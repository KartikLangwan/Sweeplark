//! Local AI assistant.
//!
//! How it stays reliable on tiny models:
//! 1. The app picks the tools itself ([`router`]) and runs them ([`facts`]); the model only
//!    reads a short list of measured facts. No free-form tool calling needed.
//! 2. Bigger models may ask for extra tools, but only through a JSON grammar, so the reply
//!    is always valid.
//! 3. Every answer goes through [`guard`]: repeated text is cut, made-up numbers or bad
//!    advice make the app fall back to its own rule-based answer.
//! 4. The model never acts. Buttons shown with the answer come from the app's findings.

pub mod actions;
pub mod catalog;
pub mod client;
pub mod download;
pub mod facts;
pub mod guard;
pub mod prompt;
pub mod providers;
pub mod review;
pub mod router;
pub mod runtime;
pub mod secret;

use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::{Value, json};

use self::actions::Proposal;
use self::catalog::{AnswerStyle, ModelSpec};
use self::client::{ChatMessage, LlamaClient, Sampling};
use self::facts::{Facts, Tool};
use crate::advisor::{self, Finding, Severity, SuggestedAction, Topic};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ReplySource {
    /// Written by the AI model (and passed the guard).
    Model,
    /// The app's own rule-based answer (no model, or the model's answer was rejected).
    Rules,
}

#[derive(Debug, Clone, Serialize)]
pub struct AssistantReply {
    pub text: String,
    pub source: ReplySource,
    /// The app's own findings shown under the answer.
    pub key_points: Vec<Finding>,
    pub tools: Vec<Tool>,
    pub actions: Vec<SuggestedAction>,
    pub model: Option<String>,
    /// Changes the model suggested, checked by the app; the user confirms each one.
    pub proposals: Vec<Proposal>,
}

/// The model answering: a local one from the catalog or one from the user's API.
#[derive(Debug, Clone)]
pub struct ModelInfo {
    pub name: String,
    pub style: AnswerStyle,
    /// Let the model call the read-only checks and propose actions itself.
    pub tool_calling: bool,
    pub sampling: Sampling,
    /// Context window in tokens (limits how much fact text is sent).
    pub context: u32,
}

impl ModelInfo {
    pub fn from_spec(spec: &ModelSpec, allow_tools: bool) -> Self {
        Self {
            name: spec.name.clone(),
            style: spec.style,
            tool_calling: allow_tools && spec.tool_calling,
            sampling: Sampling::for_spec(spec, 300),
            context: spec.context,
        }
    }
}

fn topics_for(tools: &BTreeSet<Tool>) -> Vec<Topic> {
    let mut t = Vec::new();
    for tool in tools {
        match tool {
            Tool::Performance | Tool::Startup | Tool::Live => t.push(Topic::Performance),
            Tool::Storage | Tool::Cleanup | Tool::Folder => t.push(Topic::Storage),
            Tool::Security => t.push(Topic::Security),
            Tool::Battery => t.push(Topic::Battery),
            Tool::Heat => t.push(Topic::Heat),
            Tool::Graphics | Tool::Background | Tool::Optimizer => t.push(Topic::Performance),
            Tool::Specs | Tool::History | Tool::Problems | Tool::Apps | Tool::Hardware | Tool::Settings => {}
        }
    }
    t
}

fn pick_key_points(findings: &[Finding], tools: &BTreeSet<Tool>) -> Vec<Finding> {
    let topics = topics_for(tools);
    let mut chosen: Vec<Finding> = findings
        .iter()
        .filter(|f| f.severity != Severity::Good)
        .filter(|f| topics.is_empty() || f.topics.iter().any(|t| topics.contains(t)))
        .take(4)
        .cloned()
        .collect();
    if chosen.is_empty() {
        chosen = findings.iter().take(1).cloned().collect();
    }
    chosen
}

/// Let a bigger model add tools for a vague question (grammar-constrained JSON).
fn model_pick_tools(client: &LlamaClient, question: &str) -> Vec<Tool> {
    let list: Vec<(&str, &str)> = Tool::ALL.iter().filter(|t| **t != Tool::Folder).map(|t| (t.name(), t.about())).collect();
    let names: Vec<&str> = list.iter().map(|(n, _)| *n).collect();
    let schema = json!({
        "type": "object",
        "properties": { "checks": { "type": "array", "items": { "enum": names }, "maxItems": 3 } },
        "required": ["checks"]
    });
    let msgs = [ChatMessage::system(prompt::tool_pick_system(&list)), ChatMessage::user(question)];
    client
        .chat_json(&msgs, &schema, 60)
        .ok()
        .and_then(|v| v["checks"].as_array().cloned())
        .map(|a| a.iter().filter_map(|x| x.as_str().and_then(Tool::from_name)).collect())
        .unwrap_or_default()
}

/// Cut text to `max` characters on a line end, so facts never overflow the context window.
fn fit(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max).collect();
    let end = cut.rfind('\n').filter(|&e| e > max / 2).unwrap_or(cut.len());
    format!("{}\n(more left out)", &cut[..end])
}

/// Read-only checks offered to a tool-calling model.
fn check_tools() -> Vec<Value> {
    let mut list: Vec<Value> = Tool::ALL
        .iter()
        .map(|t| {
            let params = if *t == Tool::Folder {
                json!({ "type": "object", "properties": { "path": { "type": "string", "description": "full path, or downloads/desktop/documents/pictures/videos/music" } }, "required": ["path"] })
            } else {
                json!({ "type": "object", "properties": {} })
            };
            json!({ "type": "function", "function": { "name": t.name(), "description": t.about(), "parameters": params } })
        })
        .collect();
    for (name, about) in [
        ("startup_list", "startup apps with ids and advice (for proposing to turn one off)"),
        ("optimizer_list", "recommended Optimizer tweaks still off, with ids and risk (for proposing)"),
    ] {
        list.push(json!({ "type": "function", "function": { "name": name, "description": about, "parameters": { "type": "object", "properties": {} } } }));
    }
    list.push(actions::tool_schema());
    list
}

/// Answer a question about this PC.
///
/// `model`: the model answering, if AI is on. `on_token` receives streamed text; the returned
/// reply's `text` is final (it may differ if the guard rejected the streamed answer).
pub fn answer(
    question: &str,
    history: &[ChatMessage],
    facts: &Facts,
    model: Option<(&LlamaClient, &ModelInfo)>,
    on_token: &mut dyn FnMut(&str) -> bool,
) -> AssistantReply {
    let mut tools = router::route(question);
    let folder = facts::folder_in(question);
    if folder.is_some() {
        tools.insert(Tool::Folder);
    } else {
        tools.remove(&Tool::Folder);
    }
    if let Some((client, m)) = model
        && m.style == AnswerStyle::Full
        && !m.tool_calling
        && router::is_vague(&tools)
    {
        tools.extend(model_pick_tools(client, question));
    }
    let run = |t: Tool| match (t, &folder) {
        (Tool::Folder, Some(p)) => facts.folder(p),
        _ => facts.run(t),
    };
    // Context budget: about 4 characters per token, at most a third of the window for facts.
    let budget = model.map(|(_, m)| m.context as usize * 4 / 3).unwrap_or(6000).clamp(1500, 16_000);
    let facts_text = fit(&tools.iter().map(|t| format!("[{}]\n{}", t.name(), run(*t))).collect::<Vec<_>>().join("\n"), budget);
    let findings = facts.findings();
    let key_points = pick_key_points(&findings, &tools);
    let mut actions: Vec<SuggestedAction> = Vec::new();
    for a in key_points.iter().filter_map(|f| f.action.clone()) {
        if !actions.contains(&a) {
            actions.push(a);
        }
    }
    // Buttons that open the right page for what was checked (the user still decides).
    let extra = [
        (Tool::Background, SuggestedAction::Boost),
        (Tool::Optimizer, SuggestedAction::Optimize),
        (Tool::Apps, SuggestedAction::Apps),
        (Tool::Cleanup, SuggestedAction::Clean),
        (Tool::Folder, SuggestedAction::Storage),
        (Tool::Live, SuggestedAction::Monitor),
        (Tool::Hardware, SuggestedAction::Tools),
        (Tool::Settings, SuggestedAction::Settings),
    ];
    for (tool, action) in extra {
        if tools.contains(&tool) && !actions.contains(&action) {
            actions.push(action);
        }
    }
    let mut rules_text = advisor::ask(question, &findings, facts.lang).text;
    // Without a model, still show what the extra tools found.
    for t in [Tool::Folder, Tool::Background, Tool::Optimizer, Tool::Graphics, Tool::Apps, Tool::Live, Tool::Cleanup, Tool::Hardware, Tool::Settings] {
        if tools.contains(&t) {
            let line = run(t);
            if !line.ends_with("not available.") {
                rules_text.push_str("\n\n");
                rules_text.push_str(&line);
            }
        }
    }
    let base = AssistantReply {
        text: rules_text,
        source: ReplySource::Rules,
        key_points: key_points.clone(),
        tools: tools.iter().copied().collect(),
        actions,
        model: None,
        proposals: Vec::new(),
    };
    let Some((client, m)) = model else { return base };
    let points: Vec<String> = key_points.iter().map(|f| format!("{} — {}", f.title, f.detail)).collect();
    let previous = history.iter().rev().find(|h| h.role == "assistant").map(|h| h.content.clone());

    if m.tool_calling {
        // Startup round: the measured facts above are the briefing; the model may ask for more.
        let briefing = format!("{facts_text}\nKEY POINTS:\n{}", if points.is_empty() { "- none".into() } else { points.iter().map(|p| format!("- {p}")).collect::<Vec<_>>().join("\n") });
        if let Some(r) = agent_answer(question, history, facts, client, m, &briefing, budget, &base, previous.as_deref(), on_token) {
            return r;
        }
    }

    let mut msgs = vec![ChatMessage::system(prompt::chat_system(m.style, &points, &facts_text, facts.lang))];
    if m.style == AnswerStyle::Brief {
        // Tiny models copy their last answer: they only see the user's earlier questions.
        let users: Vec<ChatMessage> = history.iter().filter(|h| h.role == "user").cloned().collect();
        msgs.extend(users[users.len().saturating_sub(2)..].iter().cloned());
    } else {
        msgs.extend(history.iter().rev().take(4).rev().cloned());
    }
    msgs.push(ChatMessage::user(question));
    let max = if m.style == AnswerStyle::Brief { 110 } else { 280 };
    let grounding = format!("{facts_text}\n{}", points.join("\n"));
    let attempt = |msgs: &[ChatMessage], sampling: &Sampling, on_token: &mut dyn FnMut(&str) -> bool| {
        let mut watch = guard::LoopWatch::default();
        let mut tok = |p: &str| watch.push(p) && on_token(p);
        client.chat_stream(msgs, sampling, &mut tok).ok().and_then(|raw| guard::check_chat(&raw, &grounding))
    };
    let sampling = m.sampling.clone().with_max(max);
    let mut text = attempt(&msgs, &sampling, on_token);
    // Same answer as last time: ask once more, fresh, without the conversation.
    if let (Some(t), Some(prev)) = (&text, &previous)
        && guard::similarity(t, prev) > 0.8
    {
        let fresh = [msgs[0].clone(), ChatMessage::user(question)];
        let warmer = sampling.clone().with_temperature((sampling.temperature + 0.2).min(1.2));
        text = attempt(&fresh, &warmer, &mut |_| true).filter(|t| guard::similarity(t, prev) <= 0.8);
    }
    match text {
        Some(text) => AssistantReply { text, source: ReplySource::Model, model: Some(m.name.clone()), ..base },
        None => base,
    }
}

/// Tool-calling answer: the model asks for checks, the app runs them (read-only) and the
/// model may propose actions. `None` when the model or provider failed (then the simple
/// answer is used).
#[allow(clippy::too_many_arguments)]
fn agent_answer(
    question: &str,
    history: &[ChatMessage],
    facts: &Facts,
    client: &LlamaClient,
    m: &ModelInfo,
    briefing: &str,
    budget: usize,
    base: &AssistantReply,
    previous: Option<&str>,
    on_token: &mut dyn FnMut(&str) -> bool,
) -> Option<AssistantReply> {
    let mut msgs: Vec<Value> = vec![json!({ "role": "system", "content": prompt::agent_system(briefing, facts.lang) })];
    for h in history.iter().rev().take(6).rev() {
        msgs.push(json!({ "role": h.role, "content": h.content }));
    }
    msgs.push(json!({ "role": "user", "content": question }));
    let tools = Value::Array(check_tools());
    let mut gathered = briefing.to_string();
    let mut used: BTreeSet<Tool> = base.tools.iter().copied().collect();
    let mut proposals: Vec<Proposal> = Vec::new();
    let sampling = m.sampling.clone().with_max(450);
    let per_result = (budget / 3).clamp(800, 4000);
    let mut final_text: Option<String> = None;
    for _round in 0..4 {
        let turn = client.chat_tools(&Value::Array(msgs.clone()), &tools, &sampling).ok()?;
        if turn.calls.is_empty() {
            final_text = Some(turn.content);
            break;
        }
        let calls: Vec<Value> = turn
            .calls
            .iter()
            .map(|(id, name, args)| json!({ "id": id, "type": "function", "function": { "name": name, "arguments": args.to_string() } }))
            .collect();
        msgs.push(json!({ "role": "assistant", "content": turn.content, "tool_calls": calls }));
        for (id, name, args) in turn.calls.iter().take(5) {
            let result = match name.as_str() {
                "propose_actions" => {
                    let checked = actions::validate(args, facts);
                    let n = checked.len();
                    for p in checked {
                        if !proposals.iter().any(|o| o.action == p.action) {
                            proposals.push(p);
                        }
                    }
                    format!("{n} suggestion(s) are shown to the user as buttons to confirm. Unknown ids were dropped.")
                }
                "startup_list" => facts.startup_detailed(),
                "optimizer_list" => facts.optimizer_detailed(),
                other => match Tool::from_name(other) {
                    Some(Tool::Folder) => {
                        used.insert(Tool::Folder);
                        let raw = args["path"].as_str().unwrap_or_default();
                        match facts::folder_in(raw).or_else(|| (!raw.trim().is_empty()).then(|| std::path::PathBuf::from(raw.trim()))) {
                            Some(p) => facts.folder(&p),
                            None => "Give a folder path.".into(),
                        }
                    }
                    Some(t) => {
                        used.insert(t);
                        facts.run(t)
                    }
                    None => "Unknown check.".into(),
                },
            };
            let result = fit(&result, per_result);
            gathered.push('\n');
            gathered.push_str(&result);
            msgs.push(json!({ "role": "tool", "tool_call_id": id, "name": name, "content": result }));
        }
    }
    let raw = match final_text {
        Some(t) if !t.trim().is_empty() => t,
        // Out of rounds (or an empty answer after checks): ask for the answer without tools.
        _ => {
            msgs.push(json!({ "role": "user", "content": "Now answer my question from the check results. Do not call checks." }));
            client.stream_raw(&Value::Array(msgs), &sampling, &mut |_| true).ok()?
        }
    };
    let mut reply = base.clone();
    reply.tools = used.into_iter().collect();
    reply.proposals = proposals;
    match guard::check_chat(&raw, &gathered).filter(|t| previous.is_none_or(|p| guard::similarity(t, p) <= 0.85)) {
        Some(text) => {
            on_token(&text);
            reply.text = text;
            reply.source = ReplySource::Model;
            reply.model = Some(m.name.clone());
        }
        None if !reply.proposals.is_empty() => {
            // The text failed the check but the checked suggestions are still useful.
            reply.text = facts.lang.pick("Here is what I suggest. Tick what you want and confirm.", "Yeh meri salah hai. Jo chahiye tick karke confirm karein.").to_string() + "\n\n" + &base.text;
        }
        None => {}
    }
    Some(reply)
}

/// Short friendly text for a notification or summary. `None` if the model's text failed
/// the guard (callers then use their own template text).
pub fn narrate(client: &LlamaClient, kind: &str, points: &[String], facts: &str, lang: crate::Lang) -> Option<String> {
    let msgs = [
        ChatMessage::system(prompt::narrate_system(kind, points, facts, lang)),
        ChatMessage::user(format!("Write the {kind} now.")),
    ];
    let raw = client.chat(&msgs, &Sampling::default().with_max(120)).ok()?;
    // Same strict check as chat: a report must never claim "I closed Chrome".
    guard::check_chat(&raw, &format!("{facts}\n{}", points.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::facts::test_support::FakePc;
    use super::*;

    #[test]
    fn without_model_uses_rules_and_actions() {
        let pc = FakePc;
        let f = Facts::new(&pc, crate::Lang::Hinglish);
        let r = answer("mera pc slow kyun hai", &[], &f, None, &mut |_| true);
        assert_eq!(r.source, ReplySource::Rules);
        assert!(r.tools.contains(&Tool::Performance));
        assert!(r.key_points.iter().any(|k| k.id == "ram.high"));
        assert!(!r.actions.is_empty());
        assert!(r.text.contains("RAM"));
    }
}
