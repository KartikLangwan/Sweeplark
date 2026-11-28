# AI assistant

Sweeplark's assistant runs on the user's PC with [llama.cpp](https://github.com/ggml-org/llama.cpp)
(`llama-server`, MIT) and open models from Hugging Face. Nothing is sent to the internet; the only
network use is the one-time download of the engine and the chosen model. Optionally the user can
connect their own OpenAI-compatible service (see the end of this page).

## Model tiers (`rules/ai/models.toml`)

| Tier | Model | Type | Download | For |
|---|---|---|---|---|
| Lite | Qwen3.5 2B Q4_K_M | dense | 1.28 GB | 4–8 GB RAM |
| Balanced | Granite 4.0 H Tiny Q4_K_M | MoE, 7B / 1B active, tool calling | 4.25 GB | 8–16 GB RAM |
| High | LFM2 8B-A1B Q4_K_M | MoE, 8.3B / 1.5B active, tool calling | 5.04 GB | 12 GB+ RAM |

Lite stays dense on purpose: a MoE model keeps every expert in memory, so even the smallest good
one needs ~4 GB and would not fit PCs with little RAM. Each model uses its maker's recommended
sampling (`temperature`, `top_p`, `top_k`, penalties) from the catalog.

All Apache-2.0. Files are pinned to a Hugging Face commit and verified with SHA-256. The engine
zip comes from a pinned llama.cpp release and is verified with the SHA-256 digest GitHub
publishes for the asset. The Vulkan build is used when a dedicated GPU is found, otherwise CPU.

## Loaded only when needed

The model process starts for a chat, a daily/weekly summary or a file review, then stops:

* background ticks unload it at the end of the tick;
* chat unloads it after `unload_after_secs` idle (default 2 min);
* only one model is ever loaded; it runs at below-normal priority on all cores but one.

## Why it works on tiny models (no tool calling needed)

1. **Router-first tools.** `ai/router.rs` picks tools from the question with keyword rules
   (English, Hinglish, Hindi). `ai/facts.rs` runs them and writes a few lines of measured facts.
   The model only has to *read*.
2. **Grammar-constrained JSON** (`response_format: json_schema`) for the bigger tiers to pick extra
   tools on vague questions, and for file reviews on every tier. Output is always valid JSON.
3. **Guard** (`ai/guard.rs`): strips `<think>`, cuts repetition, rejects answers with numbers that
   are not in the facts, forbidden advice (registry cleaners, disabling Defender …) or claims of
   having changed something. Rejected answers fall back to the app's own rule-based answer.
4. **Buttons come from the app**, never from the model.

The assistant introduces itself with `branding::APP_NAME`.

## Tested

`crates/sweeplark-core/tests/live_model.rs` runs the real engine and model end to end:

```
SWEEPLARK_LLAMA_SERVER=/path/llama-server SWEEPLARK_TEST_MODEL=/path/model.gguf \
  cargo test -p sweeplark-core --test live_model -- --ignored --nocapture
```

On a 4-core CPU: Lite loads in ~1.3 s and answers at ~25 tokens/s; Balanced loads in ~1.8 s,
~13 tokens/s. Both classify an invoice PDF and a WhatsApp photo in Temp as risky and Edge's temp
data as safe.

## Tool calling and suggested changes

Models with `tool_calling = true` (and API models where the user left it on) get the measured
facts as a short briefing, then may call read-only checks themselves (`ai/facts.rs`: every tool,
plus `startup_list` and `optimizer_list` with ids) for up to four rounds. Results are cut to fit
the context window.

To change something, the model calls `propose_actions` (`ai/actions.rs`). The app drops unknown
ids, things already done and anything it would not offer itself, and sets the risk from its own
rules (cleaner risk, startup advice, tweak risk). The user ticks suggestions (Safe ones are
pre-ticked, "Select all" exists) and confirms; they then run through the same code as the pages,
with History records and undo where the page has it.

## Your own AI service

Settings → AI service: OpenAI, Google Gemini, Groq, OpenRouter, Ollama, LM Studio or any
OpenAI-compatible server (`ai/providers.rs`). Addresses must be HTTPS (plain HTTP only to this
PC). The key is stored in `ai/api_key.bin`, encrypted with Windows DPAPI for the current user,
never sent back to the window and never exported. Only chat uses the service; background
reports and file reviews always use the local model or the app's own rules.
