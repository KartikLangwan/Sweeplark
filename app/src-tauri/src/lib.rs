//! Sweeplark desktop shell: window + tray + background agent around `sweeplark-core`.
//!
//! Lightness: the window (and its WebView, ~100 MB) only exists while it is open. Closing it
//! frees that memory; the tray and the background agent keep running with a few MB.

mod ai_engine;
mod auto;
mod commands;
mod game;
mod host;
mod pc;
mod tray;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sweeplark_core::agent::store::AgentStore;
use sweeplark_core::ai::catalog::Catalog;
use sweeplark_core::cleaner::{RuleSet, ScanReport};
use sweeplark_core::ledger::Ledger;
use sweeplark_core::optimize::OptimizePlan;
use sweeplark_core::paths::AppPaths;
use sweeplark_core::settings::Settings;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindowBuilder};

use crate::ai_engine::AiEngine;

pub struct AppState {
    pub paths: AppPaths,
    pub settings: Mutex<Settings>,
    pub rules: RuleSet,
    pub catalog: Catalog,
    pub ledger: Mutex<Ledger>,
    pub store: Mutex<AgentStore>,
    pub last_scan: Mutex<Option<ScanReport>>,
    pub last_plan: Mutex<Option<OptimizePlan>>,
    pub ai: AiEngine,
    pub update: Mutex<Option<sweeplark_core::update::UpdateInfo>>,
    pub tweaks: sweeplark_core::tweaks::TweakSet,
    pub monitor: LazyMonitor,
    /// Boost, Game mode and RAM guard have their own monitor: their slow steps (GPU sampling,
    /// memory cleanup) never make the live stats or the tray wait.
    pub boost_monitor: LazyMonitor,
    /// PC facts for tweak conditions, read once.
    pub tweak_ctx: Mutex<Option<sweeplark_core::tweaks::TweakContext>>,
    /// A restore point was made (or tried) in this session.
    pub restore_point_done: AtomicBool,
    /// Page to open when the window is created (tray menu, notifications).
    pub pending_page: Mutex<Option<String>>,
    pub game: Mutex<game::GameState>,
    pub last_uninstalled: Mutex<Option<sweeplark_core::apps::InstalledApp>>,
}

/// A live-stats monitor made on first use. Making one opens performance counters and the
/// NVIDIA library, which can take seconds: that must not happen on the main thread while the
/// app starts (the window would appear late, or the start would look like it failed).
#[derive(Default)]
pub struct LazyMonitor(Mutex<Option<sweeplark_core::monitor::Monitor>>);

pub struct MonitorGuard<'a>(std::sync::MutexGuard<'a, Option<sweeplark_core::monitor::Monitor>>);

impl LazyMonitor {
    pub fn lock(&self) -> Result<MonitorGuard<'_>, &'static str> {
        let mut g = self.0.lock().map_err(|_| "monitor unavailable")?;
        if g.is_none() {
            *g = Some(sweeplark_core::monitor::Monitor::new());
        }
        Ok(MonitorGuard(g))
    }
}

impl std::ops::Deref for MonitorGuard<'_> {
    type Target = sweeplark_core::monitor::Monitor;
    fn deref(&self) -> &Self::Target {
        self.0.as_ref().expect("made in lock()")
    }
}

impl std::ops::DerefMut for MonitorGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0.as_mut().expect("made in lock()")
    }
}

impl AppState {
    fn new() -> Result<Self, String> {
        let paths = AppPaths::discover().map_err(|e| e.to_string())?;
        paths.ensure().map_err(|e| e.to_string())?;
        sweeplark_core::log::init(&paths.data_dir.join("logs"));
        sweeplark_core::log::info(&format!(
            "Sweeplark {} starting ({}{})",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            if AppPaths::is_portable() {
                ", portable"
            } else {
                ""
            }
        ));
        let settings = Settings::load(&paths.settings_file());
        let ledger = Ledger::open(&paths.ledger_db()).map_err(|e| e.to_string())?;
        let store =
            AgentStore::open(&paths.data_dir.join("agent.db")).map_err(|e| e.to_string())?;
        let catalog = Catalog::builtin();
        Ok(Self {
            ai: AiEngine::new(&paths.data_dir, catalog.clone()),
            paths,
            settings: Mutex::new(settings),
            rules: RuleSet::builtin(),
            catalog,
            ledger: Mutex::new(ledger),
            store: Mutex::new(store),
            last_scan: Mutex::new(None),
            last_plan: Mutex::new(None),
            update: Mutex::new(None),
            tweaks: sweeplark_core::tweaks::TweakSet::builtin(),
            monitor: LazyMonitor::default(),
            boost_monitor: LazyMonitor::default(),
            tweak_ctx: Mutex::new(None),
            restore_point_done: AtomicBool::new(false),
            pending_page: Mutex::new(None),
            game: Mutex::new(game::GameState::default()),
            last_uninstalled: Mutex::new(None),
        })
    }
}

/// The window is being created right now (a second click must not make a second one).
static CREATING: AtomicBool = AtomicBool::new(false);

/// Clears `CREATING` even if window creation panics (otherwise "Open" would do nothing).
struct CreatingGuard;
impl Drop for CreatingGuard {
    fn drop(&mut self) {
        CREATING.store(false, Ordering::SeqCst);
    }
}

/// A 1180x760 window is taller than a 150 % 1080p work area and would fill the screen.
fn fit_to_screen(w: &tauri::WebviewWindow) {
    let Ok(Some(m)) = w.current_monitor() else { return };
    let scale = m.scale_factor();
    let wa = m.size().to_logical::<f64>(scale);
    let (max_w, max_h) = (wa.width * 0.88, wa.height * 0.85);
    let Ok(cur) = w.inner_size() else { return };
    let cur = cur.to_logical::<f64>(scale);
    if cur.width > max_w || cur.height > max_h {
        let _ = w.set_size(tauri::LogicalSize::new(cur.width.min(max_w), cur.height.min(max_h)));
        let _ = w.center();
    }
}

/// Show the window, creating it (and its WebView) if it was closed.
///
/// Creating a WebView2 window directly inside an event handler (tray click, tray menu,
/// single-instance callback) deadlocks on Windows, so the window is always built on its own
/// thread: the build is handed to the event loop, which creates it once it is free.
pub fn show_main(app: &AppHandle, page: Option<&str>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        if let Some(p) = page {
            let _ = app.emit("navigate", p);
        }
        return;
    }
    if let Some(p) = page
        && let Ok(mut g) = app.state::<AppState>().pending_page.lock()
    {
        *g = Some(p.to_string());
    }
    if CREATING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("sweeplark-window".into())
        .spawn(move || {
            let _guard = CreatingGuard;
            create_main(&app);
        });
    if spawned.is_err() {
        CREATING.store(false, Ordering::SeqCst);
        sweeplark_core::log::error("could not start the window thread");
    }
}

fn create_main(app: &AppHandle) {
    let Some(cfg) = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
        .cloned()
    else {
        sweeplark_core::log::error("window \"main\" missing from tauri.conf.json");
        return;
    };
    match WebviewWindowBuilder::from_config(app, &cfg).and_then(|b| b.build()) {
        Ok(w) => {
            let _ = w.unmaximize();
            let _ = w.set_fullscreen(false);
            fit_to_screen(&w);
            let _ = w.show();
            let _ = w.set_focus();
            // Also checked by the release smoke test.
            sweeplark_core::log::info("window opened");
        }
        Err(e) => {
            sweeplark_core::log::error(&format!("could not create the window: {e}"));
            if let Ok(mut g) = app.state::<AppState>().pending_page.lock() {
                *g = None;
            }
            // Only blame WebView2 when the window really failed (the registry check alone
            // can be wrong, and must never stop a working PC from opening the window).
            if sweeplark_core::platform::system::webview2_installed() {
                sweeplark_core::platform::system::message_box(
                    "Sweeplark",
                    &format!("Sweeplark could not open its window:\n{e}"),
                );
            } else {
                sweeplark_core::platform::system::message_box(
                    "Sweeplark",
                    "Sweeplark needs the Microsoft Edge WebView2 Runtime to show its window.\n\nIt will open the download page now. Install it, then open Sweeplark again.",
                );
                let _ = commands::open_url(
                    "https://developer.microsoft.com/microsoft-edge/webview2/".into(),
                );
            }
        }
    }
}

/// Tray icon shows an amber dot while something waits for the user.
pub fn refresh_tray(app: &AppHandle) {
    let attention = app
        .state::<AppState>()
        .store
        .lock()
        .map(|s| !s.pending_approvals().unwrap_or_default().is_empty())
        .unwrap_or(false);
    tray::set_attention(app, attention);
}

/// Tell an open window that settings changed outside the Settings page.
pub fn settings_changed(app: &AppHandle) {
    let _ = app.emit("settings-changed", ());
}

/// The background agent: one tick a minute on its own thread.
fn start_agent(app: AppHandle) {
    let spawned = std::thread::Builder::new().name("sweeplark-agent".into()).spawn(move || {
        // Let Windows finish logging in before the first sample.
        std::thread::sleep(Duration::from_secs(20));
        loop {
            // A bug in one tick must not end the daily reports and alerts for the rest of the session.
            let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host::run_tick(&app);
                refresh_tray(&app);
            }));
            if ok.is_err() {
                sweeplark_core::log::error("agent: a background tick failed unexpectedly; it will try again");
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
    if let Err(e) = spawned {
        sweeplark_core::log::error(&format!("agent could not start: {e}"));
    }
}

/// Unload the chat model after it sat idle for the configured time.
fn start_ai_janitor(app: AppHandle) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(15));
            let state = app.state::<AppState>();
            let secs = state
                .settings
                .lock()
                .map(|s| s.ai.unload_after_secs)
                .unwrap_or(120);
            state.ai.unload_if_idle(Duration::from_secs(secs.max(30)));
        }
    });
}

pub fn quit(app: &AppHandle) {
    sweeplark_core::log::info("quit");
    app.state::<AppState>().ai.unload();
    app.exit(0);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let background = std::env::args().any(|a| a == "--background");
    // Started by "Restart as administrator": wait (up to 10 s) for the old copy to close, so
    // the single-instance check doesn't hand this start back to it.
    if let Some(pid) = std::env::args().find_map(|a| {
        a.strip_prefix("--wait-parent=")
            .and_then(|p| p.parse::<u32>().ok())
    }) {
        for _ in 0..100 {
            if !sweeplark_core::platform::system::process_alive(pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    // "--page=clean" (set by "Restart as administrator") opens that page.
    let start_page = std::env::args().find_map(|a| a.strip_prefix("--page=").map(str::to_string));
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        sweeplark_core::log::error(&format!("crash: {info}"));
        default_hook(info);
        // A crash on the main thread ends the app: say so instead of vanishing. (Background
        // jobs only fail on their own and report the error to the window.)
        if std::thread::current().name() == Some("main") {
            sweeplark_core::platform::system::message_box(
                "Sweeplark",
                &format!(
                    "Sweeplark ran into a problem and has to close:\n{info}\n\nThe details are in the log file."
                ),
            );
        }
    }));
    let app = tauri::Builder::default()
        // A second start hands over to the running copy (often the one in the tray), and
        // opens the page it asked for ("--page=clean"), if any.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            let page = args
                .iter()
                .find_map(|a| a.strip_prefix("--page="))
                .filter(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase()));
            // A sign-in start (autostart) while Sweeplark already runs must not open the window.
            if args.iter().any(|a| a == "--background") && page.is_none() && app.tray_by_id("main").is_some() {
                return;
            }
            show_main(app, page)
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::Builder::new().args(["--background"]).build())
        .setup(move |app| {
            // A setup error would make Tauri panic and the app vanish without a word.
            let state = match AppState::new() {
                Ok(s) => s,
                Err(e) => {
                    sweeplark_core::log::error(&format!("could not start: {e}"));
                    sweeplark_core::platform::system::message_box(
                        "Sweeplark",
                        &format!("Sweeplark could not start:\n{e}\n\nPlease report this problem and include the log file."),
                    );
                    std::process::exit(1);
                }
            };
            if let Some(p) = start_page.clone()
                && let Ok(mut g) = state.pending_page.lock()
            {
                *g = Some(p);
            }
            app.manage(state);
            // Without a tray the window is the only way in: then closing it quits (see below).
            if let Err(e) = tray::build(app.handle()) {
                sweeplark_core::log::error(&format!("could not create the tray icon: {e}"));
            }
            refresh_tray(app.handle());
            commands::apply_autostart(app.handle());
            if !background {
                show_main(app.handle(), None);
            } else if app.tray_by_id("main").is_none() {
                // Sign-in: the notification area may not be ready yet. Stay hidden and retry;
                // only if there is still no tray after two minutes is the window shown.
                tray::build_with_retry(app.handle().clone());
            }
            start_agent(app.handle().clone());
            start_ai_janitor(app.handle().clone());
            game::start(app.handle().clone());
            auto::start(app.handle().clone());
            commands::start_update_check(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::auto_status,
            commands::auto_run_now,
            commands::cleaner_catalog,
            commands::get_health,
            commands::scan,
            commands::clean,
            commands::startup_list,
            commands::startup_set,
            commands::history,
            commands::undo,
            commands::optimize_plan,
            commands::optimize_apply,
            commands::optimize_undo,
            commands::settings_get,
            commands::settings_set,
            commands::settings_export,
            commands::settings_import,
            commands::inbox_list,
            commands::inbox_read,
            commands::approvals_list,
            commands::approval_decide,
            commands::ai_status,
            commands::ai_install,
            commands::ai_remove,
            commands::ai_chat,
            commands::ai_unload,
            commands::ai_warmup,
            commands::ai_providers,
            commands::ai_api_key_set,
            commands::ai_api_models,
            commands::ai_api_test,
            commands::ai_apply,
            commands::efficiency_mode,
            commands::open_windows_security,
            commands::relaunch_as_admin,
            commands::update_check,
            commands::update_install,
            commands::update_skip,
            commands::open_url,
            commands::take_pending_page,
            commands::logs_open,
            commands::bug_report,
            pc::tweaks_list,
            pc::tweak_set,
            pc::tweaks_apply_recommended,
            pc::live_stats,
            pc::process_list,
            pc::process_end,
            pc::storage_analyze,
            pc::storage_recycle,
            pc::duplicates_find,
            pc::reveal_path,
            pc::tool_run,
            pc::shutdown_schedule,
            pc::windows_tool,
            pc::hardware_info,
            pc::power_plans,
            pc::power_plan_set,
            pc::boost_plan,
            pc::boost_apply,
            pc::boost_restore,
            pc::apps_list,
            pc::app_uninstall,
            pc::app_leftovers,
            pc::app_leftovers_remove,
            pc::app_updates,
            pc::app_update,
        ])
        .build(tauri::generate_context!());
    let app = match app {
        Ok(app) => app,
        Err(e) => {
            // Without this the app would vanish without a word (no console in release builds).
            sweeplark_core::log::error(&format!("could not start: {e}"));
            sweeplark_core::platform::system::message_box(
                "Sweeplark",
                &format!(
                    "Sweeplark could not start:\n{e}\n\nPlease report this problem (Settings → Report a problem) and include the log file."
                ),
            );
            std::process::exit(1);
        }
    };
    app.run(|app, event| {
        // Closing the window frees the WebView; Sweeplark keeps running in the tray.
        // Only an explicit Quit (exit code given) ends the app. Without a tray icon, closing
        // the window quits, so Sweeplark never keeps running with no way back in.
        if let RunEvent::ExitRequested { api, code, .. } = event
            && code.is_none()
            && app.tray_by_id("main").is_some()
        {
            api.prevent_exit();
        }
    });
}
