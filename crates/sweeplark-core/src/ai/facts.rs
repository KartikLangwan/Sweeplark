//! "Tools" for the assistant. Small models cannot call tools reliably, so the *app* runs
//! them and hands the model a short text of measured facts. Every tool is read-only.

use std::cell::OnceCell;

use serde::{Deserialize, Serialize};

use crate::advisor::{self, Finding};
use crate::cleaner::{PreviewStatus, ScanReport};
use crate::health::HealthSnapshot;
use crate::ledger::{ChangeRecord, LedgerSummary};
use crate::startup::{Advice, StartupItem};
use crate::util::format_bytes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    Specs,
    Performance,
    Storage,
    Startup,
    Security,
    Battery,
    Heat,
    History,
    Problems,
    Optimizer,
    Graphics,
    Background,
    Apps,
    /// Size of one folder (path given by the user or the model).
    Folder,
    /// Live speeds: CPU per core, network, disk, GPU.
    Live,
    /// Hardware details (board, BIOS, memory sticks ...).
    Hardware,
    /// Junk scan per cleaner, with ids (for proposals).
    Cleanup,
    /// How the app itself is set up (auto-clean, Game mode, trust level ...).
    Settings,
}

impl Tool {
    pub const ALL: [Tool; 18] = [
        Tool::Specs,
        Tool::Performance,
        Tool::Storage,
        Tool::Startup,
        Tool::Security,
        Tool::Battery,
        Tool::Heat,
        Tool::History,
        Tool::Problems,
        Tool::Optimizer,
        Tool::Graphics,
        Tool::Background,
        Tool::Apps,
        Tool::Folder,
        Tool::Live,
        Tool::Hardware,
        Tool::Cleanup,
        Tool::Settings,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Specs => "specs",
            Tool::Performance => "performance",
            Tool::Storage => "storage",
            Tool::Startup => "startup",
            Tool::Security => "security",
            Tool::Battery => "battery",
            Tool::Heat => "heat",
            Tool::History => "history",
            Tool::Problems => "problems",
            Tool::Optimizer => "optimizer",
            Tool::Graphics => "graphics",
            Tool::Background => "background",
            Tool::Apps => "apps",
            Tool::Folder => "folder",
            Tool::Live => "live",
            Tool::Hardware => "hardware",
            Tool::Cleanup => "cleanup",
            Tool::Settings => "settings",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Tool::Specs => "PC hardware and Windows version",
            Tool::Performance => "RAM and CPU use, heavy apps, uptime",
            Tool::Storage => "drive space and junk files found",
            Tool::Startup => "apps that start with Windows",
            Tool::Security => "antivirus and firewall status",
            Tool::Battery => "battery charge and wear",
            Tool::Heat => "temperatures",
            Tool::History => "what the app cleaned or changed recently",
            Tool::Problems => "list of problems the app found",
            Tool::Optimizer => "Windows tweaks: which recommended ones are still off",
            Tool::Graphics => "graphics card use, video memory and temperature now",
            Tool::Background => "background apps using RAM, CPU or GPU that Boost could calm",
            Tool::Apps => "installed programs and the biggest ones",
            Tool::Folder => "size of a folder: biggest sub-folders, files and file types (give a path or downloads/desktop/documents/pictures/videos/music)",
            Tool::Live => "live speeds: CPU per core and clock, network and disk speed, GPU",
            Tool::Hardware => "hardware details: motherboard, BIOS, memory, drives",
            Tool::Cleanup => "junk files per cleaner with their ids and risk (for suggesting a cleanup)",
            Tool::Settings => "how the app is set up: auto-clean, approvals, Game mode, RAM guard, trust level",
        }
    }

    pub fn from_name(s: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| t.name() == s)
    }
}

/// Where facts come from. The real one reads the PC; tests use fixed data.
pub trait PcSource {
    fn health(&self) -> HealthSnapshot;
    /// Junk scan (slowest tool, only run when needed).
    fn scan(&self) -> Option<ScanReport>;
    fn startup(&self) -> Vec<StartupItem>;
    fn history(&self) -> Option<(LedgerSummary, Vec<ChangeRecord>)>;
    /// Optimizer tweaks and whether each is on.
    fn tweaks(&self) -> Vec<crate::tweaks::TweakState> {
        Vec::new()
    }
    /// Live CPU/GPU/RAM numbers.
    fn live(&self) -> Option<crate::monitor::LiveStats> {
        None
    }
    /// Background apps Boost would look at.
    fn background(&self) -> Option<crate::boost::BoostPlan> {
        None
    }
    fn apps(&self) -> Vec<crate::apps::InstalledApp> {
        Vec::new()
    }
    /// Size of a folder (read-only walk with a time limit).
    fn folder(&self, _path: &std::path::Path) -> Option<crate::storage::StorageReport> {
        None
    }
    fn hardware(&self) -> Vec<(String, String)> {
        Vec::new()
    }
    /// One-paragraph summary of the app's own settings.
    fn settings_summary(&self) -> Option<String> {
        None
    }
}

/// A folder the user named: a full path (`D:\Games`) or a known folder word.
pub fn folder_in(text: &str) -> Option<std::path::PathBuf> {
    // Full Windows path: drive letter, colon, backslash, up to the next quote or line end.
    let bytes: Vec<char> = text.chars().collect();
    for i in 0..bytes.len().saturating_sub(2) {
        if bytes[i].is_ascii_alphabetic()
            && bytes[i + 1] == ':'
            && (bytes[i + 2] == '\\' || bytes[i + 2] == '/')
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
        {
            let rest: String = bytes[i..].iter().collect();
            let end = rest.find(['"', '\'', '\n', '?', ',']).unwrap_or(rest.len());
            let p = rest[..end].trim().trim_end_matches('.');
            return Some(std::path::PathBuf::from(p));
        }
    }
    let lower = format!(" {} ", text.to_lowercase());
    let user = directories::UserDirs::new()?;
    let known: [(&[&str], Option<&std::path::Path>); 6] = [
        (&["downloads", "download folder", "डाउनलोड"], user.download_dir()),
        (&["desktop", "डेस्कटॉप"], user.desktop_dir()),
        (&["documents", "my documents", "डॉक्यूमेंट"], user.document_dir()),
        (&["pictures", "photos folder", "फोटो"], user.picture_dir()),
        (&["videos", "video folder", "वीडियो"], user.video_dir()),
        (&["music", "songs"], user.audio_dir()),
    ];
    for (words, dir) in known {
        if words.iter().any(|w| crate::util::has_word(&lower, w)) {
            return dir.map(std::path::Path::to_path_buf);
        }
    }
    None
}

/// Facts gathered lazily: each source is read at most once per question.
pub struct Facts<'a> {
    src: &'a dyn PcSource,
    pub lang: crate::Lang,
    health: OnceCell<HealthSnapshot>,
    scan: OnceCell<Option<ScanReport>>,
    startup: OnceCell<Vec<StartupItem>>,
    history: OnceCell<Option<(LedgerSummary, Vec<ChangeRecord>)>>,
    background: OnceCell<Option<crate::boost::BoostPlan>>,
}

fn gb(bytes: u64) -> String {
    format_bytes(bytes)
}

impl<'a> Facts<'a> {
    pub fn new(src: &'a dyn PcSource, lang: crate::Lang) -> Self {
        Self { src, lang, health: OnceCell::new(), scan: OnceCell::new(), startup: OnceCell::new(), history: OnceCell::new(), background: OnceCell::new() }
    }

    pub fn health(&self) -> &HealthSnapshot {
        self.health.get_or_init(|| self.src.health())
    }

    pub fn scan(&self) -> Option<&ScanReport> {
        self.scan.get_or_init(|| self.src.scan()).as_ref()
    }

    pub fn startup(&self) -> &[StartupItem] {
        self.startup.get_or_init(|| self.src.startup())
    }

    fn history(&self) -> Option<&(LedgerSummary, Vec<ChangeRecord>)> {
        self.history.get_or_init(|| self.src.history()).as_ref()
    }

    /// Problems found, using whatever facts are already loaded (plus health and startup).
    pub fn findings(&self) -> Vec<Finding> {
        advisor::analyze(self.health(), self.scan.get().and_then(|s| s.as_ref()), Some(self.startup()), self.lang)
    }

    /// Run one tool and describe the result in a few short lines.
    pub fn run(&self, tool: Tool) -> String {
        match tool {
            Tool::Specs => {
                let h = self.health();
                let disk = h
                    .system_disk()
                    .map(|d| format!(", {} {} {} total", d.mount.trim_end_matches('\\'), d.kind, gb(d.total_bytes)))
                    .unwrap_or_default();
                let gpu = h.gpus.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(" + ");
                format!(
                    "{} | CPU {} ({} threads) | RAM {}{}{}",
                    h.os,
                    h.cpu_brand,
                    h.cpu_cores,
                    gb(h.memory_total),
                    disk,
                    if gpu.is_empty() { String::new() } else { format!(" | GPU {gpu}") }
                )
            }
            Tool::Performance => {
                let h = self.health();
                let apps = |list: &[crate::health::AppUsage], cpu: bool| {
                    list.iter()
                        .take(4)
                        .map(|a| {
                            if cpu {
                                format!("{} {:.0}%", a.name, a.cpu_percent)
                            } else {
                                format!("{} {}", a.name, gb(a.memory_bytes))
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                format!(
                    "RAM {:.0}% used ({} of {}). Most RAM: {}.\nCPU {:.0}% now. Most CPU: {}.\nRunning {} days without restart. {} processes.",
                    h.memory_percent(),
                    gb(h.memory_used),
                    gb(h.memory_total),
                    apps(&h.top_memory, false),
                    h.cpu_percent,
                    apps(&h.top_cpu, true),
                    h.uptime_secs / 86_400,
                    h.process_count
                )
            }
            Tool::Storage => {
                let h = self.health();
                let mut lines: Vec<String> = h
                    .disks
                    .iter()
                    .filter(|d| !d.removable)
                    .map(|d| {
                        format!(
                            "{} ({}): {} free of {} ({:.0}% full)",
                            d.mount.trim_end_matches('\\'),
                            d.kind,
                            gb(d.free_bytes),
                            gb(d.total_bytes),
                            d.used_percent()
                        )
                    })
                    .collect();
                if let Some(scan) = self.scan() {
                    let mut ready: Vec<_> =
                        scan.cleaners.iter().filter(|c| matches!(c.status, PreviewStatus::Ready)).collect();
                    ready.sort_by_key(|c| std::cmp::Reverse(c.bytes));
                    let top =
                        ready.iter().take(4).map(|c| format!("{} {}", c.name, gb(c.bytes))).collect::<Vec<_>>().join(", ");
                    lines.push(format!("Junk files found: {} ({top}).", gb(scan.total_bytes)));
                }
                lines.join("\n")
            }
            Tool::Startup => {
                let items = self.startup();
                let on: Vec<&StartupItem> = items.iter().filter(|i| i.enabled).collect();
                let can_off: Vec<&str> =
                    on.iter().filter(|i| i.advice == Advice::Disable).map(|i| i.name.as_str()).take(6).collect();
                let keep: Vec<&str> =
                    on.iter().filter(|i| i.advice == Advice::Keep).map(|i| i.name.as_str()).take(4).collect();
                let mut s = format!("{} startup apps on, {} off.", on.len(), items.len() - on.len());
                if !can_off.is_empty() {
                    s.push_str(&format!(" Safe to turn off: {}.", can_off.join(", ")));
                }
                if !keep.is_empty() {
                    s.push_str(&format!(" Keep on: {}.", keep.join(", ")));
                }
                s
            }
            Tool::Security => match &self.health().security {
                None => "Security status could not be read.".into(),
                Some(sec) => {
                    let yn = |b: Option<bool>| match b {
                        Some(true) => "on",
                        Some(false) => "OFF",
                        None => "unknown",
                    };
                    let fw = if sec.firewall_profiles.is_empty() {
                        "unknown".to_string()
                    } else {
                        sec.firewall_profiles
                            .iter()
                            .map(|(n, on)| format!("{n} {}", if *on { "on" } else { "OFF" }))
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    format!(
                        "Microsoft Defender antivirus {}, real-time protection {}, virus definitions {} days old. Firewall: {fw}.",
                        yn(sec.defender_antivirus_enabled),
                        yn(sec.defender_realtime_enabled),
                        sec.defender_signature_age_days.map(|d| d.to_string()).unwrap_or_else(|| "?".into())
                    )
                }
            },
            Tool::Battery => match &self.health().battery {
                None => "No battery (desktop PC) or battery info not available.".into(),
                Some(b) => format!(
                    "Battery {}%, {}. Wear {}.",
                    b.percent.map(|p| p.to_string()).unwrap_or_else(|| "?".into()),
                    match b.charging {
                        Some(true) => "charging",
                        Some(false) => "not charging",
                        None => "charging state unknown",
                    },
                    b.wear_percent().map(|w| format!("{w:.0}%")).unwrap_or_else(|| "unknown".into())
                ),
            },
            Tool::Heat => {
                let t = &self.health().temperatures;
                if t.is_empty() {
                    "Windows did not report temperatures.".into()
                } else {
                    t.iter().take(4).map(|t| format!("{} {:.0}°C", t.label, t.celsius)).collect::<Vec<_>>().join(", ")
                }
            }
            Tool::History => match self.history() {
                None => "No history yet.".into(),
                Some((sum, rows)) => {
                    let recent = rows.iter().take(4).map(|r| r.title.clone()).collect::<Vec<_>>().join("; ");
                    format!(
                        "The app made {} changes so far and freed {} in total. Recent: {}.",
                        sum.changes,
                        gb(sum.bytes_freed),
                        if recent.is_empty() { "none".into() } else { recent }
                    )
                }
            },
            Tool::Problems => {
                let f = self.findings();
                f.iter().take(5).map(|f| format!("- {}", f.title)).collect::<Vec<_>>().join("\n")
            }
            Tool::Optimizer => {
                let all = self.tweaks();
                if all.is_empty() {
                    return "Optimizer status not available.".into();
                }
                let on = all.iter().filter(|t| t.applied).count();
                let todo: Vec<&str> =
                    all.iter().filter(|t| t.recommended && t.available && !t.applied).map(|t| t.name.as_str()).take(6).collect();
                if todo.is_empty() {
                    format!("{on} of {} tweaks are on. All recommended optimizations are already on.", all.len())
                } else {
                    format!("{on} of {} tweaks are on. Recommended but still off: {}.", all.len(), todo.join(", "))
                }
            }
            Tool::Graphics => match self.src.live() {
                None => "Graphics card numbers not available.".into(),
                Some(l) => {
                    let mut parts = vec![format!("GPU {}", l.gpu_name.clone().unwrap_or_else(|| "unknown".into()))];
                    if let Some(u) = l.gpu_percent {
                        parts.push(format!("in use {u:.0}%"));
                    }
                    if let (Some(u), Some(t)) = (l.vram_used, l.vram_total) {
                        parts.push(format!("video memory {} of {}", gb(u), gb(t)));
                    }
                    if let Some(t) = l.gpu_temp {
                        parts.push(format!("{t:.0}°C"));
                    }
                    parts.join(", ") + "."
                }
            },
            Tool::Background => match self.background() {
                None => "Background apps not available.".into(),
                Some(p) => {
                    let list = p
                        .apps
                        .iter()
                        .take(5)
                        .map(|a| format!("{} {} RAM {:.0}% CPU", a.name, gb(a.memory_bytes), a.cpu_percent))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!(
                        "RAM {} of {} in use. Background apps Boost can calm: {}.{}",
                        gb(p.ram_used),
                        gb(p.ram_total),
                        if list.is_empty() { "none heavy".into() } else { list },
                        p.foreground.as_ref().map(|f| format!(" App in front (left alone): {f}.")).unwrap_or_default()
                    )
                }
            },
            Tool::Apps => {
                let apps = self.src.apps();
                if apps.is_empty() {
                    return "Installed programs not available.".into();
                }
                let mut big: Vec<_> = apps.iter().filter(|a| a.size_bytes.is_some()).collect();
                big.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
                let top = big.iter().take(5).map(|a| format!("{} {}", a.name, gb(a.size_bytes.unwrap_or(0)))).collect::<Vec<_>>().join(", ");
                format!("{} programs installed. Biggest: {top}.", apps.len())
            }
            Tool::Folder => "Say which folder to check (a path like D:\\Games, or Downloads, Desktop, Documents).".into(),
            Tool::Live => match self.src.live() {
                None => "Live numbers not available.".into(),
                Some(l) => {
                    let mbit = |b: u64| format!("{:.1} Mbit/s", b as f64 * 8.0 / 1_000_000.0);
                    let busiest = l.per_core.iter().copied().fold(0.0f32, f32::max);
                    let mut s = format!(
                        "CPU {:.0}% at {} MHz, busiest core {busiest:.0}%. RAM {} of {}. Network down {} up {}.",
                        l.cpu_percent,
                        l.cpu_mhz,
                        gb(l.ram_used),
                        gb(l.ram_total),
                        mbit(l.net_down_bps),
                        mbit(l.net_up_bps)
                    );
                    if let (Some(r), Some(w)) = (l.disk_read_bps, l.disk_write_bps) {
                        s.push_str(&format!(" Disk read {}/s, write {}/s.", gb(r), gb(w)));
                    }
                    if let Some(t) = l.cpu_temp {
                        s.push_str(&format!(" CPU {t:.0}°C."));
                    }
                    s
                }
            },
            Tool::Hardware => {
                let items = self.src.hardware();
                if items.is_empty() {
                    "Hardware details not available.".into()
                } else {
                    items.iter().take(14).map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n")
                }
            }
            Tool::Cleanup => match self.scan() {
                None => "Junk scan not available.".into(),
                Some(scan) => {
                    let mut ready: Vec<_> = scan.cleaners.iter().filter(|c| matches!(c.status, PreviewStatus::Ready) && c.bytes > 0).collect();
                    ready.sort_by_key(|c| std::cmp::Reverse(c.bytes));
                    if ready.is_empty() {
                        return "No junk files found.".into();
                    }
                    let mut lines = vec![format!("Junk found: {} in total.", gb(scan.total_bytes))];
                    lines.extend(ready.iter().take(12).map(|c| format!("- id={} \"{}\" {} risk={}", c.id, c.name, gb(c.bytes), format!("{:?}", c.risk).to_lowercase())));
                    lines.join("\n")
                }
            },
            Tool::Settings => self.src.settings_summary().unwrap_or_else(|| "App settings not available.".into()),
        }
    }

    fn tweaks(&self) -> Vec<crate::tweaks::TweakState> {
        self.src.tweaks()
    }

    /// Size of one folder in a few lines.
    pub fn folder(&self, path: &std::path::Path) -> String {
        if !path.is_dir() {
            return format!("Folder not found: {}", path.display());
        }
        let Some(r) = self.src.folder(path) else { return "Folder check not available.".into() };
        let name = |p: &str| p.rsplit(['\\', '/']).next().unwrap_or(p).to_string();
        let subs = r.folders.iter().take(6).map(|f| format!("{} {}", name(&f.path), gb(f.bytes))).collect::<Vec<_>>().join(", ");
        let files = r.big_files.iter().take(5).map(|f| format!("{} {}", name(&f.path), gb(f.bytes))).collect::<Vec<_>>().join(", ");
        let kinds = r.by_kind.iter().filter(|(_, b)| *b > 0).take(5).map(|(k, b)| format!("{k} {}", gb(*b))).collect::<Vec<_>>().join(", ");
        format!(
            "{}: {} in {} files{}.\nBiggest folders: {}.\nBiggest files: {}.\nBy type: {}.",
            r.root,
            gb(r.total_bytes),
            r.total_files,
            if r.complete { "" } else { " (partly counted, folder is very big)" },
            if subs.is_empty() { "none".into() } else { subs },
            if files.is_empty() { "none".into() } else { files },
            if kinds.is_empty() { "none".into() } else { kinds }
        )
    }

    /// Startup apps with their ids (for proposals).
    pub fn startup_detailed(&self) -> String {
        let items = self.startup();
        if items.is_empty() {
            return "No startup apps found.".into();
        }
        items
            .iter()
            .filter(|i| i.enabled)
            .take(15)
            .map(|i| format!("- id={} \"{}\" advice={}{}", i.id, i.name, format!("{:?}", i.advice).to_lowercase(), if i.needs_admin { " (needs admin)" } else { "" }))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Recommended tweaks still off, with ids and risk (for proposals).
    pub fn optimizer_detailed(&self) -> String {
        let all = self.tweaks();
        let todo: Vec<String> = all
            .iter()
            .filter(|t| t.available && !t.applied && t.recommended)
            .take(15)
            .map(|t| format!("- id={} \"{}\" risk={}{}", t.id, t.name, format!("{:?}", t.risk).to_lowercase(), if t.needs_admin { " (needs admin)" } else { "" }))
            .collect();
        if todo.is_empty() { "All recommended tweaks are already on.".into() } else { todo.join("\n") }
    }

    fn background(&self) -> Option<&crate::boost::BoostPlan> {
        self.background.get_or_init(|| self.src.background()).as_ref()
    }

    /// Names of background apps Boost sees right now.
    pub fn background_names(&self) -> Vec<String> {
        self.background().map(|p| p.apps.iter().map(|a| a.name.clone()).collect()).unwrap_or_default()
    }

    pub fn tweak_states(&self) -> Vec<crate::tweaks::TweakState> {
        self.tweaks()
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use crate::health::{AppUsage, DiskInfo};

    pub struct FakePc;

    pub fn health() -> HealthSnapshot {
        HealthSnapshot {
            taken_at: chrono::Utc::now(),
            os: "Windows 11 Home".into(),
            host_name: "pc".into(),
            uptime_secs: 9 * 86_400,
            is_admin: false,
            cpu_brand: "Intel Core i3-1005G1".into(),
            cpu_cores: 4,
            cpu_percent: 22.0,
            memory_total: 8 << 30,
            memory_used: (73 << 30) / 10,
            swap_total: 0,
            swap_used: 0,
            process_count: 210,
            disks: vec![DiskInfo {
                mount: "C:\\".into(),
                name: "OS".into(),
                file_system: "NTFS".into(),
                kind: "SSD".into(),
                total_bytes: 237 << 30,
                free_bytes: 41 << 30,
                removable: false,
                is_system: true,
            }],
            gpus: vec![],
            top_memory: vec![
                AppUsage { name: "chrome".into(), processes: 24, memory_bytes: 3 << 30, cpu_percent: 5.0, system: false },
                AppUsage { name: "Teams".into(), processes: 6, memory_bytes: 1 << 30, cpu_percent: 1.0, system: false },
            ],
            top_cpu: vec![],
            temperatures: vec![],
            battery: None,
            security: None,
            physical_disks: vec![],
        }
    }

    impl PcSource for FakePc {
        fn health(&self) -> HealthSnapshot {
            health()
        }
        fn scan(&self) -> Option<ScanReport> {
            None
        }
        fn startup(&self) -> Vec<StartupItem> {
            Vec::new()
        }
        fn history(&self) -> Option<(LedgerSummary, Vec<ChangeRecord>)> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::FakePc;
    use super::*;

    #[test]
    fn tools_describe_facts() {
        let pc = FakePc;
        let f = Facts::new(&pc, crate::Lang::En);
        assert!(f.run(Tool::Specs).contains("Intel Core i3-1005G1"));
        let perf = f.run(Tool::Performance);
        assert!(perf.contains("RAM 91% used"), "{perf}");
        assert!(perf.contains("chrome 3.0 GB"), "{perf}");
        assert!(f.run(Tool::Storage).contains("41.0 GB free"));
        assert!(f.run(Tool::Battery).contains("No battery"));
        assert!(f.run(Tool::Problems).contains("RAM"));
        for t in Tool::ALL {
            assert_eq!(Tool::from_name(t.name()), Some(t));
        }
    }
}
