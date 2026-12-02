//! One-Click Optimize: scan everything, show the plan, fix only the safe part, report.

use serde::{Deserialize, Serialize};

use crate::advisor::{self, Finding};
use crate::cleaner::{self, CleanReport, PreviewStatus, RuleSet, ScanContext, ScanOptions, ScanReport};
use crate::health::{self, HealthSnapshot};
use crate::ledger::Ledger;
use crate::platform::processes::ProcessList;
use crate::platform::registry::RegistryBackend;
use crate::settings::Settings;
use crate::startup::{self, Advice, KnownApps, StartupFolders, StartupItem};
use crate::tweaks::{self, TweakContext, TweakSet, TweakState};
use crate::{Result, Risk};

#[derive(Debug, Clone, Serialize)]
pub struct OptimizePlan {
    pub health: HealthSnapshot,
    /// Safe cleaners only: this is what "Theek karo" will run by itself.
    pub scan: ScanReport,
    pub startup: Vec<StartupItem>,
    pub findings: Vec<Finding>,
    pub auto_fix_ids: Vec<String>,
    pub auto_fix_bytes: u64,
    /// Things that need the user's decision (not done automatically).
    pub startup_suggestions: Vec<String>,
    pub profile: Profile,
    /// Tweaks the chosen profile would apply (empty for the CLI's safe-clean-only plan).
    pub tweaks: Vec<PlannedTweak>,
    /// Start-up apps the app advises switching off.
    pub startup_actions: Vec<PlannedStartup>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OptimizeReport {
    pub clean: CleanReport,
    pub system_free_before: Option<u64>,
    pub system_free_after: Option<u64>,
    /// Suggestions left for the user to decide on.
    pub left_for_you: Vec<Finding>,
    /// What happened to each tweak / start-up item (with the real error text on failure).
    pub steps: Vec<StepResult>,
    /// Ledger ids that "Undo all of this" can revert (tweaks and start-up changes).
    pub undoable_ids: Vec<i64>,
    pub restore_point: Option<String>,
}

pub fn plan(rules: &RuleSet, settings: &Settings, reg: &dyn RegistryBackend) -> Result<OptimizePlan> {
    let health = health::snapshot(true);
    let ctx = ScanContext::system(settings);
    let scan = cleaner::scan(rules, &ctx, &ScanOptions::safe_only(settings));
    // One scan, safe cleaners only, so the number on screen is exactly what one click frees.
    let known = KnownApps::builtin().with_lang(settings.language);
    let startup = startup::list(reg, &StartupFolders::system(), &known).unwrap_or_default();
    let findings = advisor::analyze(&health, Some(&scan), Some(&startup), settings.language);
    let auto_fix_ids: Vec<String> = scan
        .cleaners
        .iter()
        .filter(|c| c.risk == Risk::Safe && matches!(c.status, PreviewStatus::Ready))
        .map(|c| c.id.clone())
        .collect();
    // Files that look like the user's are never cleaned here, so they are not counted.
    let auto_fix_bytes = scan.cleaners.iter().filter(|c| auto_fix_ids.contains(&c.id)).map(|c| c.bytes - c.flagged_bytes).sum();
    let startup_suggestions =
        startup.iter().filter(|i| i.enabled && i.advice == Advice::Disable).map(|i| i.id.clone()).collect();
    Ok(OptimizePlan {
        health,
        scan,
        startup,
        findings,
        auto_fix_ids,
        auto_fix_bytes,
        startup_suggestions,
        profile: Profile::Balanced,
        tweaks: Vec::new(),
        startup_actions: Vec::new(),
    })
}

fn system_free() -> Option<u64> {
    health::snapshot(false).system_disk().map(|d| d.free_bytes)
}

/// Apply the safe part of a plan. Never runs anything above `Risk::Safe`.
pub fn apply(plan: &OptimizePlan, rules: &RuleSet, settings: &Settings, ledger: &Ledger) -> Result<OptimizeReport> {
    let before = plan.health.system_disk().map(|d| d.free_bytes);
    let guard = crate::safety::SafetyGuard::for_current_user(settings.whitelist.clone());
    let clean = cleaner::clean(
        &plan.scan,
        &plan.auto_fix_ids,
        false, // not confirmed: anything not safe is refused by the engine
        &[],   // flagged files (look like user data) are never deleted here
        &guard,
        &ProcessList::current(),
        rules,
        Some(ledger),
    )?;
    let left_for_you = plan
        .findings
        .iter()
        .filter(|f| f.id != "junk.found" && f.severity >= advisor::Severity::Info)
        .cloned()
        .collect();
    Ok(OptimizeReport {
        clean,
        system_free_before: before,
        system_free_after: system_free(),
        left_for_you,
        steps: Vec::new(),
        undoable_ids: Vec::new(),
        restore_point: None,
    })
}

// ---------------------------------------------------------------------------------------------
// Profiles: what "Max Optimize" applies on top of cleaning.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    /// Safe cleaning and every recommended tweak.
    #[default]
    Balanced,
    MaxPerformance,
    Gaming,
    Battery,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileDef {
    pub id: Profile,
    #[serde(default)]
    pub include_recommended: bool,
    #[serde(default)]
    pub tweaks: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileFile {
    profile: Vec<ProfileDef>,
}

#[derive(Debug, Clone, Default)]
pub struct ProfileSet {
    pub profiles: Vec<ProfileDef>,
}

impl ProfileSet {
    pub fn builtin() -> Self {
        let parsed: ProfileFile = toml::from_str(include_str!("../../../rules/optimize/profiles.toml"))
            .unwrap_or_else(|e| panic!("built-in optimize profiles broken: {e}"));
        Self { profiles: parsed.profile }
    }

    pub fn get(&self, p: Profile) -> Option<&ProfileDef> {
        self.profiles.iter().find(|d| d.id == p)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PlannedTweak {
    pub id: String,
    pub name: String,
    pub description: String,
    pub risk: Risk,
    pub restart: Option<String>,
    pub note: Option<String>,
    pub needs_admin: bool,
    /// Why it is listed but will not run (above the user's trust level).
    pub blocked: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlannedStartup {
    pub id: String,
    pub name: String,
    pub note: Option<String>,
}

/// Tweaks a profile would apply: available on this PC, not applied yet, never "expert".
/// Items above the trust level are kept in the list but marked blocked.
pub fn plan_tweaks(profile: Profile, profiles: &ProfileSet, states: &[TweakState], max_risk: Risk) -> Vec<PlannedTweak> {
    let Some(def) = profiles.get(profile) else { return Vec::new() };
    states
        .iter()
        .filter(|s| {
            s.available
                && !s.applied
                && s.risk != Risk::Expert
                && (def.tweaks.iter().any(|id| *id == s.id) || (def.include_recommended && s.recommended))
        })
        .map(|s| PlannedTweak {
            id: s.id.clone(),
            name: s.name.clone(),
            description: s.description.clone(),
            risk: s.risk,
            restart: s.restart.clone(),
            note: s.note.clone(),
            needs_admin: s.needs_admin,
            blocked: (s.risk > max_risk).then(|| "above_trust_level".to_string()),
        })
        .collect()
}

/// A plan for the chosen profile: the safe cleaning plan plus tweaks and start-up advice.
pub fn plan_profile(
    rules: &RuleSet,
    settings: &Settings,
    reg: &dyn RegistryBackend,
    tweak_set: &TweakSet,
    ledger: &Ledger,
    ctx: &TweakContext,
    profile: Profile,
) -> Result<OptimizePlan> {
    let mut plan = plan(rules, settings, reg)?;
    let states = tweaks::states(tweak_set, reg, ledger, ctx);
    plan.profile = profile;
    plan.tweaks = plan_tweaks(profile, &ProfileSet::builtin(), &states, settings.trust_level.max_risk());
    plan.startup_actions = plan
        .startup
        .iter()
        .filter(|i| i.enabled && i.advice == Advice::Disable)
        .map(|i| PlannedStartup { id: i.id.clone(), name: i.name.clone(), note: i.advice_note.clone() })
        .collect();
    Ok(plan)
}

/// What the user ticked on the plan screen.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Choice {
    #[serde(default)]
    pub clean: bool,
    #[serde(default)]
    pub tweak_ids: Vec<String>,
    #[serde(default)]
    pub startup_ids: Vec<String>,
    /// Ask background apps to give back unused RAM (done by the app layer, which owns the monitor).
    #[serde(default)]
    pub trim_ram: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct StepResult {
    /// "tweak" or "startup"
    pub kind: String,
    pub id: String,
    pub name: String,
    pub ok: bool,
    /// The real error text when it failed, or why it was skipped.
    pub detail: Option<String>,
}

/// Apply the ticked tweaks and start-up changes. Only ids that are in the plan (and not
/// blocked) can run: a crafted request cannot apply anything the plan did not offer.
/// Returns the step results and the ledger ids that can be undone together.
pub fn apply_extras(
    plan: &OptimizePlan,
    choice: &Choice,
    tweak_set: &TweakSet,
    startup_items: &[StartupItem],
    reg: &dyn RegistryBackend,
    ledger: &Ledger,
    ctx: &TweakContext,
) -> (Vec<StepResult>, Vec<i64>) {
    let mut steps = Vec::new();
    let mut undoable = Vec::new();
    for id in &choice.tweak_ids {
        let planned = plan.tweaks.iter().find(|t| &t.id == id);
        let Some(planned) = planned else {
            steps.push(StepResult { kind: "tweak".into(), id: id.clone(), name: id.clone(), ok: false, detail: Some("not part of this plan".into()) });
            continue;
        };
        if let Some(why) = &planned.blocked {
            steps.push(StepResult { kind: "tweak".into(), id: id.clone(), name: planned.name.clone(), ok: false, detail: Some(why.clone()) });
            continue;
        }
        let Some(def) = tweak_set.get(id) else { continue };
        match tweaks::apply(def, reg, ledger, ctx) {
            Ok(ledger_id) => {
                if ledger_id > 0 {
                    undoable.push(ledger_id);
                }
                steps.push(StepResult { kind: "tweak".into(), id: id.clone(), name: planned.name.clone(), ok: true, detail: None });
            }
            Err(e) => steps.push(StepResult { kind: "tweak".into(), id: id.clone(), name: planned.name.clone(), ok: false, detail: Some(e.to_string()) }),
        }
    }
    for id in &choice.startup_ids {
        let planned = plan.startup_actions.iter().find(|s| &s.id == id);
        let (Some(planned), Some(item)) = (planned, startup_items.iter().find(|i| &i.id == id)) else {
            steps.push(StepResult { kind: "startup".into(), id: id.clone(), name: id.clone(), ok: false, detail: Some("not part of this plan".into()) });
            continue;
        };
        match startup::set_enabled_recorded(reg, ledger, item, false, ctx.is_admin, ctx.lang) {
            Ok(ledger_id) => {
                undoable.push(ledger_id);
                steps.push(StepResult { kind: "startup".into(), id: id.clone(), name: planned.name.clone(), ok: true, detail: None });
            }
            Err(e) => steps.push(StepResult { kind: "startup".into(), id: id.clone(), name: planned.name.clone(), ok: false, detail: Some(e.to_string()) }),
        }
    }
    (steps, undoable)
}

/// Undo a batch (newest first). Returns how many were reverted and the errors of the rest.
pub fn undo_batch(ids: &[i64], reg: &dyn RegistryBackend, ledger: &Ledger) -> (usize, Vec<String>) {
    let mut done = 0;
    let mut errors = Vec::new();
    for id in ids.iter().rev() {
        match ledger.undo(*id, reg) {
            Ok(_) => done += 1,
            Err(e) => errors.push(e.to_string()),
        }
    }
    (done, errors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::registry::{Hive, MemRegistry, RegValue};

    fn ctx(admin: bool) -> TweakContext {
        TweakContext { windows_build: 26100, laptop: false, gpu_names: Vec::new(), is_admin: admin, lang: crate::Lang::En }
    }

    #[test]
    fn every_profile_lists_only_real_non_expert_tweaks() {
        let set = TweakSet::builtin();
        let profiles = ProfileSet::builtin();
        for p in [Profile::Balanced, Profile::MaxPerformance, Profile::Gaming, Profile::Battery] {
            let def = profiles.get(p).unwrap_or_else(|| panic!("profile {p:?} missing"));
            for id in &def.tweaks {
                let t = set.get(id).unwrap_or_else(|| panic!("profile {p:?}: unknown tweak {id}"));
                assert_ne!(t.risk, Risk::Expert, "{id} is expert");
                assert!(!id.starts_with("gpu."), "{id}: GPU driver tweaks are not allowed in profiles");
                for banned in ["printing", "bluetooth", "file_sharing", "remote_desktop", "biometrics", "search_indexing", "sysmain"] {
                    assert!(!id.contains(banned), "{id} removes a feature");
                }
            }
        }
    }

    #[test]
    fn plan_skips_applied_unavailable_and_blocks_above_trust() {
        let set = TweakSet::builtin();
        let reg = MemRegistry::default();
        let ledger = Ledger::open_in_memory().unwrap();
        let c = ctx(true);
        let states = tweaks::states(&set, &reg, &ledger, &c);
        let profiles = ProfileSet::builtin();
        let planned = plan_tweaks(Profile::MaxPerformance, &profiles, &states, Risk::Safe);
        assert!(!planned.is_empty());
        // "ask" tweaks are listed but blocked at the Safe trust level; "safe" ones are not.
        let ask = planned.iter().find(|t| t.id == "perf.visual_effects").unwrap();
        assert_eq!(ask.blocked.as_deref(), Some("above_trust_level"));
        let safe = planned.iter().find(|t| t.id == "perf.multimedia_scheduler").unwrap();
        assert!(safe.blocked.is_none());
        assert!(planned.iter().all(|t| t.risk != Risk::Expert));
        // A desktop-only tweak is not offered on a laptop.
        let laptop = TweakContext { laptop: true, ..ctx(true) };
        let ls = tweaks::states(&set, &reg, &ledger, &laptop);
        assert!(!plan_tweaks(Profile::MaxPerformance, &profiles, &ls, Risk::Ask).iter().any(|t| t.id == "power.ultimate_plan"));
        // Balanced is exactly the recommended set.
        let bal = plan_tweaks(Profile::Balanced, &profiles, &states, Risk::Ask);
        assert!(bal.iter().all(|t| states.iter().find(|s| s.id == t.id).unwrap().recommended));
        assert!(bal.len() >= 10);
    }

    fn empty_plan(tweaks: Vec<PlannedTweak>) -> OptimizePlan {
        let settings = Settings::default();
        // No rules: an empty scan, without touching the disk.
        let scan = cleaner::scan(&RuleSet::default(), &ScanContext::system(&settings), &ScanOptions::safe_only(&settings));
        OptimizePlan {
            health: health::snapshot(false),
            scan,
            startup: Vec::new(),
            findings: Vec::new(),
            auto_fix_ids: Vec::new(),
            auto_fix_bytes: 0,
            startup_suggestions: Vec::new(),
            profile: Profile::Balanced,
            tweaks,
            startup_actions: Vec::new(),
        }
    }

    #[test]
    fn apply_extras_applies_only_planned_unblocked_tweaks_and_undo_reverts() {
        let set = TweakSet::builtin();
        let reg = MemRegistry::default();
        let ledger = Ledger::open_in_memory().unwrap();
        let c = ctx(true);
        let states = tweaks::states(&set, &reg, &ledger, &c);
        let planned = plan_tweaks(Profile::Balanced, &ProfileSet::builtin(), &states, Risk::Ask);
        let plan = empty_plan(planned);
        // perf.menu_delay is recommended and writes HKCU Control Panel\Desktop MenuShowDelay.
        reg.write_value(Hive::CurrentUser, r"Control Panel\Desktop", "MenuShowDelay", &RegValue::Sz("400".into())).unwrap();
        let choice = Choice {
            clean: false,
            trim_ram: false,
            tweak_ids: vec!["perf.menu_delay".into(), "perf.visual_effects".into(), "no.such.tweak".into()],
            startup_ids: vec!["run-user:Evil".into()],
        };
        let (steps, undo) = apply_extras(&plan, &choice, &set, &[], &reg, &ledger, &c);
        let ok = |id: &str| steps.iter().find(|s| s.id == id).map(|s| s.ok);
        assert_eq!(ok("perf.menu_delay"), Some(true), "{steps:?}");
        // Not in the Balanced plan (visual effects is a Max Performance tweak), or unknown: refused.
        assert_eq!(ok("perf.visual_effects"), Some(false));
        assert_eq!(ok("no.such.tweak"), Some(false));
        assert_eq!(ok("run-user:Evil"), Some(false));
        assert_eq!(undo.len(), 1);
        assert_eq!(reg.read_value(Hive::CurrentUser, r"Control Panel\Desktop", "MenuShowDelay").unwrap(), Some(RegValue::Sz("0".into())));
        let (done, errs) = undo_batch(&undo, &reg, &ledger);
        assert_eq!((done, errs.len()), (1, 0));
        assert_eq!(reg.read_value(Hive::CurrentUser, r"Control Panel\Desktop", "MenuShowDelay").unwrap(), Some(RegValue::Sz("400".into())));
    }

    #[test]
    fn blocked_tweaks_never_run() {
        let set = TweakSet::builtin();
        let reg = MemRegistry::default();
        let ledger = Ledger::open_in_memory().unwrap();
        let c = ctx(true);
        let states = tweaks::states(&set, &reg, &ledger, &c);
        let planned = plan_tweaks(Profile::MaxPerformance, &ProfileSet::builtin(), &states, Risk::Safe);
        let plan = empty_plan(planned);
        let choice = Choice { clean: false, tweak_ids: vec!["perf.visual_effects".into()], startup_ids: vec![], trim_ram: false };
        let (steps, undo) = apply_extras(&plan, &choice, &set, &[], &reg, &ledger, &c);
        assert_eq!(steps.len(), 1);
        assert!(!steps[0].ok && steps[0].detail.as_deref() == Some("above_trust_level"));
        assert!(undo.is_empty());
    }
}
