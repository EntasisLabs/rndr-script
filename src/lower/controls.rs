use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_motion::glam::Vec2;
use rndr_motion::presentation::{PerspectiveMode, PerspectivePreset, PresentationCamera};
use serde::Serialize;

use crate::helpers::{call_strings, prop_f32, prop_str, slot_call, slot_str};

/// A declarative rebindable input action binding.
#[derive(Debug, Clone, Serialize)]
pub struct ActionBindingSpec {
    pub action: String,
    pub sources: Vec<String>,
}

/// An interaction prompt HUD specification tied to an action.
#[derive(Debug, Clone, Serialize)]
pub struct PromptHudSpec {
    pub action: String,
    pub label: String,
    pub hold_seconds: f32,
    pub range: f32,
}

/// A compiled presentation rig (`rndr_motion::presentation::PerspectivePreset` +
/// `PresentationCamera`) and rebindable input mapping.
#[derive(Debug, Clone)]
pub struct ControlsBundle {
    pub name: String,
    pub preset: PerspectivePreset,
    pub sensitivity: f32,
    pub bindings: Vec<ActionBindingSpec>,
    pub prompts: Vec<PromptHudSpec>,
}

impl ControlsBundle {
    /// Instantiate a live `rndr_motion::presentation::PresentationCamera`
    /// configured with this preset.
    pub fn camera(&self) -> PresentationCamera {
        PresentationCamera::new(self.preset)
    }
}

pub fn lower_controls(ext: &MirExtension) -> Result<ControlsBundle> {
    let mut preset = match prop_str(&ext.items, "perspective").unwrap_or("third_person") {
        "first_person" => PerspectivePreset::first_person(),
        "third_person" => PerspectivePreset::third_person(),
        "over_shoulder" => PerspectivePreset {
            mode: PerspectiveMode::OverShoulder,
            distance: 1.65,
            shoulder_offset: Vec2::new(0.45, -0.04),
            fov_degrees: 58.0,
            ..PerspectivePreset::third_person()
        },
        "free_orbit" => PerspectivePreset {
            mode: PerspectiveMode::FreeOrbit,
            body_follows_camera_yaw: false,
            ..PerspectivePreset::third_person()
        },
        "cutscene" => PerspectivePreset {
            mode: PerspectiveMode::Cutscene,
            body_follows_camera_yaw: false,
            fov_degrees: 45.0,
            ..PerspectivePreset::third_person()
        },
        other => bail!("unsupported perspective mode '{other}'"),
    };

    if let Some(d) = prop_f32(&ext.items, "distance") {
        preset.distance = d.max(0.0);
    }
    if let Some(fov) = prop_f32(&ext.items, "fov") {
        preset.fov_degrees = fov.clamp(20.0, 120.0);
    }
    if let Some(sx) = prop_f32(&ext.items, "shoulder_x") {
        preset.shoulder_offset.x = sx;
    }
    if let Some(sy) = prop_f32(&ext.items, "shoulder_y") {
        preset.shoulder_offset.y = sy;
    }
    if let Some(bob) = prop_f32(&ext.items, "bob_amplitude") {
        preset.bob_amplitude = bob.max(0.0);
    }

    let sensitivity = prop_f32(&ext.items, "sensitivity").unwrap_or(1.0);
    let mut bindings = Vec::new();
    let mut prompts = Vec::new();

    for item in &ext.items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        match clause.as_str() {
            "bind" => {
                let action = slot_str(item, "action")?.to_string();
                let sources = call_strings(slot_call(item, "sources")?)?;
                bindings.push(ActionBindingSpec { action, sources });
            }
            "prompt" => {
                let action = slot_str(item, "action")?.to_string();
                let label = slot_str(item, "label")?.to_string();
                let hold_seconds = prop_f32(children, "hold_seconds").unwrap_or(0.0);
                let range = prop_f32(children, "range").unwrap_or(2.5);
                prompts.push(PromptHudSpec {
                    action,
                    label,
                    hold_seconds,
                    range,
                });
            }
            other => bail!("unexpected controls clause '{other}'"),
        }
    }

    Ok(ControlsBundle {
        name: ext.name.clone(),
        preset,
        sensitivity,
        bindings,
        prompts,
    })
}
