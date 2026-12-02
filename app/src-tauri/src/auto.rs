//! Auto mode: set once, then it works quietly in the background. Every few minutes (the
//! user picks) it looks at RAM. If RAM is at or above the limit, it frees RAM from
//! background apps. It also cleans the safe junk the user chose (never personal files:
//! anything that looks like the user's own file is kept back by the cleaner).

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use sweeplark_core::Risk;
use sweeplark_core::agent::store::{AgentStore, MessageKind};
use sweeplark_core::boost::{self, BoostOptions};
use sweeplark_core::clean_schedule::{self, Decision, Inputs, SkipReason};
use sweeplark_core::cleaner::{self, PreviewStatus, ScanContext, ScanOptions};
use sweeplark_core::ledger::{ChangeStatus, Ledger, NewChange};
use sweeplark_core::platform::processes::ProcessList;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;

#[derive(Default)]
struct Runtime {
    last_run: Option<Instant>,
    last_at: Option<String>,
    running: bool,
    status: AutoStatus,
    /// Last junk clean, loaded from the agent store on first use so a restart keeps the schedule.
    last_clean: Option<chrono::DateTime<chrono::Local>>,
    last_clean_loaded: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AutoStatus {
    /// When the last check finished (RFC 3339), if any since the app started.
    pub last_at: Option<String>,
    pub last_ram_percent: Option<f64>,
    pub last_ram_freed: u64,
    pub last_junk_freed: u64,
    pub last_eco_apps: u32,
    pub total_ram_freed: u64,
    pub total_junk_freed: u64,
    pub runs: u32,
    pub running: bool,
    /// Seconds until the next check (None while Auto mode is off).
    pub next_in_secs: Option<u64>,
    pub last_error: Option<String>,
    /// When junk was last cleaned (RFC 3339), kept across restarts.
    pub last_clean_at: Option<String>,
    /// Why a planned clean was held back right now: "not_idle", "on_battery" or "fullscreen".
    pub clean_skip: Option<String>,
    /// Size found in the last "preview only" run (nothing was deleted).
    pub last_preview_bytes: u64,
}

fn rt() -> &'static Mutex<Runtime> {
    static RT: OnceLock<Mutex<Runtime>> = OnceLock::new();
    RT.get_or_init(|| Mutex::new(Runtime::default()))
}

pub fn status(app: &AppHandle) -> AutoStatus {
    let (enabled, every) = app
        .state::<AppState>()
        .settings
        .lock()
        .map(|s| (s.auto.enabled, u64::from(s.auto.interval_minutes) * 60))
        .unwrap_or((false, 600));
    let Ok(r) = rt().lock() else {
        return AutoStatus::default();
    };
    let mut st = r.status.clone();
    st.running = r.running;
    st.last_at = r.last_at.clone();
    st.last_clean_at = r.last_clean.map(|t| t.to_rfc3339());
    st.next_in_secs = enabled.then(|| match r.last_run {
        Some(t) => every.saturating_sub(t.elapsed().as_secs()),
        None => 0,
    });
    st
}

const CLEAN_KEY: &str = "auto_junk_last";

fn skip_name(r: SkipReason) -> &'static str {
    match r {
        SkipReason::NotIdle => "not_idle",
        SkipReason::OnBattery => "on_battery",
        SkipReason::Fullscreen => "fullscreen",
    }
}

/// The disk is looked at most every 5 minutes (the timer itself ticks every 15 seconds).
fn disk_probe_due() -> bool {
    static LAST: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    let Ok(mut g) = LAST.get_or_init(|| Mutex::new(None)).lock() else { return false };
    if g.is_none_or(|t| t.elapsed() >= Duration::from_secs(300)) {
        *g = Some(Instant::now());
        true
    } else {
        false
    }
}

fn clean_inputs(with_disk: bool) -> Inputs {
    use sweeplark_core::platform::system;
    let free = with_disk
        .then(|| sweeplark_core::health::snapshot(false))
        .and_then(|h| {
            h.system_disk()
                .filter(|d| d.total_bytes > 0)
                .map(|d| ((d.free_bytes as f64 / d.total_bytes as f64) * 100.0).round().min(100.0) as u8)
        });
    Inputs {
        idle_secs: system::idle_seconds(),
        on_battery: system::battery().and_then(|b| b.on_ac_power).is_some_and(|ac| !ac),
        fullscreen: system::fullscreen_foreground().is_some(),
        system_free_percent: free,
    }
}

/// The last junk clean, from memory or (first time) from the persisted store.
fn last_clean(state: &AppState) -> Option<chrono::DateTime<chrono::Local>> {
    let mut r = rt().lock().ok()?;
    if !r.last_clean_loaded {
        r.last_clean_loaded = true;
        if let Ok(store) = AgentStore::open(&state.paths.data_dir.join("agent.db"))
            && let Ok(Some(t)) = store.get_time(CLEAN_KEY)
        {
            r.last_clean = Some(t.with_timezone(&chrono::Local));
        }
    }
    r.last_clean
}

fn remember_clean(state: &AppState) {
    let now = chrono::Local::now();
    if let Ok(mut r) = rt().lock() {
        r.last_clean = Some(now);
        r.last_clean_loaded = true;
    }
    if let Ok(store) = AgentStore::open(&state.paths.data_dir.join("agent.db")) {
        let _ = store.set_time(CLEAN_KEY, now.with_timezone(&chrono::Utc));
    }
}

/// Should the junk clean run now, according to the user's schedule and conditions?
fn clean_decision(app: &AppHandle) -> Decision {
    let state = app.state::<AppState>();
    let Ok(s) = state.settings.lock().map(|s| s.clone()) else { return Decision::NotYet };
    if !s.auto.enabled || !s.auto.clean_junk {
        return Decision::NotYet;
    }
    let now = chrono::Local::now();
    let last = last_clean(&state);
    // Cheap check first (no PC state): is a run planned at all? The disk is only read when a
    // run is planned or the low-disk trigger is on and 5 minutes have passed.
    let (sched, cond) = (&s.auto.clean_schedule, &s.auto.clean_conditions);
    let planned = clean_schedule::decide(now, last, sched, cond, &Inputs { idle_secs: u64::MAX, ..Default::default() })
        == Decision::Run;
    let probe_disk = cond.disk_low_percent > 0 && disk_probe_due();
    if !planned && !probe_disk {
        return Decision::NotYet;
    }
    clean_schedule::decide(now, last, sched, cond, &clean_inputs(probe_disk))
}

struct CleanResult {
    freed: u64,
    /// Bytes found by a preview-only run.
    previewed: u64,
    error: Option<String>,
}

/// Junk cleaning: the Safe cleaners the user ticked, plus "Ask first" cleaners only if the
/// user ticked those one by one. Personal-looking files, privacy data and anything that needs
/// administrator rights without having it are never touched.
fn clean_junk(state: &AppState, s: &sweeplark_core::settings::Settings) -> CleanResult {
    let a = &s.auto;
    let mut res = CleanResult { freed: 0, previewed: 0, error: None };
    let mut ctx = ScanContext::system(s);
    if a.clean_limits.min_age_hours_floor > 0 {
        // Files count as younger by the floor, so the effective minimum age only goes up.
        ctx.now -= Duration::from_secs(u64::from(a.clean_limits.min_age_hours_floor) * 3600);
    }

    // Safe cleaners (the usual list).
    let mut reports = Vec::new();
    if !a.cleaners.is_empty() {
        let mut opts = ScanOptions::safe_only(s);
        opts.only = Some(a.cleaners.clone());
        reports.push((cleaner::scan(&state.rules, &ctx, &opts), false));
    }
    // "Ask first" cleaners: only ids that really are Ask, not privacy, and ticked by the user.
    let extra: Vec<String> = a
        .extra_cleaners
        .iter()
        .filter(|id| state.rules.get(id).is_some_and(|d| d.risk == Risk::Ask && !d.privacy))
        .cloned()
        .collect();
    if !extra.is_empty() {
        let mut opts = ScanOptions::from_settings(s);
        opts.max_risk = Risk::Ask;
        opts.include_privacy = false;
        opts.only = Some(extra.clone());
        opts.enabled = extra;
        reports.push((cleaner::scan(&state.rules, &ctx, &opts), true));
    }

    for (report, confirmed) in reports {
        let candidates: Vec<(String, u64)> = report
            .cleaners
            .iter()
            .filter(|c| {
                matches!(c.status, PreviewStatus::Ready)
                    && c.files > c.flagged_count()
                    && (c.risk == Risk::Safe || (confirmed && c.risk == Risk::Ask))
            })
            .map(|c| (c.id.clone(), c.bytes.saturating_sub(c.flagged_bytes)))
            .collect();
        if candidates.is_empty() {
            continue;
        }
        let ids = clean_schedule::within_cap(candidates.clone(), a.clean_limits.max_gb_per_run);
        if a.clean_limits.preview_only {
            res.previewed += candidates.iter().filter(|(id, _)| ids.contains(id)).map(|(_, b)| *b).sum::<u64>();
            continue;
        }
        match Ledger::open(&state.paths.ledger_db()) {
            Ok(ledger) => match cleaner::clean(
                &report,
                &ids,
                confirmed,
                &[],
                &ctx.guard,
                &ProcessList::current(),
                &state.rules,
                Some(&ledger),
            ) {
                Ok(r) => res.freed += r.freed_bytes,
                Err(e) => res.error = Some(e.to_string()),
            },
            Err(e) => res.error = Some(e.to_string()),
        }
    }
    res
}

fn run_once(app: &AppHandle, do_checks: bool, do_clean: bool) {
    let state = app.state::<AppState>();
    let s = match state.settings.lock() {
        Ok(s) => s.clone(),
        Err(_) => return,
    };
    let a = &s.auto;
    let mut error: Option<String> = None;

    // 1. RAM: above the limit, background apps give memory back (and, if allowed, the standby list is emptied).
    let mut pct = None;
    let mut ram_freed = 0u64;
    if do_checks && let Ok(mut m) = state.boost_monitor.lock() {
        let st = m.sample();
        let p = st.ram_used as f64 / st.ram_total.max(1) as f64 * 100.0;
        pct = Some(p);
        if a.free_ram && p >= f64::from(a.ram_limit_percent) {
            let opts = BoostOptions {
                trim_ram: true,
                purge_standby: a.purge_standby && sweeplark_core::platform::system::is_admin(),
                ..Default::default()
            };
            let r = boost::apply(&mut m, &opts, &s.boost.never, None);
            ram_freed = r.ram_before.saturating_sub(r.ram_after);
            sweeplark_core::log::info(&format!(
                "Auto mode: RAM at {p:.0}%, freed {ram_freed} bytes from {} processes",
                r.trimmed
            ));
        }
    }

    // 1b. CPU / GPU: if either stays high, calm heavy background apps (Efficiency mode, undoable in History).
    let mut eco_apps = 0u32;
    if do_checks
        && (a.eco_cpu || a.eco_gpu)
        && let Ok(mut m) = state.boost_monitor.lock()
    {
        // Average a few short samples: one reading is too jumpy to act on.
        let (mut cpu_sum, mut gpu_sum, mut gpu_seen) = (0.0f32, 0.0f32, 0u32);
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(700));
            let st = m.sample();
            cpu_sum += st.cpu_percent;
            if let Some(g) = st.gpu_percent {
                gpu_sum += g;
                gpu_seen += 1;
            }
        }
        let cpu = cpu_sum / 3.0;
        let gpu = if gpu_seen > 0 {
            Some(gpu_sum / gpu_seen as f32)
        } else {
            None
        };
        let cpu_hot = a.eco_cpu && cpu >= f32::from(a.cpu_limit_percent);
        let gpu_hot = a.eco_gpu && gpu.is_some_and(|g| g >= f32::from(a.gpu_limit_percent));
        if cpu_hot || gpu_hot {
            let opts = BoostOptions {
                eco_cpu: cpu_hot,
                eco_gpu: gpu_hot,
                ..Default::default()
            };
            let report = boost::apply(&mut m, &opts, &s.boost.never, None);
            eco_apps = report.eco.len() as u32;
            let revert = report.revert_steps();
            if !revert.is_empty()
                && let Ok(ledger) = Ledger::open(&state.paths.ledger_db())
            {
                let what = match (cpu_hot, gpu_hot) {
                    (true, true) => format!("CPU {cpu:.0}%, GPU {:.0}%", gpu.unwrap_or(0.0)),
                    (true, false) => format!("CPU {cpu:.0}%"),
                    _ => format!("GPU {:.0}%", gpu.unwrap_or(0.0)),
                };
                let _ = ledger.record(&NewChange {
                    category: "boost".into(),
                    title: format!("Auto: {eco_apps} background apps calmed ({what})"),
                    risk: Risk::Safe,
                    status: ChangeStatus::Applied,
                    bytes_freed: 0,
                    items: u64::from(eco_apps),
                    details: serde_json::to_value(&report).unwrap_or_default(),
                    revert,
                });
            }
        }
    }

    // 2. Junk the user chose, on the user's own schedule (see `clean_decision`).
    let mut junk_freed = 0u64;
    let mut previewed = 0u64;
    if do_clean && a.clean_junk && (!a.cleaners.is_empty() || !a.extra_cleaners.is_empty()) {
        let r = clean_junk(&state, &s);
        junk_freed = r.freed;
        previewed = r.previewed;
        error = r.error;
        remember_clean(&state);
    }
    if let Some(e) = &error {
        sweeplark_core::log::warn(&format!("Auto mode: {e}"));
    }

    // 3. Tell the user, in the inbox (always) and as a pop-up (if allowed).
    let did = ram_freed > 0 || junk_freed > 0 || eco_apps > 0 || previewed > 0;
    if did {
        let lang = s.language;
        let (ram, junk) = (
            sweeplark_core::util::format_bytes(ram_freed),
            sweeplark_core::util::format_bytes(junk_freed),
        );
        let pct_txt = pct.map(|p| format!("{p:.0}%")).unwrap_or_default();
        let mut parts: Vec<String> = Vec::new();
        if ram_freed > 0 {
            parts.push(match lang {
                sweeplark_core::Lang::En => format!("freed {ram} of RAM (it was {pct_txt} full)"),
                _ => format!("{ram} RAM khaali ki (RAM {pct_txt} bhari thi)"),
            });
        }
        if junk_freed > 0 {
            parts.push(match lang {
                sweeplark_core::Lang::En => format!("cleaned {junk} of junk"),
                _ => format!("{junk} kachra saaf kiya"),
            });
        }
        if previewed > 0 {
            let p = sweeplark_core::util::format_bytes(previewed);
            parts.push(match lang {
                sweeplark_core::Lang::En => format!("found {p} that could be cleaned (preview only, nothing deleted)"),
                _ => format!("{p} saaf ho sakta tha (sirf preview, kuch delete nahi hua)"),
            });
        }
        if eco_apps > 0 {
            parts.push(match lang {
                sweeplark_core::Lang::En => format!("calmed {eco_apps} busy background apps"),
                _ => format!("{eco_apps} bhari background apps shaant ki"),
            });
        }
        let body = match lang {
            sweeplark_core::Lang::En => format!("Auto mode just {}.", parts.join(", ")),
            _ => format!("Auto mode ne abhi: {}.", parts.join(", ")),
        };
        // Optional: the offline AI words the message. Never while RAM is still tight, so the
        // model cannot add to the problem; it is unloaded again right after.
        let ai_body = if a.use_ai && pct.is_some_and(|p| p < 88.0) {
            ai_summary(app, &s, &parts)
        } else {
            None
        };
        let title = match lang {
            sweeplark_core::Lang::En => "Auto mode cleaned up",
            _ => "Auto mode ne safai ki",
        };
        if let Ok(store) = AgentStore::open(&state.paths.data_dir.join("agent.db")) {
            let data = serde_json::json!({ "ram_freed": ram_freed, "junk_freed": junk_freed, "eco_apps": eco_apps, "preview_bytes": previewed, "source": "auto" });
            let _ = store.add_message(
                MessageKind::Cleanup,
                title,
                &body,
                ai_body.as_deref(),
                &data,
            );
            let _ = app.emit("inbox-changed", ());
        }
        if a.notify {
            let _ = app
                .notification()
                .builder()
                .title("Sweeplark · Auto")
                .body(ai_body.as_deref().unwrap_or(&body))
                .show();
        }
    }

    if let Ok(mut r) = rt().lock() {
        if do_checks {
            r.status.last_ram_percent = pct;
            r.status.last_ram_freed = ram_freed;
            r.status.last_eco_apps = eco_apps;
        }
        if do_clean {
            r.status.last_junk_freed = junk_freed;
            r.status.last_preview_bytes = previewed;
            r.status.clean_skip = None;
        }
        r.status.total_ram_freed += ram_freed;
        r.status.total_junk_freed += junk_freed;
        r.status.runs += 1;
        r.status.last_error = error;
        r.last_at = Some(chrono::Local::now().to_rfc3339());
    }
}

/// Run everything now (the "Run now" button): the RAM/CPU check and the junk clean, ignoring
/// the schedule and conditions (the size cap and preview-only still apply).
pub fn run_now(app: &AppHandle) {
    run_parts(app, true, true);
}

fn run_parts(app: &AppHandle, do_checks: bool, do_clean: bool) {
    {
        let Ok(mut r) = rt().lock() else { return };
        if r.running {
            return;
        }
        r.running = true;
    }
    // A bug in one check must never leave Auto stuck as "running" or stop the timer.
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_once(app, do_checks, do_clean))).is_err() {
        sweeplark_core::log::error("Auto mode: a check failed unexpectedly");
        if let Ok(mut r) = rt().lock() {
            r.status.last_error =
                Some("The last check failed unexpectedly; it will try again next time.".into());
        }
    }
    if let Ok(mut r) = rt().lock() {
        r.running = false;
        if do_checks {
            r.last_run = Some(Instant::now());
        }
    }
}

pub fn start(app: AppHandle) {
    let spawned = std::thread::Builder::new().name("sweeplark-auto".into()).spawn(move || {
        // Let the app finish starting before the first check.
        std::thread::sleep(Duration::from_secs(45));
        loop {
            let (on, every) = app
                .state::<AppState>()
                .settings
                .lock()
                .map(|s| (s.auto.enabled, Duration::from_secs(u64::from(s.auto.interval_minutes) * 60)))
                .unwrap_or((false, Duration::from_secs(600)));
            if on {
                // The RAM/CPU check keeps its own interval ...
                let check_due = rt().lock().map(|r| r.last_run.is_none_or(|t| t.elapsed() >= every)).unwrap_or(false);
                // ... junk cleaning follows the schedule and conditions the user set.
                let decision = clean_decision(&app);
                if let Ok(mut r) = rt().lock() {
                    r.status.clean_skip = match decision {
                        Decision::Skip(why) => Some(skip_name(why).to_string()),
                        _ => None,
                    };
                }
                let do_clean = decision == Decision::Run;
                if check_due || do_clean {
                    run_parts(&app, check_due, do_clean);
                }
            }
            std::thread::sleep(Duration::from_secs(15));
        }
    });
    if let Err(e) = spawned {
        sweeplark_core::log::error(&format!("Auto mode could not start: {e}"));
    }
}

/// Ask the offline model to word the message. Loads the chosen model for this one call and
/// unloads it again if Auto was the one that loaded it.
fn ai_summary(
    app: &AppHandle,
    s: &sweeplark_core::settings::Settings,
    parts: &[String],
) -> Option<String> {
    let state = app.state::<AppState>();
    let mut cfg = s.clone();
    cfg.ai.enabled = true;
    if let Some(t) = s.auto.ai_tier {
        cfg.ai.tier = Some(t);
    }
    if cfg.ai.provider != sweeplark_core::settings::AiProvider::Local {
        cfg.ai.provider = sweeplark_core::settings::AiProvider::Local;
    }
    let was_loaded = state.ai.is_loaded();
    let facts = format!(
        "Auto mode just ran on its schedule and: {}.",
        parts.join("; ")
    );
    let out = state
        .ai
        .with_model(&cfg, |client, _| {
            sweeplark_core::ai::narrate(client, "auto cleanup note", parts, &facts, s.language)
        })
        .ok()
        .flatten();
    if !was_loaded {
        state.ai.unload_gentle();
    }
    out
}
