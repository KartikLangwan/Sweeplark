//! Changes the assistant may *suggest*. A capable model proposes them through a tool call;
//! the app checks every proposal against what really exists on this PC, sets the risk
//! itself (never the model), and the user ticks and confirms each one before anything runs.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::facts::Facts;
use crate::Risk;
use crate::cleaner::PreviewStatus;
use crate::startup::Advice;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProposedAction {
    /// Clean these cleaners (ids from the junk scan).
    Clean { cleaner_ids: Vec<String> },
    /// Stop one startup app from starting with Windows.
    DisableStartup { id: String },
    /// Switch one Optimizer tweak on.
    Tweak { id: String },
    /// Run Boost with its default choices.
    Boost,
    /// Put a background app in Efficiency mode.
    EcoApp { name: String },
    /// End a background app (unsaved work in it is lost).
    EndApp { name: String },
    /// One of the Windows tools (flush_dns, sfc, dism, restart_explorer ...).
    RunTool { tool: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct Proposal {
    pub action: ProposedAction,
    /// What it does, in the app's own words.
    pub title: String,
    /// The model's short reason (shown as "why").
    pub why: String,
    /// Set by the app from its own rules.
    pub risk: Risk,
    /// Ticked by default (only Safe ones).
    pub preselected: bool,
}

/// Tools that are safe enough to offer from chat (all are in the Tools page too).
const TOOLS: &[(&str, &str, Risk)] = &[
    ("flush_dns", "Clear the DNS cache", Risk::Safe),
    ("restart_explorer", "Restart Windows Explorer (taskbar blinks)", Risk::Safe),
    ("rebuild_icon_cache", "Rebuild the icon cache", Risk::Safe),
    ("sfc", "Check Windows system files (SFC)", Risk::Safe),
    ("dism", "Repair the Windows image (DISM)", Risk::Ask),
    ("component_cleanup", "Clean old Windows update files", Risk::Ask),
    ("restore_point", "Create a restore point", Risk::Safe),
    ("reset_network", "Reset network settings (needs a restart)", Risk::Expert),
];

/// JSON schema of the `propose_actions` tool for the model.
pub fn tool_schema() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "propose_actions",
            "description": "Suggest changes as buttons the user must confirm. You never run anything yourself. Use only ids you saw in check results (cleanup, startup_list, optimizer_list, background).",
            "parameters": {
                "type": "object",
                "properties": {
                    "actions": {
                        "type": "array",
                        "maxItems": 6,
                        "items": {
                            "type": "object",
                            "properties": {
                                "kind": { "enum": ["clean", "disable_startup", "tweak", "boost", "eco_app", "end_app", "run_tool"] },
                                "ids": { "type": "array", "items": { "type": "string" }, "description": "cleaner ids for clean" },
                                "id": { "type": "string", "description": "startup id or tweak id" },
                                "name": { "type": "string", "description": "app name for eco_app / end_app" },
                                "tool": { "enum": TOOLS.iter().map(|t| t.0).collect::<Vec<_>>() },
                                "why": { "type": "string", "description": "one short reason" }
                            },
                            "required": ["kind", "why"]
                        }
                    }
                },
                "required": ["actions"]
            }
        }
    })
}

/// Turn the model's proposals into checked ones. Unknown ids, things already done and
/// anything the app would not offer itself are dropped silently.
pub fn validate(args: &Value, facts: &Facts) -> Vec<Proposal> {
    let mut out: Vec<Proposal> = Vec::new();
    let lang = facts.lang;
    let pick = |en: &str, hi: &str| lang.pick(en, hi).to_string();
    for a in args["actions"].as_array().into_iter().flatten().take(6) {
        let why: String = a["why"].as_str().unwrap_or_default().chars().take(160).collect();
        let s = |k: &str| a[k].as_str().unwrap_or_default().trim().to_string();
        let p = match a["kind"].as_str().unwrap_or_default() {
            "clean" => {
                let Some(scan) = facts.scan() else { continue };
                let ids: Vec<String> = a["ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str())
                    .filter_map(|id| scan.get(id))
                    .filter(|c| matches!(c.status, PreviewStatus::Ready) && c.bytes > 0 && !c.privacy)
                    .map(|c| c.id.clone())
                    .collect();
                if ids.is_empty() {
                    continue;
                }
                let risk = ids.iter().filter_map(|id| scan.get(id)).map(|c| c.risk).max().unwrap_or(Risk::Safe);
                let bytes: u64 = ids.iter().filter_map(|id| scan.get(id)).map(|c| c.bytes).sum();
                let names: Vec<&str> = ids.iter().filter_map(|id| scan.get(id)).map(|c| c.name.as_str()).collect();
                Proposal {
                    title: pick(
                        &format!("Clean {} ({})", names.join(", "), crate::util::format_bytes(bytes)),
                        &format!("Safai: {} ({})", names.join(", "), crate::util::format_bytes(bytes)),
                    ),
                    action: ProposedAction::Clean { cleaner_ids: ids },
                    why,
                    risk,
                    preselected: false,
                }
            }
            "disable_startup" => {
                let id = s("id");
                let Some(item) = facts.startup().iter().find(|i| i.id == id && i.enabled) else { continue };
                if item.advice == Advice::Keep {
                    continue; // never offer to switch off something the app says to keep
                }
                Proposal {
                    title: pick(&format!("Stop {} starting with Windows", item.name), &format!("{} ko Windows ke saath chalu hone se roko", item.name)),
                    risk: if item.advice == Advice::Disable { Risk::Safe } else { Risk::Ask },
                    action: ProposedAction::DisableStartup { id },
                    why,
                    preselected: false,
                }
            }
            "tweak" => {
                let id = s("id");
                let Some(t) = facts.tweak_states().into_iter().find(|t| t.id == id && t.available && !t.applied) else { continue };
                Proposal {
                    title: pick(&format!("Optimizer: turn on \"{}\"", t.name), &format!("Optimizer: \"{}\" chalu karo", t.name)),
                    risk: t.risk,
                    action: ProposedAction::Tweak { id },
                    why,
                    preselected: false,
                }
            }
            "boost" => Proposal {
                title: pick("Run Boost (free RAM, calm background apps)", "Boost chalao (RAM khaali, background apps shaant)"),
                risk: Risk::Safe,
                action: ProposedAction::Boost,
                why,
                preselected: false,
            },
            kind @ ("eco_app" | "end_app") => {
                let name = s("name");
                if name.is_empty() || crate::health::is_system_process(&name) {
                    continue;
                }
                let lower = name.to_lowercase();
                let running = facts.health().top_memory.iter().chain(facts.health().top_cpu.iter()).any(|a| a.name.to_lowercase() == lower.trim_end_matches(".exe"))
                    || facts.background_names().iter().any(|n| n.to_lowercase() == lower);
                if !running {
                    continue;
                }
                if kind == "eco_app" {
                    Proposal {
                        title: pick(&format!("Efficiency mode for {name}"), &format!("{name} ko Efficiency mode mein daalo")),
                        risk: Risk::Safe,
                        action: ProposedAction::EcoApp { name },
                        why,
                        preselected: false,
                    }
                } else {
                    Proposal {
                        title: pick(&format!("End {name} (unsaved work in it is lost)"), &format!("{name} band karo (bina save kaam chala jayega)")),
                        risk: Risk::Ask,
                        action: ProposedAction::EndApp { name },
                        why,
                        preselected: false,
                    }
                }
            }
            "run_tool" => {
                let tool = s("tool");
                let Some((_, label, risk)) = TOOLS.iter().find(|t| t.0 == tool) else { continue };
                Proposal { title: (*label).to_string(), risk: *risk, action: ProposedAction::RunTool { tool }, why, preselected: false }
            }
            _ => continue,
        };
        if !out.iter().any(|o| o.action == p.action) {
            out.push(p);
        }
    }
    for p in &mut out {
        p.preselected = p.risk == Risk::Safe;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::facts::test_support::FakePc;
    use super::*;

    #[test]
    fn drops_unknown_and_sets_risk_itself() {
        let pc = FakePc;
        let f = Facts::new(&pc, crate::Lang::En);
        let args = json!({ "actions": [
            { "kind": "tweak", "id": "nope", "why": "x" },
            { "kind": "boost", "why": "RAM is full" },
            { "kind": "end_app", "name": "chrome", "why": "uses 3 GB" },
            { "kind": "end_app", "name": "csrss.exe", "why": "bad" },
            { "kind": "run_tool", "tool": "format_c", "why": "bad" },
            { "kind": "run_tool", "tool": "flush_dns", "why": "dns" }
        ]});
        let p = validate(&args, &f);
        let kinds: Vec<_> = p.iter().map(|p| &p.action).collect();
        assert_eq!(p.len(), 3, "{kinds:?}");
        assert!(p[0].preselected && p[0].risk == Risk::Safe);
        assert_eq!(p[1].risk, Risk::Ask);
        assert!(!p[1].preselected);
    }
}
