use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_motion::glam::{Quat, Vec3};
use rndr_pipeline::{
    AnatomyAttachment, AnatomyKind, AssetPipeline, AssetRecipe, BakeStageSpec, CompiledAsset,
    FullPipelineExecutor, GeometrySource, LodStageSpec, MaterialStack, MaterialStageSpec,
    PbrSurfaceHints, PipelineCache, ProxyBuildConfig, RetopoStageSpec, RigStageSpec, SdfBoolOp,
    SdfField, SdfNode, SdfPrimitive, SkeletonTemplate, StreamingAssetBundle,
};
use serde::Serialize;

use crate::helpers::{call_f32s, prop_bool, prop_f32, prop_str, prop_u32, slot_str};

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

/// A compiled 7-stage `rndr_pipeline::AssetRecipe` with attachments, rig, cloth,
/// and optional link to a declared `material` stack.
#[derive(Debug, Clone)]
pub struct AssetBundle {
    pub name: String,
    pub recipe: AssetRecipe,
    pub material_ref: Option<String>,
    pub rig_kind: String,
    pub attachments: Vec<AnatomyAttachment>,
    pub cloths: Vec<ClothAttachmentSpec>,
    pub streaming_bundle: bool,
    pub collision_proxy: String,
}

impl AssetBundle {
    /// Execute all 7 Merkle-cached stages of `rndr_pipeline::AssetPipeline`,
    /// optionally injecting a linked `MaterialStack` from the DSL bundle.
    pub fn compile(
        &self,
        material_override: Option<&MaterialStack>,
        cache: &mut PipelineCache,
    ) -> Result<CompiledAsset> {
        let mut executor = FullPipelineExecutor::new();
        if let Some(stack) = material_override {
            executor = executor.with_material_stack(stack.clone());
        }
        if let Some(skel) = skeleton_for_kind(&self.rig_kind) {
            executor = executor.with_skeleton(skel);
        }
        for att in &self.attachments {
            executor = executor.with_attachment(att.clone());
        }
        AssetPipeline::compile(&self.recipe, cache, &executor)
            .map_err(|e| anyhow::anyhow!("asset '{}' pipeline failed: {e}", self.name))
    }

    /// Compile and package a multi-LOD [`StreamingAssetBundle`] with Forsyth
    /// vertex-cache optimization, collision proxy, and PBR surface hints.
    pub fn compile_streaming_bundle(
        &self,
        material_override: Option<&MaterialStack>,
        pbr_hints: PbrSurfaceHints,
        cache: &mut PipelineCache,
    ) -> Result<StreamingAssetBundle> {
        let compiled = self.compile(material_override, cache)?;
        Ok(compiled.to_streaming_bundle(&ProxyBuildConfig::default(), pbr_hints))
    }
}

fn skeleton_for_kind(kind: &str) -> Option<SkeletonTemplate> {
    match kind {
        "quadruped" => Some(SkeletonTemplate::quadruped(1.0)),
        "winged_dragon" => Some(SkeletonTemplate::winged_dragon(1.0)),
        "serpentine" => Some(SkeletonTemplate::serpentine(10, 2.0)),
        "asymmetric_mech" => Some(SkeletonTemplate::asymmetric_mech(1.0)),
        _ => None,
    }
}

pub fn lower_asset(ext: &MirExtension) -> Result<AssetBundle> {
    let voxel_size = prop_f32(&ext.items, "voxel_size").unwrap_or(0.12);
    let smooth_iterations = prop_u32(&ext.items, "smooth_iterations").unwrap_or(2);
    let retopo_triangles = prop_u32(&ext.items, "retopo_triangles").unwrap_or(600) as usize;
    let uv_atlas = prop_u32(&ext.items, "uv_atlas").unwrap_or(256);
    let bake_size = prop_u32(&ext.items, "bake_size").unwrap_or(64);
    let ao_samples = prop_u32(&ext.items, "ao_samples").unwrap_or(8);
    let material_ref = prop_str(&ext.items, "material").map(str::to_string);
    let rig_kind = prop_str(&ext.items, "rig").unwrap_or("none").to_string();

    let mut lod_ratios = vec![1.0, 0.5];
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
                let op_str = slot_str(item, "op")?;
                let shape_str = slot_str(item, "shape")?;
                let blend = prop_f32(children, "blend").unwrap_or(0.15);
                let op = match op_str {
                    "union" => SdfBoolOp::Union,
                    "smooth_union" => SdfBoolOp::SmoothUnion { blend },
                    "subtract" => SdfBoolOp::Subtract,
                    "smooth_subtract" => SdfBoolOp::SmoothSubtract { blend },
                    other => bail!("unsupported sdf op '{other}'"),
                };
                let cx = prop_f32(children, "x").unwrap_or(0.0);
                let cy = prop_f32(children, "y").unwrap_or(0.0);
                let cz = prop_f32(children, "z").unwrap_or(0.0);
                let center = Vec3::new(cx, cy, cz);
                let primitive = match shape_str {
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
                        end: Vec3::new(
                            prop_f32(children, "ex").unwrap_or(cx),
                            prop_f32(children, "ey").unwrap_or(cy + 0.8),
                            prop_f32(children, "ez").unwrap_or(cz),
                        ),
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
                        end: Vec3::new(
                            prop_f32(children, "ex").unwrap_or(cx),
                            prop_f32(children, "ey").unwrap_or(cy + 0.7),
                            prop_f32(children, "ez").unwrap_or(cz),
                        ),
                        start_thickness: prop_f32(children, "thickness").unwrap_or(0.18),
                        end_thickness: prop_f32(children, "tip_thickness").unwrap_or(0.08),
                    },
                    "curved_horn" => {
                        let end = Vec3::new(
                            prop_f32(children, "ex").unwrap_or(cx + 0.3),
                            prop_f32(children, "ey").unwrap_or(cy + 0.6),
                            prop_f32(children, "ez").unwrap_or(cz - 0.2),
                        );
                        SdfPrimitive::CurvedHorn {
                            base: center,
                            mid: (center + end) * 0.5 + Vec3::new(0.0, 0.15, 0.0),
                            tip: end,
                            base_thickness: prop_f32(children, "thickness").unwrap_or(0.1),
                            tip_thickness: prop_f32(children, "tip_thickness").unwrap_or(0.02),
                        }
                    }
                    "torus" => SdfPrimitive::Torus {
                        center,
                        axis: Vec3::Y,
                        major_extent: prop_f32(children, "radius").unwrap_or(0.45),
                        minor_thickness: prop_f32(children, "thickness").unwrap_or(0.12),
                    },
                    other => bail!("unsupported sdf shape '{other}'"),
                };
                field.nodes.push(SdfNode {
                    op,
                    primitive,
                    material_id: 0,
                });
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
                let len = prop_f32(children, "length").unwrap_or(0.35);
                let sc = prop_f32(children, "scale").unwrap_or(1.0);
                let kind = match kind_str {
                    "curved_horn" => AnatomyKind::CurvedHorn {
                        length: len,
                        base_thickness: 0.06 * sc,
                        tip_thickness: 0.01 * sc,
                        curl_angle_rad: 1.1,
                        segments: 8,
                        sides: 8,
                    },
                    "fang_tooth" => AnatomyKind::FangTooth {
                        length: len * 0.4,
                        base_width: 0.04 * sc,
                        curve: 0.25,
                        sides: 6,
                    },
                    "claw" => AnatomyKind::Claw {
                        length: len * 0.5,
                        base_thickness: 0.03 * sc,
                        hook_angle_rad: 1.0,
                        segments: 6,
                        sides: 6,
                    },
                    "tail_spike" => AnatomyKind::TailSpike {
                        length: len,
                        base_width: 0.08 * sc,
                        sides: 6,
                    },
                    "armor_plate" => AnatomyKind::ArmorPlate {
                        size: Vec3::splat(0.3 * sc),
                        bevel: 0.03 * sc,
                    },
                    "wing_membrane" => AnatomyKind::WingMembrane {
                        span: len * 2.5,
                        chord: len,
                        subdivisions: 6,
                    },
                    other => bail!("unsupported attachment kind '{other}'"),
                };
                attachments.push(AnatomyAttachment {
                    name: att_name,
                    attach_bone: bone,
                    local_offset: offset,
                    local_rotation: Quat::IDENTITY,
                    material_slot: 0,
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

    let source = GeometrySource::Sdf {
        field,
        voxel_size,
        narrow_band_voxels: 2.5,
        smooth_iterations,
    };

    let mut recipe = AssetRecipe::new(&ext.name, source);
    recipe.retopo = RetopoStageSpec {
        enabled: retopo_triangles > 0,
        target_triangles: retopo_triangles,
        uv_atlas_size: uv_atlas,
        ..RetopoStageSpec::default()
    };
    recipe.bake = BakeStageSpec {
        enabled: true,
        texture_width: bake_size,
        texture_height: bake_size,
        ao_samples,
        thickness_samples: (ao_samples / 2).max(2),
        ..BakeStageSpec::default()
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
        rig_kind,
        attachments,
        cloths,
        streaming_bundle,
        collision_proxy,
    })
}
