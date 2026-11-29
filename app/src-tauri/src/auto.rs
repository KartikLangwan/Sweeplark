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
    st.next_in_secs = enabled.then(|| match r.last_run {
        Some(t) => every.saturating_sub(t.elapsed().as_secs()),
        None => 0,
    });
    st
}

fn run_once(app: &AppHandle) {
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
    if let Ok(mut m) = state.boost_monitor.lock() {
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
    if (a.eco_cpu || a.eco_gpu)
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

    // 2. Safe junk the user chose. Only safe cleaners; personal-looking files stay.
    let mut junk_freed = 0u64;
    if a.clean_junk && !a.cleaners.is_empty() {
        let ctx = ScanContext::system(&s);
        let mut opts = ScanOptions::safe_only(&s);
        opts.only = Some(a.cleaners.clone());
        let report = cleaner::scan(&state.rules, &ctx, &opts);
        let ids: Vec<String> = report
            .cleaners
            .iter()
            .filter(|c| {
                c.risk == Risk::Safe
                    && matches!(c.status, PreviewStatus::Ready)
                    && c.files > c.flagged_count()
            })
            .map(|c| c.id.clone())
            .collect();
        if !ids.is_empty() {
            match Ledger::open(&state.paths.ledger_db()) {
                Ok(ledger) => match cleaner::clean(
                    &report,
                    &ids,
                    false,
                    &[],
                    &ctx.guard,
                    &ProcessList::current(),
                    &state.rules,
                    Some(&ledger),
                ) {
                    Ok(r) => junk_freed = r.freed_bytes,
                    Err(e) => error = Some(e.to_string()),
                },
                Err(e) => error = Some(e.to_string()),
            }
        }
    }
    if let Some(e) = &error {
        sweeplark_core::log::warn(&format!("Auto mode: {e}"));
    }

    // 3. Tell the user, in the inbox (always) and as a pop-up (if allowed).
    let did = ram_freed > 0 || junk_freed > 0 || eco_apps > 0;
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
            let data = serde_json::json!({ "ram_freed": ram_freed, "junk_freed": junk_freed, "eco_apps": eco_apps, "source": "auto" });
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
        r.status.last_ram_percent = pct;
        r.status.last_ram_freed = ram_freed;
        r.status.last_junk_freed = junk_freed;
        r.status.last_eco_apps = eco_apps;
        r.status.total_ram_freed += ram_freed;
        r.status.total_junk_freed += junk_freed;
        r.status.runs += 1;
        r.status.last_error = error;
        r.last_at = Some(chrono::Local::now().to_rfc3339());
    }
}

/// Run a check now (the "Run now" button, and the timer).
pub fn run_now(app: &AppHandle) {
    {
        let Ok(mut r) = rt().lock() else { return };
        if r.running {
            return;
        }
        r.running = true;
    }
    // A bug in one check must never leave Auto stuck as "running" or stop the timer.
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_once(app))).is_err() {
        sweeplark_core::log::error("Auto mode: a check failed unexpectedly");
        if let Ok(mut r) = rt().lock() {
            r.status.last_error =
                Some("The last check failed unexpectedly; it will try again next time.".into());
        }
    }
    if let Ok(mut r) = rt().lock() {
        r.running = false;
        r.last_run = Some(Instant::now());
    }
}

pub fn start(app: AppHandle) {
    std::thread::Builder::new()
        .name("sweeplark-auto".into())
        .spawn(move || {
            // Let the app finish starting before the first check.
            std::thread::sleep(Duration::from_secs(45));
            loop {
                let (on, every) = app
                    .state::<AppState>()
                    .settings
                    .lock()
                    .map(|s| {
                        (
                            s.auto.enabled,
                            Duration::from_secs(u64::from(s.auto.interval_minutes) * 60),
                        )
                    })
                    .unwrap_or((false, Duration::from_secs(600)));
                if on {
                    let due = rt()
                        .lock()
                        .map(|r| r.last_run.is_none_or(|t| t.elapsed() >= every))
                        .unwrap_or(false);
                    if due {
                        run_now(&app);
                    }
                }
                std::thread::sleep(Duration::from_secs(15));
            }
        })
        .expect("auto thread");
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
