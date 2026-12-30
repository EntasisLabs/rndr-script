use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_core::Color;
use rndr_motion::glam::{Quat, Vec3};
use rndr_motion::{
    Cube, Document, Ease, Edit, Face, Floor, Fog, Foliage, GroundMist, Key, LightProbe, LocalLight,
    Look, MaterialGraph, Model, Object, OrbitCamera, PaintCanvas3d, ParticleEmitter,
    ParticleSystem, PostProcess, Project, Role, Scene3d, Shape, Sky, SkyKind, TaaConfig, Terrain,
    Track, VolumetricAtmosphere, VolumetricClouds,
};
use rndr_pipeline::PipelineCache;

use crate::helpers::{
    parse_hex_color, prop_bool, prop_f32, prop_i64, prop_str, prop_u32, slot_f32, slot_str,
    slot_u32,
};
use crate::lower::asset::AssetBundle;
use crate::lower::character::CharacterBundle;
use crate::lower::material::MaterialBundle;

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
}

/// A particle emitter specification for a `scene3d`.
#[derive(Debug, Clone)]
pub struct SceneEmitterSpec {
    pub name: String,
    pub kind: String,
    pub position: Vec3,
    pub rate: f32,
    pub steps: u32,
}

/// Surface texture assignment for a named object in `scene3d`.
#[derive(Debug, Clone)]
pub enum ObjectSurface {
    Preset(String),
    Material(String),
}

/// A compiled `rndr_motion::Document` with camera defaults, keyframe tracks,
/// terrain + foliage, local lights, particle emitters, PBR surfaces, placed models,
/// and Wave 3 rendering quality settings (TAA, local SH probes, volumetric atmosphere).
#[derive(Debug, Clone)]
pub struct Scene3dBundle {
    pub name: String,
    pub document: Document,
    pub camera: OrbitCamera,
    pub sky_kind: Option<SkyKind>,
    pub floor: Floor,
    pub ssr_strength: Option<f32>,
    pub ao_strength: Option<f32>,
    pub exposure: Option<f32>,
    pub soft_penumbra: Option<f32>,
    pub post: PostProcess,
    pub terrain: Option<Terrain>,
    pub fog: Option<Fog>,
    pub lights: Vec<LocalLight>,
    pub emitters: Vec<SceneEmitterSpec>,
    pub object_surfaces: Vec<(usize, ObjectSurface)>,
    pub placed_models: Vec<PlacedModelSpec>,
    pub keyframes: Vec<(String, u32, [f32; 3])>,
    pub taa: Option<TaaConfig>,
    pub volumetrics: Option<VolumetricAtmosphere>,
    pub probes: Vec<LightProbe>,
}

impl Scene3dBundle {
    /// Evaluate the 3D scene at a given frame index (fast headless evaluation without baking GLB models).
    pub fn scene_at(&self, frame: f32) -> Scene3d {
        let mut scene = self.document.scene(frame, self.camera);
        self.apply_scene_settings(&mut scene);
        scene
    }

    /// Evaluate the complete render-ready 3D scene, baking PBR surface textures,
    /// simulating particle emitters, and placing referenced `character` and `asset` GLBs.
    pub fn build_render_scene(
        &self,
        frame: f32,
        materials: &BTreeMap<String, MaterialBundle>,
        characters: &BTreeMap<String, CharacterBundle>,
        assets: &BTreeMap<String, AssetBundle>,
    ) -> Result<Scene3d> {
        // Start from a project copy so placed GLB models are registered through `Project::add_model`.
        let mut project = Project::new(self.document.clone());
        let mut model_cache: BTreeMap<String, Arc<Model>> = BTreeMap::new();
        let mut pipeline_cache = PipelineCache::new();
        let mut placed_transforms: Vec<(usize, usize, PlacedModelSpec)> = Vec::new();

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
                    let mat_override = asset
                        .material_ref
                        .as_deref()
                        .and_then(|m| materials.get(m))
                        .map(|mb| &mb.stack);
                    let compiled = asset.compile(mat_override, &mut pipeline_cache)?;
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

            let before_len = project.document().objects().len();
            project
                .add_model(model, &placed.name, placed.position)
                .map_err(|e| anyhow::anyhow!("failed to add model '{}': {e:?}", placed.name))?;
            let after_len = project.document().objects().len();
            placed_transforms.push((before_len, after_len, placed.clone()));
        }

        let mut scene = project.document().scene(frame, self.camera);
        self.apply_scene_settings(&mut scene);

        // Apply rotation / scale to placed model root bones and optionally spawn selection rings.
        for (start_idx, end_idx, placed) in placed_transforms {
            if let Some(root_cube) = scene.cubes.get_mut(start_idx) {
                root_cube.rotation = Quat::from_rotation_y(placed.ry_deg.to_radians());
                if (placed.scale - 1.0).abs() > 1e-4 {
                    root_cube.scale *= placed.scale;
                }
            }
            // If there are child bones, adjust only if root scale changed (already inherited via skeleton or root).
            let _ = end_idx;

            if let Some(ring_color) = placed.ring_color {
                let outer = Cube {
                    shape: Shape::Cylinder,
                    position: Vec3::new(
                        placed.position.x,
                        placed.position.y + 0.025,
                        placed.position.z,
                    ),
                    scale: Vec3::new(placed.ring_radius * 2.0, 0.025, placed.ring_radius * 2.0),
                    color: ring_color,
                    look: Look {
                        glow: 0.72,
                        roughness: Some(0.35),
                        ..Look::default()
                    },
                    ..Cube::default()
                };
                scene.cubes.push(outer);
            }
        }

        // Bake PBR surface textures (128x128) and apply them to tagged cubes.
        let mut paint_cache: BTreeMap<String, Arc<PaintCanvas3d>> = BTreeMap::new();
        for (obj_idx, surf) in &self.object_surfaces {
            let paint = match surf {
                ObjectSurface::Preset(preset) => {
                    let key = format!("preset:{preset}");
                    if let Some(p) = paint_cache.get(&key) {
                        Arc::clone(p)
                    } else {
                        let graph = preset_material_graph(preset)?;
                        let baked = graph.bake(128, 128).map_err(|e| {
                            anyhow::anyhow!("failed to bake preset surface '{preset}': {e:?}")
                        })?;
                        let p = Arc::new(PaintCanvas3d::from_baked(&baked));
                        paint_cache.insert(key, Arc::clone(&p));
                        p
                    }
                }
                ObjectSurface::Material(mat_name) => {
                    let key = format!("mat:{mat_name}");
                    if let Some(p) = paint_cache.get(&key) {
                        Arc::clone(p)
                    } else {
                        let mb = materials.get(mat_name).ok_or_else(|| {
                            anyhow::anyhow!(
                                "scene3d '{}' references unknown material '{mat_name}'",
                                self.name
                            )
                        })?;
                        let baked = mb.graph.bake(128, 128).map_err(|e| {
                            anyhow::anyhow!("failed to bake material '{mat_name}': {e:?}")
                        })?;
                        let p = Arc::new(PaintCanvas3d::from_baked(&baked));
                        paint_cache.insert(key, Arc::clone(&p));
                        p
                    }
                }
            };
            if let Some(cube) = scene.cubes.get_mut(*obj_idx) {
                for face in [
                    Face::Front,
                    Face::Back,
                    Face::Left,
                    Face::Right,
                    Face::Top,
                    Face::Bottom,
                ] {
                    cube.surface_paint.insert(face, Arc::clone(&paint));
                }
            }
        }

        // Simulate Niagara-style particle emitters (fire / sparks) and emit into `scene.sparks`.
        if !self.emitters.is_empty() {
            let mut system = ParticleSystem::new();
            let mut max_steps = 60u32;
            for em in &self.emitters {
                max_steps = max_steps.max(em.steps);
                let mut emitter = match em.kind.as_str() {
                    "fire" => ParticleEmitter::fire(em.position),
                    "sparks" => ParticleEmitter::sparks_shower(em.position),
                    other => bail!("unsupported emitter kind '{other}'"),
                };
                emitter.rate = em.rate;
                let idx = system.add_emitter(emitter);
                system.burst(idx, 24);
            }
            for _ in 0..max_steps {
                system.step(1.0 / 60.0);
            }
            system.emit_sparks(&mut scene.sparks);
        }

        Ok(scene)
    }

    fn apply_scene_settings(&self, scene: &mut Scene3d) {
        if let Some(kind) = self.sky_kind {
            scene.sky = Some(Sky::new(kind));
            scene.light = kind.light();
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
        scene.post = self.post;
        scene.terrain = self.terrain.clone();
        scene.fog = self.fog;
        scene.lights = self.lights.clone();
        scene.taa = self.taa;
        scene.volumetrics = self.volumetrics;
        scene.probes = self.probes.clone();
    }
}

fn preset_material_graph(preset: &str) -> Result<MaterialGraph> {
    Ok(match preset {
        "cobblestone" => MaterialGraph::cobblestone(),
        "wood_planks" => MaterialGraph::wood_planks(),
        "brick_wall" => MaterialGraph::brick_wall(),
        "rusted_iron" => MaterialGraph::rusted_iron(),
        "brushed_metal" => MaterialGraph::brushed_metal(),
        other => bail!("unsupported surface preset '{other}'"),
    })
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
    let mut terrain: Option<Terrain> = None;
    let mut fog: Option<Fog> = None;
    let mut lights: Vec<LocalLight> = Vec::new();
    let mut emitters: Vec<SceneEmitterSpec> = Vec::new();
    let mut object_surfaces: Vec<(usize, ObjectSurface)> = Vec::new();
    let mut placed_models: Vec<PlacedModelSpec> = Vec::new();
    let mut keyframes = Vec::new();
    let mut taa: Option<TaaConfig> = None;
    let mut volumetrics: Option<VolumetricAtmosphere> = None;
    let mut probes: Vec<LightProbe> = Vec::new();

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
                let tx = prop_f32(children, "tx").unwrap_or(camera.target.x);
                let ty = prop_f32(children, "ty").unwrap_or(camera.target.y);
                let tz = prop_f32(children, "tz").unwrap_or(camera.target.z);
                camera.target = Vec3::new(tx, ty, tz);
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
                        "sculpt" => {
                            let kind = slot_str(sub, "kind")?;
                            let x = slot_f32(sub, "x")?;
                            let z = slot_f32(sub, "z")?;
                            let radius = prop_f32(sub_children, "radius").unwrap_or(6.0);
                            let height = prop_f32(sub_children, "height").unwrap_or(2.0);
                            let strength = prop_f32(sub_children, "strength").unwrap_or(1.0);
                            match kind {
                                "raise" => t.sculpt_raise(x, z, radius, height),
                                "flatten" => t.sculpt_flatten(x, z, radius, height, strength),
                                other => bail!("unsupported terrain sculpt kind '{other}'"),
                            }
                        }
                        _ => {}
                    }
                }
                terrain = Some(t);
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
                let pos = Vec3::new(
                    slot_f32(item, "x")?,
                    slot_f32(item, "y")?,
                    slot_f32(item, "z")?,
                );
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
                    other => bail!("unsupported light kind '{other}'"),
                };
                if let Some(false) = prop_bool(children, "shadows") {
                    l = l.without_shadows();
                }
                lights.push(l);
            }
            "emitter" => {
                let name = slot_str(item, "name")?.to_string();
                let kind = slot_str(item, "kind")?.to_string();
                let position = Vec3::new(
                    slot_f32(item, "x")?,
                    slot_f32(item, "y")?,
                    slot_f32(item, "z")?,
                );
                let rate = prop_f32(children, "rate").unwrap_or(55.0);
                let steps = prop_u32(children, "steps").unwrap_or(60);
                emitters.push(SceneEmitterSpec {
                    name,
                    kind,
                    position,
                    rate,
                    steps,
                });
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
                let ring_radius = prop_f32(children, "ring_radius").unwrap_or(0.55);
                placed_models.push(PlacedModelSpec {
                    name,
                    target,
                    is_character,
                    position,
                    ry_deg,
                    scale,
                    ring_color,
                    ring_radius,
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

                let mut obj = Object::new(shape, name, color);
                obj.scale = Track::new(Vec3::new(sx, sy, sz));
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

                let obj_idx = project.document().objects().len();
                if let Some(preset) = prop_str(children, "surface") {
                    object_surfaces.push((obj_idx, ObjectSurface::Preset(preset.to_string())));
                } else if let Some(mat) = prop_str(children, "material") {
                    object_surfaces.push((obj_idx, ObjectSurface::Material(mat.to_string())));
                }

                project.edit(Edit::Add(Box::new(obj))).map_err(|e| {
                    anyhow::anyhow!("scene3d '{}' add object failed: {e:?}", ext.name)
                })?;
            }
            _ => {}
        }
    }

    Ok(Scene3dBundle {
        name: ext.name.clone(),
        document: project.document().clone(),
        camera,
        sky_kind,
        floor,
        ssr_strength,
        ao_strength,
        exposure,
        soft_penumbra,
        post,
        terrain,
        fog,
        lights,
        emitters,
        object_surfaces,
        placed_models,
        keyframes,
        taa,
        volumetrics,
        probes,
    })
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
