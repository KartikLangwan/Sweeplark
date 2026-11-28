//! The three model tiers and how to pick one for this PC.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Lite,
    Balanced,
    Power,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnswerStyle {
    /// Model writes 1-2 sentences; the app shows its own findings next to it.
    Brief,
    /// Model writes the whole answer from the facts.
    Full,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelSpec {
    pub tier: Tier,
    pub name: String,
    pub repo: String,
    pub revision: String,
    pub file: String,
    pub size: u64,
    pub sha256: String,
    pub license: String,
    pub context: u32,
    pub style: AnswerStyle,
    pub description: String,
    /// Mixture-of-experts model (only `active_params` work per word: fast).
    #[serde(default)]
    pub moe: bool,
    #[serde(default)]
    pub params: String,
    #[serde(default)]
    pub active_params: String,
    /// Reliably asks for PC checks itself with OpenAI-style tool calls.
    #[serde(default)]
    pub tool_calling: bool,
    #[serde(default = "d_temp")]
    pub temperature: f32,
    #[serde(default = "d_top_p")]
    pub top_p: f32,
    #[serde(default = "d_top_k")]
    pub top_k: u32,
    #[serde(default)]
    pub presence_penalty: f32,
    #[serde(default = "d_repeat")]
    pub repeat_penalty: f32,
    /// Switch the model's thinking off in the engine (set false for models that always reason a little and
    /// takes `reasoning_effort` instead).
    #[serde(default = "d_true")]
    pub reasoning_off: bool,
    /// Extra values for the model's chat template (e.g. thinking off).
    #[serde(default)]
    pub template_kwargs: serde_json::Map<String, serde_json::Value>,
}

fn d_true() -> bool {
    true
}
fn d_temp() -> f32 {
    0.3
}
fn d_top_p() -> f32 {
    0.9
}
fn d_top_k() -> u32 {
    40
}
fn d_repeat() -> f32 {
    1.05
}

impl ModelSpec {
    pub fn download_url(&self) -> String {
        format!("https://huggingface.co/{}/resolve/{}/{}", self.repo, self.revision, self.file)
    }

    /// Rough RAM the running model needs (weights + context + runtime).
    pub fn ram_needed(&self) -> u64 {
        self.size + u64::from(self.context) * 64 * 1024 + 300 * 1024 * 1024
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeSpec {
    pub llama_cpp_tag: String,
    pub cpu_asset_suffix: String,
    pub gpu_asset_suffix: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Catalog {
    pub runtime: RuntimeSpec,
    #[serde(rename = "model")]
    pub models: Vec<ModelSpec>,
}

impl Catalog {
    pub fn builtin() -> Self {
        toml::from_str(include_str!("../../../../rules/ai/models.toml")).expect("built-in model catalog broken")
    }

    pub fn get(&self, tier: Tier) -> &ModelSpec {
        self.models.iter().find(|m| m.tier == tier).expect("every tier is in the catalog")
    }
}

/// Pick a tier from total RAM and whether a dedicated graphics card is present.
pub fn recommend(total_ram: u64, _dedicated_gpu: bool) -> Tier {
    // MoE models keep every expert in memory: Balanced (4.3 GB file) needs ~8 GB RAM,
    // High (5 GB file) ~12 GB. A graphics card makes them faster, not smaller.
    let gb = total_ram as f64 / 1024f64.powi(3);
    if gb >= 11.5 {
        Tier::Power
    } else if gb >= 7.5 {
        Tier::Balanced
    } else {
        Tier::Lite
    }
}

/// The model fits next to Windows and the user's apps.
pub fn fits(spec: &ModelSpec, total_ram: u64) -> bool {
    spec.ram_needed() as f64 <= total_ram as f64 * 0.8
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn catalog_has_three_pinned_tiers() {
        let c = Catalog::builtin();
        for t in [Tier::Lite, Tier::Balanced, Tier::Power] {
            let m = c.get(t);
            assert_eq!(m.sha256.len(), 64);
            assert_eq!(m.revision.len(), 40, "pin to a commit, not a branch");
            assert!(m.download_url().starts_with("https://huggingface.co/"));
        }
        assert!(c.get(Tier::Lite).size < c.get(Tier::Balanced).size);
    }

    #[test]
    fn recommends_by_ram() {
        assert_eq!(recommend(4 * GB, false), Tier::Lite);
        assert_eq!(recommend(8 * GB - GB / 2, false), Tier::Balanced);
        assert_eq!(recommend(12 * GB, false), Tier::Power);
        assert_eq!(recommend(10 * GB, true), Tier::Balanced);
        assert_eq!(recommend(32 * GB, false), Tier::Power);
        let c = Catalog::builtin();
        assert!(fits(c.get(Tier::Balanced), 8 * GB));
        assert!(fits(c.get(Tier::Power), 12 * GB));
        assert!(c.models.iter().all(|m| m.size < 6 * GB), "keep models light");
        assert!(c.get(Tier::Balanced).moe && c.get(Tier::Balanced).tool_calling);
        assert!(!c.get(Tier::Lite).tool_calling);
    }
}
