use std::collections::HashMap;

use anyhow::{Result, bail, ensure};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_character::PbrExtensions;
use rndr_core::Color;
use rndr_motion::glam::{EulerRot, Quat, Vec3};
use rndr_motion::{Corner as FormCorner, Form, Make as FormMake, Sketch};
use rndr_pipeline::{
    AnatomyAttachment, AnatomyKind, AssemblyNode, AssetPipeline, AssetRecipe, BakeStageSpec,
    BoneSpec, CompiledAsset, CreatureMaterialSpec, FullPipelineExecutor, GeometrySource,
    HalfEdgeMesh, KitbashAssembly, KitbashPart, LodStageSpec, MaterialStack, MaterialStageSpec,
    Modifier, ModifierStack, MultiresAlphaKind, MultiresStampSpec, MultiresStrokeSpec,
    PbrSurfaceHints, PipelineCache, ProxyBuildConfig, RetopoStageSpec, RigStageSpec,
    SculptBrushKind, SdfBoolOp, SdfDisplacement, SdfField, SdfMirror, SdfNode, SdfNoiseKind,
    SdfPrimitive, SdfTransform, SkeletonTemplate, StreamingAssetBundle, StrokeAlpha,
    StrokeCurveKind, StrokePoint, SymmetryAxis,
};
use serde::Serialize;

use crate::helpers::{
    call_f32s, prop_bool, prop_f32, prop_i64, prop_str, prop_u32, slot_f32, slot_str,
};

/// Optional PBD cloth simulation attachment spec for a rigged asset.
#[derive(Debug, Clone, Serialize)]
pub struct ClothAttachmentSpec {
    pub name: String,
    pub bone: String,
    pub cols: u32,
    pub rows: u32,
    pub width: f32,
    pub height: f32,
    pub steps: u32,
}

/// A compiled 7-stage `rndr_pipeline::AssetRecipe` supporting all 4 modeling lanes
/// (`Sdf`, `PolyStack` + `Form` lathe/extrude, `Kitbash`, `Multires`), attachments, rig,
/// cloth, and optional link to a declared `material` stack with PBR extensions.
#[derive(Debug, Clone)]
pub struct AssetBundle {
    pub name: String,
    pub recipe: AssetRecipe,
    pub material_ref: Option<String>,
    /// How strongly it shines with its own colours.
    pub glow: f32,
    pub rig_kind: String,
    pub attachments: Vec<AnatomyAttachment>,
    pub cloths: Vec<ClothAttachmentSpec>,
    pub streaming_bundle: bool,
    pub collision_proxy: String,
    /// When true, `build` writes named bake-map PNG sidecars next to the GLB.
    pub export_maps: bool,
    /// What an author should know about it. See [`crate::lint`].
    pub notes: Vec<String>,
}

fn pbr_hints_to_extensions(h: PbrSurfaceHints) -> PbrExtensions {
    PbrExtensions {
        clearcoat_factor: h.clearcoat_factor,
        clearcoat_roughness: h.clearcoat_roughness,
        sheen_color: h.sheen_color,
        sheen_roughness: h.sheen_roughness,
        anisotropy_strength: h.anisotropy_strength,
        anisotropy_rotation: h.anisotropy_rotation,
        subsurface_strength: h.subsurface_strength,
        subsurface_color: h.subsurface_color,
        subsurface_extent: h.subsurface_extent,
    }
}

impl AssetBundle {
    /// Execute all 7 Merkle-cached stages of `rndr_pipeline::AssetPipeline`,
    /// optionally injecting a linked `MaterialStack` from the DSL bundle.
    pub fn compile(
        &self,
        material_override: Option<&MaterialStack>,
        cache: &mut PipelineCache,
    ) -> Result<CompiledAsset> {
        self.compile_with_pbr(material_override, PbrSurfaceHints::default(), cache)
    }

    /// Execute all 7 Merkle-cached stages with both a linked `MaterialStack` and
    /// advanced glTF PBR surface extensions (clearcoat, sheen, anisotropy, subsurface).
    pub fn compile_with_pbr(
        &self,
        material_override: Option<&MaterialStack>,
        pbr_hints: PbrSurfaceHints,
        cache: &mut PipelineCache,
    ) -> Result<CompiledAsset> {
        let mut executor = FullPipelineExecutor::new();
        if let Some(stack) = material_override {
            executor = executor.with_material_stack(stack.clone());
        }
        let extensions = pbr_hints_to_extensions(pbr_hints);
        if !extensions.is_default() {
            executor = executor.with_material(
                CreatureMaterialSpec::new(&self.name, Color::WHITE, 0.5, 0.0)
                    .with_extensions(extensions),
            );
        }
        if let Some(skel) = skeleton_for_kind(&self.rig_kind) {
            executor = executor.with_skeleton(skel);
        }
        for att in &self.attachments {
            executor = executor.with_attachment(att.clone());
        }
        let mut compiled = AssetPipeline::compile(&self.recipe, cache, &executor)
            .map_err(|e| anyhow::anyhow!("asset '{}' pipeline failed: {e}", self.name))?;
        if self.glow > 0.0
            && let Some(glb) = compiled.glb_bytes.as_mut()
        {
            *glb = crate::glb_export::with_emission(glb, self.glow)
                .map_err(|e| anyhow::anyhow!("asset '{}' can't glow: {e}", self.name))?;
        }
        Ok(compiled)
    }

    /// Compile and package a multi-LOD [`StreamingAssetBundle`] with Forsyth
    /// vertex-cache optimization, collision proxy, and PBR surface hints.
    pub fn compile_streaming_bundle(
        &self,
        material_override: Option<&MaterialStack>,
        pbr_hints: PbrSurfaceHints,
        cache: &mut PipelineCache,
    ) -> Result<StreamingAssetBundle> {
        let compiled = self.compile_with_pbr(material_override, pbr_hints, cache)?;
        Ok(compiled.to_streaming_bundle(&ProxyBuildConfig::default(), pbr_hints))
    }
}

fn biped_skeleton(scale: f32) -> SkeletonTemplate {
    let s = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let p = |x: f32, y: f32, z: f32| Vec3::new(x * s, y * s, z * s);
    SkeletonTemplate {
        name: "biped".to_string(),
        bones: vec![
            BoneSpec::new("Root", Option::<&str>::None, p(0.0, 0.0, 0.0)),
            BoneSpec::new("Pelvis", Some("Root"), p(0.0, 0.94, 0.0)),
            BoneSpec::new("Spine0", Some("Pelvis"), p(0.0, 1.08, 0.0)),
            BoneSpec::new("Spine1", Some("Spine0"), p(0.0, 1.24, 0.0)),
            BoneSpec::new("Chest", Some("Spine1"), p(0.0, 1.40, 0.0)),
            BoneSpec::new("Neck", Some("Chest"), p(0.0, 1.50, 0.0)),
            BoneSpec::new("Head", Some("Neck"), p(0.0, 1.64, 0.02)),
            BoneSpec::new("ShoulderL", Some("Chest"), p(0.14, 1.43, 0.0)),
            BoneSpec::new("UpperArmL", Some("ShoulderL"), p(0.22, 1.40, 0.0)),
            BoneSpec::new("ForearmL", Some("UpperArmL"), p(0.46, 1.20, 0.0)),
            BoneSpec::new("HandL", Some("ForearmL"), p(0.68, 1.02, 0.0)),
            BoneSpec::new("ShoulderR", Some("Chest"), p(-0.14, 1.43, 0.0)),
            BoneSpec::new("UpperArmR", Some("ShoulderR"), p(-0.22, 1.40, 0.0)),
            BoneSpec::new("ForearmR", Some("UpperArmR"), p(-0.46, 1.20, 0.0)),
            BoneSpec::new("HandR", Some("ForearmR"), p(-0.68, 1.02, 0.0)),
            BoneSpec::new("ThighL", Some("Pelvis"), p(0.11, 0.90, 0.0)),
            BoneSpec::new("ShinL", Some("ThighL"), p(0.11, 0.48, 0.0)),
            BoneSpec::new("FootL", Some("ShinL"), p(0.11, 0.06, 0.04)),
            BoneSpec::new("ThighR", Some("Pelvis"), p(-0.11, 0.90, 0.0)),
            BoneSpec::new("ShinR", Some("ThighR"), p(-0.11, 0.48, 0.0)),
            BoneSpec::new("FootR", Some("ShinR"), p(-0.11, 0.06, 0.04)),
        ],
    }
}

fn skeleton_for_kind(kind: &str) -> Option<SkeletonTemplate> {
    match kind {
        "biped" => Some(biped_skeleton(1.0)),
        "quadruped" => Some(SkeletonTemplate::quadruped(1.0)),
        "winged_dragon" => Some(SkeletonTemplate::winged_dragon(1.0)),
        "serpentine" => Some(SkeletonTemplate::serpentine(10, 2.0)),
        "asymmetric_mech" => Some(SkeletonTemplate::asymmetric_mech(1.0)),
        _ => None,
    }
}

struct QualityDefaults {
    voxel_size: f32,
    retopo_triangles: u32,
    uv_atlas: u32,
    bake_size: u32,
    ao_samples: u32,
    supersample: u32,
    export_maps: bool,
    subdivision_levels: u32,
    lod_ratios: Vec<f32>,
}

fn quality_defaults(tier: Option<&str>) -> Result<QualityDefaults> {
    match tier.unwrap_or("standard") {
        "draft" => Ok(QualityDefaults {
            voxel_size: 0.12,
            retopo_triangles: 600,
            uv_atlas: 256,
            bake_size: 64,
            ao_samples: 8,
            supersample: 1,
            export_maps: false,
            subdivision_levels: 2,
            lod_ratios: vec![1.0, 0.5],
        }),
        "standard" => Ok(QualityDefaults {
            voxel_size: 0.07,
            retopo_triangles: 1800,
            uv_atlas: 512,
            bake_size: 256,
            ao_samples: 12,
            supersample: 1,
            export_maps: false,
            subdivision_levels: 2,
            lod_ratios: vec![1.0, 0.5],
        }),
        "hero" => Ok(QualityDefaults {
            voxel_size: 0.04,
            retopo_triangles: 5000,
            uv_atlas: 1024,
            bake_size: 512,
            ao_samples: 24,
            supersample: 2,
            export_maps: false,
            subdivision_levels: 2,
            lod_ratios: vec![1.0, 0.5],
        }),
        "ultra" => Ok(QualityDefaults {
            voxel_size: 0.025,
            retopo_triangles: 10000,
            uv_atlas: 2048,
            bake_size: 1024,
            ao_samples: 32,
            supersample: 2,
            export_maps: false,
            subdivision_levels: 2,
            lod_ratios: vec![1.0, 0.5],
        }),
        "cinematic" => Ok(QualityDefaults {
            voxel_size: 0.008,
            retopo_triangles: 60000,
            uv_atlas: 4096,
            bake_size: 4096,
            ao_samples: 32,
            supersample: 1,
            export_maps: true,
            subdivision_levels: 4,
            lod_ratios: vec![1.0, 0.5, 0.25],
        }),
        other => bail!("unsupported asset quality tier '{other}'"),
    }
}

fn build_poly_mesh(shape: &str, children: &[Item]) -> Result<HalfEdgeMesh> {
    match shape {
        "box" => {
            // `sx`, `sy` and `sz` are half as long as the box is. The other three are how
            // long it really is, as they are for an `object`.
            let half = |half: &str, whole: &str| {
                prop_f32(children, whole)
                    .map(|whole| whole * 0.5)
                    .or_else(|| prop_f32(children, half))
                    .unwrap_or(0.5)
            };
            Ok(HalfEdgeMesh::box_mesh(Vec3::new(
                half("sx", "width"),
                half("sy", "height"),
                half("sz", "depth"),
            )))
        }
        "cylinder" => {
            let radius = prop_f32(children, "radius").unwrap_or(0.35);
            let height = prop_f32(children, "height").unwrap_or(1.0);
            let segments = prop_u32(children, "segments").unwrap_or(24);
            let rings = prop_u32(children, "rings").unwrap_or(1);
            Ok(HalfEdgeMesh::cylinder_with_rings(
                radius, height, segments, rings,
            ))
        }
        "grid" => {
            let cols = prop_u32(children, "cols").unwrap_or(4);
            let rows = prop_u32(children, "rows").unwrap_or(4);
            let width = prop_f32(children, "sx").unwrap_or(1.0);
            let depth = prop_f32(children, "sz").unwrap_or(1.0);
            Ok(HalfEdgeMesh::grid_mesh(cols, rows, [width, depth]))
        }
        "lathe" | "extrude" => {
            let mut outline = Vec::new();
            for child in children {
                if let Item::Clause {
                    clause,
                    children: pt_props,
                    ..
                } = child
                    && clause == "pt"
                {
                    let x = slot_f32(child, "x")?;
                    let y = slot_f32(child, "y")?;
                    let round = prop_f32(pt_props, "round").unwrap_or(0.0).clamp(0.0, 1.0);
                    outline.push(FormCorner { at: [x, y], round });
                }
            }
            ensure!(
                outline.len() >= 3,
                "poly '{shape}' requires at least 3 `pt <x> <y>` profile points"
            );
            let make = if shape == "lathe" {
                FormMake::Spun
            } else if prop_bool(children, "lying").unwrap_or(false) {
                FormMake::Lying
            } else {
                FormMake::Standing
            };
            let sketch = Sketch {
                outline,
                holes: Vec::new(),
                make,
                thick: prop_f32(children, "thick").unwrap_or(0.18).max(0.01),
                soft: prop_f32(children, "soft").unwrap_or(0.25).clamp(0.0, 1.0),
            };
            let form = Form::new(sketch)
                .map_err(|e| anyhow::anyhow!("invalid poly '{shape}' profile sketch: {e}"))?;
            HalfEdgeMesh::from_form(&form)
                .map_err(|e| anyhow::anyhow!("failed to convert '{shape}' form to mesh: {e}"))
        }
        other => bail!("unsupported poly shape '{other}'"),
    }
}

fn parse_symmetry_axis(s: Option<&str>) -> Result<SymmetryAxis> {
    match s.unwrap_or("x") {
        "x" => Ok(SymmetryAxis::X),
        "y" => Ok(SymmetryAxis::Y),
        "z" => Ok(SymmetryAxis::Z),
        other => bail!("unsupported symmetry axis '{other}'"),
    }
}

fn sdf_center(children: &[Item]) -> Vec3 {
    Vec3::new(
        prop_f32(children, "x").unwrap_or(0.0),
        prop_f32(children, "y").unwrap_or(0.0),
        prop_f32(children, "z").unwrap_or(0.0),
    )
}

fn sdf_end(children: &[Item], center: Vec3, default_dy: f32) -> Vec3 {
    Vec3::new(
        prop_f32(children, "ex").unwrap_or(center.x),
        prop_f32(children, "ey").unwrap_or(center.y + default_dy),
        prop_f32(children, "ez").unwrap_or(center.z),
    )
}

fn lower_sdf_points(children: &[Item], default_radius: f32) -> Result<(Vec<Vec3>, Vec<f32>)> {
    let mut points = Vec::new();
    let mut radii = Vec::new();
    for child in children {
        if let Item::Clause {
            clause,
            children: pt_props,
            ..
        } = child
            && clause == "pt"
        {
            points.push(Vec3::new(
                slot_f32(child, "x")?,
                slot_f32(child, "y")?,
                slot_f32(child, "z")?,
            ));
            radii.push(prop_f32(pt_props, "radius").unwrap_or(default_radius));
        }
    }
    Ok((points, radii))
}

fn lower_sdf_primitive(shape: &str, children: &[Item]) -> Result<SdfPrimitive> {
    let center = sdf_center(children);
    Ok(match shape {
        "sphere" => SdfPrimitive::Sphere {
            center,
            extent: prop_f32(children, "radius").unwrap_or(0.5),
        },
        "ellipsoid" => SdfPrimitive::Ellipsoid {
            center,
            half_axes: Vec3::new(
                prop_f32(children, "sx").unwrap_or(0.5),
                prop_f32(children, "sy").unwrap_or(0.6),
                prop_f32(children, "sz").unwrap_or(0.4),
            ),
        },
        "capsule" => SdfPrimitive::Capsule {
            start: center,
            end: sdf_end(children, center, 0.8),
            thickness: prop_f32(children, "thickness").unwrap_or(0.2),
        },
        "rounded_box" => SdfPrimitive::RoundedBox {
            center,
            half_extents: Vec3::new(
                prop_f32(children, "sx").unwrap_or(0.4),
                prop_f32(children, "sy").unwrap_or(0.4),
                prop_f32(children, "sz").unwrap_or(0.4),
            ),
            rounding: prop_f32(children, "rounding").unwrap_or(0.05),
        },
        "tapered_limb" => SdfPrimitive::TaperedLimb {
            start: center,
            end: sdf_end(children, center, 0.7),
            start_thickness: prop_f32(children, "thickness").unwrap_or(0.18),
            end_thickness: prop_f32(children, "tip_thickness").unwrap_or(0.08),
        },
        "curved_horn" => {
            let end = Vec3::new(
                prop_f32(children, "ex").unwrap_or(center.x + 0.3),
                prop_f32(children, "ey").unwrap_or(center.y + 0.6),
                prop_f32(children, "ez").unwrap_or(center.z - 0.2),
            );
            let default_mid = (center + end) * 0.5 + Vec3::new(0.0, 0.15, 0.0);
            SdfPrimitive::CurvedHorn {
                base: center,
                mid: Vec3::new(
                    prop_f32(children, "mx").unwrap_or(default_mid.x),
                    prop_f32(children, "my").unwrap_or(default_mid.y),
                    prop_f32(children, "mz").unwrap_or(default_mid.z),
                ),
                tip: end,
                base_thickness: prop_f32(children, "thickness").unwrap_or(0.1),
                tip_thickness: prop_f32(children, "tip_thickness").unwrap_or(0.02),
            }
        }
        "torus" => SdfPrimitive::Torus {
            center,
            axis: Vec3::new(
                prop_f32(children, "ax").unwrap_or(0.0),
                prop_f32(children, "ay").unwrap_or(1.0),
                prop_f32(children, "az").unwrap_or(0.0),
            )
            .normalize_or(Vec3::Y),
            major_extent: prop_f32(children, "radius").unwrap_or(0.45),
            minor_thickness: prop_f32(children, "thickness").unwrap_or(0.12),
        },
        "spline_tube" => {
            let default_radius = prop_f32(children, "thickness")
                .or_else(|| prop_f32(children, "radius"))
                .unwrap_or(0.08);
            let (points, radii) = lower_sdf_points(children, default_radius)?;
            ensure!(
                points.len() >= 2,
                "sdf spline_tube requires at least 2 `pt <x> <y> <z>` points"
            );
            SdfPrimitive::SplineTube { points, radii }
        }
        "muscle" => SdfPrimitive::Muscle {
            origin: center,
            insertion: sdf_end(children, center, 0.45),
            origin_radius: prop_f32(children, "thickness").unwrap_or(0.07),
            insertion_radius: prop_f32(children, "tip_thickness").unwrap_or(0.045),
            belly_radius: prop_f32(children, "belly")
                .or_else(|| prop_f32(children, "radius"))
                .unwrap_or(0.13),
        },
        "long_bone" => SdfPrimitive::LongBone {
            start: center,
            end: sdf_end(children, center, 0.45),
            shaft_radius: prop_f32(children, "thickness").unwrap_or(0.035),
            condyle_radius: prop_f32(children, "radius").unwrap_or(0.055),
        },
        "rib" => SdfPrimitive::Rib {
            center,
            axis: Vec3::new(
                prop_f32(children, "ax").unwrap_or(0.0),
                prop_f32(children, "ay").unwrap_or(1.0),
                prop_f32(children, "az").unwrap_or(0.0),
            )
            .normalize_or(Vec3::Y),
            radius: prop_f32(children, "radius").unwrap_or(0.22),
            thickness: prop_f32(children, "thickness").unwrap_or(0.025),
            arc_radians: prop_f32(children, "arc").unwrap_or(160.0).to_radians(),
            start_radians: prop_f32(children, "ry").unwrap_or(0.0).to_radians(),
        },
        "skull" => SdfPrimitive::Skull {
            center,
            half_extents: Vec3::new(
                prop_f32(children, "sx").unwrap_or(0.13),
                prop_f32(children, "sy").unwrap_or(0.15),
                prop_f32(children, "sz").unwrap_or(0.14),
            ),
        },
        "spiral_horn" => SdfPrimitive::SpiralHorn {
            base: center,
            tip: Vec3::new(
                prop_f32(children, "ex").unwrap_or(center.x + 0.12),
                prop_f32(children, "ey").unwrap_or(center.y + 0.45),
                prop_f32(children, "ez").unwrap_or(center.z - 0.08),
            ),
            helix_radius: prop_f32(children, "radius").unwrap_or(0.05),
            turns: prop_f32(children, "turns").unwrap_or(1.25),
            base_thickness: prop_f32(children, "thickness").unwrap_or(0.07),
            tip_thickness: prop_f32(children, "tip_thickness").unwrap_or(0.015),
        },
        other => bail!("unsupported sdf shape '{other}'"),
    })
}

fn lower_sdf_transform(primitive: &SdfPrimitive, children: &[Item]) -> SdfTransform {
    let rx = prop_f32(children, "rx").unwrap_or(0.0);
    let ry = prop_f32(children, "ry").unwrap_or(0.0);
    let rz = prop_f32(children, "rz").unwrap_or(0.0);
    let scale = prop_f32(children, "scale").unwrap_or(1.0);
    if rx == 0.0 && ry == 0.0 && rz == 0.0 && (scale - 1.0).abs() <= f32::EPSILON {
        return SdfTransform::identity();
    }
    let [min_p, max_p] = primitive.bounding_box();
    SdfTransform {
        pivot: (min_p + max_p) * 0.5,
        rotation: Quat::from_euler(
            EulerRot::YXZ,
            ry.to_radians(),
            rx.to_radians(),
            rz.to_radians(),
        ),
        scale: Vec3::splat(scale.max(1e-4)),
    }
}

fn lower_sdf_mirror(children: &[Item]) -> Result<SdfMirror> {
    match prop_str(children, "mirror").unwrap_or("none") {
        "none" => Ok(SdfMirror::None),
        "x" => Ok(SdfMirror::X),
        "y" => Ok(SdfMirror::Y),
        "z" => Ok(SdfMirror::Z),
        other => bail!("unsupported sdf mirror '{other}'"),
    }
}

fn lower_sdf_node(item: &Item, children: &[Item]) -> Result<SdfNode> {
    let op_str = slot_str(item, "op")?;
    let shape_str = slot_str(item, "shape")?;
    let blend = prop_f32(children, "blend").unwrap_or(0.15);
    let op = match op_str {
        "union" => SdfBoolOp::Union,
        "smooth_union" => SdfBoolOp::SmoothUnion { blend },
        "subtract" => SdfBoolOp::Subtract,
        "smooth_subtract" => SdfBoolOp::SmoothSubtract { blend },
        "intersect" => SdfBoolOp::Intersect,
        "smooth_intersect" => SdfBoolOp::SmoothIntersect { blend },
        other => bail!("unsupported sdf op '{other}'"),
    };
    let primitive = lower_sdf_primitive(shape_str, children)?;
    // Rib uses `ry` as the arc start angle, so skip node yaw for that shape.
    let transform = if shape_str == "rib" {
        let rx = prop_f32(children, "rx").unwrap_or(0.0);
        let rz = prop_f32(children, "rz").unwrap_or(0.0);
        let scale = prop_f32(children, "scale").unwrap_or(1.0);
        if rx == 0.0 && rz == 0.0 && (scale - 1.0).abs() <= f32::EPSILON {
            SdfTransform::identity()
        } else {
            let [min_p, max_p] = primitive.bounding_box();
            SdfTransform {
                pivot: (min_p + max_p) * 0.5,
                rotation: Quat::from_euler(EulerRot::YXZ, 0.0, rx.to_radians(), rz.to_radians()),
                scale: Vec3::splat(scale.max(1e-4)),
            }
        }
    } else {
        lower_sdf_transform(&primitive, children)
    };
    Ok(SdfNode {
        op,
        primitive,
        material_id: prop_u32(children, "material_slot").unwrap_or(0),
        transform,
        mirror: lower_sdf_mirror(children)?,
    })
}

fn lower_sdf_displacement(item: &Item, children: &[Item]) -> Result<SdfDisplacement> {
    let kind = match slot_str(item, "kind")? {
        "fbm" => SdfNoiseKind::Fbm,
        "ridged" => SdfNoiseKind::Ridged,
        "voronoi" => SdfNoiseKind::Voronoi,
        other => bail!("unsupported sdf displace kind '{other}'"),
    };
    let mask_center = if ["x", "y", "z"]
        .iter()
        .any(|name| prop_f32(children, name).is_some())
    {
        Some(sdf_center(children))
    } else {
        None
    };
    Ok(SdfDisplacement {
        kind,
        amplitude: prop_f32(children, "amplitude").unwrap_or(0.02),
        frequency: prop_f32(children, "frequency").unwrap_or(4.0),
        octaves: prop_u32(children, "octaves").unwrap_or(3),
        seed: prop_u32(children, "seed").unwrap_or(1),
        mask_center,
        mask_radius: prop_f32(children, "radius").unwrap_or(0.35),
        mask_falloff: prop_f32(children, "falloff").unwrap_or(0.15),
    })
}

pub fn lower_asset(ext: &MirExtension) -> Result<AssetBundle> {
    let q = quality_defaults(prop_str(&ext.items, "quality"))?;
    let voxel_size = prop_f32(&ext.items, "voxel_size").unwrap_or(q.voxel_size);
    let narrow_band_voxels = prop_f32(&ext.items, "narrow_band").unwrap_or(2.5).max(2.0);
    let smooth_iterations = prop_u32(&ext.items, "smooth_iterations").unwrap_or(2);
    let auto_smooth_deg = prop_f32(&ext.items, "auto_smooth").unwrap_or(42.0);
    let subdivision_levels =
        prop_u32(&ext.items, "subdivision_levels").unwrap_or(q.subdivision_levels);
    let retopo_triangles =
        prop_u32(&ext.items, "retopo_triangles").unwrap_or(q.retopo_triangles) as usize;
    let uv_atlas = prop_u32(&ext.items, "uv_atlas").unwrap_or(q.uv_atlas);
    let bake_size = prop_u32(&ext.items, "bake_size").unwrap_or(q.bake_size);
    let ao_samples = prop_u32(&ext.items, "ao_samples").unwrap_or(q.ao_samples);
    let supersample = prop_u32(&ext.items, "supersample").unwrap_or(q.supersample);
    let cage_offset = prop_f32(&ext.items, "cage_offset").unwrap_or(0.05);
    let max_ray_distance = prop_f32(&ext.items, "max_ray_distance").unwrap_or(0.25);
    let dilation_px = prop_u32(&ext.items, "dilation_px").unwrap_or(4);
    let export_maps = prop_bool(&ext.items, "export_maps").unwrap_or(q.export_maps);
    let tile_size = prop_u32(&ext.items, "tile_size").unwrap_or(0);
    let displacement_range = prop_f32(&ext.items, "displacement_range").unwrap_or(0.0);
    let parallax_scale = prop_f32(&ext.items, "parallax_scale").unwrap_or(0.0);
    let material_ref = prop_str(&ext.items, "material").map(str::to_string);
    let rig_kind = prop_str(&ext.items, "rig").unwrap_or("none").to_string();

    let mut lod_ratios = q.lod_ratios.clone();
    for item in &ext.items {
        if let Item::Prop {
            name,
            value: grapheme_artifact::MirExtensionSlotValue::Call(call),
            ..
        } = item
            && name == "lod_ratios"
        {
            lod_ratios = call_f32s(call)?;
        }
    }

    let mut field = SdfField::default();
    let mut poly_base: Option<HalfEdgeMesh> = None;
    let mut modifiers: Vec<Modifier> = Vec::new();
    let mut stamps: Vec<MultiresStampSpec> = Vec::new();
    let mut strokes: Vec<MultiresStrokeSpec> = Vec::new();
    let mut kitbash = KitbashAssembly::new();
    let mut kitbash_node_indices: HashMap<String, usize> = HashMap::new();
    let mut attachments = Vec::new();
    let mut cloths = Vec::new();

    for item in &ext.items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        match clause.as_str() {
            "sdf" => {
                field.nodes.push(lower_sdf_node(item, children)?);
            }
            "displace" => {
                field
                    .displacements
                    .push(lower_sdf_displacement(item, children)?);
            }
            "poly" => {
                let shape_str = slot_str(item, "shape")?;
                poly_base = Some(build_poly_mesh(shape_str, children)?);
            }
            "modifier" => {
                let kind_str = slot_str(item, "kind")?;
                let m = match kind_str {
                    "bevel" => Modifier::Bevel {
                        width: prop_f32(children, "width").unwrap_or(0.03),
                        only_weighted: prop_bool(children, "only_weighted").unwrap_or(false),
                    },
                    "subdivide" => Modifier::Subdivide {
                        levels: prop_u32(children, "levels").unwrap_or(1),
                    },
                    "mirror" => Modifier::Mirror {
                        axis: parse_symmetry_axis(prop_str(children, "axis"))?,
                        weld_threshold: prop_f32(children, "weld").unwrap_or(0.005),
                    },
                    "solidify" => Modifier::Solidify {
                        thickness: prop_f32(children, "thickness").unwrap_or(0.04),
                    },
                    "linear_array" => Modifier::LinearArray {
                        count: prop_u32(children, "count").unwrap_or(3),
                        offset: Vec3::new(
                            // Only a row that goes nowhere gets a way to go.
                            prop_f32(children, "dx").unwrap_or(
                                if ["dy", "dz"]
                                    .iter()
                                    .any(|at| prop_f32(children, at).is_some())
                                {
                                    0.0
                                } else {
                                    0.5
                                },
                            ),
                            prop_f32(children, "dy").unwrap_or(0.0),
                            prop_f32(children, "dz").unwrap_or(0.0),
                        ),
                    },
                    "radial_array" => Modifier::RadialArray {
                        count: prop_u32(children, "count").unwrap_or(6),
                        axis: parse_symmetry_axis(prop_str(children, "axis").or(Some("y")))?,
                    },
                    other => bail!("unsupported poly modifier '{other}'"),
                };
                modifiers.push(m);
            }
            "part" => {
                let part_name = slot_str(item, "name")?.to_string();
                let shape_str = slot_str(item, "shape")?;
                let mut mesh = build_poly_mesh(shape_str, children)?;
                if let Some(mat_slot) = prop_u32(children, "material_slot") {
                    for f in mesh.faces_mut() {
                        f.material_slot = mat_slot;
                    }
                }
                let bevel_w = prop_f32(children, "bevel").unwrap_or(0.0);
                let sub_lvl = prop_u32(children, "subdivide").unwrap_or(0);
                if bevel_w > 0.0 || sub_lvl > 0 {
                    let mut pstack = ModifierStack::new(mesh);
                    if bevel_w > 0.0 {
                        pstack.push(Modifier::Bevel {
                            width: bevel_w,
                            only_weighted: false,
                        });
                    }
                    if sub_lvl > 0 {
                        pstack.push(Modifier::Subdivide { levels: sub_lvl });
                    }
                    mesh = pstack.evaluate().map_err(|e| {
                        anyhow::anyhow!("part '{part_name}' modifier evaluation failed: {e}")
                    })?;
                }
                let pivot = Vec3::new(
                    prop_f32(children, "px").unwrap_or(0.0),
                    prop_f32(children, "py").unwrap_or(0.0),
                    prop_f32(children, "pz").unwrap_or(0.0),
                );
                let parent = match prop_str(children, "parent") {
                    Some(pname) => Some(*kitbash_node_indices.get(pname).ok_or_else(|| {
                        anyhow::anyhow!(
                            "asset '{}' part '{}' references unknown parent part '{}'",
                            ext.name,
                            part_name,
                            pname
                        )
                    })?),
                    None => None,
                };
                let translation = Vec3::new(
                    prop_f32(children, "x").unwrap_or(0.0),
                    prop_f32(children, "y").unwrap_or(0.0),
                    prop_f32(children, "z").unwrap_or(0.0),
                );
                let rotation = Quat::from_euler(
                    EulerRot::YXZ,
                    prop_f32(children, "ry").unwrap_or(0.0).to_radians(),
                    prop_f32(children, "rx").unwrap_or(0.0).to_radians(),
                    prop_f32(children, "rz").unwrap_or(0.0).to_radians(),
                );
                let uniform_scale = prop_f32(children, "scale").unwrap_or(1.0);
                let scale = Vec3::new(
                    prop_f32(children, "scale_x").unwrap_or(uniform_scale),
                    prop_f32(children, "scale_y").unwrap_or(uniform_scale),
                    prop_f32(children, "scale_z").unwrap_or(uniform_scale),
                );
                kitbash.add_part(KitbashPart {
                    name: part_name.clone(),
                    pivot,
                    mesh,
                });
                let idx = kitbash
                    .add_node(AssemblyNode {
                        name: part_name.clone(),
                        part_name: part_name.clone(),
                        parent,
                        translation,
                        rotation,
                        scale,
                    })
                    .map_err(|e| anyhow::anyhow!("asset '{}' kitbash node error: {e}", ext.name))?;
                kitbash_node_indices.insert(part_name, idx);
            }
            "stamp" => {
                let alpha = match slot_str(item, "alpha")? {
                    "soft_dome" => MultiresAlphaKind::SoftDome,
                    "scales" => MultiresAlphaKind::Scales,
                    "rivet_ring" => MultiresAlphaKind::RivetRing,
                    "crease_line" => MultiresAlphaKind::CreaseLine,
                    other => bail!("unsupported multires stamp alpha '{other}'"),
                };
                let center = Vec3::new(
                    slot_f32(item, "x")?,
                    slot_f32(item, "y")?,
                    slot_f32(item, "z")?,
                );
                stamps.push(MultiresStampSpec {
                    center,
                    extent: prop_f32(children, "extent").unwrap_or(0.25),
                    strength: prop_f32(children, "strength").unwrap_or(0.04),
                    alpha,
                    level: prop_u32(children, "level").unwrap_or(subdivision_levels) as usize,
                });
            }
            "stroke" => {
                strokes.push(parse_stroke(item, children, subdivision_levels)?);
            }
            "attach" => {
                let att_name = slot_str(item, "name")?.to_string();
                let kind_str = slot_str(item, "kind")?;
                let bone = slot_str(item, "bone")?.to_string();
                let offset = Vec3::new(
                    prop_f32(children, "x").unwrap_or(0.0),
                    prop_f32(children, "y").unwrap_or(0.0),
                    prop_f32(children, "z").unwrap_or(0.0),
                );
                let local_rotation = Quat::from_euler(
                    EulerRot::YXZ,
                    prop_f32(children, "ry").unwrap_or(0.0).to_radians(),
                    prop_f32(children, "rx").unwrap_or(0.0).to_radians(),
                    prop_f32(children, "rz").unwrap_or(0.0).to_radians(),
                );
                let len = prop_f32(children, "length").unwrap_or(0.35);
                let sc = prop_f32(children, "scale").unwrap_or(1.0);
                let curl = prop_f32(children, "curl").unwrap_or(1.1);
                let segs = prop_u32(children, "segments").unwrap_or(8);
                let sides = prop_u32(children, "sides").unwrap_or(8);
                let kind = match kind_str {
                    "curved_horn" => AnatomyKind::CurvedHorn {
                        length: len,
                        base_thickness: 0.06 * sc,
                        tip_thickness: 0.01 * sc,
                        curl_angle_rad: curl,
                        segments: segs,
                        sides,
                    },
                    "fang_tooth" => AnatomyKind::FangTooth {
                        length: len * 0.4,
                        base_width: 0.04 * sc,
                        curve: 0.25,
                        sides: sides.max(4),
                    },
                    "claw" => AnatomyKind::Claw {
                        length: len * 0.5,
                        base_thickness: 0.03 * sc,
                        hook_angle_rad: curl,
                        segments: segs.max(4),
                        sides: sides.max(4),
                    },
                    "tail_spike" => AnatomyKind::TailSpike {
                        length: len,
                        base_width: 0.08 * sc,
                        sides: sides.max(4),
                    },
                    "armor_plate" => AnatomyKind::ArmorPlate {
                        size: Vec3::splat(0.3 * sc),
                        bevel: 0.03 * sc,
                    },
                    "wing_membrane" => AnatomyKind::WingMembrane {
                        span: len * 2.5,
                        chord: len,
                        subdivisions: segs.max(4),
                    },
                    other => bail!("unsupported attachment kind '{other}'"),
                };
                attachments.push(AnatomyAttachment {
                    name: att_name,
                    attach_bone: bone,
                    local_offset: offset,
                    local_rotation,
                    material_slot: prop_u32(children, "material_slot").unwrap_or(0) as usize,
                    kind,
                });
            }
            "cloth" => {
                cloths.push(ClothAttachmentSpec {
                    name: slot_str(item, "name")?.to_string(),
                    bone: slot_str(item, "bone")?.to_string(),
                    cols: prop_u32(children, "cols").unwrap_or(8),
                    rows: prop_u32(children, "rows").unwrap_or(10),
                    width: prop_f32(children, "width").unwrap_or(0.5),
                    height: prop_f32(children, "height").unwrap_or(0.7),
                    steps: prop_u32(children, "steps").unwrap_or(20),
                });
            }
            other => bail!("unexpected asset clause '{other}'"),
        }
    }

    // Select the active `rndr_pipeline::GeometrySource` lane cleanly.
    let has_sdf = !field.nodes.is_empty();
    let has_kitbash = !kitbash.nodes.is_empty();
    let has_poly = poly_base.is_some();
    let has_stamps = !stamps.is_empty();
    let has_strokes = !strokes.is_empty();
    if has_strokes {
        ensure!(
            poly_base.is_some(),
            "asset '{}' `stroke` clauses require a `poly` base mesh",
            ext.name
        );
    }

    let source = if has_kitbash {
        ensure!(
            !has_sdf && !has_poly,
            "asset '{}' cannot mix `part` kitbash clauses with `sdf` or `poly` clauses",
            ext.name
        );
        GeometrySource::Kitbash {
            assembly: kitbash,
            auto_smooth_deg,
        }
    } else if let Some(base) = poly_base {
        ensure!(
            !has_sdf,
            "asset '{}' cannot mix `poly` clauses with `sdf` clauses",
            ext.name
        );
        if has_stamps || has_strokes {
            GeometrySource::Multires {
                base_mesh: base,
                subdivision_levels,
                stamps,
                strokes,
            }
        } else {
            let mut stack = ModifierStack::new(base);
            for m in modifiers {
                stack.push(m);
            }
            GeometrySource::PolyStack {
                stack,
                auto_smooth_deg,
            }
        }
    } else if has_sdf {
        GeometrySource::Sdf {
            field,
            voxel_size,
            narrow_band_voxels,
            smooth_iterations,
        }
    } else {
        bail!(
            "asset '{}' requires at least one geometry clause (`sdf`, `poly`, or `part`)",
            ext.name
        );
    };

    let mut recipe = AssetRecipe::new(&ext.name, source);
    // `retopo_triangles: 0` keeps the extracted density so thin horns and bones
    // survive. UV unwrap still has to run: skipping the stage leaves spherical
    // fallback UVs, and the bake then paints height bands across the creature.
    recipe.retopo = RetopoStageSpec {
        enabled: true,
        target_triangles: retopo_triangles,
        uv_atlas_size: uv_atlas,
        ..RetopoStageSpec::default()
    };
    recipe.bake = BakeStageSpec {
        enabled: true,
        texture_width: bake_size,
        texture_height: bake_size,
        cage_offset,
        max_ray_distance,
        ao_samples,
        thickness_samples: (ao_samples / 2).max(2),
        dilation_px,
        supersample,
        export_detail_maps: export_maps,
        tile_size,
        displacement_range,
        parallax_scale,
    };
    recipe.material = MaterialStageSpec {
        preset_name: material_ref
            .clone()
            .unwrap_or_else(|| "default".to_string()),
        ..MaterialStageSpec::default()
    };
    recipe.rig = RigStageSpec {
        enabled: rig_kind != "none",
        template_name: rig_kind.clone(),
        ..RigStageSpec::default()
    };
    let max_distances = lod_ratios
        .iter()
        .enumerate()
        .map(|(i, _)| 12.0 * (i as f32 + 1.0))
        .collect();
    recipe.lods = LodStageSpec {
        ratios: lod_ratios,
        distances: max_distances,
        ..LodStageSpec::default()
    };

    let streaming_bundle = prop_bool(&ext.items, "streaming_bundle").unwrap_or(false);
    let collision_proxy = prop_str(&ext.items, "collision_proxy")
        .unwrap_or("convex_hull")
        .to_string();

    Ok(AssetBundle {
        name: ext.name.clone(),
        recipe,
        material_ref,
        glow: prop_f32(&ext.items, "glow").unwrap_or(0.0).max(0.0),
        rig_kind,
        attachments,
        cloths,
        streaming_bundle,
        collision_proxy,
        export_maps,
        notes: Vec::new(),
    })
}

impl AssetBundle {
    /// Make stroke alpha image paths absolute, seen from the folder of the `.gr` file.
    pub fn resolve_paths(&mut self, base: &std::path::Path) {
        if let GeometrySource::Multires { strokes, .. } = &mut self.recipe.source {
            for stroke in strokes {
                if let StrokeAlpha::ImagePath { path } = &mut stroke.alpha {
                    let current = std::path::Path::new(path);
                    if current.is_relative() {
                        *path = base.join(current).to_string_lossy().into_owned();
                    }
                }
            }
        }
    }

    /// Grayscale alpha images referenced by sculpt strokes.
    pub fn stroke_alpha_paths(&self) -> impl Iterator<Item = &str> {
        let strokes = match &self.recipe.source {
            GeometrySource::Multires { strokes, .. } => strokes.as_slice(),
            _ => &[],
        };
        strokes.iter().filter_map(|stroke| match &stroke.alpha {
            StrokeAlpha::ImagePath { path } => Some(path.as_str()),
            _ => None,
        })
    }
}

fn parse_stroke(
    item: &Item,
    children: &[Item],
    subdivision_levels: u32,
) -> Result<MultiresStrokeSpec> {
    let brush = match slot_str(item, "brush")? {
        "clay" => SculptBrushKind::Clay,
        "inflate" => SculptBrushKind::Inflate,
        "pinch" => SculptBrushKind::Pinch,
        "crease" => SculptBrushKind::Crease,
        "smooth" => SculptBrushKind::Smooth,
        "flatten" => SculptBrushKind::Flatten,
        other => bail!("unsupported sculpt stroke brush '{other}'"),
    };
    let curve = match prop_str(children, "curve").unwrap_or("spline") {
        "polyline" => StrokeCurveKind::Polyline,
        "spline" => StrokeCurveKind::Spline,
        other => bail!("unsupported sculpt stroke curve '{other}'"),
    };
    let mirror = match prop_str(children, "mirror").unwrap_or("none") {
        "none" => None,
        "x" => Some(SymmetryAxis::X),
        "y" => Some(SymmetryAxis::Y),
        "z" => Some(SymmetryAxis::Z),
        other => bail!("unsupported sculpt stroke mirror '{other}'"),
    };
    let default_radius = prop_f32(children, "radius").unwrap_or(0.08).max(1e-4);
    let default_pressure = prop_f32(children, "pressure")
        .unwrap_or(1.0)
        .clamp(0.0, 1.0);
    let mut points = Vec::new();
    for child in children {
        if let Item::Clause {
            clause,
            children: pt_props,
            ..
        } = child
            && clause == "pt"
        {
            points.push(StrokePoint {
                position: Vec3::new(
                    slot_f32(child, "x")?,
                    slot_f32(child, "y")?,
                    slot_f32(child, "z")?,
                ),
                radius: prop_f32(pt_props, "radius")
                    .unwrap_or(default_radius)
                    .max(1e-4),
                pressure: prop_f32(pt_props, "pressure")
                    .unwrap_or(default_pressure)
                    .clamp(0.0, 1.0),
            });
        }
    }
    ensure!(
        !points.is_empty(),
        "stroke '{brush:?}' requires at least one `pt <x> <y> <z>`"
    );

    let alpha_kind = prop_str(children, "alpha").unwrap_or("soft_dome");
    let alpha = match alpha_kind {
        "soft_dome" => StrokeAlpha::SoftDome,
        "wrinkle" => StrokeAlpha::Wrinkle {
            frequency: prop_f32(children, "frequency").unwrap_or(5.0),
            angle_radians: prop_f32(children, "angle").unwrap_or(0.0),
        },
        "crack" => StrokeAlpha::Crack {
            seed: prop_i64(children, "seed").unwrap_or(1).max(0) as u32,
        },
        "pore" => StrokeAlpha::Pore {
            frequency: prop_f32(children, "frequency").unwrap_or(6.0),
        },
        "scar" => StrokeAlpha::Scar,
        "image" => {
            let Some(path) = prop_str(children, "alpha_path") else {
                bail!("stroke alpha 'image' requires `alpha_path`");
            };
            StrokeAlpha::ImagePath {
                path: path.to_string(),
            }
        }
        other => bail!("unsupported sculpt stroke alpha '{other}'"),
    };

    let default_strength = match brush {
        SculptBrushKind::Clay => 0.04,
        SculptBrushKind::Inflate => 0.03,
        SculptBrushKind::Pinch => 0.35,
        SculptBrushKind::Crease => 0.04,
        SculptBrushKind::Smooth => 0.55,
        SculptBrushKind::Flatten => 0.65,
    };

    Ok(MultiresStrokeSpec {
        brush,
        curve,
        points,
        strength: prop_f32(children, "strength").unwrap_or(default_strength),
        spacing: prop_f32(children, "spacing")
            .unwrap_or(match brush {
                SculptBrushKind::Crease | SculptBrushKind::Pinch => 0.16,
                _ => 0.28,
            })
            .clamp(0.08, 1.5),
        alpha,
        mirror,
        level: prop_u32(children, "level").unwrap_or(subdivision_levels) as usize,
    })
}
