use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_core::Color;
use rndr_motion::glam::Vec3;
use rndr_motion::{
    Document, Ease, Edit, Key, Look, Object, OrbitCamera, Project, Role, Scene3d, Shape, SkyKind,
    Track,
};

use crate::helpers::{parse_hex_color, prop_f32, prop_str, prop_u32, slot_f32, slot_str, slot_u32};

/// A compiled `rndr_motion::Document` with camera defaults and keyframe tracks.
#[derive(Debug, Clone)]
pub struct Scene3dBundle {
    pub name: String,
    pub document: Document,
    pub camera: OrbitCamera,
    pub keyframes: Vec<(String, u32, [f32; 3])>,
}

impl Scene3dBundle {
    /// Evaluate the 3D scene at a given frame index.
    pub fn scene_at(&self, frame: f32) -> Scene3d {
        self.document.scene(frame, self.camera)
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
