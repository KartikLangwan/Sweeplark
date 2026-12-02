use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ai::catalog::Tier;
use crate::clean_schedule::{CleanConditions, CleanLimits, CleanSchedule};
use crate::{Lang, Result, TrustLevel};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub trust_level: TrustLevel,
    /// Folders/files the cleaner must never touch.
    pub whitelist: Vec<PathBuf>,
    /// Only empty recycle-bin items older than this many days.
    pub recycle_bin_min_age_days: u32,
    /// Browser history/cookies cleaners stay off until the user agrees once.
    pub privacy_consent: bool,
    /// Cleaner ids the user turned off.
    pub disabled_cleaners: Vec<String>,
    /// Cleaner ids (normally off by default) the user turned on.
    pub enabled_cleaners: Vec<String>,
    pub language: Lang,
    pub agent: AgentSettings,
    pub ai: AiSettings,
    /// Check GitHub for a new version at startup.
    pub check_updates: bool,
    /// A version the user chose to skip.
    pub skipped_version: Option<String>,
    pub boost: BoostSettings,
    /// Auto mode: a background routine that frees RAM and cleans chosen safe junk.
    pub auto: AutoSettings,
    /// Create a Windows restore point before Optimizer changes that need administrator.
    pub restore_point_before_tweaks: bool,
    /// Goes up on every save. A save based on an older copy is refused, so a change made
    /// meanwhile (tray, AI download) is never overwritten silently.
    pub rev: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BoostSettings {
    /// App names (without .exe) that Boost and Game mode never touch.
    pub never: Vec<String>,
    /// Game mode: when a full-screen app is in front, calm heavy background apps by
    /// themselves and put them back when the game closes.
    pub auto_game: bool,
    /// RAM guard: when RAM stays above `ram_guard_percent` for a minute, free RAM from
    /// background apps by itself (at most every 10 minutes).
    pub ram_guard: bool,
    pub ram_guard_percent: u8,
}

/// Auto mode: every `interval_minutes` the app looks at RAM. If it is above the limit it
/// frees RAM from background apps; it also cleans the chosen *safe* junk. One-time setup.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoSettings {
    pub enabled: bool,
    /// How often to check (1 to 1440 minutes).
    pub interval_minutes: u32,
    /// Free RAM when usage is at or above this percent.
    pub ram_limit_percent: u8,
    pub free_ram: bool,
    pub clean_junk: bool,
    /// Cleaner ids (safe ones only) that Auto mode may run.
    pub cleaners: Vec<String>,
    /// Show a notification when something was freed.
    pub notify: bool,
    /// Calm heavy background apps (Efficiency mode) while the CPU stays at or above the limit.
    /// Recorded in History so it can be undone.
    pub eco_cpu: bool,
    pub cpu_limit_percent: u8,
    /// Same for apps that keep the graphics card busy in the background.
    pub eco_gpu: bool,
    pub gpu_limit_percent: u8,
    /// When freeing RAM, also empty Windows' standby list (needs administrator).
    pub purge_standby: bool,
    /// Let the offline AI write the message about what Auto did. Off by default: Auto works
    /// fine with plain rules. The model is loaded only for that moment and unloaded again.
    pub use_ai: bool,
    /// Which downloaded model Auto may load (`None` = the one chosen in AI settings).
    pub ai_tier: Option<Tier>,
    /// When junk cleaning runs (separate from the RAM/CPU check above).
    pub clean_schedule: CleanSchedule,
    pub clean_conditions: CleanConditions,
    pub clean_limits: CleanLimits,
    /// "Ask first" cleaners the user ticked one by one to run unattended. Safe cleaners are in
    /// `cleaners`; privacy cleaners can never be listed here.
    pub extra_cleaners: Vec<String>,
}

/// Safe cleaners that Auto mode runs until the user picks others.
pub const AUTO_DEFAULT_CLEANERS: &[&str] = &[
    "windows.temp.user",
    "windows.thumbnails",
    "windows.crash_dumps.user",
    "windows.error_reports.user",
];

impl Default for AutoSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_minutes: 10,
            ram_limit_percent: 85,
            free_ram: true,
            clean_junk: true,
            cleaners: AUTO_DEFAULT_CLEANERS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            notify: true,
            eco_cpu: false,
            cpu_limit_percent: 90,
            eco_gpu: false,
            gpu_limit_percent: 90,
            purge_standby: false,
            use_ai: false,
            ai_tier: None,
            clean_schedule: CleanSchedule::default(),
            clean_conditions: CleanConditions::default(),
            clean_limits: CleanLimits::default(),
            extra_cleaners: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalMode {
    /// Ask before every cleanup (default).
    #[default]
    AskAlways,
    /// Clean safe junk by itself; ask only for risky items.
    RiskyOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    Off,
    #[default]
    Daily,
    Weekly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeeklySlot {
    /// 0 = Monday ... 6 = Sunday
    pub weekday: u8,
    /// "HH:MM", local time
    pub time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoCleanSettings {
    pub frequency: Frequency,
    pub time: String,
    pub weekday: u8,
    /// Wait until nobody has used the PC for a few minutes.
    pub only_when_idle: bool,
    /// Also run when the system drive gets nearly full.
    pub when_disk_low: bool,
}

impl Default for AutoCleanSettings {
    fn default() -> Self {
        Self {
            frequency: Frequency::Daily,
            time: "13:00".into(),
            weekday: 6,
            only_when_idle: true,
            when_disk_low: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NotifySettings {
    pub enabled: bool,
    pub sound: bool,
    pub max_per_day: u32,
    /// No pop-ups between these times ("HH:MM", local). Messages still go to the inbox.
    pub quiet_from: String,
    pub quiet_to: String,
}

impl Default for NotifySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            sound: true,
            max_per_day: 4,
            quiet_from: "22:30".into(),
            quiet_to: "08:00".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentSettings {
    /// Background monitor (no AI, almost no CPU).
    pub enabled: bool,
    pub start_with_windows: bool,
    pub sample_minutes: u32,
    pub daily_summary: Option<String>,
    pub weekly_summary: Option<WeeklySlot>,
    pub smart_alerts: bool,
    pub auto_clean: AutoCleanSettings,
    pub approval: ApprovalMode,
    pub notify: NotifySettings,
}

impl Default for AgentSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            start_with_windows: true,
            sample_minutes: 5,
            daily_summary: Some("21:00".into()),
            weekly_summary: Some(WeeklySlot {
                weekday: 6,
                time: "20:00".into(),
            }),
            smart_alerts: true,
            auto_clean: AutoCleanSettings::default(),
            approval: ApprovalMode::AskAlways,
            notify: NotifySettings::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    /// Turned on by the user after downloading a model.
    pub enabled: bool,
    pub tier: Option<Tier>,
    pub use_gpu: bool,
    /// Unload the model after this many idle seconds in chat.
    pub unload_after_secs: u64,
    /// Ask the AI about unclear files during automatic cleanup.
    pub review_files: bool,
    /// Let the AI write the daily/weekly summary text.
    pub write_summaries: bool,
    /// Where answers come from: the model on this PC, or the user's own API.
    pub provider: AiProvider,
    pub api: ApiSettings,
    /// Let capable models run checks and suggest actions themselves (tool calling).
    pub tool_calling: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProvider {
    #[default]
    Local,
    Api,
}

/// An OpenAI-compatible API chosen by the user. The key is stored separately (encrypted).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ApiSettings {
    /// Preset id from `ai::providers` ("custom" for anything else).
    pub preset: String,
    pub base_url: String,
    pub model: String,
    /// The model supports tool calling (most big hosted models do).
    pub tool_calling: bool,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            tier: None,
            use_gpu: true,
            unload_after_secs: 120,
            review_files: true,
            write_summaries: true,
            provider: AiProvider::Local,
            api: ApiSettings {
                preset: "gemini".into(),
                tool_calling: true,
                ..Default::default()
            },
            tool_calling: true,
        }
    }
}

impl Default for BoostSettings {
    fn default() -> Self {
        Self {
            never: Vec::new(),
            auto_game: false,
            ram_guard: false,
            ram_guard_percent: 88,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            trust_level: TrustLevel::Ask,
            whitelist: Vec::new(),
            recycle_bin_min_age_days: 7,
            privacy_consent: false,
            disabled_cleaners: Vec::new(),
            enabled_cleaners: Vec::new(),
            language: Lang::En,
            agent: AgentSettings::default(),
            ai: AiSettings::default(),
            check_updates: true,
            skipped_version: None,
            boost: BoostSettings::default(),
            auto: AutoSettings::default(),
            restore_point_before_tweaks: true,
            rev: 0,
        }
    }
}

impl Settings {
    /// Load settings; a missing or broken file gives defaults (never blocks the app).
    pub fn load(path: &Path) -> Self {
        let defaults = || {
            let mut s = Settings::default();
            // A portable copy should not register itself to start with Windows.
            if crate::paths::AppPaths::is_portable() {
                s.agent.start_with_windows = false;
            }
            s
        };
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                // A missing file is the first start. Any other read error (sharing violation,
                // permissions) must not silently lose the user's whitelist: keep a copy aside.
                if e.kind() != std::io::ErrorKind::NotFound && path.exists() {
                    let backup = path.with_extension(format!(
                        "unreadable-{}.json",
                        chrono::Utc::now().format("%Y%m%d-%H%M%S")
                    ));
                    let _ = std::fs::copy(path, &backup);
                    crate::log::warn(&format!("settings unreadable ({e}); copy kept at {}", backup.display()));
                }
                return defaults();
            }
        };
        match serde_json::from_str::<Settings>(&text) {
            Ok(s) => s.sanitized(),
            // Readable JSON with one bad value (e.g. from a newer version): keep every part
            // that still reads, so the whitelist is never dropped because of one field.
            Err(e)
                if serde_json::from_str::<serde_json::Value>(&text)
                    .is_ok_and(|v| v.is_object()) =>
            {
                let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
                let mut base = serde_json::to_value(defaults()).unwrap_or_default();
                if let (Some(obj), Some(b)) = (v.as_object(), base.as_object_mut()) {
                    for (k, val) in obj {
                        let mut trial = b.clone();
                        trial.insert(k.clone(), val.clone());
                        if serde_json::from_value::<Settings>(serde_json::Value::Object(trial))
                            .is_ok()
                        {
                            b.insert(k.clone(), val.clone());
                        } else {
                            crate::log::warn(&format!(
                                "settings: ignored unreadable \"{k}\" ({e})"
                            ));
                        }
                    }
                }
                let backup = path.with_extension(format!(
                    "broken-{}.json",
                    chrono::Utc::now().format("%Y%m%d-%H%M%S")
                ));
                let _ = std::fs::copy(path, &backup);
                serde_json::from_value::<Settings>(base)
                    .map(Settings::sanitized)
                    .unwrap_or_else(|_| defaults())
            }
            Err(e) => {
                // Keep the broken file so the whitelist and choices are not lost for good.
                let backup = path.with_extension(format!(
                    "broken-{}.json",
                    chrono::Utc::now().format("%Y%m%d-%H%M%S")
                ));
                let _ = std::fs::copy(path, &backup);
                crate::log::warn(&format!(
                    "settings file unreadable ({e}); using defaults, copy kept at {}",
                    backup.display()
                ));
                defaults()
            }
        }
    }

    /// Clamp values a hand-edited or old file might have out of range.
    pub fn sanitized(mut self) -> Self {
        let a = &mut self.agent;
        a.sample_minutes = a.sample_minutes.clamp(1, 60);
        a.auto_clean.weekday = a.auto_clean.weekday.min(6);
        a.notify.max_per_day = a.notify.max_per_day.min(50);
        if let Some(w) = a.weekly_summary.as_mut() {
            w.weekday = w.weekday.min(6);
        }
        self.recycle_bin_min_age_days = self.recycle_bin_min_age_days.min(3650);
        self.ai.unload_after_secs = self.ai.unload_after_secs.clamp(30, 3600);
        self.ai.api.model = self.ai.api.model.trim().chars().take(200).collect();
        if !self.ai.api.base_url.trim().is_empty() {
            match crate::ai::providers::normalize_base_url(&self.ai.api.base_url) {
                Ok(u) => self.ai.api.base_url = u,
                Err(_) => {
                    crate::log::warn("settings: unsafe AI address dropped");
                    self.ai.api.base_url.clear();
                }
            }
        }
        if self.ai.provider == AiProvider::Api
            && (self.ai.api.base_url.is_empty() || self.ai.api.model.is_empty())
        {
            self.ai.provider = AiProvider::Local;
        }
        // Times must be "HH:MM"; anything else would silently switch a feature off.
        let fix = |t: &mut String, default: &str| {
            if crate::agent::schedule::parse_hm(t).is_none() {
                crate::log::warn(&format!("settings: bad time \"{t}\", using {default}"));
                *t = default.into();
            }
        };
        fix(&mut self.agent.auto_clean.time, "13:00");
        fix(&mut self.agent.notify.quiet_from, "22:30");
        fix(&mut self.agent.notify.quiet_to, "08:00");
        if let Some(w) = self.agent.weekly_summary.as_mut() {
            fix(&mut w.time, "20:00");
        }
        if let Some(d) = self.agent.daily_summary.as_mut() {
            fix(d, "21:00");
        }
        self.whitelist.retain(|p| !p.as_os_str().is_empty());
        self.boost.never.retain(|n| !n.trim().is_empty());
        self.boost.ram_guard_percent = self.boost.ram_guard_percent.clamp(70, 97);
        self.auto.interval_minutes = self.auto.interval_minutes.clamp(1, 1440);
        self.auto.ram_limit_percent = self.auto.ram_limit_percent.clamp(60, 97);
        self.auto.cpu_limit_percent = self.auto.cpu_limit_percent.clamp(50, 99);
        self.auto.gpu_limit_percent = self.auto.gpu_limit_percent.clamp(50, 99);
        self.auto.cleaners.retain(|c| !c.trim().is_empty());
        self.auto.cleaners.dedup();
        self.auto.extra_cleaners.iter_mut().for_each(|c| *c = c.trim().to_string());
        self.auto.extra_cleaners.retain(|c| !c.is_empty());
        self.auto.extra_cleaners.sort();
        self.auto.extra_cleaners.dedup();
        self.auto.clean_schedule = std::mem::take(&mut self.auto.clean_schedule).sanitized();
        self.auto.clean_conditions = std::mem::take(&mut self.auto.clean_conditions).sanitized();
        self.auto.clean_limits = std::mem::take(&mut self.auto.clean_limits).sanitized();
        self
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Unique temp name: two writers (app, agent, CLI) must never share one tmp file.
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = path.with_extension(format!("json.{}.{stamp}.tmp", std::process::id()));
        let result = (|| -> Result<()> {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(&serde_json::to_vec_pretty(self)?)?;
            // On disk before the rename, so a power cut can't leave an empty settings file.
            f.sync_all()?;
            std::fs::rename(&tmp, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_roundtrip_and_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.json");
        assert_eq!(Settings::load(&p).recycle_bin_min_age_days, 7);
        let s = Settings {
            recycle_bin_min_age_days: 30,
            ..Default::default()
        };
        s.save(&p).unwrap();
        assert_eq!(Settings::load(&p).recycle_bin_min_age_days, 30);
        std::fs::write(&p, "{ broken").unwrap();
        assert_eq!(Settings::load(&p).recycle_bin_min_age_days, 7);
        // The broken file is kept, so choices like the whitelist are not lost for good.
        let kept = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().contains("broken-"));
        assert!(kept);
        // Out-of-range values from an old or hand-edited file are pulled back.
        let mut odd = Settings::default();
        odd.agent.sample_minutes = 0;
        odd.boost.ram_guard_percent = 5;
        let fixed = odd.sanitized();
        assert_eq!(fixed.agent.sample_minutes, 1);
        assert_eq!(fixed.boost.ram_guard_percent, 70);
        // One unknown value (from a newer version) keeps the rest, whitelist included.
        std::fs::write(
            &p,
            r#"{"whitelist":["C:\\keep"],"language":"klingon","recycle_bin_min_age_days":30}"#,
        )
        .unwrap();
        let partly = Settings::load(&p);
        assert_eq!(partly.whitelist, vec![std::path::PathBuf::from("C:\\keep")]);
        assert_eq!(partly.recycle_bin_min_age_days, 30);
        assert_eq!(partly.language, Lang::En);
    }

    #[test]
    fn auto_mode_is_off_by_default_and_survives_old_and_odd_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.json");
        // A file from before Auto existed: Auto is simply off with safe defaults.
        std::fs::write(&p, r#"{"recycle_bin_min_age_days":14}"#).unwrap();
        let s = Settings::load(&p);
        assert!(!s.auto.enabled && !s.auto.use_ai && !s.auto.eco_cpu && !s.auto.eco_gpu && !s.auto.purge_standby);
        assert_eq!(s.auto.interval_minutes, 10);
        assert!(s.auto.cleaners.iter().any(|c| c == "windows.temp.user"));
        // Wild values are pulled back; blank cleaner ids are dropped.
        let mut odd = Settings::default();
        odd.auto.interval_minutes = 0;
        odd.auto.ram_limit_percent = 1;
        odd.auto.cpu_limit_percent = 255;
        odd.auto.gpu_limit_percent = 0;
        odd.auto.cleaners = vec!["".into(), "  ".into(), "windows.temp.user".into()];
        let f = odd.sanitized();
        assert_eq!(f.auto.interval_minutes, 1);
        assert_eq!(f.auto.ram_limit_percent, 60);
        assert_eq!(f.auto.cpu_limit_percent, 99);
        assert_eq!(f.auto.gpu_limit_percent, 50);
        assert_eq!(f.auto.cleaners, vec!["windows.temp.user".to_string()]);
        // Old files get the new schedule defaults; wild schedule values are pulled back.
        assert_eq!(s.auto.clean_schedule.every_hours, 6);
        assert!(s.auto.extra_cleaners.is_empty() && !s.auto.clean_limits.preview_only);
        let mut wild = Settings::default();
        wild.auto.clean_schedule.every_hours = 0;
        wild.auto.clean_conditions.disk_low_percent = 99;
        wild.auto.extra_cleaners = vec![" office.file_cache ".into(), "".into(), "office.file_cache".into()];
        let w = wild.sanitized();
        assert_eq!(w.auto.clean_schedule.every_hours, 1);
        assert_eq!(w.auto.clean_conditions.disk_low_percent, 50);
        assert_eq!(w.auto.extra_cleaners, vec!["office.file_cache".to_string()]);
        let big = Settings { auto: AutoSettings { interval_minutes: 999_999, ..Default::default() }, ..Default::default() }.sanitized();
        assert_eq!(big.auto.interval_minutes, 1440);
    }
}
