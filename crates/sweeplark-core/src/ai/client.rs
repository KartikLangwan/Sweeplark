//! Client for OpenAI-compatible chat APIs: the local llama-server on 127.0.0.1, or a
//! provider the user configured (OpenAI, Gemini, Groq, OpenRouter, Ollama, LM Studio ...).

use std::io::{BufRead, BufReader};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::catalog::ModelSpec;
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn system(c: impl Into<String>) -> Self {
        Self { role: "system".into(), content: c.into() }
    }
    pub fn user(c: impl Into<String>) -> Self {
        Self { role: "user".into(), content: c.into() }
    }
    pub fn assistant(c: impl Into<String>) -> Self {
        Self { role: "assistant".into(), content: c.into() }
    }
}

/// How the model picks words. Values come from the model's own recommendations.
#[derive(Debug, Clone)]
pub struct Sampling {
    pub max_tokens: u32,
    pub temperature: f32,
    pub top_p: f32,
    pub top_k: u32,
    pub presence_penalty: f32,
    pub repeat_penalty: f32,
    pub template_kwargs: serde_json::Map<String, Value>,
}

impl Default for Sampling {
    fn default() -> Self {
        Self {
            max_tokens: 260,
            temperature: 0.3,
            top_p: 0.9,
            top_k: 40,
            presence_penalty: 0.5,
            repeat_penalty: 1.05,
            template_kwargs: serde_json::Map::new(),
        }
    }
}

impl Sampling {
    pub fn for_spec(spec: &ModelSpec, max_tokens: u32) -> Self {
        Self {
            max_tokens,
            temperature: spec.temperature,
            top_p: spec.top_p,
            top_k: spec.top_k,
            presence_penalty: spec.presence_penalty,
            repeat_penalty: spec.repeat_penalty,
            template_kwargs: spec.template_kwargs.clone(),
        }
    }

    pub fn with_max(mut self, max_tokens: u32) -> Self {
        self.max_tokens = max_tokens;
        self
    }

    pub fn with_temperature(mut self, t: f32) -> Self {
        self.temperature = t;
        self
    }
}

/// One answer turn when tools are offered: text, or checks the model wants to run.
#[derive(Debug, Clone, Default)]
pub struct ToolTurn {
    pub content: String,
    /// (call id, tool name, JSON arguments)
    pub calls: Vec<(String, String, Value)>,
}

#[derive(Clone)]
pub struct LlamaClient {
    /// API root including `/v1` (e.g. `http://127.0.0.1:8080/v1`).
    base: String,
    agent: ureq::Agent,
    key: Option<String>,
    /// Model name to ask for (remote APIs); the local engine serves one model.
    model: Option<String>,
    /// The local llama.cpp engine: accepts its extra sampling options.
    local: bool,
}

impl LlamaClient {
    pub fn new(port: u16) -> Self {
        Self::with_key(port, None)
    }

    /// The local engine on 127.0.0.1 (random key per run).
    pub fn with_key(port: u16, key: Option<String>) -> Self {
        let agent = ureq::Agent::config_builder()
            .proxy(None) // local only: never send prompts through a proxy
            .timeout_connect(Some(Duration::from_secs(2)))
            .timeout_global(Some(Duration::from_secs(180)))
            .http_status_as_error(false)
            .build()
            .into();
        Self { base: format!("http://127.0.0.1:{port}/v1"), agent, key, model: None, local: true }
    }

    /// A provider the user configured. `base_url` is the API root (".../v1").
    pub fn remote(base_url: &str, key: Option<String>, model: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(120)))
            .http_status_as_error(false)
            .user_agent("Sweeplark")
            .build()
            .into();
        Self {
            base: base_url.trim().trim_end_matches('/').to_string(),
            agent,
            key: key.filter(|k| !k.trim().is_empty()),
            model: Some(model.trim().to_string()).filter(|m| !m.is_empty()),
            local: false,
        }
    }

    pub fn is_local(&self) -> bool {
        self.local
    }

    fn root(&self) -> &str {
        self.base.trim_end_matches("/v1")
    }

    pub fn is_ready(&self) -> bool {
        self.agent
            .get(format!("{}/health", self.root()))
            .call()
            .map(|r| r.status().as_u16() == 200)
            .unwrap_or(false)
    }

    fn body(&self, messages: &Value, s: &Sampling, stream: bool) -> Value {
        let mut b = json!({
            "messages": messages,
            "stream": stream,
            "max_tokens": s.max_tokens,
            "temperature": s.temperature,
        });
        if let Some(m) = &self.model {
            b["model"] = json!(m);
        }
        if self.local {
            // llama.cpp-only options (remote APIs reject unknown fields).
            b["top_p"] = json!(s.top_p);
            b["top_k"] = json!(s.top_k);
            b["min_p"] = json!(0.0);
            b["presence_penalty"] = json!(s.presence_penalty);
            b["repeat_penalty"] = json!(s.repeat_penalty);
            b["repeat_last_n"] = json!(256);
            b["dry_multiplier"] = json!(0.8); // stops word-for-word loops in small models
            b["cache_prompt"] = json!(true);
            if !s.template_kwargs.is_empty() {
                b["chat_template_kwargs"] = Value::Object(s.template_kwargs.clone());
            }
        }
        b
    }

    fn post(&self, body: &Value) -> Result<ureq::http::Response<ureq::Body>> {
        let mut req = self.agent.post(format!("{}/chat/completions", self.base));
        if let Some(k) = &self.key {
            req = req.header("Authorization", &format!("Bearer {k}"));
        }
        let mut resp = req
            .send_json(body)
            .map_err(|e| Error::Other(format!("AI did not answer: {e}")))?;
        let code = resp.status().as_u16();
        if code != 200 {
            let text = resp.body_mut().read_to_string().unwrap_or_default();
            return Err(Error::Other(format!("AI error: HTTP {code} {}", api_error(&text))));
        }
        Ok(resp)
    }

    fn msgs(messages: &[ChatMessage]) -> Value {
        serde_json::to_value(messages).unwrap_or_default()
    }

    /// Whole answer at once.
    pub fn chat(&self, messages: &[ChatMessage], s: &Sampling) -> Result<String> {
        let mut resp = self.post(&self.body(&Self::msgs(messages), s, false))?;
        let v: Value = resp.body_mut().read_json().map_err(|e| Error::Other(format!("bad AI reply: {e}")))?;
        Ok(v["choices"][0]["message"]["content"].as_str().unwrap_or_default().to_string())
    }

    /// Stream the answer; `on_token` gets each piece and returns `false` to stop early.
    pub fn chat_stream(&self, messages: &[ChatMessage], s: &Sampling, on_token: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        self.stream_raw(&Self::msgs(messages), s, on_token)
    }

    /// Stream with messages in raw OpenAI form (used after tool calls).
    pub fn stream_raw(&self, messages: &Value, s: &Sampling, on_token: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        let resp = self.post(&self.body(messages, s, true))?;
        let reader = BufReader::new(resp.into_body().into_reader());
        let mut full = String::new();
        for line in reader.lines() {
            let line = line.map_err(|e| Error::Other(format!("AI stream broke: {e}")))?;
            let Some(data) = line.strip_prefix("data:") else { continue };
            let data = data.trim();
            if data == "[DONE]" {
                break;
            }
            let Ok(v) = serde_json::from_str::<Value>(data) else { continue };
            if let Some(piece) = v["choices"][0]["delta"]["content"].as_str()
                && !piece.is_empty()
            {
                full.push_str(piece);
                if !on_token(piece) {
                    break;
                }
            }
        }
        Ok(full)
    }

    /// One turn with tools offered (OpenAI function calling). Not streamed.
    pub fn chat_tools(&self, messages: &Value, tools: &Value, s: &Sampling) -> Result<ToolTurn> {
        let mut body = self.body(messages, s, false);
        body["tools"] = tools.clone();
        body["tool_choice"] = json!("auto");
        let mut resp = self.post(&body)?;
        let v: Value = resp.body_mut().read_json().map_err(|e| Error::Other(format!("bad AI reply: {e}")))?;
        let msg = &v["choices"][0]["message"];
        let mut turn = ToolTurn { content: msg["content"].as_str().unwrap_or_default().to_string(), calls: Vec::new() };
        for (i, c) in msg["tool_calls"].as_array().into_iter().flatten().enumerate() {
            let name = c["function"]["name"].as_str().unwrap_or_default().to_string();
            if name.is_empty() {
                continue;
            }
            // Arguments arrive as a JSON string (sometimes already as an object).
            let args = match &c["function"]["arguments"] {
                Value::String(s) => serde_json::from_str(s).unwrap_or(json!({})),
                other if other.is_object() => other.clone(),
                _ => json!({}),
            };
            let id = c["id"].as_str().map(str::to_string).unwrap_or_else(|| format!("call_{i}"));
            turn.calls.push((id, name, args));
        }
        Ok(turn)
    }

    /// Answer forced to match a JSON schema (grammar-constrained on the local engine).
    pub fn chat_json(&self, messages: &[ChatMessage], schema: &Value, max_tokens: u32) -> Result<Value> {
        let mut body = self.body(&Self::msgs(messages), &Sampling::default().with_max(max_tokens).with_temperature(0.0), false);
        body["response_format"] = json!({ "type": "json_schema", "json_schema": { "name": "answer", "schema": schema } });
        let mut resp = self.post(&body)?;
        let v: Value = resp.body_mut().read_json().map_err(|e| Error::Other(format!("bad AI reply: {e}")))?;
        let text = v["choices"][0]["message"]["content"].as_str().unwrap_or_default();
        // Some providers wrap JSON in a code block.
        let text = text.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
        serde_json::from_str(text).map_err(|e| Error::Other(format!("AI returned invalid JSON: {e}")))
    }

    /// Model names the provider offers (`GET /models`).
    pub fn list_models(&self) -> Result<Vec<String>> {
        let mut req = self.agent.get(format!("{}/models", self.base));
        if let Some(k) = &self.key {
            req = req.header("Authorization", &format!("Bearer {k}"));
        }
        let mut resp = req.call().map_err(|e| Error::Other(format!("could not reach the API: {e}")))?;
        let code = resp.status().as_u16();
        if code != 200 {
            let text = resp.body_mut().read_to_string().unwrap_or_default();
            return Err(Error::Other(format!("HTTP {code} {}", api_error(&text))));
        }
        let v: Value = resp.body_mut().read_json().map_err(|e| Error::Other(format!("bad model list: {e}")))?;
        let mut names: Vec<String> = v["data"]
            .as_array()
            .or_else(|| v["models"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|m| m["id"].as_str().or_else(|| m["name"].as_str()))
            .map(|n| n.trim_start_matches("models/").to_string())
            .collect();
        names.sort();
        names.dedup();
        Ok(names)
    }
}

/// A short, readable message from a provider's error JSON (never the request itself).
fn api_error(body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let v = if v.is_array() { v[0].clone() } else { v };
    let msg = v["error"]["message"].as_str().or_else(|| v["error"].as_str()).or_else(|| v["message"].as_str()).unwrap_or("");
    msg.chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_body_has_no_llama_only_fields() {
        let c = LlamaClient::remote("https://api.example.com/v1/", Some("k".into()), "m1");
        let b = c.body(&json!([]), &Sampling::default(), false);
        assert_eq!(b["model"], "m1");
        assert!(b.get("top_k").is_none() && b.get("repeat_penalty").is_none());
        assert_eq!(c.base, "https://api.example.com/v1");
        let l = LlamaClient::new(5);
        let b = l.body(&json!([]), &Sampling::default(), false);
        assert!(b.get("top_k").is_some() && b.get("model").is_none());
        assert_eq!(l.root(), "http://127.0.0.1:5");
    }

    #[test]
    fn reads_api_errors() {
        assert_eq!(api_error(r#"{"error":{"message":"bad key"}}"#), "bad key");
        assert_eq!(api_error(r#"[{"error":{"message":"quota"}}]"#), "quota");
        assert_eq!(api_error("nope"), "");
    }
}
