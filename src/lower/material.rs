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

fn rgb_opt(items: &[Item], key: &str, fallback: LinearRgb) -> Result<LinearRgb> {
    match prop_str(items, key) {
        Some(hex) => hex_to_linear_rgb(hex),
        None => Ok(fallback),
    }
}

pub fn lower_material(ext: &MirExtension) -> Result<MaterialBundle> {
    let preset = prop_str(&ext.items, "preset").unwrap_or("custom");
    let primary = rgb_opt(
        &ext.items,
        "primary_color",
        LinearRgb::new(0.22, 0.36, 0.62),
    )?;
    let secondary = rgb_opt(
        &ext.items,
        "secondary_color",
        LinearRgb::new(0.62, 0.64, 0.67),
    )?;
    let accent = rgb_opt(&ext.items, "accent_color", LinearRgb::new(0.32, 0.14, 0.06))?;

    let mut pbr_hints = PbrSurfaceHints::default();
    let mut stack = match preset {
        "worn_robot_armor" => MaterialStack::worn_robot_armor(
            primary,
            secondary,
            accent,
            LinearRgb::new(0.42, 0.40, 0.36),
            secondary,
        ),
        "organic_creature_hide" => {
            pbr_hints.subsurface_strength = 0.25;
            pbr_hints.subsurface_color = [0.68, 0.22, 0.14];
            pbr_hints.subsurface_extent = 0.015;
            MaterialStack::organic_creature_hide(primary, secondary, accent, secondary)
        }
        "tactical_woven_cloth" => {
            pbr_hints.sheen_color = [0.35, 0.35, 0.35];
            pbr_hints.sheen_roughness = 0.65;
            MaterialStack::tactical_woven_cloth(primary, secondary, accent)
        }
        "cobalt_axle_mech" => {
            pbr_hints.clearcoat_factor = 0.35;
            pbr_hints.clearcoat_roughness = 0.18;
            pbr_hints.anisotropy_strength = 0.30;
            MaterialStack::cobalt_axle_mech(
                primary,
                secondary,
                LinearRgb::new(0.04, 0.045, 0.055),
                accent,
                LinearRgb::new(0.30, 0.28, 0.25),
            )
        }
        "ossified_brute_flesh" => {
            pbr_hints.subsurface_strength = 0.40;
            pbr_hints.subsurface_color = [0.58, 0.16, 0.12];
            pbr_hints.subsurface_extent = 0.025;
            MaterialStack::ossified_brute_flesh(
                primary,
                LinearRgb::new(0.09, 0.05, 0.05),
                secondary,
                accent,
            )
        }
        "forged_steel" => {
            let base = rgb_opt(
                &ext.items,
                "primary_color",
                LinearRgb::new(0.46, 0.49, 0.54),
            )?;
            let edge = rgb_opt(
                &ext.items,
                "secondary_color",
                LinearRgb::new(0.80, 0.83, 0.88),
            )?;
            let soot = rgb_opt(&ext.items, "accent_color", LinearRgb::new(0.11, 0.10, 0.09))?;
            pbr_hints.anisotropy_strength = 0.42;
            pbr_hints.anisotropy_rotation = 0.35;
            pbr_hints.clearcoat_factor = 0.12;
            pbr_hints.clearcoat_roughness = 0.22;
            MaterialStack::new(&ext.name)
                .with_bump_strength(1.1)
                .with_patina_strength(0.45)
                .with_layer(MaterialLayer::new(
                    "SteelBase",
                    LayerSurface::solid(base, 0.32, 0.94).with_variation(0.10, 12.0, 11),
                    SmartMask::Full,
                ))
                .with_layer(MaterialLayer::new(
                    "CreviceScale",
                    LayerSurface::solid(soot, 0.68, 0.45).with_height(-0.25),
                    SmartMask::RecessGrime {
                        ao_weight: 0.75,
                        curvature_weight: 0.55,
                        contrast: 0.55,
                        breakup_scale: 8.0,
                        seed: 21,
                    },
                ))
                .with_layer(MaterialLayer::new(
                    "BurnishedEdges",
                    LayerSurface::solid(edge, 0.16, 0.98).with_height(0.15),
                    SmartMask::ChamferWear {
                        curvature_threshold: 0.56,
                        sharpness: 9.0,
                        scratch_scale: 10.0,
                        scratch_contrast: 0.55,
                        seed: 31,
                    },
                ))
        }
        "brushed_brass" => {
            let base = rgb_opt(
                &ext.items,
                "primary_color",
                LinearRgb::new(0.74, 0.54, 0.22),
            )?;
            let bright = rgb_opt(
                &ext.items,
                "secondary_color",
                LinearRgb::new(0.92, 0.76, 0.38),
            )?;
            let tarnish = rgb_opt(&ext.items, "accent_color", LinearRgb::new(0.18, 0.22, 0.15))?;
            pbr_hints.anisotropy_strength = 0.55;
            pbr_hints.anisotropy_rotation = 0.0;
            pbr_hints.clearcoat_factor = 0.18;
            pbr_hints.clearcoat_roughness = 0.16;
            MaterialStack::new(&ext.name)
                .with_bump_strength(0.95)
                .with_patina_strength(0.50)
                .with_layer(MaterialLayer::new(
                    "BrassBase",
                    LayerSurface::solid(base, 0.28, 0.95).with_variation(0.08, 16.0, 41),
                    SmartMask::Full,
                ))
                .with_layer(MaterialLayer::new(
                    "RecessPatina",
                    LayerSurface::solid(tarnish, 0.74, 0.35).with_height(-0.18),
                    SmartMask::RecessGrime {
                        ao_weight: 0.8,
                        curvature_weight: 0.5,
                        contrast: 0.5,
                        breakup_scale: 7.0,
                        seed: 42,
                    },
                ))
                .with_layer(MaterialLayer::new(
                    "PolishedRim",
                    LayerSurface::solid(bright, 0.14, 0.98).with_height(0.1),
                    SmartMask::ChamferWear {
                        curvature_threshold: 0.58,
                        sharpness: 8.5,
                        scratch_scale: 12.0,
                        scratch_contrast: 0.45,
                        seed: 43,
                    },
                ))
        }
        "aged_wood" => {
            let base = rgb_opt(
                &ext.items,
                "primary_color",
                LinearRgb::new(0.26, 0.16, 0.09),
            )?;
            let wear = rgb_opt(
                &ext.items,
                "secondary_color",
                LinearRgb::new(0.42, 0.30, 0.18),
            )?;
            let grime = rgb_opt(&ext.items, "accent_color", LinearRgb::new(0.09, 0.06, 0.04))?;
            MaterialStack::new(&ext.name)
                .with_bump_strength(1.35)
                .with_patina_strength(0.55)
                .with_layer(MaterialLayer::new(
                    "TimberGrain",
                    LayerSurface::solid(base, 0.76, 0.0).with_variation(0.18, 14.0, 51),
                    SmartMask::Full,
                ))
                .with_layer(MaterialLayer::new(
                    "GrainCrevices",
                    LayerSurface::solid(grime, 0.90, 0.0).with_height(-0.35),
                    SmartMask::RecessGrime {
                        ao_weight: 0.8,
                        curvature_weight: 0.45,
                        contrast: 0.6,
                        breakup_scale: 10.0,
                        seed: 52,
                    },
                ))
                .with_layer(MaterialLayer::new(
                    "WornEdges",
                    LayerSurface::solid(wear, 0.62, 0.0).with_height(0.12),
                    SmartMask::ChamferWear {
                        curvature_threshold: 0.55,
                        sharpness: 7.0,
                        scratch_scale: 8.0,
                        scratch_contrast: 0.5,
                        seed: 53,
                    },
                ))
        }
        "carved_marble" => {
            let base = rgb_opt(
                &ext.items,
                "primary_color",
                LinearRgb::new(0.84, 0.82, 0.78),
            )?;
            let vein = rgb_opt(
                &ext.items,
                "secondary_color",
                LinearRgb::new(0.52, 0.50, 0.48),
            )?;
            let recess = rgb_opt(&ext.items, "accent_color", LinearRgb::new(0.36, 0.35, 0.32))?;
            pbr_hints.clearcoat_factor = 0.45;
            pbr_hints.clearcoat_roughness = 0.14;
            pbr_hints.subsurface_strength = 0.28;
            pbr_hints.subsurface_color = [0.92, 0.86, 0.76];
            pbr_hints.subsurface_extent = 0.022;
            MaterialStack::new(&ext.name)
                .with_bump_strength(0.65)
                .with_layer(MaterialLayer::new(
                    "MarbleBase",
                    LayerSurface::solid(base, 0.24, 0.0).with_variation(0.06, 6.0, 61),
                    SmartMask::Full,
                ))
                .with_layer(
                    MaterialLayer::new(
                        "MineralVeins",
                        LayerSurface::solid(vein, 0.30, 0.0).with_height(-0.08),
                        SmartMask::TriplanarNoise {
                            scale: 5.5,
                            blend_sharpness: 6.0,
                            octaves: 4,
                            seed: 62,
                        },
                    )
                    .with_opacity(0.45),
                )
                .with_layer(MaterialLayer::new(
                    "CarvedCrevice",
                    LayerSurface::solid(recess, 0.65, 0.0).with_height(-0.2),
                    SmartMask::RecessGrime {
                        ao_weight: 0.75,
                        curvature_weight: 0.5,
                        contrast: 0.5,
                        breakup_scale: 6.0,
                        seed: 63,
                    },
                ))
        }
        "oiled_leather" => {
            let base = rgb_opt(
                &ext.items,
                "primary_color",
                LinearRgb::new(0.24, 0.13, 0.07),
            )?;
            let crease = rgb_opt(
                &ext.items,
                "secondary_color",
                LinearRgb::new(0.42, 0.24, 0.13),
            )?;
            let dark = rgb_opt(&ext.items, "accent_color", LinearRgb::new(0.10, 0.05, 0.03))?;
            pbr_hints.clearcoat_factor = 0.16;
            pbr_hints.clearcoat_roughness = 0.32;
            pbr_hints.sheen_color = [0.22, 0.15, 0.10];
            pbr_hints.sheen_roughness = 0.55;
            MaterialStack::new(&ext.name)
                .with_bump_strength(1.15)
                .with_patina_strength(0.48)
                .with_layer(MaterialLayer::new(
                    "LeatherHide",
                    LayerSurface::solid(base, 0.46, 0.0).with_variation(0.12, 18.0, 71),
                    SmartMask::Full,
                ))
                .with_layer(MaterialLayer::new(
                    "StitchShadow",
                    LayerSurface::solid(dark, 0.72, 0.0).with_height(-0.25),
                    SmartMask::RecessGrime {
                        ao_weight: 0.8,
                        curvature_weight: 0.55,
                        contrast: 0.55,
                        breakup_scale: 12.0,
                        seed: 72,
                    },
                ))
                .with_layer(MaterialLayer::new(
                    "PullUpWear",
                    LayerSurface::solid(crease, 0.36, 0.0).with_height(0.08),
                    SmartMask::ChamferWear {
                        curvature_threshold: 0.54,
                        sharpness: 6.5,
                        scratch_scale: 10.0,
                        scratch_contrast: 0.42,
                        seed: 73,
                    },
                ))
        }
        "glazed_ceramic" => {
            let base = rgb_opt(
                &ext.items,
                "primary_color",
                LinearRgb::new(0.14, 0.30, 0.36),
            )?;
            let rim = rgb_opt(
                &ext.items,
                "secondary_color",
                LinearRgb::new(0.66, 0.58, 0.46),
            )?;
            pbr_hints.clearcoat_factor = 0.88;
            pbr_hints.clearcoat_roughness = 0.06;
            MaterialStack::new(&ext.name)
                .with_bump_strength(0.40)
                .with_layer(MaterialLayer::new(
                    "GlazeBase",
                    LayerSurface::solid(base, 0.14, 0.0).with_variation(0.08, 7.0, 81),
                    SmartMask::Full,
                ))
                .with_layer(MaterialLayer::new(
                    "FiredClayRim",
                    LayerSurface::solid(rim, 0.52, 0.0).with_height(-0.08),
                    SmartMask::ChamferWear {
                        curvature_threshold: 0.62,
                        sharpness: 8.0,
                        scratch_scale: 6.0,
                        scratch_contrast: 0.35,
                        seed: 82,
                    },
                ))
        }
        "velvet_cloth" => {
            let base = rgb_opt(
                &ext.items,
                "primary_color",
                LinearRgb::new(0.32, 0.06, 0.10),
            )?;
            let highlight = rgb_opt(
                &ext.items,
                "secondary_color",
                LinearRgb::new(0.58, 0.16, 0.22),
            )?;
            pbr_hints.sheen_color = [highlight.r, highlight.g, highlight.b];
            pbr_hints.sheen_roughness = 0.38;
            MaterialStack::new(&ext.name)
                .with_bump_strength(0.75)
                .with_layer(MaterialLayer::new(
                    "VelvetBase",
                    LayerSurface::solid(base, 0.84, 0.0).with_variation(0.08, 22.0, 91),
                    SmartMask::Full,
                ))
                .with_layer(
                    MaterialLayer::new(
                        "MicroWeave",
                        LayerSurface::solid(highlight, 0.78, 0.0).with_height(0.12),
                        SmartMask::FabricWeave {
                            warp_scale: 42.0,
                            weft_scale: 42.0,
                            thread_contrast: 0.35,
                        },
                    )
                    .with_opacity(0.45),
                )
        }
        "human_skin" => {
            let base = rgb_opt(
                &ext.items,
                "primary_color",
                LinearRgb::new(0.68, 0.45, 0.34),
            )?;
            let sss = rgb_opt(
                &ext.items,
                "secondary_color",
                LinearRgb::new(0.78, 0.24, 0.16),
            )?;
            let pore = rgb_opt(&ext.items, "accent_color", LinearRgb::new(0.46, 0.28, 0.20))?;
            pbr_hints.subsurface_strength = 0.62;
            pbr_hints.subsurface_color = [sss.r, sss.g, sss.b];
            pbr_hints.subsurface_extent = 0.018;
            pbr_hints.clearcoat_factor = 0.10;
            pbr_hints.clearcoat_roughness = 0.34;
            MaterialStack::new(&ext.name)
                .with_bump_strength(0.55)
                .with_layer(MaterialLayer::new(
                    "Epidermis",
                    LayerSurface::solid(base, 0.48, 0.0).with_variation(0.07, 26.0, 101),
                    SmartMask::Full,
                ))
                .with_layer(
                    MaterialLayer::new(
                        "SubsurfaceThin",
                        LayerSurface::solid(sss, 0.44, 0.0),
                        SmartMask::SubsurfaceThin {
                            max_thickness: 0.45,
                            softness: 0.40,
                        },
                    )
                    .with_opacity(0.42),
                )
                .with_layer(
                    MaterialLayer::new(
                        "PoreCrevice",
                        LayerSurface::solid(pore, 0.56, 0.0).with_height(-0.14),
                        SmartMask::RecessGrime {
                            ao_weight: 0.65,
                            curvature_weight: 0.45,
                            contrast: 0.35,
                            breakup_scale: 32.0,
                            seed: 102,
                        },
                    )
                    .with_opacity(0.35),
                )
        }
        "obsidian_glass" => {
            let base = rgb_opt(
                &ext.items,
                "primary_color",
                LinearRgb::new(0.03, 0.035, 0.045),
            )?;
            let chip = rgb_opt(
                &ext.items,
                "secondary_color",
                LinearRgb::new(0.14, 0.16, 0.22),
            )?;
            pbr_hints.clearcoat_factor = 1.0;
            pbr_hints.clearcoat_roughness = 0.04;
            MaterialStack::new(&ext.name)
                .with_bump_strength(0.35)
                .with_layer(MaterialLayer::new(
                    "VolcanicGlass",
                    LayerSurface::solid(base, 0.08, 0.12).with_variation(0.05, 9.0, 111),
                    SmartMask::Full,
                ))
                .with_layer(MaterialLayer::new(
                    "ConchoidalEdge",
                    LayerSurface::solid(chip, 0.14, 0.22).with_height(0.12),
                    SmartMask::ChamferWear {
                        curvature_threshold: 0.60,
                        sharpness: 11.0,
                        scratch_scale: 9.0,
                        scratch_contrast: 0.45,
                        seed: 112,
                    },
                ))
        }
        "creature_flesh" => {
            pbr_hints.subsurface_strength = 0.38;
            pbr_hints.subsurface_color = [0.56, 0.16, 0.12];
            pbr_hints.subsurface_extent = 0.024;
            MaterialStack::creature_flesh(primary, accent, accent, secondary)
        }
        "rusty_chain_metal" => {
            pbr_hints.anisotropy_strength = 0.28;
            MaterialStack::rusty_chain_metal(primary, accent, secondary)
        }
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
        let finish = prop_str(children, "finish");
        let (finish_color, finish_rough, finish_metal) = finish_defaults(finish, primary)?;
        let color = match prop_str(children, "color") {
            Some(hex) => hex_to_linear_rgb(hex)?,
            None => finish_color,
        };
        let roughness = prop_f32(children, "roughness").unwrap_or(finish_rough);
        let metallic = prop_f32(children, "metallic").unwrap_or(finish_metal);
        let mut surface = LayerSurface::solid(color, roughness, metallic);
        if let Some(h) = prop_f32(children, "height") {
            surface = surface.with_height(h);
        }
        if let Some(amp) = prop_f32(children, "color_variation") {
            let vscale = prop_f32(children, "variation_scale").unwrap_or(8.0);
            let vseed = prop_u32(children, "variation_seed").unwrap_or(17);
            surface = surface.with_variation(amp, vscale, vseed);
        }

        let mask = lower_layer_mask(children)?;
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
                "darken" => StackBlendMode::Darken,
                "lighten" => StackBlendMode::Lighten,
                other => bail!("unsupported material blend mode '{other}'"),
            };
        }
        stack.push_layer(layer);
    }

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

fn finish_defaults(finish: Option<&str>, primary: LinearRgb) -> Result<(LinearRgb, f32, f32)> {
    Ok(match finish {
        None => (primary, 0.5, 0.0),
        Some("dried_blood") => (hex_to_linear_rgb("#4a1410")?, 0.42, 0.0),
        Some("dirt") => (hex_to_linear_rgb("#2a221c")?, 0.88, 0.0),
        Some("bone") => (hex_to_linear_rgb("#cfc6b4")?, 0.42, 0.02),
        Some("flesh") => (primary, 0.58, 0.0),
        Some("wet") => (primary, 0.22, 0.0),
        Some("rust") => (hex_to_linear_rgb("#6b3819")?, 0.78, 0.18),
        Some(other) => bail!("unsupported material finish '{other}'"),
    })
}

fn lower_layer_mask(children: &[Item]) -> Result<SmartMask> {
    for child in children {
        if let Item::Clause { clause, .. } = child {
            bail!("unexpected material layer clause '{clause}'");
        }
    }

    let kind = prop_str(children, "mask").unwrap_or("full");
    let mut mask = lower_mask_kind(kind, children)?;
    let combine = prop_str(children, "combine").unwrap_or("multiply");
    if let Some(with) = prop_str(children, "with") {
        let other = lower_mask_kind(with, children)?;
        mask = combine_masks(mask, other, combine)?;
    }
    if let Some(also) = prop_str(children, "also") {
        let other = lower_mask_kind(also, children)?;
        mask = combine_masks(mask, other, combine)?;
    }
    Ok(apply_mask_adjustments(mask, children))
}

fn apply_mask_adjustments(mut mask: SmartMask, items: &[Item]) -> SmartMask {
    if let (Some(low), Some(high)) = (
        prop_f32(items, "levels_low"),
        prop_f32(items, "levels_high"),
    ) {
        mask = mask.levels(low, high, prop_f32(items, "gamma").unwrap_or(1.0));
    } else if let Some(gamma) = prop_f32(items, "gamma") {
        mask = mask.levels(0.0, 1.0, gamma);
    }
    if let Some(amount) = prop_f32(items, "breakup") {
        let scale = prop_f32(items, "scale").unwrap_or(8.0);
        let seed = prop_u32(items, "seed").unwrap_or(42);
        mask = mask.breakup(scale, amount, seed);
    }
    if prop_bool(items, "invert").unwrap_or(false) {
        mask = mask.inverted();
    }
    mask
}

fn combine_masks(a: SmartMask, b: SmartMask, combine: &str) -> Result<SmartMask> {
    Ok(match combine {
        "multiply" => a.multiply(b),
        "add" => a.plus(b),
        "subtract" => a.subtract(b),
        "min" => a.min(b),
        "max" => a.max(b),
        other => bail!("unsupported mask combine '{other}'"),
    })
}

fn lower_mask_kind(kind: &str, items: &[Item]) -> Result<SmartMask> {
    let threshold = prop_f32(items, "threshold").unwrap_or(0.58);
    let sharpness = prop_f32(items, "sharpness").unwrap_or(8.0);
    let scale = prop_f32(items, "scale").unwrap_or(6.0);
    let contrast = prop_f32(items, "contrast").unwrap_or(0.5);
    let seed = prop_u32(items, "seed").unwrap_or(42);
    Ok(match kind {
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
        "triplanar_noise" | "noise" => SmartMask::TriplanarNoise {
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
            min_y: prop_f32(items, "min_y").unwrap_or(-0.5),
            max_y: prop_f32(items, "max_y").unwrap_or(threshold),
            softness: contrast,
        },
        "decal" => SmartMask::Decal {
            center: [0.5, 0.5],
            size: [0.35, 0.35],
            rotation_rad: 0.0,
            edge_hardness: contrast,
        },
        "cavity" => SmartMask::Cavity {
            ao_weight: 0.7,
            curvature_weight: 0.6,
            contrast: contrast.max(0.1),
        },
        "convex" => SmartMask::Convexity {
            threshold,
            sharpness,
        },
        "concave" => SmartMask::Concavity {
            threshold: prop_f32(items, "threshold").unwrap_or(0.45),
            sharpness,
        },
        "occlusion" => SmartMask::Occlusion {
            contrast: contrast.max(0.1),
        },
        "height" => SmartMask::HeightGradient {
            from_y: prop_f32(items, "from_y").unwrap_or(1.0),
            to_y: prop_f32(items, "to_y").unwrap_or(0.0),
        },
        "voronoi" => SmartMask::Voronoi {
            scale,
            jitter: contrast.clamp(0.0, 1.0),
            edges: false,
            seed,
        },
        "streaks" => SmartMask::Streaks {
            scale,
            stretch: prop_f32(items, "stretch").unwrap_or(4.0),
            seed,
        },
        other => bail!("unsupported smart mask '{other}'"),
    })
}
