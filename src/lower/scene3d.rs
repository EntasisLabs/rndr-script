use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_core::Color;
use rndr_motion::glam::Vec3;
use rndr_motion::{
    Document, Ease, Edit, GroundMist, Key, LightProbe, Look, Object, OrbitCamera, Project, Role,
    Scene3d, Shape, SkyKind, TaaConfig, Track, VolumetricAtmosphere, VolumetricClouds,
};

use crate::helpers::{
    parse_hex_color, prop_bool, prop_f32, prop_i64, prop_str, prop_u32, slot_f32, slot_str,
    slot_u32,
};

/// A compiled `rndr_motion::Document` with camera defaults, keyframe tracks,
/// and Wave 3 rendering quality settings (TAA, local SH probes, volumetric atmosphere).
#[derive(Debug, Clone)]
pub struct Scene3dBundle {
    pub name: String,
    pub document: Document,
    pub camera: OrbitCamera,
    pub keyframes: Vec<(String, u32, [f32; 3])>,
    pub taa: Option<TaaConfig>,
    pub volumetrics: Option<VolumetricAtmosphere>,
    pub probes: Vec<LightProbe>,
}

impl Scene3dBundle {
    /// Evaluate the 3D scene at a given frame index, applying TAA, probes, and volumetrics.
    pub fn scene_at(&self, frame: f32) -> Scene3d {
        let mut scene = self.document.scene(frame, self.camera);
        scene.taa = self.taa;
        scene.volumetrics = self.volumetrics;
        scene.probes = self.probes.clone();
        scene
    }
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
    if let Some(sky) = prop_str(&ext.items, "sky") {
        let kind = parse_sky_kind(sky)?;
        project
            .edit(Edit::PickSky(Some(kind)))
            .map_err(|e| anyhow::anyhow!("scene3d '{}' set sky failed: {e:?}", ext.name))?;
    }

    let mut camera = OrbitCamera::default();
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

                let mut obj = Object::new(shape, name, color);
                obj.scale = Track::new(Vec3::splat(scale));
                if let Some(role) = prop_str(children, "role") {
                    obj.role = parse_role(role)?;
                }
                let mut look = Look::default();
                let mut has_look = false;
                if let Some(m) = prop_f32(children, "metallic") {
                    look.metallic = m;
                    has_look = true;
                }
                if let Some(r) = prop_f32(children, "roughness") {
                    look.roughness = Some(r);
                    has_look = true;
                }
                if let Some(g) = prop_f32(children, "glow") {
                    look.glow = g;
                    has_look = true;
                }
                if has_look {
                    obj.look = Some(look);
                }

                let mut obj_keys = Vec::new();
                for child in children {
                    if let Item::Clause { clause: c, .. } = child
                        && c == "keyframe"
                    {
                        let frame = slot_u32(child, "frame")?;
                        let kx = slot_f32(child, "x")?;
                        let ky = slot_f32(child, "y")?;
                        let kz = slot_f32(child, "z")?;
                        keyframes.push((name.to_string(), frame, [kx, ky, kz]));
                        obj_keys.push(Key {
                            frame,
                            value: Vec3::new(kx, ky, kz),
                            ease: Ease::default(),
                        });
                    }
                }
                obj.position = if obj_keys.is_empty() {
                    Track::new(Vec3::new(x, y, z))
                } else {
                    Track::with_keys(obj_keys)
                };

                project.edit(Edit::Add(Box::new(obj))).map_err(|e| {
                    anyhow::anyhow!("scene3d '{}' add object '{name}' failed: {e:?}", ext.name)
                })?;
            }
            other => bail!("unexpected scene3d clause '{other}'"),
        }
    }

    Ok(Scene3dBundle {
        name: ext.name.clone(),
        document: project.document().clone(),
        camera,
        keyframes,
        taa,
        volumetrics,
        probes,
    })
}

pub fn parse_sky_kind(s: &str) -> Result<SkyKind> {
    match s {
        "day" => Ok(SkyKind::Day),
        "sunset" => Ok(SkyKind::Sunset),
        "night" => Ok(SkyKind::Night),
        "space" => Ok(SkyKind::Space),
        other => bail!("unsupported sky kind '{other}'"),
    }
}

pub fn parse_role(s: &str) -> Result<Role> {
    match s {
        "solid" => Ok(Role::Solid),
        "scenery" => Ok(Role::Scenery),
        "loose" => Ok(Role::Loose),
        "coin" => Ok(Role::Coin),
        "danger" => Ok(Role::Danger),
        "goal" => Ok(Role::Goal),
        "checkpoint" => Ok(Role::Checkpoint),
        "door" => Ok(Role::Door),
        "enemy" => Ok(Role::Enemy),
        "hero" => Ok(Role::Hero),
        other => bail!("unsupported role '{other}'"),
    }
}
