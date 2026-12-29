use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_motion::MaterialGraph;
use rndr_pipeline::{
    LayerSurface, LinearRgb, MaterialLayer, MaterialStack, PbrSurfaceHints, SmartMask,
    StackBlendMode,
};

use crate::helpers::{parse_hex_color, prop_bool, prop_f32, prop_str, prop_u32, slot_str};

/// A compiled geometry-aware PBR smart-material stack (`rndr_pipeline::MaterialStack`
/// lowered and validated into `rndr_motion::MaterialGraph`) plus PBR extension hints
/// (clearcoat, sheen, anisotropy, subsurface).
#[derive(Debug, Clone)]
pub struct MaterialBundle {
    pub name: String,
    pub stack: MaterialStack,
    pub graph: MaterialGraph,
    pub pbr_hints: PbrSurfaceHints,
}

fn hex_to_linear_rgb(hex: &str) -> Result<LinearRgb> {
    let c = parse_hex_color(hex)?;
    Ok(LinearRgb::new(c.r, c.g, c.b))
}

pub fn lower_material(ext: &MirExtension) -> Result<MaterialBundle> {
    let preset = prop_str(&ext.items, "preset").unwrap_or("custom");
    let primary = match prop_str(&ext.items, "primary_color") {
        Some(hex) => hex_to_linear_rgb(hex)?,
        None => LinearRgb::new(0.22, 0.36, 0.62),
    };
    let secondary = match prop_str(&ext.items, "secondary_color") {
        Some(hex) => hex_to_linear_rgb(hex)?,
        None => LinearRgb::new(0.62, 0.64, 0.67),
    };
    let accent = match prop_str(&ext.items, "accent_color") {
        Some(hex) => hex_to_linear_rgb(hex)?,
        None => LinearRgb::new(0.32, 0.14, 0.06),
    };

    let mut stack = match preset {
        "worn_robot_armor" => MaterialStack::worn_robot_armor(
            primary,
            secondary,
            accent,
            LinearRgb::new(0.42, 0.40, 0.36),
            secondary,
        ),
        "organic_creature_hide" => {
            MaterialStack::organic_creature_hide(primary, secondary, accent, secondary)
        }
        "tactical_woven_cloth" => MaterialStack::tactical_woven_cloth(primary, secondary, accent),
        "custom" => MaterialStack::new(&ext.name),
        other => bail!("unsupported material preset '{other}'"),
    };
    stack.name = ext.name.clone();

    if let Some(bump) = prop_f32(&ext.items, "bump_strength") {
        stack = stack.with_bump_strength(bump);
    }
    if let Some(patina) = prop_f32(&ext.items, "patina") {
        stack = stack.with_patina_strength(patina);
    }

    for item in &ext.items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        if clause != "layer" {
            bail!("unexpected material clause '{clause}'");
        }
        let layer_name = slot_str(item, "name")?;
        let color = match prop_str(children, "color") {
            Some(hex) => hex_to_linear_rgb(hex)?,
            None => primary,
        };
        let roughness = prop_f32(children, "roughness").unwrap_or(0.5);
        let metallic = prop_f32(children, "metallic").unwrap_or(0.0);
        let mut surface = LayerSurface::solid(color, roughness, metallic);
        if let Some(h) = prop_f32(children, "height") {
            surface = surface.with_height(h);
        }

        let threshold = prop_f32(children, "threshold").unwrap_or(0.58);
        let sharpness = prop_f32(children, "sharpness").unwrap_or(8.0);
        let scale = prop_f32(children, "scale").unwrap_or(6.0);
        let contrast = prop_f32(children, "contrast").unwrap_or(0.5);
        let seed = prop_u32(children, "seed").unwrap_or(42);

        let mask = match prop_str(children, "mask").unwrap_or("full") {
            "full" => SmartMask::Full,
            "chamfer_wear" => SmartMask::ChamferWear {
                curvature_threshold: threshold,
                sharpness,
                scratch_scale: scale,
                scratch_contrast: contrast,
                seed,
            },
            "chipped_paint" => SmartMask::ChippedPaint {
                curvature_threshold: threshold,
                sharpness,
                chip_scale: scale,
                chip_threshold: contrast,
                seed,
            },
            "recess_grime" => SmartMask::RecessGrime {
                ao_weight: 0.7,
                curvature_weight: 0.5,
                contrast: contrast.max(0.1),
                breakup_scale: scale,
                seed,
            },
            "top_dust" => SmartMask::TopDust {
                normal_threshold: threshold,
                sharpness,
                breakup_scale: scale,
                seed,
            },
            "subsurface_thin" => SmartMask::SubsurfaceThin {
                max_thickness: threshold,
                softness: contrast,
            },
            "triplanar_noise" => SmartMask::TriplanarNoise {
                scale,
                blend_sharpness: sharpness,
                octaves: 4,
                seed,
            },
            "fabric_weave" => SmartMask::FabricWeave {
                warp_scale: scale,
                weft_scale: scale,
                thread_contrast: contrast,
            },
            "height_band" => SmartMask::HeightBand {
                min_y: -0.5,
                max_y: threshold,
                softness: contrast,
            },
            "decal" => SmartMask::Decal {
                center: [0.5, 0.5],
                size: [0.35, 0.35],
                rotation_rad: 0.0,
                edge_hardness: contrast,
            },
            other => bail!("unsupported smart mask '{other}'"),
        };

        let mut layer = MaterialLayer::new(layer_name, surface, mask);
        if let Some(enabled) = prop_bool(children, "enabled") {
            layer.enabled = enabled;
        }
        if let Some(opacity) = prop_f32(children, "opacity") {
            layer.opacity = opacity.clamp(0.0, 1.0);
        }
        if let Some(blend) = prop_str(children, "blend") {
            layer.blend_mode = match blend {
                "normal" => StackBlendMode::Normal,
                "multiply" => StackBlendMode::Multiply,
                "screen" => StackBlendMode::Screen,
                "overlay" => StackBlendMode::Overlay,
                "add" => StackBlendMode::Add,
                other => bail!("unsupported material blend mode '{other}'"),
            };
        }
        stack.push_layer(layer);
    }

    let mut pbr_hints = PbrSurfaceHints::default();
    if let Some(v) = prop_f32(&ext.items, "clearcoat") {
        pbr_hints.clearcoat_factor = v.clamp(0.0, 1.0);
    }
    if let Some(v) = prop_f32(&ext.items, "clearcoat_roughness") {
        pbr_hints.clearcoat_roughness = v.clamp(0.0, 1.0);
    }
    if let Some(hex) = prop_str(&ext.items, "sheen_color") {
        let c = parse_hex_color(hex)?;
        pbr_hints.sheen_color = [c.r, c.g, c.b];
    }
    if let Some(v) = prop_f32(&ext.items, "sheen_roughness") {
        pbr_hints.sheen_roughness = v.clamp(0.0, 1.0);
    }
    if let Some(v) = prop_f32(&ext.items, "anisotropy") {
        pbr_hints.anisotropy_strength = v.clamp(0.0, 1.0);
    }
    if let Some(v) = prop_f32(&ext.items, "anisotropy_rotation") {
        pbr_hints.anisotropy_rotation = v;
    }
    if let Some(v) = prop_f32(&ext.items, "subsurface") {
        pbr_hints.subsurface_strength = v.clamp(0.0, 1.0);
    }
    if let Some(hex) = prop_str(&ext.items, "subsurface_color") {
        let c = parse_hex_color(hex)?;
        pbr_hints.subsurface_color = [c.r, c.g, c.b];
    }
    if let Some(v) = prop_f32(&ext.items, "subsurface_extent") {
        pbr_hints.subsurface_extent = v.max(0.0);
    }

    let graph = stack
        .compile_to_material_graph()
        .map_err(|e| anyhow::anyhow!("material '{}' failed to compile: {e}", ext.name))?;

    Ok(MaterialBundle {
        name: ext.name.clone(),
        stack,
        graph,
        pbr_hints,
    })
}
