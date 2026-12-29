use anyhow::Result;
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_motion::{
    ProceduralWorldGenerator, StreamBudget, StreamConfig, TerrainTileConfig, WorldStreamer,
};
use serde::{Deserialize, Serialize};

use crate::helpers::{prop_f32, prop_u32};

/// Lowered open-world spatial streaming configuration backed by `rndr_motion::streaming`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorldBundle {
    pub name: String,
    pub config: StreamConfig,
    pub generator: ProceduralWorldGenerator,
}

impl WorldBundle {
    /// Creates a validated headless `WorldStreamer` ready for deterministic frame updates.
    pub fn into_streamer(&self) -> Result<WorldStreamer> {
        WorldStreamer::new(self.config.clone())
            .map_err(|e| anyhow::anyhow!("world '{}' invalid StreamConfig: {e}", self.name))
    }
}

pub fn lower_world(ext: &MirExtension) -> Result<WorldBundle> {
    let mut config = StreamConfig::default();
    if let Some(v) = prop_f32(&ext.items, "cell_size") {
        config.cell_size = v;
    }
    if let Some(v) = prop_f32(&ext.items, "active_ring") {
        config.active_ring_distance = v;
    }
    if let Some(v) = prop_f32(&ext.items, "prefetch_ring") {
        config.prefetch_ring_distance = v;
    }
    if let Some(v) = prop_f32(&ext.items, "unload_ring") {
        config.unload_hysteresis_distance = v;
    }
    if let Some(v) = prop_f32(&ext.items, "hlod_distance") {
        config.hlod_switch_distance = v;
    }
    if let Some(v) = prop_f32(&ext.items, "lookahead_seconds") {
        config.velocity_lookahead_seconds = v;
    }
    let mut budget = StreamBudget::default();
    if let Some(v) = prop_u32(&ext.items, "max_active_cells") {
        budget.max_active_cells = v as usize;
    }
    if let Some(v) = prop_u32(&ext.items, "max_triangles") {
        budget.max_triangles = v as usize;
    }
    if let Some(v) = prop_u32(&ext.items, "max_loads_per_frame") {
        budget.max_loads_per_frame = v as usize;
    }
    config.budget = budget;
    config
        .validate()
        .map_err(|e| anyhow::anyhow!("world '{}' invalid streaming config: {e}", ext.name))?;

    let mut terrain = TerrainTileConfig {
        cell_size: config.cell_size,
        ..TerrainTileConfig::default()
    };
    for item in &ext.items {
        if let Item::Clause {
            clause, children, ..
        } = item
            && clause == "terrain"
        {
            if let Some(v) = prop_u32(children, "subdivisions") {
                terrain.subdivisions = v;
            }
            if let Some(v) = prop_f32(children, "height_scale") {
                terrain.height_scale = v;
            }
            if let Some(v) = prop_f32(children, "frequency") {
                terrain.frequency = v;
            }
            if let Some(v) = prop_u32(children, "seed") {
                terrain.seed = v;
            }
            if let Some(v) = prop_u32(children, "octaves") {
                terrain.octaves = v;
            }
        }
    }

    let props_per_cell = prop_u32(&ext.items, "props_per_cell").unwrap_or(6) as usize;
    let generator = ProceduralWorldGenerator {
        terrain_config: terrain,
        props_per_cell,
    };

    Ok(WorldBundle {
        name: ext.name.clone(),
        config,
        generator,
    })
}
