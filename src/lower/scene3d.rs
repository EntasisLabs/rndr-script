use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_core::Color;
use rndr_motion::glam::{EulerRot, Quat, Vec2, Vec3};
use rndr_motion::{
    Corner, Document, Ease, Edit, EmitterShape, Floor, Fog, Foliage, Form, GroundMist, Key, Light,
    LightProbe, LightmapConfig, LocalLight, Look, Make, Model, Object, OrbitCamera,
    ParticleEmitter, ParticleSystem, PostProcess, Project, Role, Scene3d, Shape, Sketch, Sky,
    SkyKind, TaaConfig, Terrain, TerrainLayerPreset, TerrainMaterialLayer, TerrainMaterialStack,
    TerrainSplatMap, TonemapMode, Track, VegetationField, VegetationSpeciesKind,
    VolumetricAtmosphere, VolumetricClouds, WaterSurface, WorldDecal,
    bake_scene_lightmap_with_canopies, canopy_spheres, extract_character_probes,
    scatter_vegetation,
};
use rndr_pipeline::{
    CharacterStance, ClutterPropKind, ClutterScatterSpec, ClutterZone, EnvAssetGlb,
    GearedCharacterSpec, HeroArchetype, PipelineCache, RockFormationSpec, RuinsKind,
    SplineDockSpec, SplineFenceSpec, SplineRoadSpec, SplineStairsSpec, StoneRuinsSpec,
    ThatchCottageSpec, TimberStructureKind, TimberStructureSpec, WorldSpline, build_rock_formation,
    build_spline_dock, build_spline_fence, build_spline_road, build_spline_stairs,
    build_stone_ruins, build_thatch_cottage, build_timber_structure, mount_geared_character,
    scatter_clutter,
};

use crate::helpers::{
    call_f32s, call_strings, parse_hex_color, prop_bool, prop_call, prop_f32, prop_i64, prop_slot,
    prop_str, prop_u32, slot_f32, slot_str, slot_u32,
};
use crate::lower::asset::AssetBundle;
use crate::lower::canvas3d::Canvas3dBundle;
use crate::lower::character::CharacterBundle;
use crate::lower::dress::{
    self, CastLight, MirrorSpec, ObjectDress, PoseSpec, Posed, RainSpec, Sight, Wardrobe,
};
use crate::lower::material::MaterialBundle;
use crate::lower::paint::{Procedural, SurfaceOptions};

/// A placed procedural character or pipeline asset in a `scene3d`.
#[derive(Debug, Clone)]
pub struct PlacedModelSpec {
    pub name: String,
    pub target: String,
    pub is_character: bool,
    pub position: Vec3,
    pub ry_deg: f32,
    pub scale: f32,
    pub ring_color: Option<Color>,
    pub ring_radius: f32,
    pub on_terrain: bool,
    pub pose: Option<PoseSpec>,
}

/// A placed posed, geared 32-part medieval CRPG hero or coastal raider (`place_hero`).
#[derive(Debug, Clone)]
pub struct PlacedHeroSpec {
    pub name: String,
    pub archetype: HeroArchetype,
    pub stance: CharacterStance,
    pub position: Vec3,
    pub ry_deg: f32,
    pub scale: f32,
    pub ring_color: Option<Color>,
    pub ring_radius: f32,
    pub on_terrain: bool,
}

/// Declarative micro-clutter & architectural seam dressing specification (`clutter`).
#[derive(Debug, Clone)]
pub struct SceneClutterSpec {
    pub spec: ClutterScatterSpec,
    pub water_level: Option<f32>,
}

/// A particle emitter specification for a `scene3d`.
#[derive(Debug, Clone)]
pub struct SceneEmitterSpec {
    pub name: String,
    pub kind: String,
    /// Fully set up, except for the height of the terrain.
    pub emitter: ParticleEmitter,
    pub burst: u32,
    pub steps: u32,
    pub on_terrain: bool,
}

/// Surface texture assignment for a named object in `scene3d`.
#[derive(Debug, Clone)]
pub enum ObjectSurface {
    Preset(String),
    Material(String),
}

/// Custom sky palette overrides (`Sky.top`, `Sky.horizon`, `Sky.fog`).
#[derive(Debug, Clone, Copy)]
pub struct SkyPaletteOverride {
    pub top: Option<Color>,
    pub horizon: Option<Color>,
    pub fog: Option<f32>,
}

/// Post-processing overrides (lens, film and colour grade).
#[derive(Debug, Clone, Copy, Default)]
pub struct PostFxOverride {
    pub motion_blur: Option<f32>,
    pub chromatic_aberration: Option<f32>,
    pub film_grain: Option<f32>,
    pub temperature: Option<f32>,
    pub tint: Option<f32>,
    pub lift: Option<[f32; 3]>,
    pub gamma: Option<[f32; 3]>,
    pub gain: Option<[f32; 3]>,
    pub vignette: Option<f32>,
    pub contrast: Option<f32>,
    pub saturation: Option<f32>,
    pub dof_focus_distance: Option<f32>,
    pub dof_aperture: Option<f32>,
    pub dof_max_blur: Option<f32>,
}

/// Baked static lightmap + auto-extracted dynamic character SH probe configuration.
#[derive(Debug, Clone)]
pub struct SceneLightmapSpec {
    pub config: LightmapConfig,
    pub probe_grid: [u32; 2],
    pub probe_height: f32,
}

/// Authored world-space deferred decal specification.
#[derive(Debug, Clone)]
pub struct SceneDecalSpec {
    pub decal: WorldDecal,
    pub on_terrain: bool,
}

/// Spline road specification plus optional terrain/vegetation splat application flag.
#[derive(Debug, Clone)]
pub struct SceneSplineRoadSpec {
    pub spec: SplineRoadSpec,
    pub apply_splat: bool,
}

/// Placed SDF rock formation specification.
#[derive(Debug, Clone)]
pub struct RockPlacementSpec {
    pub spec: RockFormationSpec,
    pub x: f32,
    pub z: f32,
    pub y: Option<f32>,
    pub sink: f32,
    pub ry_deg: f32,
}

/// Placed HalfEdge thatched cottage specification.
#[derive(Debug, Clone)]
pub struct ThatchCottagePlacementSpec {
    pub spec: ThatchCottageSpec,
    pub x: f32,
    pub z: f32,
    pub y: Option<f32>,
    pub ry_deg: f32,
    pub hide_roof: bool,
}

/// Placed structural timber kit asset specification.
#[derive(Debug, Clone)]
pub struct TimberPlacementSpec {
    pub spec: TimberStructureSpec,
    pub x: f32,
    pub z: f32,
    pub y: Option<f32>,
    pub ry_deg: f32,
}

/// Placed weathered stone ruins specification.
#[derive(Debug, Clone)]
pub struct RuinsPlacementSpec {
    pub spec: StoneRuinsSpec,
    pub x: f32,
    pub z: f32,
    pub y: Option<f32>,
    pub ry_deg: f32,
}

/// A compiled `rndr_motion::Document` with camera defaults, keyframe tracks,
/// PBR terrain materials + multi-species vegetation + tropical water, baked lightmaps,
/// `env_kit` spline/modular assets, deferred decals, local lights, particle emitters,
/// PBR surfaces, placed models, and rendering quality settings (TAA, SH probes, volumetrics).
#[derive(Debug, Clone)]
pub struct Scene3dBundle {
    pub name: String,
    pub document: Document,
    pub camera: OrbitCamera,
    pub sky_kind: Option<SkyKind>,
    pub sky_palette: Option<SkyPaletteOverride>,
    pub sun: Option<Light>,
    pub floor: Floor,
    pub ssr_strength: Option<f32>,
    pub ao_strength: Option<f32>,
    pub exposure: Option<f32>,
    pub soft_penumbra: Option<f32>,
    pub contact_shadow_strength: Option<f32>,
    pub shadow_map_resolution: Option<u32>,
    pub tonemap: Option<TonemapMode>,
    pub post: PostProcess,
    pub post_fx: Option<PostFxOverride>,
    pub terrain: Option<Terrain>,
    pub water: Option<WaterSurface>,
    pub vegetation: Option<VegetationField>,
    pub lightmap: Option<SceneLightmapSpec>,
    pub fog: Option<Fog>,
    pub lights: Vec<LocalLight>,
    pub on_terrain_lights: Vec<(usize, f32)>,
    pub emitters: Vec<SceneEmitterSpec>,
    pub decals: Vec<SceneDecalSpec>,
    pub spline_roads: Vec<SceneSplineRoadSpec>,
    pub spline_stairs: Vec<SplineStairsSpec>,
    pub spline_fences: Vec<SplineFenceSpec>,
    pub spline_docks: Vec<SplineDockSpec>,
    pub rock_formations: Vec<RockPlacementSpec>,
    pub thatch_cottages: Vec<ThatchCottagePlacementSpec>,
    pub timber_structures: Vec<TimberPlacementSpec>,
    pub stone_ruins: Vec<RuinsPlacementSpec>,
    pub object_opacities: Vec<(usize, f32)>,
    /// Glow above 1, which the document has no room for.
    pub object_glows: Vec<(usize, f32)>,
    pub on_terrain_objects: Vec<(usize, f32)>,
    pub placed_models: Vec<PlacedModelSpec>,
    pub placed_heroes: Vec<PlacedHeroSpec>,
    pub clutter_specs: Vec<SceneClutterSpec>,
    pub keyframes: Vec<(String, u32, [f32; 3])>,
    pub taa: Option<TaaConfig>,
    pub volumetrics: Option<VolumetricAtmosphere>,
    pub probes: Vec<LightProbe>,
    /// What is baked onto objects, and what light they throw.
    pub dressed: Vec<ObjectDress>,
    /// What an author should know about it. See [`crate::lint`].
    pub notes: Vec<String>,
    pub rain: Option<RainSpec>,
    pub mirror: Option<MirrorSpec>,
    /// Every `canvas3d` of the file, filled in once all of it is lowered.
    pub canvases: Arc<BTreeMap<String, Canvas3dBundle>>,
}

/// Local bone/cube binding relative to an actor's foot anchor for live interactive animation.
#[derive(Debug, Clone)]
pub struct ActorBone {
    pub cube_idx: usize,
    pub local_pos: Vec3,
    pub local_rot: Quat,
}

/// Interactive actor handle extracted from a `place_character` declaration in a `scene3d`.
#[derive(Debug, Clone)]
pub struct PlayableActor {
    pub name: String,
    pub is_ally: bool,
    pub position: Vec3,
    pub facing_rad: f32,
    pub y_offset: f32,
    pub on_terrain: bool,
    pub ring_color: Option<Color>,
    pub ring_radius: f32,
    pub bones: Vec<ActorBone>,
    pub target_pos: Option<Vec3>,
    pub walk_phase: f32,
}

/// A single cooked Wave 3 environment kit `.glb` asset with its world placement metadata.
#[derive(Debug, Clone)]
pub struct CookedEnvAsset {
    pub kind: &'static str,
    pub asset: EnvAssetGlb,
    pub anchor: Vec3,
    pub yaw_rad: f32,
}

/// Complete output of cooking all Wave 3 environment kit pieces for a [`Scene3dBundle`].
#[derive(Debug, Clone)]
pub struct CookedEnvKit {
    pub assets: Vec<CookedEnvAsset>,
    pub decals: Vec<WorldDecal>,
    pub terrain: Option<Terrain>,
    pub vegetation: Option<VegetationField>,
}

/// A render-ready 3D scene paired with live playable actor handles and base static decals.
#[derive(Debug, Clone)]
pub struct PlayableScene {
    pub name: String,
    pub scene: Scene3d,
    pub default_camera: OrbitCamera,
    pub actors: Vec<PlayableActor>,
    pub base_decals: Vec<WorldDecal>,
}

impl Scene3dBundle {
    /// Evaluate the 3D scene at a given frame index (fast headless evaluation without baking GLB models or lightmaps).
    pub fn scene_at(&self, frame: f32) -> Scene3d {
        let mut scene = self.document.scene(frame, self.camera);
        self.apply_scene_settings(&mut scene, self.terrain.clone(), self.vegetation.clone());
        scene
    }

    /// Returns `true` if this `scene3d` declares any Wave 3 procedural environment kit geometry
    /// (`spline_*`, `rock_formation`, `thatch_cottage`, `timber_structure`, `stone_ruins`).
    pub fn has_env_kit_assets(&self) -> bool {
        !self.spline_roads.is_empty()
            || !self.spline_stairs.is_empty()
            || !self.spline_fences.is_empty()
            || !self.spline_docks.is_empty()
            || !self.rock_formations.is_empty()
            || !self.thatch_cottages.is_empty()
            || !self.timber_structures.is_empty()
            || !self.stone_ruins.is_empty()
    }

    /// Cook all Wave 3 procedural environment kit pieces into standalone glTF 2.0 `.glb` payloads
    /// readable directly by `rndr_motion::Model::read`, along with their world anchor/yaw and decals.
    pub fn cook_env_kit(&self) -> CookedEnvKit {
        let mut terrain = self.terrain.clone();
        let mut vegetation = self.vegetation.clone();
        let mut env_assets: Vec<CookedEnvAsset> = Vec::new();
        let mut env_decals: Vec<WorldDecal> = Vec::new();

        // 1. Build spline roads first so road splats & vegetation exclusions update terrain/veg.
        for road_spec in &self.spline_roads {
            let built = build_spline_road(&road_spec.spec, terrain.as_ref());
            if road_spec.apply_splat
                && let Some(ter) = terrain.as_mut()
            {
                if let Some(veg) = vegetation.as_mut() {
                    built.apply_to_terrain_and_vegetation(ter, veg);
                } else {
                    let mut dummy_veg = VegetationField::default();
                    built.apply_to_terrain_and_vegetation(ter, &mut dummy_veg);
                }
            }
            for d in &built.decals {
                env_decals.push(d.to_world_decal());
            }
            env_assets.push(CookedEnvAsset {
                kind: "spline_road",
                asset: built.asset,
                anchor: Vec3::ZERO,
                yaw_rad: 0.0,
            });
        }

        // 2. Build spline stairs, fences, and docks.
        for stairs_spec in &self.spline_stairs {
            let built = build_spline_stairs(stairs_spec, terrain.as_ref());
            for d in &built.decals {
                env_decals.push(d.to_world_decal());
            }
            env_assets.push(CookedEnvAsset {
                kind: "spline_stairs",
                asset: built.asset,
                anchor: Vec3::ZERO,
                yaw_rad: 0.0,
            });
        }
        for fence_spec in &self.spline_fences {
            let built = build_spline_fence(fence_spec, terrain.as_ref());
            env_assets.push(CookedEnvAsset {
                kind: "spline_fence",
                asset: built.asset,
                anchor: Vec3::ZERO,
                yaw_rad: 0.0,
            });
        }
        for dock_spec in &self.spline_docks {
            let built = build_spline_dock(dock_spec, terrain.as_ref());
            for d in &built.decals {
                env_decals.push(d.to_world_decal());
            }
            env_assets.push(CookedEnvAsset {
                kind: "spline_dock",
                asset: built.asset,
                anchor: Vec3::ZERO,
                yaw_rad: 0.0,
            });
        }

        // 3. Build modular SDF rock formations (cached by geometry/material signature for speed).
        let mut rock_cache: BTreeMap<String, EnvAssetGlb> = BTreeMap::new();
        for rp in &self.rock_formations {
            let key = format!(
                "{:.2}:{:.2}:{:.2}:{}:{}:{:.3}:{:.3}:{:.3}:{}:{}",
                rp.spec.extent.x,
                rp.spec.extent.y,
                rp.spec.extent.z,
                rp.spec.boulder_count,
                rp.spec.strata_layers,
                rp.spec.voxel_size,
                rp.spec.smooth_blend,
                rp.spec.moss_amount,
                rp.spec.texture_size,
                rp.spec.seed
            );
            let anchor_y = rp.y.unwrap_or_else(|| {
                terrain.as_ref().map_or(0.0, |t| t.height_at(rp.x, rp.z)) + rp.sink
            });
            let anchor = Vec3::new(rp.x, anchor_y, rp.z);
            let mut asset = if let Some(cached) = rock_cache.get(&key) {
                cached.clone()
            } else {
                let mut spec = rp.spec.clone();
                spec.origin = Vec3::ZERO;
                let built = build_rock_formation(&spec);
                rock_cache.insert(key, built.asset.clone());
                built.asset
            };
            asset.name = rp.spec.name.clone();
            env_assets.push(CookedEnvAsset {
                kind: "rock_formation",
                asset,
                anchor,
                yaw_rad: rp.ry_deg.to_radians(),
            });
        }

        // 4. Build HalfEdge thatched cottages, structural timber kits, and stone ruins.
        for cp in &self.thatch_cottages {
            let anchor_y =
                cp.y.unwrap_or_else(|| terrain.as_ref().map_or(0.0, |t| t.height_at(cp.x, cp.z)));
            let anchor = Vec3::new(cp.x, anchor_y, cp.z);
            let mut spec = cp.spec.clone();
            spec.origin = anchor;
            let built = build_thatch_cottage(&spec);
            for d in &built.decals {
                env_decals.push(d.to_world_decal());
            }
            let yaw_rad = cp.ry_deg.to_radians();
            env_assets.push(CookedEnvAsset {
                kind: "thatch_cottage_body",
                asset: built.body,
                anchor,
                yaw_rad,
            });
            if !cp.hide_roof {
                env_assets.push(CookedEnvAsset {
                    kind: "thatch_cottage_roof",
                    asset: built.roof,
                    anchor,
                    yaw_rad,
                });
            }
        }
        for tp in &self.timber_structures {
            let anchor_y =
                tp.y.unwrap_or_else(|| terrain.as_ref().map_or(0.0, |t| t.height_at(tp.x, tp.z)));
            let anchor = Vec3::new(tp.x, anchor_y, tp.z);
            let mut spec = tp.spec.clone();
            spec.origin = anchor;
            let built = build_timber_structure(&spec);
            for d in &built.decals {
                env_decals.push(d.to_world_decal());
            }
            env_assets.push(CookedEnvAsset {
                kind: "timber_structure",
                asset: built.asset,
                anchor,
                yaw_rad: tp.ry_deg.to_radians(),
            });
        }
        for rp in &self.stone_ruins {
            let anchor_y =
                rp.y.unwrap_or_else(|| terrain.as_ref().map_or(0.0, |t| t.height_at(rp.x, rp.z)));
            let anchor = Vec3::new(rp.x, anchor_y, rp.z);
            let mut spec = rp.spec.clone();
            spec.origin = anchor;
            let built = build_stone_ruins(&spec);
            for d in &built.decals {
                env_decals.push(d.to_world_decal());
            }
            env_assets.push(CookedEnvAsset {
                kind: "stone_ruins",
                asset: built.asset,
                anchor,
                yaw_rad: rp.ry_deg.to_radians(),
            });
        }

        CookedEnvKit {
            assets: env_assets,
            decals: env_decals,
            terrain,
            vegetation,
        }
    }

    /// Evaluate the complete render-ready 3D scene:
    /// - applies Wave 1 terrain PBR materials & water
    /// - builds & mounts Wave 3 `env_kit` splines, SDF rocks, HalfEdge cottages, timber & ruins
    /// - applies Wave 2 multi-species vegetation + road exclusions
    /// - bakes PBR surface textures & places referenced `character` and `asset` GLBs
    /// - emits deferred world-space PBR decals & crisp tactical ground rings
    /// - simulates particle emitters
    /// - bakes Wave 2 static scene lightmap + auto-extracted SH character probes
    pub fn build_render_scene(
        &self,
        frame: f32,
        materials: &BTreeMap<String, MaterialBundle>,
        characters: &BTreeMap<String, CharacterBundle>,
        assets: &BTreeMap<String, AssetBundle>,
    ) -> Result<Scene3d> {
        Ok(self
            .build_playable_scene(frame, materials, characters, assets)?
            .scene)
    }

    /// Same, for one picture that is `height` pixels high: only what its camera can see is
    /// painted, and only as finely as it can see it.
    pub fn build_still(
        &self,
        frame: f32,
        height: u32,
        materials: &BTreeMap<String, MaterialBundle>,
        characters: &BTreeMap<String, CharacterBundle>,
        assets: &BTreeMap<String, AssetBundle>,
    ) -> Result<Scene3d> {
        let still = Some(height);
        Ok(self
            .build(frame, still, materials, characters, assets)?
            .scene)
    }

    /// Build a complete render-ready [`PlayableScene`] with live character actor handles and
    /// separated base decals so interactive gameplay can move party formations at 60 FPS.
    pub fn build_playable_scene(
        &self,
        frame: f32,
        materials: &BTreeMap<String, MaterialBundle>,
        characters: &BTreeMap<String, CharacterBundle>,
        assets: &BTreeMap<String, AssetBundle>,
    ) -> Result<PlayableScene> {
        self.build(frame, None, materials, characters, assets)
    }

    fn build(
        &self,
        frame: f32,
        still: Option<u32>,
        materials: &BTreeMap<String, MaterialBundle>,
        characters: &BTreeMap<String, CharacterBundle>,
        assets: &BTreeMap<String, AssetBundle>,
    ) -> Result<PlayableScene> {
        let CookedEnvKit {
            assets: env_assets_to_mount,
            decals: env_decals,
            terrain,
            vegetation,
        } = self.cook_env_kit();

        // 5. Register placed procedural characters & pipeline assets via Project::add_model.
        let mut project = Project::new(self.document.clone());
        let mut model_cache = self.people(characters)?;
        let mut pipeline_cache = PipelineCache::new();
        let mut placed_transforms: Vec<(usize, usize, PlacedModelSpec, Vec3)> = Vec::new();
        let mut before_len = self.document.objects().len();
        let mut models = Vec::new();
        let mut poses: BTreeMap<usize, Posed> = BTreeMap::new();

        for placed in &self.placed_models {
            let cache_key = format!(
                "{}:{}",
                if placed.is_character { "char" } else { "asset" },
                placed.target
            );
            let model = if let Some(m) = model_cache.get(&cache_key) {
                Arc::clone(m)
            } else {
                let glb = if placed.is_character {
                    let ch = characters.get(&placed.target).ok_or_else(|| {
                        anyhow::anyhow!(
                            "scene3d '{}' references unknown character '{}'",
                            self.name,
                            placed.target
                        )
                    })?;
                    ch.to_glb()?
                } else {
                    let asset = assets.get(&placed.target).ok_or_else(|| {
                        anyhow::anyhow!(
                            "scene3d '{}' references unknown asset '{}'",
                            self.name,
                            placed.target
                        )
                    })?;
                    let linked_mat = asset.material_ref.as_deref().and_then(|m| materials.get(m));
                    let mat_override = linked_mat.map(|mb| &mb.stack);
                    let pbr_hints = linked_mat.map(|mb| mb.pbr_hints).unwrap_or_default();
                    let compiled =
                        asset.compile_with_pbr(mat_override, pbr_hints, &mut pipeline_cache)?;
                    compiled.glb_bytes.ok_or_else(|| {
                        anyhow::anyhow!("asset '{}' did not produce GLB bytes", placed.target)
                    })?
                };
                let loaded = Arc::new(Model::read(glb).map_err(|e| {
                    anyhow::anyhow!("failed to decode GLB for '{}': {e}", placed.target)
                })?);
                model_cache.insert(cache_key, Arc::clone(&loaded));
                loaded
            };

            let mut world_pos = placed.position;
            if placed.on_terrain
                && let Some(ter) = terrain.as_ref()
            {
                world_pos.y += ter.height_at(world_pos.x, world_pos.z);
            }

            if let Some(pose) = &placed.pose {
                let posed = pose.of(&model).map_err(|e| {
                    anyhow::anyhow!("scene3d '{}' '{}': {e}", self.name, placed.name)
                })?;
                poses.insert(before_len, posed);
            }
            // Every bone is an object.
            let after_len = before_len + model.bone_names().len();
            models.push(Edit::AddModel {
                model,
                name: placed.name.clone(),
                at: world_pos,
            });
            placed_transforms.push((before_len, after_len, placed.clone(), world_pos));
            before_len = after_len;
        }
        project
            .edit(Edit::All(models))
            .map_err(|e| anyhow::anyhow!("scene3d '{}' can't place its models: {e}", self.name))?;
        if project.document().objects().len() != before_len {
            bail!("scene3d '{}': a model has more parts than bones", self.name);
        }

        // 6. Evaluate scene at frame & apply all scene-level Wave 1-3 settings.
        let mut scene = project.document().scene(frame, self.camera);
        self.apply_scene_settings(&mut scene, terrain.clone(), vegetation.clone());

        // Snap tagged primitive objects & local lights to terrain height when `on_terrain: true`.
        if let Some(ter) = terrain.as_ref() {
            for &(obj_idx, y_off) in &self.on_terrain_objects {
                if let Some(cube) = scene.cubes.get_mut(obj_idx) {
                    cube.position.y = ter.height_at(cube.position.x, cube.position.z) + y_off;
                }
            }
            for &(light_idx, y_off) in &self.on_terrain_lights {
                if let Some(l) = scene.lights.get_mut(light_idx) {
                    l.position.y = ter.height_at(l.position.x, l.position.z) + y_off;
                }
            }
        }
        for &(obj_idx, glow) in &self.object_glows {
            if let Some(cube) = scene.cubes.get_mut(obj_idx) {
                cube.look.glow = glow;
            }
        }
        for &(obj_idx, opacity) in &self.object_opacities {
            if let Some(cube) = scene.cubes.get_mut(obj_idx) {
                cube.look.opacity = opacity.clamp(0.0, 1.0);
            }
        }

        // 7. Apply rotation/scale to placed character/asset root bones, capture interactive
        //    bone bindings for characters, and emit crisp tactical selection rings!
        let mut tactical_decals: Vec<WorldDecal> = Vec::new();
        let mut static_model_decals: Vec<WorldDecal> = Vec::new();
        let mut actors: Vec<PlayableActor> = Vec::new();
        for (start_idx, end_idx, placed, world_pos) in placed_transforms {
            let yaw_rad = placed.ry_deg.to_radians();
            // Every bone turns and grows about the foot of the model, as the `.glb` export does.
            let yaw = Quat::from_rotation_y(yaw_rad);
            let posed = poses.get(&start_idx);
            for idx in start_idx..end_idx {
                let Some(bone) = scene.cubes.get_mut(idx) else {
                    continue;
                };
                let (from_foot, rotation, scale) =
                    match posed.and_then(|posed| posed.bones.get(idx - start_idx)) {
                        Some(pose) => *pose,
                        None => (bone.position - world_pos, bone.rotation, bone.scale),
                    };
                bone.position = world_pos + yaw * (from_foot * placed.scale);
                bone.rotation = yaw * rotation;
                bone.scale = scale * placed.scale;
            }
            let mut carried = Vec::new();
            if let Some((color, hand)) = placed
                .pose
                .as_ref()
                .and_then(|pose| pose.umbrella)
                .zip(posed.and_then(|posed| posed.hand))
            {
                let hand = world_pos + yaw * (hand * placed.scale);
                let first = scene.cubes.len();
                scene.cubes.extend(dress::umbrella(hand, yaw, 0.14, color)?);
                carried.extend(first..scene.cubes.len());
            }
            if placed.is_character {
                let inv_yaw = Quat::from_rotation_y(-yaw_rad);
                let mut bones = Vec::with_capacity(end_idx.saturating_sub(start_idx));
                for idx in (start_idx..end_idx).chain(carried) {
                    if let Some(cube) = scene.cubes.get(idx) {
                        bones.push(ActorBone {
                            cube_idx: idx,
                            local_pos: inv_yaw * (cube.position - world_pos),
                            local_rot: inv_yaw * cube.rotation,
                        });
                    }
                }
                let is_hostile = placed
                    .ring_color
                    .is_some_and(|c| c.r > 0.65 && c.g < 0.45 && c.b < 0.45);
                actors.push(PlayableActor {
                    name: placed.name.clone(),
                    is_ally: !is_hostile,
                    position: world_pos,
                    facing_rad: yaw_rad,
                    y_offset: placed.position.y,
                    on_terrain: placed.on_terrain,
                    ring_color: placed.ring_color,
                    ring_radius: placed.ring_radius,
                    bones,
                    target_pos: None,
                    walk_phase: 0.0,
                });
            }
            if let Some(ring_color) = placed.ring_color {
                let mut ring =
                    WorldDecal::selection_ring(world_pos, placed.ring_radius, ring_color)
                        .with_rotation(Quat::from_rotation_y(yaw_rad));
                ring.half_extents.y = 0.28;
                if placed.is_character {
                    tactical_decals.push(ring);
                } else {
                    static_model_decals.push(ring);
                }
            }
        }
        // If every character had a hostile ring, still allow controlling the first character.
        if !actors.is_empty() && actors.iter().all(|a| !a.is_ally) {
            actors[0].is_ally = true;
        }

        // 8. Bake PBR surfaces and `canvas3d` artwork at the true size of every face, and let
        //    objects that shine light up what is around them.
        self.dress_objects(&mut scene, materials, still)?;

        // 9. Mount all cooked `env_kit` GLBs at exact 1:1 world meters.
        for item in &env_assets_to_mount {
            item.asset
                .mount_in_scene(&mut scene, item.anchor, item.yaw_rad)
                .map_err(|e| {
                    anyhow::anyhow!("failed to mount env_kit GLB '{}': {e}", item.asset.name)
                })?;
        }

        // 9b. Mount declarative micro-clutter & architectural seam dressing (`clutter`).
        if !self.clutter_specs.is_empty()
            && let Some(ter) = terrain.as_ref()
        {
            let default_water_level = self.water.map_or(0.0, |w| w.level);
            for cs in &self.clutter_specs {
                let wl = cs.water_level.unwrap_or(default_water_level);
                let out = scatter_clutter(&cs.spec, ter, wl);
                out.mount_in_scene(&mut scene);
            }
        }

        // 10. Combine env_kit decals + authored decals + tactical character rings.
        scene.decals.extend(env_decals);
        for d in &self.decals {
            let mut decal = d.decal;
            if d.on_terrain
                && let Some(ter) = terrain.as_ref()
            {
                decal.position.y += ter.height_at(decal.position.x, decal.position.z);
            }
            scene.decals.push(decal);
        }
        scene.decals.extend(static_model_decals);
        let base_decals = scene.decals.clone();
        scene.decals.extend(tactical_decals);

        // 11. Simulate Niagara-style particle emitters and emit into `scene.sparks`.
        for em in &self.emitters {
            let mut emitter = em.emitter.clone();
            if em.on_terrain
                && let Some(ter) = terrain.as_ref()
            {
                emitter.origin.y += ter.height_at(emitter.origin.x, emitter.origin.z);
            }
            let mut system = ParticleSystem::new();
            let idx = system.add_emitter(emitter);
            system.burst(idx, em.burst);
            for _ in 0..em.steps {
                system.step(1.0 / 60.0);
            }
            system.emit_sparks(&mut scene.sparks);
        }

        // 12. Wave 2: Bake static scene lightmap (contact AO + 1-bounce GI + canopy shadows)
        //     and extract dynamic L0+L1 SH character probes!
        if let Some(lm_spec) = &self.lightmap {
            let canopies = match (terrain.as_ref(), vegetation.as_ref()) {
                (Some(ter), Some(veg)) => {
                    let chunks = scatter_vegetation(ter, veg);
                    canopy_spheres(&chunks)
                }
                _ => Vec::new(),
            };
            let (lightmap, _stats) =
                bake_scene_lightmap_with_canopies(&scene, &canopies, &lm_spec.config);
            let extracted_probes = extract_character_probes(
                &scene,
                &lightmap,
                lm_spec.probe_grid,
                lm_spec.probe_height,
            );
            scene.probes.extend(extracted_probes);
            scene.lightmap = Some(lightmap);
        }

        // 12b. Mount posed, geared 32-part medieval CRPG heroes & coastal raiders (`place_hero`)
        //      after static lightmap baking so dynamic party members cast live CSM + contact
        //      shadows without baking ghost shadows into the ground, and wire them as playable actors!
        for hero in &self.placed_heroes {
            let mut world_pos = hero.position;
            if hero.on_terrain
                && let Some(ter) = terrain.as_ref()
            {
                world_pos.y += ter.height_at(world_pos.x, world_pos.z);
            }
            let yaw_rad = hero.ry_deg.to_radians();
            let mut spec = GearedCharacterSpec::new(
                hero.name.clone(),
                hero.archetype,
                hero.stance,
                world_pos,
                yaw_rad,
            );
            spec.scale = hero.scale;
            let rig = mount_geared_character(&spec, &mut scene);
            let bones: Vec<ActorBone> = rig
                .base_offsets
                .iter()
                .map(|&(cube_idx, local_pos, local_euler)| ActorBone {
                    cube_idx,
                    local_pos,
                    local_rot: Quat::from_euler(
                        EulerRot::YXZ,
                        local_euler.x,
                        local_euler.y,
                        local_euler.z,
                    ),
                })
                .collect();
            let is_hostile = hero.archetype == HeroArchetype::CoastalRaider
                || hero
                    .ring_color
                    .is_some_and(|c| c.r > 0.65 && c.g < 0.45 && c.b < 0.45);
            actors.push(PlayableActor {
                name: hero.name.clone(),
                is_ally: !is_hostile,
                position: world_pos,
                facing_rad: yaw_rad,
                y_offset: hero.position.y,
                on_terrain: hero.on_terrain,
                ring_color: hero.ring_color,
                ring_radius: hero.ring_radius,
                bones,
                target_pos: None,
                walk_phase: 0.0,
            });
            if let Some(ring_color) = hero.ring_color {
                let mut ring = WorldDecal::selection_ring(world_pos, hero.ring_radius, ring_color)
                    .with_rotation(Quat::from_rotation_y(yaw_rad));
                ring.half_extents.y = 0.28;
                scene.decals.push(ring);
            }
        }
        if !actors.is_empty() && actors.iter().all(|a| !a.is_ally) {
            actors[0].is_ally = true;
        }

        // 13. Let it rain, now that every light is known, and keep the lights that count.
        if let Some(rain) = &self.rain {
            let seconds = frame / self.document.fps().max(1) as f32;
            rain.fall(&mut scene, seconds);
        }
        let camera = scene.camera;
        dress::keep_lights(&mut scene.lights, &camera);

        scene.camera_cut = true;
        Ok(PlayableScene {
            name: self.name.clone(),
            scene,
            default_camera: self.camera,
            actors,
            base_decals,
        })
    }

    /// Export the complete `scene3d` — terrain, water, multi-species vegetation, primitives,
    /// painted surfaces, declarative micro-clutter, 32-part geared `place_hero` characters,
    /// modular `env_kit` architecture/splines/rocks, and placed `character`/`asset` GLBs —
    /// into a single self-contained binary glTF 2.0 (`.glb`) readable by `rndr_motion::Model::read`.
    pub fn to_glb(
        &self,
        frame: f32,
        materials: &BTreeMap<String, MaterialBundle>,
        characters: &BTreeMap<String, CharacterBundle>,
        assets: &BTreeMap<String, AssetBundle>,
    ) -> Result<Vec<u8>> {
        use crate::glb_export::{EmbeddedGlbPlacement, GlbSceneBuilder};

        let CookedEnvKit {
            assets: env_assets,
            terrain,
            vegetation,
            ..
        } = self.cook_env_kit();

        let mut scene = self.document.scene(frame, self.camera);
        self.apply_scene_settings(&mut scene, terrain.clone(), vegetation.clone());

        if let Some(ter) = terrain.as_ref() {
            for &(obj_idx, y_off) in &self.on_terrain_objects {
                if let Some(cube) = scene.cubes.get_mut(obj_idx) {
                    cube.position.y = ter.height_at(cube.position.x, cube.position.z) + y_off;
                }
            }
        }
        for &(obj_idx, glow) in &self.object_glows {
            if let Some(cube) = scene.cubes.get_mut(obj_idx) {
                cube.look.glow = glow;
            }
        }
        for &(obj_idx, opacity) in &self.object_opacities {
            if let Some(cube) = scene.cubes.get_mut(obj_idx) {
                cube.look.opacity = opacity.clamp(0.0, 1.0);
            }
        }

        // Bake surfaces and `canvas3d` artwork onto primitive cubes.
        self.dress_objects(&mut scene, materials, None)?;

        // Mount declarative micro-clutter and 32-part geared heroes into `scene.cubes`.
        if !self.clutter_specs.is_empty()
            && let Some(ter) = terrain.as_ref()
        {
            let default_water_level = self.water.map_or(0.0, |w| w.level);
            for cs in &self.clutter_specs {
                let wl = cs.water_level.unwrap_or(default_water_level);
                let out = scatter_clutter(&cs.spec, ter, wl);
                out.mount_in_scene(&mut scene);
            }
        }
        for hero in &self.placed_heroes {
            let mut world_pos = hero.position;
            if hero.on_terrain
                && let Some(ter) = terrain.as_ref()
            {
                world_pos.y += ter.height_at(world_pos.x, world_pos.z);
            }
            let mut spec = GearedCharacterSpec::new(
                hero.name.clone(),
                hero.archetype,
                hero.stance,
                world_pos,
                hero.ry_deg.to_radians(),
            );
            spec.scale = hero.scale;
            let _ = mount_geared_character(&spec, &mut scene);
        }

        // Compile placed character and asset GLBs once per unique target.
        let mut glb_cache: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut pipeline_cache = PipelineCache::new();
        let mut placed_records: Vec<(String, String, Vec3, Quat, Vec3)> = Vec::new();
        for placed in &self.placed_models {
            let cache_key = format!(
                "{}:{}",
                if placed.is_character { "char" } else { "asset" },
                placed.target
            );
            if !glb_cache.contains_key(&cache_key) {
                let bytes = if placed.is_character {
                    let ch = characters.get(&placed.target).ok_or_else(|| {
                        anyhow::anyhow!(
                            "scene3d '{}' references unknown character '{}'",
                            self.name,
                            placed.target
                        )
                    })?;
                    ch.to_glb()?
                } else {
                    let asset = assets.get(&placed.target).ok_or_else(|| {
                        anyhow::anyhow!(
                            "scene3d '{}' references unknown asset '{}'",
                            self.name,
                            placed.target
                        )
                    })?;
                    let linked_mat = asset.material_ref.as_deref().and_then(|m| materials.get(m));
                    let pbr_hints = linked_mat.map(|m| m.pbr_hints).unwrap_or_default();
                    let compiled = asset.compile_with_pbr(
                        linked_mat.map(|m| &m.stack),
                        pbr_hints,
                        &mut pipeline_cache,
                    )?;
                    compiled.glb_bytes.ok_or_else(|| {
                        anyhow::anyhow!("asset '{}' did not produce GLB bytes", placed.target)
                    })?
                };
                glb_cache.insert(cache_key.clone(), bytes);
            }
            let mut world_pos = placed.position;
            if placed.on_terrain
                && let Some(ter) = terrain.as_ref()
            {
                world_pos.y += ter.height_at(world_pos.x, world_pos.z);
            }
            placed_records.push((
                placed.name.clone(),
                cache_key,
                world_pos,
                Quat::from_rotation_y(placed.ry_deg.to_radians()),
                Vec3::splat(placed.scale),
            ));
        }

        let mut embedded: Vec<EmbeddedGlbPlacement<'_>> =
            Vec::with_capacity(env_assets.len() + placed_records.len());
        for item in &env_assets {
            embedded.push(EmbeddedGlbPlacement {
                name: &item.asset.name,
                glb_bytes: &item.asset.glb_bytes,
                translation: item.anchor,
                rotation: Quat::from_rotation_y(item.yaw_rad),
                scale: Vec3::ONE,
            });
        }
        for (name, key, pos, rot, scale) in &placed_records {
            if let Some(bytes) = glb_cache.get(key) {
                embedded.push(EmbeddedGlbPlacement {
                    name,
                    glb_bytes: bytes,
                    translation: *pos,
                    rotation: *rot,
                    scale: *scale,
                });
            }
        }

        GlbSceneBuilder::export_scene(&self.name, &scene, &embedded)
    }

    /// Everybody in the scene. It takes seconds to make somebody, so they are made at once.
    fn people(
        &self,
        characters: &BTreeMap<String, CharacterBundle>,
    ) -> Result<BTreeMap<String, Arc<Model>>> {
        let wanted: BTreeMap<&str, &CharacterBundle> = (self.placed_models.iter())
            .filter(|placed| placed.is_character)
            .filter_map(|placed| Some((placed.target.as_str(), characters.get(&placed.target)?)))
            .collect();
        let make = |name: &str, who: &CharacterBundle| -> Result<Arc<Model>> {
            let model = Model::read(who.to_glb()?)
                .map_err(|e| anyhow::anyhow!("failed to decode GLB for '{name}': {e}"))?;
            Ok(Arc::new(model))
        };
        std::thread::scope(|scope| {
            let made: Vec<_> = (wanted.iter())
                .map(|(name, who)| (name, scope.spawn(|| make(name, who))))
                .collect();
            made.into_iter()
                .map(|(name, model)| {
                    let model = model
                        .join()
                        .map_err(|_| anyhow::anyhow!("failed to make character '{name}'"))??;
                    Ok((format!("char:{name}"), model))
                })
                .collect()
        })
    }

    /// Bake what objects are made of onto them.
    fn dress_objects(
        &self,
        scene: &mut Scene3d,
        materials: &BTreeMap<String, MaterialBundle>,
        still: Option<u32>,
    ) -> Result<()> {
        let sight = still.map(|high| Sight::new(&scene.camera, self.mirror.as_ref(), high));
        let mut wardrobe = Wardrobe::new(materials, &self.canvases, sight);
        for dress in &self.dressed {
            if let Some(cube) = scene.cubes.get_mut(dress.index) {
                let lights = wardrobe
                    .put_on(dress, cube)
                    .map_err(|e| anyhow::anyhow!("scene3d '{}': {e}", self.name))?;
                scene.lights.extend(lights);
            }
        }
        Ok(())
    }

    fn apply_scene_settings(
        &self,
        scene: &mut Scene3d,
        terrain: Option<Terrain>,
        vegetation: Option<VegetationField>,
    ) {
        if let Some(kind) = self.sky_kind {
            let mut sky = Sky::new(kind);
            if let Some(pal) = self.sky_palette {
                if let Some(top) = pal.top {
                    sky.top = top;
                }
                if let Some(horizon) = pal.horizon {
                    sky.horizon = horizon;
                }
                if let Some(fog) = pal.fog {
                    sky.fog = fog;
                }
            }
            scene.sky = Some(sky);
            scene.light = kind.light();
        }
        if let Some(sun) = self.sun {
            scene.light = sun;
        }
        scene.floor = self.floor;
        if let Some(ssr) = self.ssr_strength {
            scene.ssr_strength = ssr;
        }
        if let Some(ao) = self.ao_strength {
            scene.ao_strength = ao;
        }
        if let Some(exp) = self.exposure {
            scene.exposure = exp;
        }
        if let Some(sp) = self.soft_penumbra {
            scene.soft_penumbra = sp;
        }
        if let Some(cs) = self.contact_shadow_strength {
            scene.contact_shadow_strength = cs;
        }
        if let Some(smr) = self.shadow_map_resolution {
            scene.shadow_map_resolution = smr;
        }
        if let Some(tm) = self.tonemap {
            scene.tonemap = tm;
        }
        let mut post = self.post;
        if let Some(pfx) = self.post_fx {
            if let Some(v) = pfx.vignette {
                post.vignette = v;
            }
            if let Some(v) = pfx.motion_blur {
                post.motion_blur = v;
            }
            if let Some(v) = pfx.chromatic_aberration {
                post.chromatic_aberration = v;
            }
            if let Some(v) = pfx.film_grain {
                post.film_grain = v;
            }
            if let Some(v) = pfx.temperature {
                post.temperature = v;
            }
            if let Some(v) = pfx.tint {
                post.tint = v;
            }
            if let Some(v) = pfx.lift {
                post.lift = v;
            }
            if let Some(v) = pfx.gamma {
                post.gamma = v;
            }
            if let Some(v) = pfx.gain {
                post.gain = v;
            }
            if let Some(v) = pfx.contrast {
                post.contrast = v;
            }
            if let Some(v) = pfx.saturation {
                post.saturation = v;
            }
            if let Some(v) = pfx.dof_focus_distance {
                post.dof_focus_distance = v;
            }
            if let Some(v) = pfx.dof_aperture {
                post.dof_aperture = v;
            }
            if let Some(v) = pfx.dof_max_blur {
                post.dof_max_blur = v;
            }
        }
        scene.post = post;
        scene.terrain = terrain;
        scene.vegetation = vegetation;
        scene.water = self.water;
        scene.fog = self.fog;
        scene.lights = self.lights.clone();
        scene.taa = self.taa;
        scene.volumetrics = self.volumetrics;
        scene.probes = self.probes.clone();
    }
}

fn parse_terrain_layer_preset(s: &str) -> Result<TerrainLayerPreset> {
    Ok(match s {
        "mossy_grass" => TerrainLayerPreset::MossyGrass,
        "sandy_dirt" => TerrainLayerPreset::SandyDirt,
        "cobblestone" => TerrainLayerPreset::Cobblestone,
        "stratified_cliff_rock" => TerrainLayerPreset::StratifiedCliffRock,
        "beach_sand" => TerrainLayerPreset::BeachSand,
        other => bail!("unsupported terrain material layer preset '{other}'"),
    })
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if span.abs() <= 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Initialize terrain heightmap around `base_height` with subtle organic undulation.
fn init_terrain_base_heights(terrain: &mut Terrain, base_height: f32) {
    let res = terrain.resolution.max(2) as usize;
    let size = terrain.size.max(1.0);
    let half = size * 0.5;
    let inv = 1.0 / (res - 1) as f32;
    let amp = terrain.height_scale.max(0.0) * 0.14;
    let phase = (terrain.seed % 1000) as f32 * 0.13;
    let mut heights = Vec::with_capacity(res * res);
    for iz in 0..res {
        let z = -half + (iz as f32 * inv) * size;
        for ix in 0..res {
            let x = -half + (ix as f32 * inv) * size;
            let micro = amp
                * (0.55 * (x * 0.14 + phase).sin() * (z * 0.13 - phase * 0.5).cos()
                    + 0.30 * ((x + z) * 0.24 + phase).cos()
                    + 0.15 * (x * 0.42 - z * 0.31).sin());
            heights.push(base_height + micro);
        }
    }
    terrain.heights = Some(heights);
}

/// Ensure terrain has an explicit mutable height grid (evaluating noise first if needed).
fn ensure_terrain_heights(terrain: &mut Terrain) {
    if terrain.heights.is_some() {
        return;
    }
    // `sculpt_raise` with zero delta is a no-op, so populate via height_at grid directly.
    let res = terrain.resolution.max(2) as usize;
    let size = terrain.size.max(1.0);
    let half = size * 0.5;
    let inv = 1.0 / (res - 1) as f32;
    let mut heights = Vec::with_capacity(res * res);
    for iz in 0..res {
        let z = -half + (iz as f32 * inv) * size;
        for ix in 0..res {
            let x = -half + (ix as f32 * inv) * size;
            heights.push(terrain.height_at(x, z));
        }
    }
    terrain.heights = Some(heights);
}

/// Directional smooth ramp / terrace transition along unit direction `(dx, dz)`.
#[allow(clippy::too_many_arguments)]
fn sculpt_terrain_ramp(
    terrain: &mut Terrain,
    cx: f32,
    cz: f32,
    dx: f32,
    dz: f32,
    span: f32,
    height_to: f32,
    radius: Option<f32>,
) {
    ensure_terrain_heights(terrain);
    let len = dx.hypot(dz).max(1e-5);
    let nx = dx / len;
    let nz = dz / len;
    let half_span = (span.max(0.5)) * 0.5;
    let res = terrain.resolution.max(2) as usize;
    let size = terrain.size.max(1.0);
    let half = size * 0.5;
    let inv = 1.0 / (res - 1) as f32;
    let Some(heights) = terrain.heights.as_mut() else {
        return;
    };
    for iz in 0..res {
        let z = -half + (iz as f32 * inv) * size;
        for ix in 0..res {
            let x = -half + (ix as f32 * inv) * size;
            let rel_x = x - cx;
            let rel_z = z - cz;
            let proj = rel_x * nx + rel_z * nz;
            let mut blend = smoothstep(-half_span, half_span, proj);
            if let Some(r) = radius {
                let perp = (rel_x * (-nz) + rel_z * nx).abs();
                let lat = 1.0 - smoothstep(r * 0.65, r, perp);
                blend *= lat;
            }
            let idx = iz * res + ix;
            heights[idx] = lerp(heights[idx], height_to, blend);
        }
    }
}

/// Organic wave-carved sheer coastal cliff dropping to `height_to` on the `+dir` side.
#[allow(clippy::too_many_arguments)]
fn sculpt_terrain_cliff_drop(
    terrain: &mut Terrain,
    cx: f32,
    cz: f32,
    dx: f32,
    dz: f32,
    span: f32,
    height_to: f32,
    wave_amp: f32,
) {
    ensure_terrain_heights(terrain);
    let len = dx.hypot(dz).max(1e-5);
    let nx = dx / len;
    let nz = dz / len;
    let tx = -nz;
    let tz = nx;
    let half_span = (span.max(0.4)) * 0.5;
    let res = terrain.resolution.max(2) as usize;
    let size = terrain.size.max(1.0);
    let half = size * 0.5;
    let inv = 1.0 / (res - 1) as f32;
    let Some(heights) = terrain.heights.as_mut() else {
        return;
    };
    for iz in 0..res {
        let z = -half + (iz as f32 * inv) * size;
        for ix in 0..res {
            let x = -half + (ix as f32 * inv) * size;
            let rel_x = x - cx;
            let rel_z = z - cz;
            let along = rel_x * tx + rel_z * tz;
            let wave = wave_amp * (along * 0.34).sin() + (wave_amp * 0.44) * (along * 0.72).cos();
            let dist = rel_x * nx + rel_z * nz - wave;
            let drop = smoothstep(-half_span, half_span, dist);
            let idx = iz * res + ix;
            heights[idx] = lerp(heights[idx], height_to, drop);
        }
    }
}

/// Curved tropical sandy cove shoreline: `sd >= 0` rises as golden dry beach,
/// `sd < 0` slopes smoothly through turquoise shallows into `deep_depth`.
#[allow(clippy::too_many_arguments)]
fn sculpt_terrain_cove_shore(
    terrain: &mut Terrain,
    cx: f32,
    cz: f32,
    dx: f32,
    dz: f32,
    wave_amp: f32,
    beach_slope: f32,
    shallow_slope: f32,
    deep_depth: f32,
    max_beach: f32,
) {
    ensure_terrain_heights(terrain);
    let len = dx.hypot(dz).max(1e-5);
    let nx = dx / len;
    let nz = dz / len;
    let res = terrain.resolution.max(2) as usize;
    let size = terrain.size.max(1.0);
    let half = size * 0.5;
    let inv = 1.0 / (res - 1) as f32;
    let Some(heights) = terrain.heights.as_mut() else {
        return;
    };
    for iz in 0..res {
        let z = -half + (iz as f32 * inv) * size;
        for ix in 0..res {
            let x = -half + (ix as f32 * inv) * size;
            let wave = wave_amp * (z * 0.28).sin() + (wave_amp * 0.48) * (x * 0.22).cos();
            let sd = (x - cx) * nx + (z - cz) * nz + wave;
            let h = if sd >= 0.0 {
                (sd * beach_slope).clamp(0.0, max_beach) + 0.08 * (x * 0.35 + z * 0.22).sin()
            } else {
                let d = -sd;
                let shallow = -shallow_slope * d;
                let deep = -1.55 - 0.32 * (d - 6.0).max(0.0);
                let mix_deep = smoothstep(4.2, 8.8, d);
                lerp(shallow, deep, mix_deep).max(deep_depth)
            };
            heights[iz * res + ix] = h;
        }
    }
}

fn collect_xz_points(children: &[Item]) -> Result<Vec<[f32; 2]>> {
    let mut pts = Vec::new();
    for sub in children {
        let Item::Clause { clause, .. } = sub else {
            continue;
        };
        if clause == "point" {
            pts.push([slot_f32(sub, "x")?, slot_f32(sub, "z")?]);
        }
    }
    Ok(pts)
}

fn collect_spline_points(children: &[Item]) -> Result<Vec<Vec3>> {
    let mut pts = Vec::new();
    for sub in children {
        let Item::Clause { clause, .. } = sub else {
            continue;
        };
        if clause == "point" {
            pts.push(Vec3::new(slot_f32(sub, "x")?, 0.0, slot_f32(sub, "z")?));
        }
    }
    Ok(pts)
}

pub fn lower_scene3d(ext: &MirExtension) -> Result<Scene3dBundle> {
    let mut project = Project::new(Document::default());
    if let Some(fps) = prop_u32(&ext.items, "fps") {
        project
            .edit(Edit::SetFps(fps))
            .map_err(|e| anyhow::anyhow!("scene3d '{}' set fps failed: {e:?}", ext.name))?;
    }
    if let Some(frames) = prop_u32(&ext.items, "frames") {
        project
            .edit(Edit::SetLastFrame(frames))
            .map_err(|e| anyhow::anyhow!("scene3d '{}' set frames failed: {e:?}", ext.name))?;
    }
    let sky_kind = if let Some(sky) = prop_str(&ext.items, "sky") {
        let kind = parse_sky_kind(sky)?;
        project
            .edit(Edit::PickSky(Some(kind)))
            .map_err(|e| anyhow::anyhow!("scene3d '{}' set sky failed: {e:?}", ext.name))?;
        Some(kind)
    } else {
        None
    };

    let ssr_strength = prop_f32(&ext.items, "ssr");
    let ao_strength = prop_f32(&ext.items, "ao");
    let exposure = prop_f32(&ext.items, "exposure");
    let soft_penumbra = prop_f32(&ext.items, "soft_penumbra");
    let contact_shadow_strength = prop_f32(&ext.items, "contact_shadow");
    let shadow_map_resolution = prop_u32(&ext.items, "shadow_resolution");
    let tonemap = match prop_str(&ext.items, "tonemap") {
        Some("preserve_sdr") => Some(TonemapMode::PreserveSdr),
        Some("agx") => Some(TonemapMode::AgxFilmic),
        Some("aces") => Some(TonemapMode::AcesFilmic),
        Some(other) => bail!("unsupported tonemap '{other}'"),
        None => None,
    };
    let post = match prop_str(&ext.items, "post") {
        Some("cinematic") => PostProcess::cinematic(),
        Some("vintage") => PostProcess::vintage(),
        _ => PostProcess::neutral(),
    };
    let floor = match prop_str(&ext.items, "floor") {
        Some("none") => Floor::None,
        Some("grid") => Floor::Grid,
        _ => Floor::Plain,
    };

    let mut camera = OrbitCamera::default();
    let mut sky_palette: Option<SkyPaletteOverride> = None;
    let mut sun: Option<Light> = None;
    let mut post_fx: Option<PostFxOverride> = None;
    let mut terrain: Option<Terrain> = None;
    let mut water: Option<WaterSurface> = None;
    let mut vegetation: Option<VegetationField> = None;
    let mut lightmap: Option<SceneLightmapSpec> = None;
    let mut fog: Option<Fog> = None;
    let mut lights: Vec<LocalLight> = Vec::new();
    let mut on_terrain_lights: Vec<(usize, f32)> = Vec::new();
    let mut emitters: Vec<SceneEmitterSpec> = Vec::new();
    let mut decals: Vec<SceneDecalSpec> = Vec::new();
    let mut spline_roads: Vec<SceneSplineRoadSpec> = Vec::new();
    let mut spline_stairs: Vec<SplineStairsSpec> = Vec::new();
    let mut spline_fences: Vec<SplineFenceSpec> = Vec::new();
    let mut spline_docks: Vec<SplineDockSpec> = Vec::new();
    let mut rock_formations: Vec<RockPlacementSpec> = Vec::new();
    let mut thatch_cottages: Vec<ThatchCottagePlacementSpec> = Vec::new();
    let mut timber_structures: Vec<TimberPlacementSpec> = Vec::new();
    let mut stone_ruins: Vec<RuinsPlacementSpec> = Vec::new();
    let mut dressed: Vec<ObjectDress> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut rain: Option<RainSpec> = None;
    let mut mirror: Option<MirrorSpec> = None;
    let mut object_opacities: Vec<(usize, f32)> = Vec::new();
    let mut object_glows: Vec<(usize, f32)> = Vec::new();
    let mut on_terrain_objects: Vec<(usize, f32)> = Vec::new();
    let mut placed_models: Vec<PlacedModelSpec> = Vec::new();
    let mut placed_heroes: Vec<PlacedHeroSpec> = Vec::new();
    let mut clutter_specs: Vec<SceneClutterSpec> = Vec::new();
    let mut keyframes = Vec::new();
    let mut taa: Option<TaaConfig> = None;
    let mut volumetrics: Option<VolumetricAtmosphere> = None;
    let mut probes: Vec<LightProbe> = Vec::new();

    let mut forms: BTreeMap<String, Arc<Form>> = BTreeMap::new();
    let first_object = project.document().objects().len();
    let mut added: Vec<Object> = Vec::new();

    // First pass: capture terrain size if defined so vegetation can use it even if ordered differently.
    let mut terrain_size_hint = 64.0_f32;
    for item in &ext.items {
        if let Item::Clause {
            clause, children, ..
        } = item
            && clause == "terrain"
            && let Some(sz) = prop_f32(children, "size")
        {
            terrain_size_hint = sz;
        }
    }

    for item in &ext.items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        match clause.as_str() {
            "camera" => {
                if let Some(y) = prop_f32(children, "yaw") {
                    camera.yaw = y;
                }
                if let Some(p) = prop_f32(children, "pitch") {
                    camera.pitch = p;
                }
                if let Some(d) = prop_f32(children, "distance") {
                    camera.distance = d;
                }
                if let Some(fov_deg) = prop_f32(children, "fov") {
                    camera.fov_y = fov_deg.to_radians();
                }
                if let Some(oh) = prop_f32(children, "ortho_height") {
                    camera.ortho_height = Some(oh);
                }
                let tx = prop_f32(children, "tx").unwrap_or(camera.target.x);
                let ty = prop_f32(children, "ty").unwrap_or(camera.target.y);
                let tz = prop_f32(children, "tz").unwrap_or(camera.target.z);
                camera.target = Vec3::new(tx, ty, tz);
            }
            "sun" => {
                let mut l = sky_kind.unwrap_or(SkyKind::Day).light();
                let dx = prop_f32(children, "dx").unwrap_or(l.toward.x);
                let dy = prop_f32(children, "dy").unwrap_or(l.toward.y);
                let dz = prop_f32(children, "dz").unwrap_or(l.toward.z);
                let dir = Vec3::new(dx, dy, dz);
                if dir.length_squared() > 1e-6 {
                    l.toward = dir.normalize();
                }
                if let Some(hex) = prop_str(children, "color") {
                    l.color = parse_hex_color(hex)?;
                }
                if let Some(v) = prop_f32(children, "intensity") {
                    l.intensity = v;
                }
                if let Some(v) = prop_f32(children, "ambient") {
                    l.ambient = v;
                }
                if let Some(v) = prop_f32(children, "softness") {
                    l.softness = v;
                }
                sun = Some(l);
            }
            "sky_palette" => {
                let top = match prop_str(children, "top") {
                    Some(hex) => Some(parse_hex_color(hex)?),
                    None => None,
                };
                let horizon = match prop_str(children, "horizon") {
                    Some(hex) => Some(parse_hex_color(hex)?),
                    None => None,
                };
                let fog_val = prop_f32(children, "fog");
                sky_palette = Some(SkyPaletteOverride {
                    top,
                    horizon,
                    fog: fog_val,
                });
            }
            "post_fx" => {
                post_fx = Some(PostFxOverride {
                    vignette: prop_f32(children, "vignette"),
                    contrast: prop_f32(children, "contrast"),
                    saturation: prop_f32(children, "saturation"),
                    dof_focus_distance: prop_f32(children, "dof_focus_distance"),
                    dof_aperture: prop_f32(children, "dof_aperture"),
                    dof_max_blur: prop_f32(children, "dof_max_blur"),
                    motion_blur: prop_f32(children, "motion_blur"),
                    chromatic_aberration: prop_f32(children, "chromatic_aberration"),
                    film_grain: prop_f32(children, "film_grain"),
                    temperature: prop_f32(children, "temperature"),
                    tint: prop_f32(children, "tint"),
                    lift: prop_rgb(children, "lift")?,
                    gamma: prop_rgb(children, "gamma")?,
                    gain: prop_rgb(children, "gain")?,
                });
            }
            "terrain" => {
                let mut t = Terrain::default();
                if let Some(v) = prop_f32(children, "size") {
                    t.size = v;
                }
                if let Some(v) = prop_u32(children, "resolution") {
                    t.resolution = v;
                }
                if let Some(v) = prop_f32(children, "height_scale") {
                    t.height_scale = v;
                }
                if let Some(v) = prop_u32(children, "seed") {
                    t.seed = v;
                }
                if let Some(v) = prop_u32(children, "octaves") {
                    t.octaves = v;
                }
                if let Some(v) = prop_f32(children, "frequency") {
                    t.frequency = v;
                }
                if let Some(hex) = prop_str(children, "grass_color") {
                    t.grass_color = parse_hex_color(hex)?;
                }
                if let Some(hex) = prop_str(children, "rock_color") {
                    t.rock_color = parse_hex_color(hex)?;
                }
                if let Some(hex) = prop_str(children, "snow_color") {
                    t.snow_color = parse_hex_color(hex)?;
                }
                if let Some(v) = prop_f32(children, "snow_height") {
                    t.snow_height = v;
                }
                if let Some(v) = prop_f32(children, "rock_slope") {
                    t.rock_slope = v;
                }
                if let Some(base_h) = prop_f32(children, "base_height") {
                    init_terrain_base_heights(&mut t, base_h);
                }

                // Apply sculpt operations BEFORE initializing terrain materials/splat map
                // so `TerrainSplatMap::from_terrain_rules` sees final sculpted slopes & heights!
                for sub in children {
                    let Item::Clause {
                        clause: sub_clause,
                        children: sub_children,
                        ..
                    } = sub
                    else {
                        continue;
                    };
                    if sub_clause == "sculpt" {
                        let kind = slot_str(sub, "kind")?;
                        let x = slot_f32(sub, "x")?;
                        let z = slot_f32(sub, "z")?;
                        let radius = prop_f32(sub_children, "radius").unwrap_or(6.0);
                        let height = prop_f32(sub_children, "height").unwrap_or(2.0);
                        let strength = prop_f32(sub_children, "strength").unwrap_or(1.0);
                        match kind {
                            "raise" => t.sculpt_raise(x, z, radius, height),
                            "flatten" => t.sculpt_flatten(x, z, radius, height, strength),
                            "smooth" => {
                                let iters = prop_u32(sub_children, "iterations").unwrap_or(1);
                                for _ in 0..iters {
                                    t.sculpt_smooth(x, z, radius, strength);
                                }
                            }
                            "ramp" => {
                                let dx = prop_f32(sub_children, "dx").unwrap_or(0.0);
                                let dz = prop_f32(sub_children, "dz").unwrap_or(-1.0);
                                let span = prop_f32(sub_children, "span").unwrap_or(8.0);
                                let height_to =
                                    prop_f32(sub_children, "height_to").unwrap_or(height);
                                let lat_rad = prop_f32(sub_children, "radius");
                                sculpt_terrain_ramp(&mut t, x, z, dx, dz, span, height_to, lat_rad);
                            }
                            "cliff_drop" => {
                                let dx = prop_f32(sub_children, "dx").unwrap_or(1.0);
                                let dz = prop_f32(sub_children, "dz").unwrap_or(0.0);
                                let span = prop_f32(sub_children, "span").unwrap_or(3.2);
                                let height_to = prop_f32(sub_children, "height_to").unwrap_or(-4.4);
                                let wave_amp = prop_f32(sub_children, "wave_amp").unwrap_or(1.25);
                                sculpt_terrain_cliff_drop(
                                    &mut t, x, z, dx, dz, span, height_to, wave_amp,
                                );
                            }
                            "cove_shore" => {
                                let dx = prop_f32(sub_children, "dx").unwrap_or(0.68);
                                let dz = prop_f32(sub_children, "dz").unwrap_or(-0.73);
                                let wave_amp = prop_f32(sub_children, "wave_amp").unwrap_or(0.72);
                                let beach_slope =
                                    prop_f32(sub_children, "beach_slope").unwrap_or(0.26);
                                let shallow_slope =
                                    prop_f32(sub_children, "shallow_slope").unwrap_or(0.22);
                                let deep_depth =
                                    prop_f32(sub_children, "deep_depth").unwrap_or(-4.15);
                                let max_beach = prop_f32(sub_children, "height").unwrap_or(2.45);
                                sculpt_terrain_cove_shore(
                                    &mut t,
                                    x,
                                    z,
                                    dx,
                                    dz,
                                    wave_amp,
                                    beach_slope,
                                    shallow_slope,
                                    deep_depth,
                                    max_beach,
                                );
                            }
                            other => bail!("unsupported terrain sculpt kind '{other}'"),
                        }
                    }
                }

                // Now process `foliage` and Wave 1 `materials` clauses.
                for sub in children {
                    let Item::Clause {
                        clause: sub_clause,
                        children: sub_children,
                        ..
                    } = sub
                    else {
                        continue;
                    };
                    match sub_clause.as_str() {
                        "foliage" => {
                            let mut f = Foliage::default();
                            if let Some(v) = prop_f32(sub_children, "density") {
                                f.density = v;
                            }
                            if let Some(v) = prop_f32(sub_children, "blade_height") {
                                f.blade_height = v;
                            }
                            if let Some(v) = prop_f32(sub_children, "wind_strength") {
                                f.wind_strength = v;
                            }
                            if let Some(v) = prop_u32(sub_children, "seed") {
                                f.seed = v;
                            }
                            if let Some(hex) = prop_str(sub_children, "color_base") {
                                f.color_base = parse_hex_color(hex)?;
                            }
                            if let Some(hex) = prop_str(sub_children, "color_tip") {
                                f.color_tip = parse_hex_color(hex)?;
                            }
                            t.foliage = Some(f);
                        }
                        "materials" => {
                            let tile_res = prop_u32(sub_children, "tile_resolution").unwrap_or(128);
                            let splat_res =
                                prop_u32(sub_children, "splat_resolution").unwrap_or(256);
                            let mut stack = TerrainMaterialStack::crpg_coastal_village(tile_res);
                            stack.tile_resolution = tile_res;
                            if let Some(v) = prop_f32(sub_children, "blend_sharpness") {
                                stack.blend_sharpness = v;
                            }
                            if let Some(v) = prop_f32(sub_children, "cliff_slope_start") {
                                stack.cliff_slope_start = v;
                            }
                            if let Some(v) = prop_f32(sub_children, "cliff_slope_end") {
                                stack.cliff_slope_end = v;
                            }
                            if let Some(v) = prop_f32(sub_children, "triplanar_sharpness") {
                                stack.triplanar_sharpness = v;
                            }
                            if let Some(v) = prop_f32(sub_children, "parallax_scale") {
                                stack.parallax_scale = v;
                            }
                            if let Some(v) = prop_f32(sub_children, "anti_tiling") {
                                stack.anti_tiling = v;
                            }
                            stack.splat = TerrainSplatMap::from_terrain_rules(&t, splat_res);

                            for msub in sub_children {
                                let Item::Clause {
                                    clause: mc,
                                    children: mch,
                                    ..
                                } = msub
                                else {
                                    continue;
                                };
                                match mc.as_str() {
                                    "layer" => {
                                        let idx = slot_u32(msub, "index")? as usize;
                                        let preset =
                                            parse_terrain_layer_preset(slot_str(msub, "preset")?)?;
                                        let mut layer = TerrainMaterialLayer::from_preset(preset);
                                        if let Some(ts) = prop_f32(mch, "tile_scale") {
                                            layer.tile_scale = ts;
                                        }
                                        if let Some(rs) = prop_f32(mch, "roughness_scale") {
                                            layer.roughness_scale = rs;
                                        }
                                        if idx < stack.layers.len() {
                                            stack.layers[idx] = layer;
                                        }
                                    }
                                    "tint" => {
                                        let idx = slot_u32(msub, "layer")? as usize;
                                        let r = slot_f32(msub, "r")?;
                                        let g = slot_f32(msub, "g")?;
                                        let b = slot_f32(msub, "b")?;
                                        if idx < stack.layers.len() {
                                            stack.layers[idx].tint = [r, g, b];
                                        }
                                    }
                                    "paint_circle" => {
                                        let idx = slot_u32(msub, "layer")? as usize;
                                        let px = slot_f32(msub, "x")?;
                                        let pz = slot_f32(msub, "z")?;
                                        let r = prop_f32(mch, "radius").unwrap_or(4.0);
                                        let falloff = prop_f32(mch, "falloff").unwrap_or(0.35);
                                        let strength = prop_f32(mch, "strength").unwrap_or(0.85);
                                        stack.splat.paint_circle(
                                            t.size,
                                            [px, pz],
                                            r,
                                            falloff,
                                            idx,
                                            strength,
                                        );
                                    }
                                    "paint_road" => {
                                        let idx = slot_u32(msub, "layer")? as usize;
                                        let pts = collect_xz_points(mch)?;
                                        let width = prop_f32(mch, "width").unwrap_or(2.8);
                                        let border = prop_f32(mch, "falloff").unwrap_or(1.1);
                                        stack.splat.paint_polyline_road(
                                            t.size,
                                            &pts,
                                            width * 0.5,
                                            border,
                                            idx,
                                            1,
                                        );
                                    }
                                    _ => {}
                                }
                            }
                            t = t.with_materials(stack);
                        }
                        _ => {}
                    }
                }
                terrain = Some(t);
            }
            "water" => {
                let level = prop_f32(children, "level").unwrap_or(0.0);
                let mut w = match prop_str(children, "preset") {
                    Some("alpine_lake") => WaterSurface::alpine_lake(level),
                    Some("custom") => WaterSurface {
                        level,
                        ..WaterSurface::default()
                    },
                    _ => WaterSurface::tropical_cove(level),
                };
                w.bounds_min = [
                    prop_f32(children, "min_x").unwrap_or(w.bounds_min[0]),
                    prop_f32(children, "min_z").unwrap_or(w.bounds_min[1]),
                ];
                w.bounds_max = [
                    prop_f32(children, "max_x").unwrap_or(w.bounds_max[0]),
                    prop_f32(children, "max_z").unwrap_or(w.bounds_max[1]),
                ];
                if let Some(v) = prop_f32(children, "time") {
                    w.time = v;
                }
                if let Some(v) = prop_f32(children, "wave_amplitude") {
                    w.wave_amplitude = v;
                }
                if let Some(v) = prop_f32(children, "wave_frequency") {
                    w.wave_frequency = v;
                }
                if let Some(v) = prop_f32(children, "wave_speed") {
                    w.wave_speed = v;
                }
                if let Some(hex) = prop_str(children, "shallow_color") {
                    let c = parse_hex_color(hex)?;
                    w.shallow_color = [c.r, c.g, c.b];
                }
                if let Some(hex) = prop_str(children, "deep_color") {
                    let c = parse_hex_color(hex)?;
                    w.deep_color = [c.r, c.g, c.b];
                }
                if let Some(v) = prop_f32(children, "caustics_intensity") {
                    w.caustics_intensity = v;
                }
                if let Some(v) = prop_f32(children, "caustics_scale") {
                    w.caustics_scale = v;
                }
                if let Some(v) = prop_f32(children, "foam_width") {
                    w.foam_width = v;
                }
                if let Some(v) = prop_f32(children, "foam_intensity") {
                    w.foam_intensity = v;
                }
                if let Some(v) = prop_f32(children, "wet_band_height") {
                    w.wet_band_height = v;
                }
                if let Some(v) = prop_f32(children, "wet_darkening") {
                    w.wet_darkening = v;
                }
                if let Some(v) = prop_f32(children, "refraction_strength") {
                    w.refraction_strength = v;
                }
                if let Some(v) = prop_f32(children, "roughness") {
                    w.roughness = v;
                }
                water = Some(w);
            }
            "vegetation" => {
                let seed = prop_u32(children, "seed").unwrap_or(4040);
                let sz = terrain.as_ref().map_or(terrain_size_hint, |t| t.size);
                let mut veg = VegetationField::crpg_coastal_meadow(sz, seed);
                if let Some(v) = prop_f32(children, "wind_time") {
                    veg.wind_time = v;
                }
                if let Some(v) = prop_f32(children, "wind_strength") {
                    veg.wind_strength = v;
                }
                if let Some(v) = prop_f32(children, "transmission_strength") {
                    veg.transmission_strength = v;
                }
                if let Some(v) = prop_u32(children, "max_chunks") {
                    veg.max_resident_chunks = v;
                }
                if let Some(v) = prop_u32(children, "max_instances") {
                    veg.max_resident_instances = v;
                }
                let min_elev = prop_f32(children, "min_elevation");
                let max_elev = prop_f32(children, "max_elevation");
                let tree_min_elev = prop_f32(children, "tree_min_elevation");
                let tree_max_elev = prop_f32(children, "tree_max_elevation");
                let tree_density = prop_f32(children, "tree_density");
                let grass_density = prop_f32(children, "grass_density");
                let wf_density = prop_f32(children, "wildflower_density");
                let fern_density = prop_f32(children, "fern_density");
                let shrub_density = prop_f32(children, "shrub_density");

                for rule in &mut veg.species {
                    match rule.kind {
                        VegetationSpeciesKind::Tree => {
                            if let Some(v) = tree_min_elev.or(min_elev) {
                                rule.min_elevation = v;
                            }
                            if let Some(v) = tree_max_elev.or(max_elev) {
                                rule.max_elevation = v;
                            }
                            if let Some(v) = tree_density {
                                rule.density = v;
                            }
                        }
                        kind => {
                            if let Some(v) = min_elev {
                                rule.min_elevation = v;
                            }
                            if let Some(v) = max_elev {
                                rule.max_elevation = v;
                            }
                            match kind {
                                VegetationSpeciesKind::GrassClump => {
                                    if let Some(v) = grass_density {
                                        rule.density = v;
                                    }
                                }
                                VegetationSpeciesKind::Wildflower => {
                                    if let Some(v) = wf_density {
                                        rule.density = v;
                                    }
                                }
                                VegetationSpeciesKind::Fern => {
                                    if let Some(v) = fern_density {
                                        rule.density = v;
                                    }
                                }
                                VegetationSpeciesKind::Shrub => {
                                    if let Some(v) = shrub_density {
                                        rule.density = v;
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }

                for sub in children {
                    let Item::Clause {
                        clause: sub_c,
                        children: sub_ch,
                        ..
                    } = sub
                    else {
                        continue;
                    };
                    match sub_c.as_str() {
                        "exclude_circle" => {
                            let ex = slot_f32(sub, "x")?;
                            let ez = slot_f32(sub, "z")?;
                            let r = prop_f32(sub_ch, "radius").unwrap_or(3.0);
                            let falloff = prop_f32(sub_ch, "falloff").unwrap_or(0.25);
                            veg.mask.exclude_circle(sz, [ex, ez], r, falloff);
                        }
                        "exclude_road" => {
                            let pts = collect_xz_points(sub_ch)?;
                            let width = prop_f32(sub_ch, "width").unwrap_or(2.4);
                            let falloff = prop_f32(sub_ch, "falloff").unwrap_or(0.8);
                            veg.mask
                                .exclude_polyline_road(sz, &pts, width * 0.5, falloff);
                        }
                        "density_circle" => {
                            let dx = slot_f32(sub, "x")?;
                            let dz = slot_f32(sub, "z")?;
                            let r = prop_f32(sub_ch, "radius").unwrap_or(4.5);
                            let density = prop_f32(sub_ch, "density").unwrap_or(1.0);
                            let falloff = prop_f32(sub_ch, "falloff").unwrap_or(0.5);
                            veg.mask
                                .paint_density_circle(sz, [dx, dz], r, density, falloff);
                        }
                        _ => {}
                    }
                }
                vegetation = Some(veg);
            }
            "lightmap" => {
                let mut cfg = LightmapConfig {
                    resolution: 64,
                    samples_per_texel: 16,
                    ao_radius: 4.5,
                    ao_strength: 0.72,
                    bounce_strength: 0.85,
                    intensity: 1.0,
                    sun_bounce_intensity: 1.25,
                    sky_intensity: 0.48,
                    local_light_bounce: 0.85,
                    denoise_passes: 2,
                    hdr_scale: 4.0,
                    padding: 1.5,
                    seed: 4040,
                };
                if let Some(v) = prop_u32(children, "resolution") {
                    cfg.resolution = v;
                }
                if let Some(v) = prop_u32(children, "samples") {
                    cfg.samples_per_texel = v;
                }
                if let Some(v) = prop_f32(children, "ao_radius") {
                    cfg.ao_radius = v;
                }
                if let Some(v) = prop_f32(children, "ao_strength") {
                    cfg.ao_strength = v;
                }
                if let Some(v) = prop_f32(children, "bounce_strength") {
                    cfg.bounce_strength = v;
                }
                if let Some(v) = prop_f32(children, "intensity") {
                    cfg.intensity = v;
                }
                if let Some(v) = prop_f32(children, "sun_bounce") {
                    cfg.sun_bounce_intensity = v;
                }
                if let Some(v) = prop_f32(children, "sky_intensity") {
                    cfg.sky_intensity = v;
                }
                if let Some(v) = prop_f32(children, "local_light_bounce") {
                    cfg.local_light_bounce = v;
                }
                if let Some(v) = prop_u32(children, "denoise_passes") {
                    cfg.denoise_passes = v;
                }
                if let Some(v) = prop_f32(children, "hdr_scale") {
                    cfg.hdr_scale = v;
                }
                if let Some(v) = prop_f32(children, "padding") {
                    cfg.padding = v;
                }
                if let Some(v) = prop_u32(children, "seed") {
                    cfg.seed = v;
                }
                let gx = prop_u32(children, "probe_grid_x").unwrap_or(3);
                let gz = prop_u32(children, "probe_grid_z").unwrap_or(3);
                let ph = prop_f32(children, "probe_height").unwrap_or(1.35);
                lightmap = Some(SceneLightmapSpec {
                    config: cfg,
                    probe_grid: [gx, gz],
                    probe_height: ph,
                });
            }
            "fog" => {
                let mut f = Fog::default();
                if let Some(v) = prop_f32(children, "density") {
                    f.density = v;
                }
                if let Some(v) = prop_f32(children, "height_falloff") {
                    f.height_falloff = v;
                }
                if let Some(v) = prop_f32(children, "base_height") {
                    f.base_height = v;
                }
                if let Some(v) = prop_f32(children, "inscattering") {
                    f.inscattering = v;
                }
                if let Some(v) = prop_f32(children, "shafts") {
                    f.shafts = v;
                }
                if let Some(hex) = prop_str(children, "color") {
                    f.color = Some(parse_hex_color(hex)?);
                }
                fog = Some(f);
            }
            "light" => {
                let kind = slot_str(item, "kind")?;
                let y_val = slot_f32(item, "y")?;
                let pos = Vec3::new(slot_f32(item, "x")?, y_val, slot_f32(item, "z")?);
                let color = match prop_str(children, "color") {
                    Some(hex) => parse_hex_color(hex)?,
                    None => Color::rgb(1.0, 0.75, 0.45),
                };
                let intensity = prop_f32(children, "intensity").unwrap_or(6.0);
                let range = prop_f32(children, "range").unwrap_or(10.0);
                let mut l = match kind {
                    "point" => LocalLight::point(pos, color, intensity, range),
                    "spot" => {
                        let dir = Vec3::new(
                            prop_f32(children, "dx").unwrap_or(0.0),
                            prop_f32(children, "dy").unwrap_or(-1.0),
                            prop_f32(children, "dz").unwrap_or(0.0),
                        );
                        let inner = prop_f32(children, "inner_cone").unwrap_or(0.35);
                        let outer = prop_f32(children, "outer_cone").unwrap_or(0.75);
                        LocalLight::spot(pos, dir, color, intensity, range, inner, outer)
                    }
                    "area" => {
                        let out = Vec3::new(
                            prop_f32(children, "dx").unwrap_or(0.0),
                            prop_f32(children, "dy").unwrap_or(0.0),
                            prop_f32(children, "dz").unwrap_or(1.0),
                        )
                        .normalize_or(Vec3::Z);
                        // It lights the side that right x up points to.
                        let right = if out.y.abs() > 0.99 {
                            Vec3::X
                        } else {
                            Vec3::Y.cross(out).normalize()
                        };
                        let up = out.cross(right);
                        let width = prop_f32(children, "width").unwrap_or(1.0).max(0.01);
                        let height = prop_f32(children, "height").unwrap_or(1.0).max(0.01);
                        LocalLight::area(pos, right, up, width, height, color, intensity, range)
                    }
                    other => bail!("unsupported light kind '{other}'"),
                };
                if let Some(false) = prop_bool(children, "shadows") {
                    l = l.without_shadows();
                }
                let light_idx = lights.len();
                if prop_bool(children, "on_terrain").unwrap_or(false) {
                    on_terrain_lights.push((light_idx, y_val));
                }
                lights.push(l);
            }
            "emitter" => emitters.push(lower_emitter(item, children)?),
            "decal" => {
                let kind = slot_str(item, "kind")?;
                let pos = Vec3::new(
                    slot_f32(item, "x")?,
                    slot_f32(item, "y")?,
                    slot_f32(item, "z")?,
                );
                let sx = prop_f32(children, "sx").unwrap_or(1.4);
                let sy = prop_f32(children, "sy").unwrap_or(0.6);
                let sz = prop_f32(children, "sz").unwrap_or(1.4);
                let radius = prop_f32(children, "radius").unwrap_or(0.70);
                let color_opt = match prop_str(children, "color") {
                    Some(hex) => Some(parse_hex_color(hex)?),
                    None => None,
                };
                let mut decal = match kind {
                    "dirt" => WorldDecal::dirt(pos, Vec3::new(sx, sy, sz)),
                    "moss" => WorldDecal::moss(pos, Vec3::new(sx, sy, sz)),
                    "wear" => WorldDecal::wear(pos, Vec3::new(sx, sy, sz)),
                    "cracked_stone" => WorldDecal::cracked_stone(pos, Vec3::new(sx, sy, sz)),
                    "puddle" => WorldDecal::puddle(pos, Vec3::new(sx, sy, sz)),
                    "selection_ring" => WorldDecal::selection_ring(
                        pos,
                        radius,
                        color_opt.unwrap_or(Color::rgb(0.22, 0.74, 0.97)),
                    ),
                    "move_marker" => WorldDecal::move_marker(
                        pos,
                        radius,
                        color_opt.unwrap_or(Color::rgb(0.98, 0.80, 0.22)),
                    ),
                    "area_indicator" => WorldDecal::area_indicator(
                        pos,
                        radius,
                        color_opt.unwrap_or(Color::rgb(0.28, 0.80, 0.95)),
                    ),
                    other => bail!("unsupported decal kind '{other}'"),
                };
                if let Some(c) = color_opt {
                    decal = decal.with_color(c);
                }
                // Decals fall along their own -Y, so one for a wall has to be turned to it.
                let onto = match prop_str(children, "facing") {
                    None | Some("up") => Quat::IDENTITY,
                    Some("down") => Quat::from_rotation_x(std::f32::consts::PI),
                    Some("front") => Quat::from_rotation_arc(Vec3::Y, Vec3::Z),
                    Some("back") => Quat::from_rotation_arc(Vec3::Y, Vec3::NEG_Z),
                    Some("left") => Quat::from_rotation_arc(Vec3::Y, Vec3::NEG_X),
                    Some("right") => Quat::from_rotation_arc(Vec3::Y, Vec3::X),
                    Some(other) => bail!("unsupported decal facing '{other}'"),
                };
                let turned = |name: &str| prop_f32(children, name).unwrap_or(0.0).to_radians();
                let own = Quat::from_euler(EulerRot::YXZ, turned("ry"), turned("rx"), turned("rz"));
                decal = decal.with_rotation(onto * own);
                if let Some(v) = prop_f32(children, "opacity") {
                    decal = decal.with_opacity(v);
                }
                if let Some(v) = prop_f32(children, "edge_softness") {
                    decal = decal.with_edge_softness(v);
                }
                if let Some(v) = prop_f32(children, "ring_width") {
                    decal = decal.with_ring_width(v);
                }
                if let Some(v) = prop_f32(children, "phase") {
                    decal = decal.with_phase(v);
                }
                if let Some(p) = prop_i64(children, "priority") {
                    decal = decal.with_priority(p as i32);
                }
                let on_terrain = prop_bool(children, "on_terrain").unwrap_or(false);
                decals.push(SceneDecalSpec { decal, on_terrain });
            }
            "spline_road" => {
                let name = slot_str(item, "name")?;
                let pts = collect_spline_points(children)?;
                let closed = prop_bool(children, "closed").unwrap_or(false);
                let mut spec = SplineRoadSpec::new(name, WorldSpline::new(pts, closed));
                if let Some(v) = prop_f32(children, "width") {
                    spec.width = v;
                }
                if let Some(v) = prop_f32(children, "curb_width") {
                    spec.curb_width = v;
                }
                if let Some(v) = prop_f32(children, "curb_height") {
                    spec.curb_height = v;
                }
                if let Some(v) = prop_f32(children, "crown_height") {
                    spec.crown_height = v;
                }
                if let Some(v) = prop_f32(children, "skirt_depth") {
                    spec.skirt_depth = v;
                }
                if let Some(v) = prop_f32(children, "sample_spacing") {
                    spec.sample_spacing = v;
                }
                if let Some(v) = prop_f32(children, "dirt_border_width") {
                    spec.dirt_border_width = v;
                }
                if let Some(v) = prop_u32(children, "texture_size") {
                    spec.texture_size = v;
                }
                if let Some(v) = prop_u32(children, "seed") {
                    spec.seed = v;
                }
                let apply_splat = prop_bool(children, "apply_splat").unwrap_or(true);
                spline_roads.push(SceneSplineRoadSpec { spec, apply_splat });
            }
            "spline_stairs" => {
                let name = slot_str(item, "name")?;
                let pts = collect_spline_points(children)?;
                let mut spec = SplineStairsSpec::new(name, WorldSpline::new(pts, false));
                if let Some(v) = prop_f32(children, "width") {
                    spec.width = v;
                }
                if let Some(v) = prop_f32(children, "step_rise") {
                    spec.step_rise = v;
                }
                if let Some(v) = prop_f32(children, "step_run") {
                    spec.step_run = v;
                }
                if let Some(v) = prop_f32(children, "nosing_overhang") {
                    spec.nosing_overhang = v;
                }
                if let Some(v) = prop_f32(children, "cheek_wall_width") {
                    spec.cheek_wall_width = v;
                }
                if let Some(v) = prop_f32(children, "cheek_wall_height") {
                    spec.cheek_wall_height = v;
                }
                if let Some(v) = prop_f32(children, "embed_depth") {
                    spec.embed_depth = v;
                }
                if let Some(v) = prop_u32(children, "texture_size") {
                    spec.texture_size = v;
                }
                if let Some(v) = prop_u32(children, "seed") {
                    spec.seed = v;
                }
                spline_stairs.push(spec);
            }
            "spline_fence" => {
                let name = slot_str(item, "name")?;
                let pts = collect_spline_points(children)?;
                let closed = prop_bool(children, "closed").unwrap_or(false);
                let mut spec = SplineFenceSpec::new(name, WorldSpline::new(pts, closed));
                if let Some(v) = prop_f32(children, "post_spacing") {
                    spec.post_spacing = v;
                }
                if let Some(v) = prop_f32(children, "post_height") {
                    spec.post_height = v;
                }
                if let Some(v) = prop_f32(children, "post_width") {
                    spec.post_width = v;
                }
                if let Some(v) = prop_f32(children, "embed_depth") {
                    spec.embed_depth = v;
                }
                if let Some(v) = prop_f32(children, "rail_height_lower") {
                    spec.rail_height_lower = v;
                }
                if let Some(v) = prop_f32(children, "rail_height_upper") {
                    spec.rail_height_upper = v;
                }
                if let Some(v) = prop_f32(children, "rail_thickness") {
                    spec.rail_thickness = v;
                }
                if let (Some(gs), Some(ge)) = (
                    prop_f32(children, "gate_start"),
                    prop_f32(children, "gate_end"),
                ) {
                    spec.gate_ranges = vec![[gs, ge]];
                }
                if let Some(v) = prop_u32(children, "texture_size") {
                    spec.texture_size = v;
                }
                if let Some(v) = prop_u32(children, "seed") {
                    spec.seed = v;
                }
                spline_fences.push(spec);
            }
            "spline_dock" => {
                let name = slot_str(item, "name")?;
                let pts = collect_spline_points(children)?;
                let water_level = prop_f32(children, "water_level").unwrap_or(0.0);
                let mut spec = SplineDockSpec::new(name, WorldSpline::new(pts, false), water_level);
                if let Some(v) = prop_f32(children, "deck_width") {
                    spec.deck_width = v;
                }
                if let Some(v) = prop_f32(children, "deck_elevation") {
                    spec.deck_elevation = v;
                }
                if let Some(v) = prop_f32(children, "piling_spacing") {
                    spec.piling_spacing = v;
                }
                if let Some(v) = prop_f32(children, "piling_diameter") {
                    spec.piling_diameter = v;
                }
                if let Some(v) = prop_f32(children, "plank_width") {
                    spec.plank_width = v;
                }
                if let Some(v) = prop_f32(children, "plank_thickness") {
                    spec.plank_thickness = v;
                }
                if let Some(v) = prop_u32(children, "texture_size") {
                    spec.texture_size = v;
                }
                if let Some(v) = prop_u32(children, "seed") {
                    spec.seed = v;
                }
                spline_docks.push(spec);
            }
            "rock_formation" => {
                let name = slot_str(item, "name")?;
                let x = slot_f32(item, "x")?;
                let z = slot_f32(item, "z")?;
                let seed = prop_u32(children, "seed").unwrap_or(4501);
                let mut spec = RockFormationSpec::new(name, seed);
                spec.extent = Vec3::new(
                    prop_f32(children, "sx").unwrap_or(spec.extent.x),
                    prop_f32(children, "sy").unwrap_or(spec.extent.y),
                    prop_f32(children, "sz").unwrap_or(spec.extent.z),
                );
                if let Some(v) = prop_u32(children, "boulders") {
                    spec.boulder_count = v as usize;
                }
                if let Some(v) = prop_u32(children, "strata") {
                    spec.strata_layers = v as usize;
                }
                if let Some(v) = prop_f32(children, "voxel_size") {
                    spec.voxel_size = v;
                }
                if let Some(v) = prop_f32(children, "smooth_blend") {
                    spec.smooth_blend = v;
                }
                if let Some(v) = prop_f32(children, "moss") {
                    spec.moss_amount = v;
                }
                if let Some(v) = prop_u32(children, "texture_size") {
                    spec.texture_size = v;
                }
                rock_formations.push(RockPlacementSpec {
                    spec,
                    x,
                    z,
                    y: prop_f32(children, "y"),
                    sink: prop_f32(children, "sink").unwrap_or(-0.32),
                    ry_deg: prop_f32(children, "ry").unwrap_or(0.0),
                });
            }
            "thatch_cottage" => {
                let name = slot_str(item, "name")?;
                let x = slot_f32(item, "x")?;
                let z = slot_f32(item, "z")?;
                let seed = prop_u32(children, "seed").unwrap_or(4601);
                let mut spec = ThatchCottageSpec::new(name, seed);
                if let Some(v) = prop_f32(children, "width") {
                    spec.width = v;
                }
                if let Some(v) = prop_f32(children, "depth") {
                    spec.depth = v;
                }
                if let Some(v) = prop_f32(children, "wall_height") {
                    spec.wall_height = v;
                }
                if let Some(v) = prop_f32(children, "plinth_height") {
                    spec.plinth_height = v;
                }
                if let Some(v) = prop_f32(children, "roof_pitch_height") {
                    spec.roof_pitch_height = v;
                }
                if let Some(v) = prop_f32(children, "roof_overhang") {
                    spec.roof_overhang = v;
                }
                if let Some(v) = prop_f32(children, "thatch_thickness") {
                    spec.thatch_thickness = v;
                }
                if let Some(v) = prop_u32(children, "texture_size") {
                    spec.texture_size = v;
                }
                thatch_cottages.push(ThatchCottagePlacementSpec {
                    spec,
                    x,
                    z,
                    y: prop_f32(children, "y"),
                    ry_deg: prop_f32(children, "ry").unwrap_or(0.0),
                    hide_roof: prop_bool(children, "hide_roof").unwrap_or(false),
                });
            }
            "timber_structure" => {
                let name = slot_str(item, "name")?;
                let kind = match slot_str(item, "kind")? {
                    "pergola" => TimberStructureKind::Pergola,
                    "market_stall" => TimberStructureKind::MarketStall,
                    "watchtower" => TimberStructureKind::WatchtowerFrame,
                    other => bail!("unsupported timber_structure kind '{other}'"),
                };
                let x = slot_f32(item, "x")?;
                let z = slot_f32(item, "z")?;
                let seed = prop_u32(children, "seed").unwrap_or(4701);
                let mut spec = TimberStructureSpec::new(name, kind, seed);
                if let Some(v) = prop_f32(children, "width") {
                    spec.width = v;
                }
                if let Some(v) = prop_f32(children, "depth") {
                    spec.depth = v;
                }
                if let Some(v) = prop_f32(children, "height") {
                    spec.height = v;
                }
                if let Some(v) = prop_f32(children, "timber_thickness") {
                    spec.timber_thickness = v;
                }
                if let Some(v) = prop_u32(children, "texture_size") {
                    spec.texture_size = v;
                }
                timber_structures.push(TimberPlacementSpec {
                    spec,
                    x,
                    z,
                    y: prop_f32(children, "y"),
                    ry_deg: prop_f32(children, "ry").unwrap_or(0.0),
                });
            }
            "stone_ruins" => {
                let name = slot_str(item, "name")?;
                let kind = match slot_str(item, "kind")? {
                    "archway" => RuinsKind::Archway,
                    "colonnade" => RuinsKind::BrokenColonnade,
                    "ruined_wall" => RuinsKind::RuinedWall,
                    other => bail!("unsupported stone_ruins kind '{other}'"),
                };
                let x = slot_f32(item, "x")?;
                let z = slot_f32(item, "z")?;
                let seed = prop_u32(children, "seed").unwrap_or(4801);
                let mut spec = StoneRuinsSpec::new(name, kind, seed);
                if let Some(v) = prop_f32(children, "width") {
                    spec.width = v;
                }
                if let Some(v) = prop_f32(children, "height") {
                    spec.height = v;
                }
                if let Some(v) = prop_f32(children, "depth") {
                    spec.depth = v;
                }
                if let Some(v) = prop_f32(children, "weathering") {
                    spec.weathering = v;
                }
                if let Some(v) = prop_u32(children, "texture_size") {
                    spec.texture_size = v;
                }
                stone_ruins.push(RuinsPlacementSpec {
                    spec,
                    x,
                    z,
                    y: prop_f32(children, "y"),
                    ry_deg: prop_f32(children, "ry").unwrap_or(0.0),
                });
            }
            "place_hero" => {
                let name = slot_str(item, "name")?.to_string();
                let archetype = match slot_str(item, "archetype")? {
                    "knight" => HeroArchetype::Knight,
                    "ranger" => HeroArchetype::Ranger,
                    "mage" => HeroArchetype::Mage,
                    "rogue" => HeroArchetype::Rogue,
                    "coastal_raider" => HeroArchetype::CoastalRaider,
                    other => bail!("unsupported hero archetype '{other}'"),
                };
                let stance = match prop_str(children, "stance") {
                    Some("stair_climb") => CharacterStance::StairClimb,
                    Some("combat_ready") => CharacterStance::CombatReady,
                    Some("dock_guard") => CharacterStance::DockGuard,
                    Some("natural_idle") | None => CharacterStance::NaturalIdle,
                    Some(other) => bail!("unsupported hero stance '{other}'"),
                };
                let position = Vec3::new(
                    slot_f32(item, "x")?,
                    slot_f32(item, "y")?,
                    slot_f32(item, "z")?,
                );
                let ry_deg = prop_f32(children, "ry").unwrap_or(0.0);
                let scale = prop_f32(children, "scale").unwrap_or(1.0);
                let ring_color = match prop_str(children, "ring_color") {
                    Some(hex) => Some(parse_hex_color(hex)?),
                    None => None,
                };
                let ring_radius = prop_f32(children, "ring_radius").unwrap_or(0.65);
                let on_terrain = prop_bool(children, "on_terrain").unwrap_or(false);
                placed_heroes.push(PlacedHeroSpec {
                    name,
                    archetype,
                    stance,
                    position,
                    ry_deg,
                    scale,
                    ring_color,
                    ring_radius,
                    on_terrain,
                });
            }
            "clutter" => {
                let seed = u64::from(prop_u32(children, "seed").unwrap_or(404077));
                let water_level = prop_f32(children, "water_level");
                let mut spec = ClutterScatterSpec::new(seed);
                for sub in children {
                    let Item::Clause {
                        clause: sub_clause,
                        children: sub_children,
                        ..
                    } = sub
                    else {
                        continue;
                    };
                    let kinds = parse_clutter_kinds(sub_children)?;
                    match sub_clause.as_str() {
                        "seam" => {
                            let start = Vec2::new(slot_f32(sub, "x0")?, slot_f32(sub, "z0")?);
                            let end = Vec2::new(slot_f32(sub, "x1")?, slot_f32(sub, "z1")?);
                            let offset = prop_f32(sub_children, "offset").unwrap_or(0.4);
                            let density = prop_f32(sub_children, "density").unwrap_or(1.0);
                            spec.zones.push(ClutterZone::WallSeam {
                                start,
                                end,
                                offset,
                                density,
                                kinds: if kinds.is_empty() {
                                    vec![
                                        ClutterPropKind::SeamWeeds,
                                        ClutterPropKind::ScatteredPebbles,
                                    ]
                                } else {
                                    kinds
                                },
                            });
                        }
                        "disc" => {
                            let center = Vec2::new(slot_f32(sub, "x")?, slot_f32(sub, "z")?);
                            let radius = prop_f32(sub_children, "radius").unwrap_or(3.0);
                            let density = prop_f32(sub_children, "density").unwrap_or(0.5);
                            spec.zones.push(ClutterZone::Disc {
                                center,
                                radius,
                                density,
                                kinds: if kinds.is_empty() {
                                    vec![
                                        ClutterPropKind::ScatteredPebbles,
                                        ClutterPropKind::FallenTwigs,
                                    ]
                                } else {
                                    kinds
                                },
                            });
                        }
                        "dock" => {
                            let start = Vec3::new(
                                slot_f32(sub, "x0")?,
                                slot_f32(sub, "y0")?,
                                slot_f32(sub, "z0")?,
                            );
                            let end = Vec3::new(
                                slot_f32(sub, "x1")?,
                                slot_f32(sub, "y1")?,
                                slot_f32(sub, "z1")?,
                            );
                            let half_width = prop_f32(sub_children, "half_width").unwrap_or(1.0);
                            let count = prop_u32(sub_children, "count").unwrap_or(4) as usize;
                            spec.zones.push(ClutterZone::DeckSegment {
                                start,
                                end,
                                half_width,
                                count,
                                kinds: if kinds.is_empty() {
                                    vec![
                                        ClutterPropKind::CoiledRope,
                                        ClutterPropKind::HoopedBarrel,
                                        ClutterPropKind::SupplyCrate,
                                    ]
                                } else {
                                    kinds
                                },
                            });
                        }
                        "seabed" => {
                            let center = Vec2::new(slot_f32(sub, "x")?, slot_f32(sub, "z")?);
                            let radius = prop_f32(sub_children, "radius").unwrap_or(6.0);
                            let min_depth = prop_f32(sub_children, "min_depth").unwrap_or(0.2);
                            let max_depth = prop_f32(sub_children, "max_depth").unwrap_or(1.8);
                            let count = prop_u32(sub_children, "count").unwrap_or(12) as usize;
                            spec.zones.push(ClutterZone::SeabedShallows {
                                center,
                                radius,
                                min_depth,
                                max_depth,
                                count,
                                kinds: if kinds.is_empty() {
                                    vec![
                                        ClutterPropKind::SubmergedPebbles,
                                        ClutterPropKind::SubmergedSeaweed,
                                    ]
                                } else {
                                    kinds
                                },
                            });
                        }
                        _ => {}
                    }
                }
                clutter_specs.push(SceneClutterSpec { spec, water_level });
            }
            "place_character" | "place_asset" => {
                let is_character = clause == "place_character";
                let name = slot_str(item, "name")?.to_string();
                let target =
                    slot_str(item, if is_character { "character" } else { "asset" })?.to_string();
                let position = Vec3::new(
                    slot_f32(item, "x")?,
                    slot_f32(item, "y")?,
                    slot_f32(item, "z")?,
                );
                let ry_deg = prop_f32(children, "ry").unwrap_or(0.0);
                let scale = prop_f32(children, "scale").unwrap_or(1.0);
                let ring_color = match prop_str(children, "ring_color") {
                    Some(hex) => Some(parse_hex_color(hex)?),
                    None => None,
                };
                let ring_radius = prop_f32(children, "ring_radius").unwrap_or(0.65);
                let on_terrain = prop_bool(children, "on_terrain").unwrap_or(false);
                let umbrella = match prop_str(children, "umbrella") {
                    Some(hex) => {
                        let clear = prop_f32(children, "umbrella_opacity").unwrap_or(1.0);
                        Some(parse_hex_color(hex)?.with_alpha(clear.clamp(0.0, 1.0)))
                    }
                    None => None,
                };
                let clip = match prop_str(children, "pose") {
                    Some("rest") => None,
                    Some(clip) => Some(clip.to_owned()),
                    // Nobody stands with their arms out, unless they are asked to.
                    None => is_character.then(|| "idle".to_owned()),
                };
                if clip.is_none() && umbrella.is_some() {
                    bail!("'{name}' needs a pose other than rest to hold an umbrella");
                }
                if !is_character && clip.is_some() {
                    bail!("asset '{name}' has no poses, only characters do");
                }
                let pose = clip.map(|clip| PoseSpec {
                    clip,
                    phase: prop_f32(children, "pose_phase").unwrap_or(0.0),
                    umbrella,
                });
                placed_models.push(PlacedModelSpec {
                    pose,
                    name,
                    target,
                    is_character,
                    position,
                    ry_deg,
                    scale,
                    ring_color,
                    ring_radius,
                    on_terrain,
                });
            }
            "taa" => {
                let mut cfg = TaaConfig::default();
                if let Some(en) = prop_bool(children, "enabled") {
                    cfg.enabled = en;
                }
                if let Some(bf) = prop_f32(children, "blend_factor") {
                    cfg.blend_factor = bf;
                }
                if let Some(vg) = prop_f32(children, "variance_gamma") {
                    cfg.variance_gamma = vg;
                }
                if let Some(js) = prop_f32(children, "jitter_scale") {
                    cfg.jitter_scale = js;
                }
                taa = Some(cfg.sanitized());
            }
            "clouds" => {
                let mut atmo = volumetrics.unwrap_or_default();
                let mut clouds = if prop_str(children, "preset") == Some("golden_hour") {
                    VolumetricAtmosphere::golden_hour_clouds().clouds
                } else {
                    VolumetricClouds {
                        enabled: true,
                        ..VolumetricClouds::default()
                    }
                };
                if let Some(v) = prop_f32(children, "coverage") {
                    clouds.coverage = v;
                }
                if let Some(v) = prop_f32(children, "density") {
                    clouds.density = v;
                }
                if let Some(v) = prop_f32(children, "base_altitude") {
                    clouds.base_altitude = v;
                }
                if let Some(v) = prop_f32(children, "top_altitude") {
                    clouds.top_altitude = v;
                }
                if let Some(v) = prop_f32(children, "detail_scale") {
                    clouds.detail_scale = v;
                }
                if let Some(v) = prop_f32(children, "silver_lining") {
                    clouds.silver_lining = v;
                }
                for (name, tint) in [
                    ("ambient_color", &mut clouds.ambient_tint),
                    ("sun_color", &mut clouds.sun_tint),
                ] {
                    if let Some(hex) = prop_str(children, name) {
                        let c = parse_hex_color(hex)?;
                        *tint = [c.r, c.g, c.b].map(|side| side.powf(2.2));
                    }
                }
                atmo.clouds = clouds;
                volumetrics = Some(atmo);
            }
            "mist" => {
                let mut atmo = volumetrics.unwrap_or_default();
                let mut mist = GroundMist {
                    enabled: true,
                    ..GroundMist::default()
                };
                if let Some(v) = prop_f32(children, "density") {
                    mist.density = v;
                }
                if let Some(v) = prop_f32(children, "base_height") {
                    mist.base_height = v;
                }
                if let Some(v) = prop_f32(children, "ceiling_height") {
                    mist.ceiling_height = v;
                }
                if let Some(v) = prop_f32(children, "turbulence") {
                    mist.turbulence = v;
                }
                if let Some(hex) = prop_str(children, "color") {
                    let c = parse_hex_color(hex)?;
                    mist.color = [c.r, c.g, c.b];
                }
                if let Some(v) = prop_f32(children, "sun_scatter") {
                    mist.sun_scatter = v;
                }
                if let Some(v) = prop_f32(children, "max_distance") {
                    mist.max_distance = v;
                }
                atmo.mist = mist;
                volumetrics = Some(atmo);
            }
            "rain" => {
                rain = Some(RainSpec {
                    drops: prop_u32(children, "drops").unwrap_or(2500),
                    center: [
                        prop_f32(children, "x").unwrap_or(0.0),
                        prop_f32(children, "z").unwrap_or(0.0),
                    ],
                    size: Vec3::new(
                        prop_f32(children, "width").unwrap_or(10.0).max(0.1),
                        prop_f32(children, "height").unwrap_or(8.0).max(0.1),
                        prop_f32(children, "depth").unwrap_or(20.0).max(0.1),
                    ),
                    length: prop_f32(children, "length").unwrap_or(0.28).max(0.005),
                    thickness: prop_f32(children, "thickness").unwrap_or(0.0022).max(5e-4),
                    color: match prop_str(children, "color") {
                        Some(hex) => parse_hex_color(hex)?,
                        None => Color::rgb(0.72, 0.80, 0.92),
                    },
                    opacity: prop_f32(children, "opacity").unwrap_or(0.40),
                    slant: prop_f32(children, "slant").unwrap_or(3.0),
                    splashes: prop_u32(children, "splashes").unwrap_or(260),
                    ground: prop_f32(children, "ground").unwrap_or(0.0),
                    seed: prop_u32(children, "seed").unwrap_or(7),
                });
            }
            "mirror" => {
                mirror = Some(MirrorSpec {
                    level: prop_f32(children, "level").unwrap_or(0.0),
                    strength: prop_f32(children, "strength")
                        .unwrap_or(1.0)
                        .clamp(0.0, 4.0),
                    ripples: prop_f32(children, "ripples")
                        .unwrap_or(0.25)
                        .clamp(0.0, 1.0),
                    max_roughness: prop_f32(children, "max_roughness")
                        .unwrap_or(0.75)
                        .clamp(0.05, 1.0),
                    samples: prop_u32(children, "samples").unwrap_or(32),
                });
            }
            "probe" => {
                let kind = slot_str(item, "kind")?;
                let pos = Vec3::new(
                    prop_f32(children, "x").unwrap_or(0.0),
                    prop_f32(children, "y").unwrap_or(2.0),
                    prop_f32(children, "z").unwrap_or(0.0),
                );
                let half_extents = Vec3::new(
                    prop_f32(children, "sx").unwrap_or(8.0),
                    prop_f32(children, "sy").unwrap_or(5.0),
                    prop_f32(children, "sz").unwrap_or(8.0),
                );
                let sky_rgb = match prop_str(children, "sky_color") {
                    Some(hex) => {
                        let c = parse_hex_color(hex)?;
                        [c.r, c.g, c.b]
                    }
                    None => [0.55, 0.72, 0.95],
                };
                let ground_rgb = match prop_str(children, "ground_color") {
                    Some(hex) => {
                        let c = parse_hex_color(hex)?;
                        [c.r, c.g, c.b]
                    }
                    None => [0.22, 0.20, 0.18],
                };
                let horizon_rgb = match prop_str(children, "horizon_color") {
                    Some(hex) => {
                        let c = parse_hex_color(hex)?;
                        [c.r, c.g, c.b]
                    }
                    None => [0.68, 0.74, 0.80],
                };
                let mut probe = match kind {
                    "sky_ground" => {
                        LightProbe::sky_ground(pos, half_extents, sky_rgb, ground_rgb, horizon_rgb)
                    }
                    "interior_box" => LightProbe::interior_box(
                        pos,
                        half_extents,
                        sky_rgb,
                        ground_rgb,
                        horizon_rgb,
                    ),
                    other => bail!("unsupported probe kind '{other}'"),
                };
                if let Some(v) = prop_f32(children, "intensity") {
                    probe.intensity = v;
                }
                if let Some(v) = prop_f32(children, "specular_intensity") {
                    probe.specular_intensity = v;
                }
                if let Some(p) = prop_i64(children, "priority") {
                    probe.priority = p as i32;
                }
                if let Some(pc) = prop_bool(children, "parallax_correct") {
                    probe.parallax_correct = pc;
                }
                probes.push(probe);
            }
            "object" => {
                let name = slot_str(item, "name")?;
                let shape = match slot_str(item, "kind")? {
                    "cube" => Shape::Cube,
                    "sphere" => Shape::Sphere,
                    "cylinder" => Shape::Cylinder,
                    "plane" => Shape::Plane,
                    // Drawn below, once its corners are known.
                    "outline" => Shape::Cube,
                    other => bail!("unsupported 3D object kind '{other}'"),
                };
                let color = match prop_str(children, "color") {
                    Some(hex) => parse_hex_color(hex)?,
                    None => Color::rgb(0.75, 0.78, 0.85),
                };
                let x = prop_f32(children, "x").unwrap_or(0.0);
                let y = prop_f32(children, "y").unwrap_or(0.0);
                let z = prop_f32(children, "z").unwrap_or(0.0);
                let scale = prop_f32(children, "scale").unwrap_or(1.0);
                let sx = prop_f32(children, "sx").unwrap_or(scale);
                let sy = prop_f32(children, "sy").unwrap_or(scale);
                let sz = prop_f32(children, "sz").unwrap_or(scale);
                let rx = prop_f32(children, "rx").unwrap_or(0.0);
                let ry = prop_f32(children, "ry").unwrap_or(0.0);
                let rz = prop_f32(children, "rz").unwrap_or(0.0);

                let mut size = Vec3::new(sx, sy, sz);
                let mut shape = shape;
                if slot_str(item, "kind")? == "outline" {
                    let form = lower_outline(children)
                        .map_err(|e| anyhow::anyhow!("outline '{name}': {e}"))?;
                    size *= form.size();
                    shape = Shape::Made(shared_form(&mut forms, form));
                } else if let Some(bevel) = prop_f32(children, "bevel").filter(|b| *b > 0.0) {
                    if shape != Shape::Cube {
                        bail!("object '{name}': only a cube can have a bevel");
                    }
                    let form = dress::bevelled_box(size, bevel)
                        .map_err(|e| anyhow::anyhow!("object '{name}': {e}"))?;
                    size = form.size();
                    shape = Shape::Made(shared_form(&mut forms, form));
                }
                let mut obj = Object::new(shape, name, color);
                obj.scale = Track::new(size);
                if rx.abs() > 1e-6 || ry.abs() > 1e-6 || rz.abs() > 1e-6 {
                    obj.rotation = Track::new(Vec3::new(rx, ry, rz));
                }
                if let Some(role) = prop_str(children, "role") {
                    obj.role = parse_role(role)?;
                }
                let mut look = Look::default();
                let mut has_look = false;
                if let Some(m) = prop_f32(children, "metallic") {
                    look.metallic = m.clamp(0.0, 1.0);
                    has_look = true;
                }
                if let Some(r) = prop_f32(children, "roughness") {
                    look.roughness = Some(r.clamp(0.0, 1.0));
                    has_look = true;
                }
                if let Some(g) = prop_f32(children, "glow") {
                    // Over 1 is brighter than white paper, as a lamp is.
                    look.glow = g.clamp(0.0, 1.0);

                    has_look = true;
                }
                if let Some(s) = prop_f32(children, "shine") {
                    look.shine = s.clamp(0.0, 1.0);
                    has_look = true;
                }
                if let Some(cc) = prop_f32(children, "clearcoat") {
                    look.clearcoat = cc.clamp(0.0, 1.0);
                    has_look = true;
                }
                if has_look {
                    obj.look = Some(look);
                }

                let mut pos_keys = vec![Key {
                    frame: 0,
                    value: Vec3::new(x, y, z),
                    ease: Ease::Linear,
                }];
                for sub in children {
                    let Item::Clause { clause: sub_c, .. } = sub else {
                        continue;
                    };
                    if sub_c == "keyframe" {
                        let frame = slot_u32(sub, "frame")?;
                        let kx = slot_f32(sub, "x")?;
                        let ky = slot_f32(sub, "y")?;
                        let kz = slot_f32(sub, "z")?;
                        pos_keys.push(Key {
                            frame,
                            value: Vec3::new(kx, ky, kz),
                            ease: Ease::Smooth,
                        });
                        keyframes.push((name.to_string(), frame, [kx, ky, kz]));
                    }
                }
                pos_keys.sort_by_key(|k| k.frame);
                pos_keys.dedup_by_key(|k| k.frame);
                obj.position = Track::with_keys(pos_keys);

                let obj_idx = first_object + added.len();
                let surface = match (
                    prop_str(children, "surface"),
                    prop_str(children, "material"),
                ) {
                    (Some(preset), _) => Some(ObjectSurface::Preset(preset.to_string())),
                    (None, Some(mat)) => Some(ObjectSurface::Material(mat.to_string())),
                    (None, None) => None,
                };
                let canvas = prop_str(children, "canvas").map(str::to_owned);
                let cast_light = prop_f32(children, "cast_light").map(|intensity| CastLight {
                    intensity: intensity.max(0.0),
                    range: prop_f32(children, "cast_range").unwrap_or(8.0).max(0.1),
                });
                let own_color = matches!(&surface, Some(ObjectSurface::Preset(name))
                    if Procedural::from_name(name).is_some());
                if surface.is_some() {
                    for (set, fix) in [
                        ("color", "use `tint` to colour it"),
                        (
                            "roughness",
                            "use `wetness`, or set it on a layer of the material",
                        ),
                        ("metallic", "set it on a layer of the material"),
                    ] {
                        let works = set == "color" && own_color;
                        if prop_slot(children, set).is_some() && !works {
                            notes.push(format!(
                                "`{set}` does nothing on an object with a surface or material: {fix}"
                            ));
                        }
                    }
                } else if ["texture_size", "tile", "wetness", "grime", "tint"]
                    .iter()
                    .any(|name| prop_slot(children, name).is_some())
                {
                    notes.push(format!(
                        "object '{name}' has no surface or material for `tile`, `wetness`, \
                         `grime`, `tint` or `texture_size` to change"
                    ));
                }
                if surface.is_some() || canvas.is_some() || cast_light.is_some() {
                    dressed.push(ObjectDress {
                        index: obj_idx,
                        surface,
                        options: SurfaceOptions {
                            texture_size: prop_u32(children, "texture_size"),
                            tile: prop_f32(children, "tile").filter(|tile| *tile > 0.0),
                            wetness: prop_f32(children, "wetness").unwrap_or(0.0).clamp(0.0, 1.0),
                            grime: prop_f32(children, "grime").unwrap_or(0.0).clamp(0.0, 1.0),
                            tint: match prop_str(children, "tint") {
                                Some(hex) => Some(parse_hex_color(hex)?),
                                None => None,
                            },
                        },
                        color: prop_str(children, "color").map(|_| color),
                        canvas,
                        canvas_faces: dress::parse_faces(
                            prop_str(children, "canvas_face").unwrap_or("front"),
                        )?,
                        cast_light,
                    });
                }
                if let Some(glow) = prop_f32(children, "glow").filter(|glow| *glow > 1.0) {
                    object_glows.push((obj_idx, glow.min(16.0)));
                }
                if let Some(op) = prop_f32(children, "opacity") {
                    object_opacities.push((obj_idx, op));
                }
                if prop_bool(children, "on_terrain").unwrap_or(false) {
                    on_terrain_objects.push((obj_idx, y));
                }

                added.push(obj);
            }
            _ => {}
        }
    }

    Ok(Scene3dBundle {
        name: ext.name.clone(),
        document: with_objects(project, added, &ext.name)?,
        camera,
        sky_kind,
        sky_palette,
        sun,
        floor,
        ssr_strength,
        ao_strength,
        exposure,
        soft_penumbra,
        contact_shadow_strength,
        shadow_map_resolution,
        tonemap,
        post,
        post_fx,
        terrain,
        water,
        vegetation,
        lightmap,
        fog,
        lights,
        on_terrain_lights,
        emitters,
        decals,
        spline_roads,
        spline_stairs,
        spline_fences,
        spline_docks,
        rock_formations,
        thatch_cottages,
        timber_structures,
        stone_ruins,
        dressed,
        notes,
        rain,
        mirror,
        canvases: Arc::default(),
        object_opacities,
        object_glows,
        on_terrain_objects,
        placed_models,
        placed_heroes,
        clutter_specs,
        keyframes,
        taa,
        volumetrics,
        probes,
    })
}

/// Add `objects` in one step. Every step copies the document, so that it can be undone, and
/// a step for each object takes four times as long for a scene that is twice as large.
fn with_objects(mut project: Project, objects: Vec<Object>, scene: &str) -> Result<Document> {
    let add = |object: &Object| Edit::Add(Box::new(object.clone()));
    let Err(error) = project.edit(Edit::All(objects.iter().map(add).collect())) else {
        return Ok(project.document().clone());
    };
    // Which one was it?
    let refused = objects
        .iter()
        .find_map(|object| Some((object, project.edit(add(object)).err()?)));
    match refused {
        Some((object, error)) => bail!("scene3d '{scene}' object '{}': {error}", object.name),
        None => bail!("scene3d '{scene}' add objects failed: {error}"),
    }
}

/// A shape that is the same as one before is that one, so the engine draws them together.
fn shared_form(forms: &mut BTreeMap<String, Arc<Form>>, form: Form) -> Arc<Form> {
    let key = format!("{form:?}");
    Arc::clone(forms.entry(key).or_insert_with(|| Arc::new(form)))
}

/// An `rgb(r, g, b)` call of plain numbers.
fn prop_rgb(items: &[Item], name: &str) -> Result<Option<[f32; 3]>> {
    let Some(call) = prop_call(items, name) else {
        return Ok(None);
    };
    match call_f32s(call)?[..] {
        [r, g, b] => Ok(Some([r, g, b])),
        _ => bail!("{name} needs three numbers: rgb(r, g, b)"),
    }
}

/// A shape that is drawn corner by corner.
fn lower_outline(items: &[Item]) -> Result<Form> {
    let mut outline = Vec::new();
    let mut holes: BTreeMap<u32, Vec<Corner>> = BTreeMap::new();
    for item in items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        if clause != "corner" && clause != "hole_corner" {
            continue;
        }
        let corner = Corner {
            at: [slot_f32(item, "x")?, slot_f32(item, "y")?],
            round: prop_f32(children, "round").unwrap_or(0.0).clamp(0.0, 1.0),
        };
        if clause == "corner" {
            outline.push(corner);
        } else {
            holes
                .entry(slot_u32(item, "hole")?)
                .or_default()
                .push(corner);
        }
    }
    Form::new(Sketch {
        outline,
        holes: holes.into_values().collect(),
        make: match prop_str(items, "make") {
            Some("lying") => Make::Lying,
            Some("spun") => Make::Spun,
            _ => Make::Standing,
        },
        thick: prop_f32(items, "thickness").unwrap_or(0.1),
        soft: prop_f32(items, "soft").unwrap_or(0.0).clamp(0.0, 1.0),
    })
    .map_err(|e| anyhow::anyhow!("{e}"))
}

fn lower_emitter(item: &Item, children: &[Item]) -> Result<SceneEmitterSpec> {
    let kind = slot_str(item, "kind")?.to_string();
    let origin = Vec3::new(
        slot_f32(item, "x")?,
        slot_f32(item, "y")?,
        slot_f32(item, "z")?,
    );
    let extent = prop_f32(children, "extent");
    let (mut emitter, burst, steps) = match kind.as_str() {
        "fire" => (ParticleEmitter::fire(origin), 24, 60),
        "sparks" => (ParticleEmitter::sparks_shower(origin), 24, 60),
        "smoke" => (ParticleEmitter::smoke(origin), 0, 300),
        "steam" => {
            let mut steam = ParticleEmitter::smoke(origin);
            // Thin, pale, and quick to go.
            for stop in &mut steam.color_over_life.stops {
                let fade = stop.color.a * 0.30;
                stop.color = Color::rgb(0.82, 0.84, 0.88).with_alpha(fade);
            }
            steam.lifetime = [1.6, 3.2];
            steam.rate = 26.0;
            (steam, 0, 300)
        }
        "snow" => {
            let snow = ParticleEmitter::snow(origin, extent.unwrap_or(6.0));
            (snow, 0, 420)
        }
        "magic" => (ParticleEmitter::magic_vortex(origin), 0, 180),
        other => bail!("unsupported emitter kind '{other}'"),
    };
    // What these two did before they could be set.
    if matches!(kind.as_str(), "fire" | "sparks") {
        emitter.rate = 55.0;
    }
    if let Some(v) = prop_f32(children, "rate") {
        emitter.rate = v.max(0.0);
    }
    if let Some(v) = prop_u32(children, "max_particles") {
        emitter.max_particles = v as usize;
    }
    if let Some(v) = prop_f32(children, "lifetime") {
        emitter.lifetime = [v * 0.7, v * 1.3];
    }
    if let Some(v) = prop_f32(children, "speed") {
        emitter.speed = [v * 0.7, v * 1.3];
    }
    if let Some(v) = prop_f32(children, "gravity") {
        emitter.gravity = Vec3::new(0.0, v, 0.0);
    }
    if let Some(v) = prop_f32(children, "drag") {
        emitter.drag = v;
    }
    if let Some(v) = prop_f32(children, "turbulence") {
        emitter.turbulence = v;
    }
    if let Some(v) = prop_f32(children, "glow") {
        emitter.glow = v;
    }
    if let Some(v) = prop_u32(children, "seed") {
        emitter.seed = u64::from(v);
    }
    if let Some(floor) = prop_f32(children, "floor") {
        emitter.floor_y = Some(floor);
    }
    let toward = Vec3::new(
        prop_f32(children, "dx").unwrap_or(0.0),
        prop_f32(children, "dy").unwrap_or(0.0),
        prop_f32(children, "dz").unwrap_or(0.0),
    );
    if toward.length_squared() > 1e-6 {
        emitter.direction = toward.normalize();
    }
    if let Some(v) = extent.filter(|_| kind != "snow") {
        emitter.shape = EmitterShape::Box {
            half_extents: Vec3::new(v, v * 0.1, v),
        };
    }
    if let Some(v) = prop_f32(children, "size") {
        for stop in &mut emitter.size_over_life.stops {
            stop.size *= v;
        }
    }
    let color = match prop_str(children, "color") {
        Some(hex) => Some(parse_hex_color(hex)?),
        None => None,
    };
    let opacity = prop_f32(children, "opacity").unwrap_or(1.0);
    for stop in &mut emitter.color_over_life.stops {
        let alpha = (stop.color.a * opacity).clamp(0.0, 1.0);
        stop.color = color.unwrap_or(stop.color).with_alpha(alpha);
    }
    Ok(SceneEmitterSpec {
        name: slot_str(item, "name")?.to_string(),
        kind,
        emitter,
        burst: prop_u32(children, "burst").unwrap_or(burst),
        steps: prop_u32(children, "steps").unwrap_or(steps),
        on_terrain: prop_bool(children, "on_terrain").unwrap_or(false),
    })
}

fn parse_clutter_kinds(children: &[Item]) -> Result<Vec<ClutterPropKind>> {
    let Some(call) = prop_call(children, "kinds") else {
        return Ok(Vec::new());
    };
    let names = call_strings(call)?;
    let mut out = Vec::with_capacity(names.len());
    for raw in names {
        let kind = ClutterPropKind::from_script_name(&raw).map_err(|e| anyhow::anyhow!("{e}"))?;
        out.push(kind);
    }
    Ok(out)
}

pub fn parse_sky_kind(s: &str) -> Result<SkyKind> {
    Ok(match s {
        "day" => SkyKind::Day,
        "sunset" => SkyKind::Sunset,
        "night" => SkyKind::Night,
        "space" => SkyKind::Space,
        other => bail!("unsupported sky '{other}'"),
    })
}

pub fn parse_role(s: &str) -> Result<Role> {
    Ok(match s {
        "solid" => Role::Solid,
        "scenery" => Role::Scenery,
        "loose" => Role::Loose,
        "coin" => Role::Coin,
        "danger" => Role::Danger,
        "goal" => Role::Goal,
        "checkpoint" => Role::Checkpoint,
        "door" => Role::Door,
        "enemy" => Role::Enemy,
        "hero" => Role::Hero,
        other => bail!("unsupported role '{other}'"),
    })
}
