//! Ready-made settings for OpenAI-compatible AI providers. The user picks one (or "custom"),
//! adds their own key and chooses a model from the provider's list.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub base_url: &'static str,
    pub needs_key: bool,
    /// Where to get a key.
    pub key_url: &'static str,
    /// A model to start with (the list from the provider can be loaded too).
    pub default_model: &'static str,
    pub note: &'static str,
    /// Runs on this PC (nothing leaves it).
    pub local: bool,
}

pub const PROVIDERS: &[Provider] = &[
    Provider {
        id: "openai",
        name: "OpenAI",
        base_url: "https://api.openai.com/v1",
        needs_key: true,
        key_url: "https://platform.openai.com/api-keys",
        default_model: "gpt-4o-mini",
        note: "Paid. Strong tool calling.",
        local: false,
    },
    Provider {
        id: "gemini",
        name: "Google Gemini",
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        needs_key: true,
        key_url: "https://aistudio.google.com/apikey",
        default_model: "gemini-2.5-flash",
        note: "Free tier available. Tool calling.",
        local: false,
    },
    Provider {
        id: "groq",
        name: "Groq",
        base_url: "https://api.groq.com/openai/v1",
        needs_key: true,
        key_url: "https://console.groq.com/keys",
        default_model: "openai/gpt-oss-20b",
        note: "Free tier, very fast. Tool calling.",
        local: false,
    },
    Provider {
        id: "openrouter",
        name: "OpenRouter",
        base_url: "https://openrouter.ai/api/v1",
        needs_key: true,
        key_url: "https://openrouter.ai/keys",
        default_model: "openai/gpt-oss-20b:free",
        note: "Many models in one place, some free.",
        local: false,
    },
    Provider {
        id: "ollama",
        name: "Ollama (on this PC)",
        base_url: "http://localhost:11434/v1",
        needs_key: false,
        key_url: "https://ollama.com/download",
        default_model: "qwen3:4b",
        note: "Runs your own models locally.",
        local: true,
    },
    Provider {
        id: "lmstudio",
        name: "LM Studio (on this PC)",
        base_url: "http://localhost:1234/v1",
        needs_key: false,
        key_url: "https://lmstudio.ai",
        default_model: "",
        note: "Runs your own models locally.",
        local: true,
    },
    Provider {
        id: "custom",
        name: "Custom (OpenAI-compatible)",
        base_url: "",
        needs_key: false,
        key_url: "",
        default_model: "",
        note: "Any server with an OpenAI-compatible /v1 API.",
        local: false,
    },
];

/// Check and tidy a base URL. Keys are only sent over HTTPS, or plain HTTP to this PC.
pub fn normalize_base_url(url: &str) -> Result<String, String> {
    let mut u = url.trim().trim_end_matches('/').to_string();
    for suffix in ["/chat/completions", "/models"] {
        if let Some(s) = u.strip_suffix(suffix) {
            u = s.trim_end_matches('/').to_string();
        }
    }
    let lower = u.to_lowercase();
    let local = ["http://localhost", "http://127.0.0.1", "http://[::1]"].iter().any(|p| {
        lower.strip_prefix(p).is_some_and(|rest| rest.is_empty() || rest.starts_with(':') || rest.starts_with('/'))
    });
    if !(lower.starts_with("https://") || local) {
        return Err("The address must start with https:// (or http://localhost for a server on this PC).".into());
    }
    if u.len() < 12 || u.contains(char::is_whitespace) {
        return Err("This is not a valid address.".into());
    }
    Ok(u)
}

pub fn is_local_url(url: &str) -> bool {
    let l = url.to_lowercase();
    l.starts_with("http://localhost") || l.starts_with("http://127.0.0.1") || l.starts_with("http://[::1]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(normalize_base_url("https://api.groq.com/openai/v1/chat/completions/").unwrap(), "https://api.groq.com/openai/v1");
        assert_eq!(normalize_base_url("http://localhost:11434/v1").unwrap(), "http://localhost:11434/v1");
        assert!(normalize_base_url("http://evil.com/v1").is_err());
        assert!(normalize_base_url("http://localhost.evil.com/v1").is_err());
        assert!(normalize_base_url("ftp://x").is_err());
        assert!(PROVIDERS.iter().all(|p| p.base_url.is_empty() || normalize_base_url(p.base_url).is_ok()));
    }
}
