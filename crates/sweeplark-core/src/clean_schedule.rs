//! Customizable schedule for Auto's junk cleaning: every N hours, daily at a time, or on chosen
//! weekdays, plus conditions (idle, battery, fullscreen, low disk) and limits. The decision is a
//! pure function so every mode and every skip reason is unit-tested without touching the PC.

use chrono::{DateTime, Duration, Local};
use serde::{Deserialize, Serialize};

use crate::agent::schedule::{is_due, last_daily_slot, last_weekly_slot, parse_hm};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleMode {
    /// Every `every_hours` hours.
    #[default]
    Interval,
    /// Once a day at `time`.
    Daily,
    /// At `time` on each chosen weekday.
    Weekly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanSchedule {
    pub mode: ScheduleMode,
    /// 1 to 720 hours (interval mode).
    pub every_hours: u32,
    /// "HH:MM", local time (daily and weekly mode).
    pub time: String,
    /// 0 = Monday ... 6 = Sunday (weekly mode).
    pub weekdays: Vec<u8>,
}

impl Default for CleanSchedule {
    fn default() -> Self {
        Self { mode: ScheduleMode::Interval, every_hours: 6, time: "13:00".into(), weekdays: vec![6] }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanConditions {
    /// Wait until nobody has used the PC for this many minutes (0 = do not wait).
    pub only_idle_minutes: u32,
    pub skip_on_battery: bool,
    /// Never clean while a fullscreen app (game, video, presentation) is in front.
    pub skip_when_fullscreen: bool,
    /// If the PC was off at the planned time, clean at the next check instead of skipping.
    pub run_missed_on_start: bool,
    /// Also clean when the system drive has less than this percent free (0 = off).
    pub disk_low_percent: u8,
}

impl Default for CleanConditions {
    fn default() -> Self {
        Self {
            only_idle_minutes: 3,
            skip_on_battery: false,
            skip_when_fullscreen: true,
            run_missed_on_start: true,
            disk_low_percent: 10,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanLimits {
    /// Stop after about this many GB per run (0 = no cap). Smallest cleaners go first.
    pub max_gb_per_run: u32,
    /// Only touch files at least this old, on top of each rule's own minimum (never lowers it).
    pub min_age_hours_floor: u32,
    /// Look and report, delete nothing.
    pub preview_only: bool,
}

impl CleanSchedule {
    pub fn sanitized(mut self) -> Self {
        self.every_hours = self.every_hours.clamp(1, 720);
        if parse_hm(&self.time).is_none() {
            self.time = "13:00".into();
        }
        self.weekdays.retain(|d| *d < 7);
        self.weekdays.sort_unstable();
        self.weekdays.dedup();
        if self.weekdays.is_empty() {
            self.weekdays = vec![6];
        }
        self
    }
}

impl CleanConditions {
    pub fn sanitized(mut self) -> Self {
        self.only_idle_minutes = self.only_idle_minutes.min(240);
        self.disk_low_percent = self.disk_low_percent.min(50);
        self
    }
}

impl CleanLimits {
    pub fn sanitized(mut self) -> Self {
        self.max_gb_per_run = self.max_gb_per_run.min(1000);
        self.min_age_hours_floor = self.min_age_hours_floor.min(24 * 365);
        self
    }
}

/// What the PC looks like right now.
#[derive(Debug, Clone, Copy, Default)]
pub struct Inputs {
    pub idle_secs: u64,
    pub on_battery: bool,
    pub fullscreen: bool,
    /// Free space on the system drive in percent, if known.
    pub system_free_percent: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    NotIdle,
    OnBattery,
    Fullscreen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Nothing is planned right now.
    NotYet,
    /// Planned, but a condition holds it back; it is tried again at the next check.
    Skip(SkipReason),
    Run,
}

/// A disk-low run may repeat at most this often, so a full disk cannot trigger a loop.
const DISK_LOW_COOLDOWN: Duration = Duration::hours(1);
/// How long after a planned daily/weekly time a missed run is still worth doing.
const CATCH_UP: Duration = Duration::hours(24);
/// Without catch-up, a slot is only used if it is this fresh (the timer ticks every 15 s).
const FRESH: Duration = Duration::minutes(10);

fn planned(now: DateTime<Local>, last: Option<DateTime<Local>>, s: &CleanSchedule, c: &CleanConditions) -> bool {
    let catch_up = if c.run_missed_on_start { CATCH_UP } else { FRESH };
    match s.mode {
        ScheduleMode::Interval => last.is_none_or(|l| now - l >= Duration::hours(i64::from(s.every_hours))),
        ScheduleMode::Daily => {
            let Some(t) = parse_hm(&s.time) else { return false };
            is_due(last_daily_slot(now, t), last, now, catch_up)
        }
        ScheduleMode::Weekly => {
            let Some(t) = parse_hm(&s.time) else { return false };
            // Every chosen weekday has its own latest slot; the newest one decides.
            let newest = s.weekdays.iter().filter_map(|d| last_weekly_slot(now, *d, t)).max();
            is_due(newest, last, now, catch_up)
        }
    }
}

/// Decide whether Auto should clean right now.
pub fn decide(
    now: DateTime<Local>,
    last_run: Option<DateTime<Local>>,
    s: &CleanSchedule,
    c: &CleanConditions,
    inp: &Inputs,
) -> Decision {
    let disk_low = c.disk_low_percent > 0
        && inp.system_free_percent.is_some_and(|p| p < c.disk_low_percent)
        && last_run.is_none_or(|l| now - l >= DISK_LOW_COOLDOWN);
    if !planned(now, last_run, s, c) && !disk_low {
        return Decision::NotYet;
    }
    if c.only_idle_minutes > 0 && inp.idle_secs < u64::from(c.only_idle_minutes) * 60 {
        return Decision::Skip(SkipReason::NotIdle);
    }
    if c.skip_on_battery && inp.on_battery {
        return Decision::Skip(SkipReason::OnBattery);
    }
    if c.skip_when_fullscreen && inp.fullscreen {
        return Decision::Skip(SkipReason::Fullscreen);
    }
    Decision::Run
}

/// Pick cleaners (as `(id, bytes)`) smallest first until the cap is reached. `cap_gb == 0` keeps all.
pub fn within_cap(mut items: Vec<(String, u64)>, cap_gb: u32) -> Vec<String> {
    if cap_gb == 0 {
        return items.into_iter().map(|(id, _)| id).collect();
    }
    let cap = u64::from(cap_gb) * 1_073_741_824;
    items.sort_by_key(|(_, b)| *b);
    let mut total = 0u64;
    let mut out = Vec::new();
    for (id, bytes) in items {
        // The first one is always allowed, even if it alone is above the cap: otherwise a
        // single big cleaner could never run.
        if !out.is_empty() && total.saturating_add(bytes) > cap {
            break;
        }
        total = total.saturating_add(bytes);
        out.push(id);
    }
    out
}

/// The "Light / Balanced / Deep" presets the UI offers. They only fill the fields above.
pub fn preset(name: &str) -> Option<(CleanSchedule, CleanConditions)> {
    let sched = |mode, every_hours, time: &str| CleanSchedule {
        mode,
        every_hours,
        time: time.into(),
        weekdays: vec![0, 1, 2, 3, 4, 5, 6],
    };
    match name {
        "light" => Some((sched(ScheduleMode::Daily, 24, "13:00"), CleanConditions::default())),
        "balanced" => Some((sched(ScheduleMode::Interval, 6, "13:00"), CleanConditions::default())),
        "deep" => Some((
            sched(ScheduleMode::Interval, 1, "13:00"),
            CleanConditions { only_idle_minutes: 5, disk_low_percent: 15, ..CleanConditions::default() },
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn local(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(y, m, d, h, min, 0).unwrap()
    }
    fn idle() -> Inputs {
        Inputs { idle_secs: 3600, ..Default::default() }
    }
    fn interval(h: u32) -> CleanSchedule {
        CleanSchedule { mode: ScheduleMode::Interval, every_hours: h, ..Default::default() }
    }

    #[test]
    fn interval_waits_for_the_hours_and_runs_on_first_start() {
        let c = CleanConditions::default();
        let now = local(2026, 12, 2, 12, 0);
        assert_eq!(decide(now, None, &interval(1), &c, &idle()), Decision::Run);
        assert_eq!(decide(now, Some(now - Duration::minutes(59)), &interval(1), &c, &idle()), Decision::NotYet);
        assert_eq!(decide(now, Some(now - Duration::minutes(60)), &interval(1), &c, &idle()), Decision::Run);
        assert_eq!(decide(now, Some(now - Duration::hours(5)), &interval(6), &c, &idle()), Decision::NotYet);
    }

    #[test]
    fn daily_runs_once_per_slot_and_catches_up_only_if_allowed() {
        let s = CleanSchedule { mode: ScheduleMode::Daily, time: "13:00".into(), ..Default::default() };
        let c = CleanConditions::default();
        let yesterday = local(2026, 12, 1, 13, 0);
        // On time.
        assert_eq!(decide(local(2026, 12, 2, 13, 1), Some(yesterday), &s, &c, &idle()), Decision::Run);
        // Already ran today's slot.
        assert_eq!(decide(local(2026, 12, 2, 18, 0), Some(local(2026, 12, 2, 13, 2)), &s, &c, &idle()), Decision::NotYet);
        // PC was off at 13:00; at 18:00 it catches up when allowed ...
        assert_eq!(decide(local(2026, 12, 2, 18, 0), Some(yesterday), &s, &c, &idle()), Decision::Run);
        // ... and does not when catching up is off.
        let strict = CleanConditions { run_missed_on_start: false, ..c };
        assert_eq!(decide(local(2026, 12, 2, 18, 0), Some(yesterday), &s, &strict, &idle()), Decision::NotYet);
        // Two days off: it runs once for the latest slot, not once per missed day.
        let now = local(2026, 12, 3, 14, 30);
        assert_eq!(decide(now, Some(local(2026, 12, 1, 13, 0)), &s, &c, &idle()), Decision::Run);
        assert_eq!(decide(now, Some(now), &s, &c, &idle()), Decision::NotYet);
    }

    #[test]
    fn weekly_uses_only_the_chosen_weekdays() {
        // 2026-12-02 is a Wednesday (2); 2026-11-29 a Sunday (6).
        let s = CleanSchedule { mode: ScheduleMode::Weekly, time: "20:00".into(), weekdays: vec![2, 6], ..Default::default() };
        let c = CleanConditions::default();
        let last_sun = local(2026, 11, 29, 20, 1);
        assert_eq!(decide(local(2026, 12, 2, 20, 5), Some(last_sun), &s, &c, &idle()), Decision::Run);
        assert_eq!(decide(local(2026, 12, 3, 9, 0), Some(local(2026, 12, 2, 20, 5)), &s, &c, &idle()), Decision::NotYet);
        // Monday is not chosen: with only Sunday set, Monday morning has nothing new.
        let sun_only = CleanSchedule { weekdays: vec![6], ..s };
        assert_eq!(decide(local(2026, 11, 30, 9, 0), Some(last_sun), &sun_only, &c, &idle()), Decision::NotYet);
    }

    #[test]
    fn conditions_hold_a_planned_run_back_with_a_reason() {
        let now = local(2026, 12, 2, 12, 0);
        let s = interval(1);
        let c = CleanConditions { only_idle_minutes: 5, skip_on_battery: true, ..Default::default() };
        let busy = Inputs { idle_secs: 30, ..Default::default() };
        assert_eq!(decide(now, None, &s, &c, &busy), Decision::Skip(SkipReason::NotIdle));
        let bat = Inputs { idle_secs: 999, on_battery: true, ..Default::default() };
        assert_eq!(decide(now, None, &s, &c, &bat), Decision::Skip(SkipReason::OnBattery));
        let full = Inputs { idle_secs: 999, fullscreen: true, ..Default::default() };
        assert_eq!(decide(now, None, &s, &c, &full), Decision::Skip(SkipReason::Fullscreen));
        // Nothing planned: no reason is reported at all.
        assert_eq!(decide(now, Some(now - Duration::minutes(5)), &s, &c, &busy), Decision::NotYet);
        // Idle check off: runs even while the user is active.
        let free = CleanConditions { only_idle_minutes: 0, ..c };
        assert_eq!(decide(now, None, &s, &free, &busy), Decision::Run);
    }

    #[test]
    fn low_disk_triggers_a_run_with_a_cooldown() {
        let now = local(2026, 12, 2, 12, 0);
        let s = interval(24);
        let c = CleanConditions { disk_low_percent: 10, ..Default::default() };
        let low = Inputs { idle_secs: 999, system_free_percent: Some(6), ..Default::default() };
        assert_eq!(decide(now, Some(now - Duration::hours(2)), &s, &c, &low), Decision::Run);
        // Ran 20 minutes ago: no loop on a full disk.
        assert_eq!(decide(now, Some(now - Duration::minutes(20)), &s, &c, &low), Decision::NotYet);
        let fine = Inputs { system_free_percent: Some(40), ..low };
        assert_eq!(decide(now, Some(now - Duration::hours(2)), &s, &c, &fine), Decision::NotYet);
        let off = CleanConditions { disk_low_percent: 0, ..c };
        assert_eq!(decide(now, Some(now - Duration::hours(2)), &s, &off, &low), Decision::NotYet);
    }

    #[test]
    fn sanitize_pulls_wild_values_back() {
        let s = CleanSchedule { mode: ScheduleMode::Weekly, every_hours: 0, time: "25:99".into(), weekdays: vec![9, 3, 3, 1] }.sanitized();
        assert_eq!((s.every_hours, s.time.as_str()), (1, "13:00"));
        assert_eq!(s.weekdays, vec![1, 3]);
        assert_eq!(CleanSchedule { weekdays: vec![8], ..Default::default() }.sanitized().weekdays, vec![6]);
        assert_eq!(CleanSchedule { every_hours: 99_999, ..Default::default() }.sanitized().every_hours, 720);
        let c = CleanConditions { only_idle_minutes: 9999, disk_low_percent: 200, ..Default::default() }.sanitized();
        assert_eq!((c.only_idle_minutes, c.disk_low_percent), (240, 50));
        let l = CleanLimits { max_gb_per_run: 99_999, min_age_hours_floor: u32::MAX, preview_only: true }.sanitized();
        assert_eq!((l.max_gb_per_run, l.min_age_hours_floor), (1000, 24 * 365));
    }

    #[test]
    fn size_cap_takes_the_smallest_first_and_always_allows_one() {
        let gb = 1_073_741_824u64;
        let items = vec![("big".to_string(), 5 * gb), ("small".to_string(), gb / 2), ("mid".to_string(), gb)];
        assert_eq!(within_cap(items.clone(), 0), vec!["big", "small", "mid"]);
        assert_eq!(within_cap(items.clone(), 2), vec!["small", "mid"]);
        // One cleaner alone is above the cap: it still runs, nothing else does.
        assert_eq!(within_cap(vec![("huge".into(), 50 * gb), ("tiny".into(), 100)], 1), vec!["tiny"]);
        assert_eq!(within_cap(vec![("huge".into(), 50 * gb)], 1), vec!["huge"]);
    }

    #[test]
    fn presets_exist_and_are_valid() {
        for name in ["light", "balanced", "deep"] {
            let (s, c) = preset(name).unwrap();
            assert_eq!(s.clone().sanitized(), s);
            assert_eq!(c.clone().sanitized(), c);
        }
        assert!(preset("nope").is_none());
        assert_eq!(preset("deep").unwrap().0.every_hours, 1);
    }
}
