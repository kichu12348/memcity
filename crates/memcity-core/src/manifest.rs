//! Serde bindings for assets/buildings/manifest.json and assets/props/manifest.json (read-only inputs).
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildingManifest {
    pub units: String,
    pub bbox_axes: String,
    pub gltf_up_axis: String,
    pub stack_step: f64,
    pub assets: Vec<BuildingAsset>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bbox {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub width: f64,
    pub depth: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildingAsset {
    pub id: String,
    pub role: String,
    pub file: String,
    pub bbox: Bbox,
    pub native_height: f64,
    pub triangles: u64,
    pub windows: u64,
    pub bytes: u64,
    pub model_seed: u64,
    /// `[min, max)`; `max` may be `null` (mega_tower). Only present for role `function`.
    #[serde(default)]
    pub size_range_bytes: Option<(u64, Option<u64>)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropsManifest {
    pub units: String,
    pub up: String,
    pub origin: String,
    pub props: Vec<PropEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropEntry {
    pub name: String,
    pub file: String,
    pub role: String,
    pub native_height: f64,
    /// `[width, depth]`
    pub footprint: [f64; 2],
    pub triangles: u64,
}

impl BuildingManifest {
    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(s)
    }
    pub fn asset(&self, id: &str) -> Option<&BuildingAsset> {
        self.assets.iter().find(|a| a.id == id)
    }
}

impl PropsManifest {
    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(s)
    }
    /// Props are always selected by `name`.
    pub fn prop(&self, name: &str) -> Option<&PropEntry> {
        self.props.iter().find(|p| p.name == name)
    }
}
