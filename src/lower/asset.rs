use std::collections::HashMap;

use anyhow::{Result, bail, ensure};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_character::PbrExtensions;
use rndr_core::Color;
use rndr_motion::glam::{EulerRot, Mat4, Quat, Vec3};
use rndr_motion::{Corner as FormCorner, Form, Make as FormMake, Sketch};
use rndr_pipeline::{
    AnatomyAttachment, AnatomyKind, AssemblyNode, AssetPipeline, AssetRecipe, BakeStageSpec,
    BoneSpec, CarveMode, CarvePattern, CarveSpec, ChainKind, ChainSpec, ClothSimConfig,
    ClothSimulator, CompiledAsset, CreatureMaterialSpec, FullPipelineExecutor, GeometrySource,
    HalfEdgeMesh, KitbashAssembly, KitbashPart, LodStageSpec, MaterialStack, MaterialStageSpec,
    Modifier, ModifierStack, MultiresAlpha, MultiresAlphaKind, MultiresSculpt, MultiresStampSpec,
    PbrSurfaceHints, PipelineCache, ProxyBuildConfig, RetopoStageSpec, RigStageSpec, SdfBoolOp,
    SdfField, SdfMirror, SdfNode, SdfPrimitive, SdfTransform, SkeletonTemplate, SparseSdfGrid,
    StreamingAssetBundle, SymmetryAxis, apply_carve, build_chain_mesh, decode_height_png,
    extract_surface_mesh, hard_surface::mesh_bounds, tear_cloth_mesh, wrap_helix_path,
};
use serde::Serialize;

use crate::helpers::{call_f32s, prop_bool, prop_f32, prop_str, prop_u32, slot_f32, slot_str};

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
    /// Ragged-hem amount in `0.0..=1.0`. `0` leaves the existing unused cloth spec.
    pub ragged: f32,
    /// Interior hole amount in `0.0..=1.0`.
    pub holes: f32,
    /// Deterministic tear seed.
    pub seed: u32,
}

/// Height-map carve whose PNG is resolved next to the `.gr` file.
#[derive(Debug, Clone)]
pub struct PendingCarveImage {
    /// Index into the post-process carve list, or `None` when the carve already
    /// lives on a poly [`ModifierStack`].
    pub image: String,
    pub origin: Vec3,
    pub direction: Vec3,
    pub extent: f32,
    pub strength: f32,
    pub mode: CarveMode,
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
    /// What an author should know about it. See [`crate::lint`].
    pub notes: Vec<String>,
    /// Height-map carves waiting for [`Self::resolve_paths`].
    pub pending_carves: Vec<PendingCarveImage>,
    auto_smooth_deg: f32,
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
        let recipe = self.recipe_with_resolved_carves()?;
        let mut compiled = AssetPipeline::compile(&recipe, cache, &executor)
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

    /// Load carve height maps from paths relative to the `.gr` folder.
    pub fn resolve_paths(&mut self, base: &std::path::Path) {
        for pending in &mut self.pending_carves {
            let path = std::path::Path::new(&pending.image);
            if path.is_relative() {
                pending.image = base.join(path).to_string_lossy().into_owned();
            }
        }
    }

    fn recipe_with_resolved_carves(&self) -> Result<AssetRecipe> {
        if self.pending_carves.is_empty() {
            return Ok(self.recipe.clone());
        }
        let mut recipe = self.recipe.clone();
        let mut mesh = geometry_to_mesh(&recipe.source)?;
        for pending in &self.pending_carves {
            let bytes = std::fs::read(&pending.image).map_err(|e| {
                anyhow::anyhow!("asset '{}' carve image '{}': {e}", self.name, pending.image)
            })?;
            let (width, height, samples) = decode_height_png(&bytes)
                .map_err(|e| anyhow::anyhow!("asset '{}' carve image: {e}", self.name))?;
            mesh = apply_carve(
                &mesh,
                &CarveSpec {
                    pattern: CarvePattern::HeightMap,
                    mode: pending.mode,
                    origin: pending.origin,
                    direction: pending.direction,
                    extent: pending.extent,
                    strength: pending.strength,
                    height_map: samples,
                    height_width: width,
                    height_height: height,
                },
            )
            .map_err(|e| anyhow::anyhow!("asset '{}' height-map carve failed: {e}", self.name))?;
        }
        recipe.source = GeometrySource::PolyStack {
            stack: ModifierStack::new(mesh),
            auto_smooth_deg: self.auto_smooth_deg,
        };
        Ok(recipe)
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
        }),
        "standard" => Ok(QualityDefaults {
            voxel_size: 0.07,
            retopo_triangles: 1800,
            uv_atlas: 512,
            bake_size: 256,
            ao_samples: 12,
            supersample: 1,
        }),
        "hero" => Ok(QualityDefaults {
            voxel_size: 0.04,
            retopo_triangles: 5000,
            uv_atlas: 1024,
            bake_size: 512,
            ao_samples: 24,
            supersample: 2,
        }),
        "ultra" => Ok(QualityDefaults {
            voxel_size: 0.025,
            retopo_triangles: 10000,
            uv_atlas: 2048,
            bake_size: 1024,
            ao_samples: 32,
            supersample: 2,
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

pub fn lower_asset(ext: &MirExtension) -> Result<AssetBundle> {
    let q = quality_defaults(prop_str(&ext.items, "quality"))?;
    let voxel_size = prop_f32(&ext.items, "voxel_size").unwrap_or(q.voxel_size);
    let narrow_band_voxels = prop_f32(&ext.items, "narrow_band").unwrap_or(2.5).max(2.0);
    let smooth_iterations = prop_u32(&ext.items, "smooth_iterations").unwrap_or(2);
    let auto_smooth_deg = prop_f32(&ext.items, "auto_smooth").unwrap_or(42.0);
    let subdivision_levels = prop_u32(&ext.items, "subdivision_levels").unwrap_or(2);
    let retopo_triangles =
        prop_u32(&ext.items, "retopo_triangles").unwrap_or(q.retopo_triangles) as usize;
    let uv_atlas = prop_u32(&ext.items, "uv_atlas").unwrap_or(q.uv_atlas);
    let bake_size = prop_u32(&ext.items, "bake_size").unwrap_or(q.bake_size);
    let ao_samples = prop_u32(&ext.items, "ao_samples").unwrap_or(q.ao_samples);
    let supersample = prop_u32(&ext.items, "supersample").unwrap_or(q.supersample);
    let cage_offset = prop_f32(&ext.items, "cage_offset").unwrap_or(0.05);
    let max_ray_distance = prop_f32(&ext.items, "max_ray_distance").unwrap_or(0.25);
    let dilation_px = prop_u32(&ext.items, "dilation_px").unwrap_or(4);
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
    let mut poly_base: Option<HalfEdgeMesh> = None;
    let mut modifiers: Vec<Modifier> = Vec::new();
    let mut stamps: Vec<MultiresStampSpec> = Vec::new();
    let mut kitbash = KitbashAssembly::new();
    let mut kitbash_node_indices: HashMap<String, usize> = HashMap::new();
    let mut attachments = Vec::new();
    let mut cloths = Vec::new();
    let mut chains: Vec<(String, ChainBuild)> = Vec::new();
    let mut pending_carves: Vec<PendingCarveImage> = Vec::new();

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
                    "intersect" => SdfBoolOp::Intersect,
                    "smooth_intersect" => SdfBoolOp::SmoothIntersect { blend },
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
                        let default_mid = (center + end) * 0.5 + Vec3::new(0.0, 0.15, 0.0);
                        let mid = Vec3::new(
                            prop_f32(children, "mx").unwrap_or(default_mid.x),
                            prop_f32(children, "my").unwrap_or(default_mid.y),
                            prop_f32(children, "mz").unwrap_or(default_mid.z),
                        );
                        SdfPrimitive::CurvedHorn {
                            base: center,
                            mid,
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
                    other => bail!("unsupported sdf shape '{other}'"),
                };
                field.nodes.push(SdfNode {
                    op,
                    primitive,
                    material_id: prop_u32(children, "material_slot").unwrap_or(0),
                    transform: SdfTransform::default(),
                    mirror: SdfMirror::None,
                });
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
                    "weather" => Modifier::Weather {
                        chip: prop_f32(children, "chip").unwrap_or(0.35),
                        dent: prop_f32(children, "dent").unwrap_or(0.2),
                        rough: prop_f32(children, "rough").unwrap_or(0.003),
                        seed: prop_u32(children, "seed").unwrap_or(1),
                    },
                    "carve" => parse_carve_modifier(children, &mut pending_carves)?,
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
                    ragged: prop_f32(children, "ragged").unwrap_or(0.0).clamp(0.0, 1.0),
                    holes: prop_f32(children, "holes").unwrap_or(0.0).clamp(0.0, 1.0),
                    seed: prop_u32(children, "seed").unwrap_or(1),
                });
            }
            "chain" => {
                chains.push((
                    slot_str(item, "name")?.to_string(),
                    parse_chain(item, children)?,
                ));
            }
            other => bail!("unexpected asset clause '{other}'"),
        }
    }

    // Select the active `rndr_pipeline::GeometrySource` lane cleanly.
    let has_sdf = !field.nodes.is_empty();
    let has_kitbash = !kitbash.nodes.is_empty();
    let has_poly = poly_base.is_some();
    let has_stamps = !stamps.is_empty();
    let kitbash_for_wrap = kitbash.clone();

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
        if has_stamps {
            GeometrySource::Multires {
                base_mesh: base,
                subdivision_levels,
                stamps,
                strokes: Vec::new(),
            }
        } else {
            let mut stack = ModifierStack::new(base);
            for m in modifiers.iter().cloned() {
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

    let torn_cloth = cloths
        .iter()
        .any(|cloth| cloth.ragged > 0.0 || cloth.holes > 0.0);
    let extra_modifiers = !matches!(source, GeometrySource::PolyStack { .. })
        && modifiers
            .iter()
            .any(|m| matches!(m, Modifier::Weather { .. } | Modifier::Carve { .. }));
    let source = if !chains.is_empty() || torn_cloth || extra_modifiers {
        dress_source(DressSpec {
            asset_name: &ext.name,
            source,
            modifiers: &modifiers,
            extra_modifiers,
            chains: &chains,
            kitbash: &kitbash_for_wrap,
            cloths: &cloths,
            auto_smooth_deg,
        })?
    } else {
        source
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
        cage_offset,
        max_ray_distance,
        ao_samples,
        thickness_samples: (ao_samples / 2).max(2),
        dilation_px,
        supersample,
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
        glow: prop_f32(&ext.items, "glow").unwrap_or(0.0).max(0.0),
        rig_kind,
        attachments,
        cloths,
        streaming_bundle,
        collision_proxy,
        notes: Vec::new(),
        pending_carves,
        auto_smooth_deg,
    })
}

struct ChainBuild {
    spec: ChainSpec,
    wrap: Option<String>,
    origin: Vec3,
    axis: Vec3,
    radius: Option<f32>,
    height: Option<f32>,
    turns: f32,
}

fn parse_carve_modifier(
    children: &[Item],
    pending: &mut Vec<PendingCarveImage>,
) -> Result<Modifier> {
    let pattern = match prop_str(children, "pattern").unwrap_or("skull") {
        "skull" => CarvePattern::Skull,
        "rivets" => CarvePattern::Rivets,
        "runes" => CarvePattern::Runes,
        "noise" => CarvePattern::Noise,
        "height" => CarvePattern::HeightMap,
        other => bail!("unsupported carve pattern '{other}'"),
    };
    let mode = match prop_str(children, "mode").unwrap_or("deboss") {
        "emboss" => CarveMode::Emboss,
        "deboss" => CarveMode::Deboss,
        other => bail!("unsupported carve mode '{other}'"),
    };
    let origin = Vec3::new(
        prop_f32(children, "x").unwrap_or(0.0),
        prop_f32(children, "y").unwrap_or(0.0),
        prop_f32(children, "z").unwrap_or(0.0),
    );
    let direction = Vec3::new(
        prop_f32(children, "nx").unwrap_or(0.0),
        prop_f32(children, "ny").unwrap_or(0.0),
        prop_f32(children, "nz").unwrap_or(1.0),
    )
    .normalize_or(Vec3::Z);
    let extent = prop_f32(children, "extent").unwrap_or(0.12);
    let strength = prop_f32(children, "strength").unwrap_or(0.02);
    if let Some(image) = prop_str(children, "image") {
        pending.push(PendingCarveImage {
            image: image.to_string(),
            origin,
            direction,
            extent,
            strength,
            mode,
        });
    }
    Ok(Modifier::Carve {
        pattern,
        mode,
        origin,
        direction,
        extent,
        strength,
        height_map: Vec::new(),
        height_width: 0,
        height_height: 0,
    })
}

fn parse_chain(item: &Item, children: &[Item]) -> Result<ChainBuild> {
    let kind = match slot_str(item, "kind")? {
        "links" => ChainKind::Links,
        "rope" => ChainKind::Rope,
        "strap" => ChainKind::Strap,
        "belt" => ChainKind::Belt,
        other => bail!("unsupported chain kind '{other}'"),
    };
    let mut path = Vec::new();
    for child in children {
        if let Item::Clause { clause, .. } = child
            && clause == "pt"
        {
            path.push(Vec3::new(
                slot_f32(child, "x")?,
                slot_f32(child, "y")?,
                slot_f32(child, "z")?,
            ));
        }
    }
    if path.len() < 2 {
        let start = Vec3::new(
            prop_f32(children, "x").unwrap_or(0.0),
            prop_f32(children, "y").unwrap_or(0.0),
            prop_f32(children, "z").unwrap_or(0.0),
        );
        let end = Vec3::new(
            prop_f32(children, "ex").unwrap_or(start.x),
            prop_f32(children, "ey").unwrap_or(start.y + 0.4),
            prop_f32(children, "ez").unwrap_or(start.z),
        );
        path = vec![start, end];
    }
    Ok(ChainBuild {
        spec: ChainSpec {
            kind,
            path,
            size: prop_f32(children, "size").unwrap_or(0.04),
            thickness: prop_f32(children, "thickness").unwrap_or(0.008),
            twist_deg: prop_f32(children, "twist").unwrap_or(90.0),
            sag: prop_f32(children, "sag").unwrap_or(0.0),
            hang: prop_f32(children, "hang").unwrap_or(0.0),
        },
        wrap: prop_str(children, "wrap").map(str::to_string),
        origin: Vec3::new(
            prop_f32(children, "x").unwrap_or(0.0),
            prop_f32(children, "y").unwrap_or(0.0),
            prop_f32(children, "z").unwrap_or(0.0),
        ),
        axis: Vec3::new(
            prop_f32(children, "ax").unwrap_or(0.0),
            prop_f32(children, "ay").unwrap_or(1.0),
            prop_f32(children, "az").unwrap_or(0.0),
        ),
        radius: prop_f32(children, "radius"),
        height: prop_f32(children, "height"),
        turns: prop_f32(children, "turns").unwrap_or(2.5),
    })
}

fn geometry_to_mesh(source: &GeometrySource) -> Result<HalfEdgeMesh> {
    match source {
        GeometrySource::PolyStack { stack, .. } => stack
            .evaluate()
            .map_err(|e| anyhow::anyhow!("poly stack evaluation failed: {e}")),
        GeometrySource::Kitbash { assembly, .. } => assembly
            .flatten_to_mesh()
            .map_err(|e| anyhow::anyhow!("kitbash flatten failed: {e}")),
        GeometrySource::Sdf {
            field,
            voxel_size,
            narrow_band_voxels,
            smooth_iterations,
        } => {
            let mut grid =
                SparseSdfGrid::sample_from_field(field, *voxel_size, *narrow_band_voxels);
            if *smooth_iterations > 0 {
                grid.smooth_narrow_band(*smooth_iterations, 0.5);
            }
            let extracted = extract_surface_mesh(&grid, Some(field));
            triangles_to_mesh(&extracted.positions, &extracted.indices)
        }
        GeometrySource::Multires {
            base_mesh,
            subdivision_levels,
            stamps,
            strokes: _,
        } => {
            let sculpt_mesh = base_mesh.to_sculpt_mesh();
            let (raw_positions, _, _, raw_indices) = sculpt_mesh.to_triangles();
            let base_positions: Vec<Vec3> =
                raw_positions.into_iter().map(Vec3::from_array).collect();
            let base_faces: Vec<[u32; 3]> = raw_indices.as_chunks::<3>().0.to_vec();
            let mut sculpt = MultiresSculpt::from_triangles(base_positions, base_faces);
            for _ in 0..*subdivision_levels {
                sculpt.add_subdivision_level();
            }
            let max_level = sculpt.max_level();
            for stamp in stamps {
                let target_level = stamp.level.min(max_level);
                match stamp.alpha {
                    MultiresAlphaKind::SoftDome => sculpt.apply_alpha_stamp(
                        target_level,
                        stamp.center,
                        stamp.extent,
                        stamp.strength,
                        &MultiresAlpha::SmoothDome,
                    ),
                    MultiresAlphaKind::Scales => sculpt.apply_alpha_stamp(
                        target_level,
                        stamp.center,
                        stamp.extent,
                        stamp.strength,
                        &MultiresAlpha::Scales { frequency: 3.0 },
                    ),
                    MultiresAlphaKind::CreaseLine => sculpt.apply_alpha_stamp(
                        target_level,
                        stamp.center,
                        stamp.extent,
                        stamp.strength,
                        &MultiresAlpha::SharpCrease,
                    ),
                    MultiresAlphaKind::RivetRing => sculpt.apply_detail_stamp(
                        target_level,
                        stamp.center,
                        stamp.extent,
                        stamp.strength,
                        rivet_ring_alpha,
                    ),
                }
            }
            sculpt.reconstruct_fine();
            let extracted = sculpt.active_mesh(max_level);
            triangles_to_mesh(&extracted.positions, &extracted.indices)
        }
        GeometrySource::SculptSurface { .. } => {
            bail!("sculpt-surface sources are evaluated by the asset pipeline")
        }
    }
}

fn rivet_ring_alpha(u: f32, v: f32) -> f32 {
    let r = (u * u + v * v).sqrt();
    let ring = (1.0 - ((r - 0.62).abs() / 0.18)).clamp(0.0, 1.0);
    let ang = v.atan2(u);
    let rivet = ((ang * 8.0).cos() * 0.5 + 0.5).powf(4.0);
    ring * rivet
}

fn triangles_to_mesh(positions: &[Vec3], indices: &[u32]) -> Result<HalfEdgeMesh> {
    let faces = indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| vec![tri[0], tri[1], tri[2]])
        .collect();
    HalfEdgeMesh::from_polygons(positions.to_vec(), faces)
        .map_err(|e| anyhow::anyhow!("triangle mesh conversion failed: {e}"))
}

struct DressSpec<'a> {
    asset_name: &'a str,
    source: GeometrySource,
    modifiers: &'a [Modifier],
    extra_modifiers: bool,
    chains: &'a [(String, ChainBuild)],
    kitbash: &'a KitbashAssembly,
    cloths: &'a [ClothAttachmentSpec],
    auto_smooth_deg: f32,
}

fn dress_source(dress: DressSpec<'_>) -> Result<GeometrySource> {
    let asset_name = dress.asset_name;
    let mut mesh = geometry_to_mesh(&dress.source)?;
    if dress.extra_modifiers {
        for modifier in dress.modifiers {
            mesh = apply_one_modifier(&mesh, modifier)
                .map_err(|e| anyhow::anyhow!("asset '{asset_name}' modifier failed: {e}"))?;
        }
    }
    let mut parts = vec![(mesh.clone(), Mat4::IDENTITY)];
    for (name, chain) in dress.chains {
        let mut spec = chain.spec.clone();
        spec.path = resolve_chain_path(chain, dress.kitbash, &mesh)
            .map_err(|e| anyhow::anyhow!("asset '{asset_name}' chain '{name}': {e}"))?;
        let chain_mesh = build_chain_mesh(&spec)
            .map_err(|e| anyhow::anyhow!("asset '{asset_name}' chain '{name}': {e}"))?;
        parts.push((chain_mesh, Mat4::IDENTITY));
    }
    for cloth in dress.cloths {
        if cloth.ragged <= 0.0 && cloth.holes <= 0.0 {
            continue;
        }
        let cloth_mesh = bake_torn_cloth(cloth)
            .map_err(|e| anyhow::anyhow!("asset '{asset_name}' cloth '{}': {e}", cloth.name))?;
        parts.push((cloth_mesh, Mat4::IDENTITY));
    }
    mesh = HalfEdgeMesh::merge_meshes(&parts)
        .map_err(|e| anyhow::anyhow!("asset '{asset_name}' dress merge failed: {e}"))?;
    Ok(GeometrySource::PolyStack {
        stack: ModifierStack::new(mesh),
        auto_smooth_deg: dress.auto_smooth_deg,
    })
}

fn apply_one_modifier(mesh: &HalfEdgeMesh, modifier: &Modifier) -> Result<HalfEdgeMesh, String> {
    let mut stack = ModifierStack::new(mesh.clone());
    stack.push(modifier.clone());
    stack.evaluate()
}

fn resolve_chain_path(
    chain: &ChainBuild,
    kitbash: &KitbashAssembly,
    host: &HalfEdgeMesh,
) -> Result<Vec<Vec3>, String> {
    if let Some(wrap) = &chain.wrap {
        let target = kitbash_part_mesh(kitbash, wrap).unwrap_or_else(|_| host.clone());
        let bounds = mesh_bounds(&target);
        let axis = chain.axis.normalize_or(Vec3::Y);
        let center = bounds.center();
        let size = bounds.size();
        let radius = chain.radius.unwrap_or_else(|| {
            size.x.max(size.z) * 0.5 + chain.spec.size * 0.32 + chain.spec.thickness
        });
        let height = chain.height.unwrap_or(size.y * 0.85);
        let origin = center - axis * (height * 0.5);
        return Ok(wrap_helix_path(
            origin,
            axis,
            radius,
            height,
            chain.turns,
            16,
        ));
    }
    if let Some(radius) = chain.radius
        && chain.turns > 0.0
    {
        let height = chain.height.unwrap_or(0.4);
        return Ok(wrap_helix_path(
            chain.origin,
            chain.axis,
            radius,
            height,
            chain.turns,
            16,
        ));
    }
    Ok(chain.spec.path.clone())
}

fn kitbash_part_mesh(assembly: &KitbashAssembly, name: &str) -> Result<HalfEdgeMesh, String> {
    let (idx, node) = assembly
        .nodes
        .iter()
        .enumerate()
        .find(|(_, node)| node.name == name || node.part_name == name)
        .ok_or_else(|| format!("unknown wrap target '{name}'"))?;
    let part = assembly
        .parts
        .get(&node.part_name)
        .ok_or_else(|| format!("wrap target '{name}' is missing its part mesh"))?;
    let world = assembly.world_transform(idx)?;
    let pivot = world * Mat4::from_translation(-part.pivot);
    HalfEdgeMesh::merge_meshes(&[(part.mesh.clone(), pivot)])
}

fn bake_torn_cloth(cloth: &ClothAttachmentSpec) -> Result<HalfEdgeMesh, String> {
    let mut sim = ClothSimulator::grid(
        cloth.cols,
        cloth.rows,
        [cloth.width, cloth.height],
        Vec3::new(-cloth.width * 0.5, 0.0, 0.0),
        true,
    );
    let cfg = ClothSimConfig::default();
    let dt = 1.0 / 60.0;
    for _ in 0..cloth.steps.max(1) {
        sim.step(dt, &cfg, &[]);
    }
    tear_cloth_mesh(
        sim.positions(),
        sim.indices(),
        cloth.cols,
        cloth.rows,
        cloth.ragged,
        cloth.holes,
        cloth.seed,
    )
}
