//! What makes the things of a `scene3d` look real: surfaces baked at their true size, artwork
//! on faces, light that signs throw, bevelled and drawn shapes, rain, and people in motion.

use std::collections::{BTreeMap, HashMap};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use anyhow::{Result, anyhow, bail};
use rndr_core::Color;
use rndr_motion::glam::{Quat, Vec3};
use rndr_motion::{
    Corner, Cube, Edit, Face, Form, LocalLight, Look, Make, MaterialGraph, Model, OrbitCamera,
    PaintCanvas3d, Project, Scene3d, Shape, Sketch,
};
use rndr_pipeline::SmartMask;

use crate::lower::canvas3d::{Artwork, Canvas3dBundle};
use crate::lower::material::MaterialBundle;
use crate::lower::paint::{
    self, FaceArea, Procedural, SurfaceOptions, bake_procedural, chance, mix, smooth,
};
use crate::lower::scene3d::ObjectSurface;

/// How many local lights the engine shades with at once.
pub const MOST_LIGHTS: usize = 32;
const PRESET_TEXELS: u32 = 256;

/// Light that an object throws on what is around it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CastLight {
    pub intensity: f32,
    pub range: f32,
}

/// Everything that is baked onto one object.
#[derive(Debug, Clone)]
pub struct ObjectDress {
    pub index: usize,
    pub surface: Option<ObjectSurface>,
    pub options: SurfaceOptions,
    /// The colour that was written down, if any.
    pub color: Option<Color>,
    pub canvas: Option<String>,
    pub canvas_faces: Vec<Face>,
    pub cast_light: Option<CastLight>,
}

/// Rain that hangs in the air, and the rings where it lands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RainSpec {
    pub drops: u32,
    pub center: [f32; 2],
    /// Width, height and depth in meters.
    pub size: Vec3,
    pub length: f32,
    pub thickness: f32,
    pub color: Color,
    pub opacity: f32,
    pub slant: f32,
    pub splashes: u32,
    pub ground: f32,
    pub seed: u32,
}

/// A mirror in the ground, rendered from below and blurred by how rough the ground is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MirrorSpec {
    pub level: f32,
    pub strength: f32,
    /// How much the water is stirred, from 0 to 1.
    pub ripples: f32,
    /// Ground rougher than this doesn't mirror at all.
    pub max_roughness: f32,
    pub samples: u32,
}

/// How someone placed in a scene stands.
#[derive(Debug, Clone, PartialEq)]
pub struct PoseSpec {
    /// One of the animations of the model.
    pub clip: String,
    /// Where in it, from 0 to 1.
    pub phase: f32,
    pub umbrella: Option<Color>,
}

pub fn parse_faces(name: &str) -> Result<Vec<Face>> {
    Ok(match name {
        "front" => vec![Face::Front],
        "back" => vec![Face::Back],
        "left" => vec![Face::Left],
        "right" => vec![Face::Right],
        "top" => vec![Face::Top],
        "bottom" => vec![Face::Bottom],
        "front_back" => vec![Face::Front, Face::Back],
        "left_right" => vec![Face::Left, Face::Right],
        "sides" => vec![Face::Front, Face::Back, Face::Left, Face::Right],
        "all" => Face::ALL.to_vec(),
        other => bail!("unsupported canvas face '{other}'"),
    })
}

/// Right, up and out, for someone who looks straight at a face.
fn axes(face: Face) -> [Vec3; 3] {
    let (right, up) = match face {
        Face::Front => (Vec3::X, Vec3::Y),
        Face::Back => (Vec3::NEG_X, Vec3::Y),
        Face::Right => (Vec3::NEG_Z, Vec3::Y),
        Face::Left => (Vec3::Z, Vec3::Y),
        Face::Top => (Vec3::X, Vec3::NEG_Z),
        Face::Bottom => (Vec3::X, Vec3::Z),
    };
    [right, up, right.cross(up)]
}

/// The faces that a shape shows, each with its size, where it is and which way it looks.
fn faces_of(cube: &Cube) -> Vec<FaceArea> {
    let size = cube.scale.abs();
    let place = |face: Face, wide: f32, high: f32| {
        let [right, up, out] = axes(face).map(|axis| cube.rotation * axis);
        let middle = cube.position + out * size.dot(axes(face)[2].abs()) * 0.5;
        FaceArea {
            face,
            size: [wide, high],
            origin: [middle.dot(right) - wide * 0.5, -middle.dot(up) - high * 0.5],
            normal: out,
        }
    };
    let flat = |face: Face| {
        let [right, up, _] = axes(face);
        place(face, size.dot(right.abs()), size.dot(up.abs()))
    };
    match &cube.shape {
        Shape::Cube => Face::ALL.map(flat).to_vec(),
        Shape::Plane => vec![flat(Face::Top)],
        Shape::Sphere => vec![place(Face::Front, size.x * PI, size.y * PI * 0.5)],
        Shape::Cylinder => vec![
            place(Face::Front, (size.x + size.z) * 0.5 * PI, size.y),
            flat(Face::Top),
            flat(Face::Bottom),
        ],
        Shape::Made(form) => form
            .faces()
            .iter()
            .map(|face| match face {
                // It goes all the way round.
                Face::Right => {
                    if form.faces().contains(&Face::Front) {
                        place(Face::Right, (size.x + size.y) * 2.0, size.z)
                    } else {
                        place(Face::Right, (size.x + size.z) * 2.0, size.y)
                    }
                }
                Face::Front if form.faces().len() == 1 => {
                    place(Face::Front, (size.x + size.z) * 0.5 * PI, size.y)
                }
                face => flat(*face),
            })
            .collect(),
        Shape::Bone => Vec::new(),
    }
}

/// Whether any layer looks at the geometry it is on.
fn needs_geometry(material: &MaterialBundle) -> bool {
    material.stack.layers.iter().any(|layer| {
        matches!(
            layer.mask,
            SmartMask::ChamferWear { .. }
                | SmartMask::ChippedPaint { .. }
                | SmartMask::RecessGrime { .. }
                | SmartMask::TopDust { .. }
                | SmartMask::SubsurfaceThin { .. }
                | SmartMask::TriplanarNoise { .. }
                | SmartMask::HeightBand { .. }
        )
    })
}

fn preset_graph(preset: &str) -> Result<MaterialGraph> {
    Ok(match preset {
        "cobblestone" => MaterialGraph::cobblestone(),
        "wood_planks" => MaterialGraph::wood_planks(),
        "brick_wall" => MaterialGraph::brick_wall(),
        "rusted_iron" => MaterialGraph::rusted_iron(),
        "brushed_metal" => MaterialGraph::brushed_metal(),
        other => bail!("unsupported surface preset '{other}'"),
    })
}

/// From where a still is taken. What it can't see needs no texture, and what is far away
/// needs only as many texels as it covers pixels: the engine has no mipmaps, so more than
/// that would shimmer.
#[derive(Debug, Clone)]
pub struct Sight {
    /// Every eye, and where it looks. A mirror looks from below the ground.
    eyes: Vec<[Vec3; 2]>,
    /// Pixels that a meter covers at a distance of one.
    pixels: f32,
}

impl Sight {
    pub fn new(camera: &OrbitCamera, mirror: Option<&MirrorSpec>, height: u32) -> Self {
        let (at, target) = (camera.eye(), camera.target);
        let mut eyes = vec![[at, (target - at).normalize_or(Vec3::NEG_Z)]];
        if let Some(mirror) = mirror {
            let [mut at, mut ahead] = eyes[0];
            at.y = 2.0 * mirror.level - at.y;
            ahead.y = -ahead.y;
            eyes.push([at, ahead]);
        }
        let pixels = match camera.ortho_height {
            // Everything is as large as it would be this far away.
            Some(_) => f32::INFINITY,
            None => height as f32 * 0.5 / (camera.fov_y * 0.5).tan(),
        };
        Self { eyes, pixels }
    }

    /// How many texels each meter of a face is worth, or none if it can't be seen.
    fn texels(&self, area: &FaceArea, cube: &Cube) -> Option<f32> {
        if self.pixels.is_infinite() {
            return Some(self.pixels);
        }
        let flat = matches!(cube.shape, Shape::Cube)
            || matches!(cube.shape, Shape::Plane)
            || (matches!(cube.shape, Shape::Made(_)) && area.face != Face::Right);
        let half = cube.scale.abs() * 0.5;
        let [right, up, out] = axes(area.face).map(|axis| cube.rotation * axis);
        let deep = half.dot(axes(area.face)[2].abs());
        let middle = cube.position + out * deep;
        let mut near = f32::INFINITY;
        for [at, ahead] in &self.eyes {
            if !flat {
                let far = (*at - cube.position).length() - half.length();
                near = near.min(far.max(0.2));
                continue;
            }
            let to = *at - middle;
            if to.dot(out) <= 0.0 && !matches!(cube.shape, Shape::Plane) {
                continue;
            }
            let corners = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)]
                .map(|(x, y)| middle + right * (x * area.size[0]) + up * (y * area.size[1]));
            if corners.iter().all(|c| (*c - *at).dot(*ahead) < 0.0) {
                continue;
            }
            let on = |axis: Vec3, size: f32| {
                let along = to.dot(axis);
                along - along.clamp(-size * 0.5, size * 0.5)
            };
            let off = Vec3::new(on(right, area.size[0]), on(up, area.size[1]), to.dot(out));
            near = near.min(off.length().max(0.2));
        }
        // A bit more than a texel for each pixel, as filtering softens.
        near.is_finite().then(|| self.pixels / near * 1.4)
    }
}

/// Up to the next half of an octave, so that things of about a size share a texture.
fn step_up(x: f32) -> f32 {
    ((x.max(1e-6).log2() * 2.0).ceil() * 0.5).exp2()
}

/// Bakes surfaces once and hands them out again.
pub struct Wardrobe<'a> {
    sight: Option<Sight>,
    materials: &'a BTreeMap<String, MaterialBundle>,
    canvases: &'a BTreeMap<String, Canvas3dBundle>,
    drawn: HashMap<String, Arc<Artwork>>,
    painted: HashMap<String, Arc<PaintCanvas3d>>,
}

impl<'a> Wardrobe<'a> {
    pub fn new(
        materials: &'a BTreeMap<String, MaterialBundle>,
        canvases: &'a BTreeMap<String, Canvas3dBundle>,
        sight: Option<Sight>,
    ) -> Self {
        Self {
            sight,
            materials,
            canvases,
            drawn: HashMap::new(),
            painted: HashMap::new(),
        }
    }

    /// Artwork at `share` of its full resolution.
    fn artwork(&mut self, name: &str, share: f32) -> Result<Arc<Artwork>> {
        let key = format!("{name}*{share:.4}");
        if let Some(art) = self.drawn.get(&key) {
            return Ok(Arc::clone(art));
        }
        let canvas = self
            .canvases
            .get(name)
            .ok_or_else(|| anyhow!("unknown canvas3d '{name}'"))?;
        let art = Arc::new(canvas.draw_at(canvas.resolution * share)?);
        self.drawn.insert(key, Arc::clone(&art));
        Ok(art)
    }

    fn material(&self, name: &str) -> Result<&'a MaterialBundle> {
        self.materials
            .get(name)
            .ok_or_else(|| anyhow!("unknown material '{name}'"))
    }

    /// Bake what `dress` says onto `cube`, and return the light it throws.
    pub fn put_on(&mut self, dress: &ObjectDress, cube: &mut Cube) -> Result<Vec<LocalLight>> {
        if let Some(ObjectSurface::Material(name)) = &dress.surface {
            let coat = self.material(name)?.pbr_hints.clearcoat_factor;
            cube.look.clearcoat = cube.look.clearcoat.max(coat);
        }
        let areas = faces_of(cube);
        let thin = cube.scale.abs().min_element();
        for area in &areas {
            let art = dress
                .canvas
                .as_ref()
                .filter(|_| dress.canvas_faces.contains(&area.face) || areas.len() == 1);
            if dress.surface.is_none() && art.is_none() {
                continue;
            }
            let worth = match &self.sight {
                Some(sight) => match sight.texels(area, cube) {
                    Some(worth) => worth,
                    None => continue,
                },
                None => f32::INFINITY,
            };
            let art = art.map(String::as_str);
            let paint = self.paint(dress, cube, area, art, thin, worth)?;
            cube.surface_paint.insert(area.face, paint);
        }
        let Some(cast) = dress.cast_light else {
            return Ok(Vec::new());
        };
        let color = match &dress.canvas {
            Some(name) => self.artwork(name, 0.25)?.mean(),
            None => cube.color,
        };
        let shines: Vec<&FaceArea> = if dress.canvas.is_some() {
            let on = |area: &&FaceArea| dress.canvas_faces.contains(&area.face);
            areas.iter().filter(on).collect()
        } else {
            // The largest side that is seen, and the one behind it.
            let large = |area: &FaceArea| area.size[0] * area.size[1];
            let most = areas.iter().map(large).fold(0.0, f32::max);
            areas.iter().filter(|a| large(a) >= most * 0.99).collect()
        };
        Ok(shines
            .into_iter()
            .map(|area| {
                let [right, up, out] = axes(area.face).map(|axis| cube.rotation * axis);
                let far = cube.scale.abs().dot(axes(area.face)[2].abs()) * 0.5;
                LocalLight::area(
                    cube.position + out * (far + 0.04),
                    right,
                    up,
                    area.size[0],
                    area.size[1],
                    color,
                    cast.intensity,
                    cast.range,
                )
                .without_shadows()
            })
            .collect())
    }

    fn paint(
        &mut self,
        dress: &ObjectDress,
        cube: &Cube,
        area: &FaceArea,
        canvas: Option<&str>,
        thin: f32,
        worth: f32,
    ) -> Result<Arc<PaintCanvas3d>> {
        let mut area = *area;
        let mut options = dress.options;
        let longest = area.size[0].max(area.size[1]);
        if worth.is_finite() {
            let [wide, high] = paint::face_texels(area.size, options.texture_size, paint::DETAIL);
            let own = match (&dress.surface, options.texture_size) {
                (Some(ObjectSurface::Preset(name)), None)
                    if Procedural::from_name(name).is_some() =>
                {
                    wide.max(high)
                }
                (_, set) => set.unwrap_or(PRESET_TEXELS),
            };
            let enough = step_up(worth * longest).clamp(16.0, 4096.0) as u32;
            options.texture_size = Some(own.min(enough));
        }
        let options = &options;
        let share = match canvas.and_then(|name| self.canvases.get(name)) {
            Some(art) => {
                let full = art.resolution * art.width.max(art.height);
                step_up(worth * longest / full.max(1.0)).clamp(1.0 / 64.0, 1.0)
            }
            None => 1.0,
        };
        let (rough, metal) = (cube.look.effective_roughness(), cube.look.metallic);
        // What a texture depends on is what it is kept under.
        let mut key = String::new();
        let sized = match &dress.surface {
            None => false,
            Some(ObjectSurface::Preset(name)) => {
                Procedural::from_name(name).is_some()
                    || options.tile.is_some()
                    || options.wetness > 0.0
                    || options.grime > 0.0
            }
            Some(ObjectSurface::Material(name)) => {
                options.tile.is_some()
                    || options.wetness > 0.0
                    || options.grime > 0.0
                    || needs_geometry(self.material(name)?)
            }
        };
        if sized {
            // Nobody sees where the grain of a small thing starts, so those can share.
            if area.size[0] * area.size[1] < 1.0 {
                let spot = (area.origin[0] * 7.0).round() as i32;
                let which = (chance(spot, (area.origin[1] * 7.0).round() as i32, 3) * 3.99).floor();
                area.origin = [which * 3.7, which * 5.3];
            }
            for value in area.size.into_iter().chain(area.origin) {
                key.push_str(&format!("{:.0},", value * 200.0));
            }
            let n = area.normal;
            key.push_str(&format!("{:.1},{:.1},{:.1};", n.x, n.y, n.z));
        }
        key.push_str(&format!("{:?};{options:?};", dress.surface));
        if let Some(ObjectSurface::Preset(name)) = &dress.surface
            && Procedural::from_name(name).is_some()
        {
            key.push_str(&format!("{:?};", dress.color));
        }
        if let Some(name) = canvas {
            key.push_str(&format!("{name}*{share:.4};{rough:.3};{metal:.3}"));
        }
        if let Some(done) = self.painted.get(&key) {
            return Ok(Arc::clone(done));
        }
        let ball = matches!(cube.shape, Shape::Sphere);
        let under = match &dress.surface {
            None => None,
            Some(ObjectSurface::Preset(name)) => Some(match Procedural::from_name(name) {
                Some(kind) => bake_procedural(kind, &area, dress.color, options),
                None => {
                    let texels = options.texture_size.unwrap_or(PRESET_TEXELS);
                    let baked = preset_graph(name)?
                        .bake(texels, texels)
                        .map_err(|e| anyhow!("failed to bake surface '{name}': {e:?}"))?;
                    if options.tile.is_some() {
                        paint::spread(&baked, &area, options)
                    } else {
                        paint::weathered(baked, &area, options)
                    }
                }
            }),
            Some(ObjectSurface::Material(name)) => {
                let material = self.material(name)?;
                let failed = |e| anyhow!("failed to bake material '{name}': {e:?}");
                let texels = options.texture_size.unwrap_or(PRESET_TEXELS);
                Some(if sized {
                    let size = paint::face_texels(area.size, Some(texels), 0.0);
                    let mut masks = if ball {
                        paint::ball_masks(size, cube.scale.abs().max_element())
                    } else {
                        paint::box_masks(&area, size, thin)
                    };
                    let zoom = 1.0 / options.tile.unwrap_or(1.0).max(0.01);
                    for place in &mut masks.world_position {
                        *place = place.map(|side| side * zoom);
                    }
                    let baked = material
                        .graph
                        .bake_with_geometry(size[0], size[1], &masks)
                        .map_err(failed)?;
                    paint::weathered(baked, &area, options)
                } else {
                    let baked = material.graph.bake(texels, texels).map_err(failed)?;
                    paint::weathered(baked, &area, options)
                })
            }
        };
        let maps = match canvas {
            Some(name) => self.artwork(name, share)?.onto(under, rough, metal),
            None => under.ok_or_else(|| anyhow!("nothing to bake"))?,
        };
        let done = Arc::new(PaintCanvas3d::from_baked(&maps));
        self.painted.insert(key, Arc::clone(&done));
        Ok(done)
    }
}

/// A box whose edges are rounded by `bevel` meters.
pub fn bevelled_box(size: Vec3, bevel: f32) -> Result<Form> {
    let size = size.abs().max(Vec3::splat(0.012));
    let (x, y) = (size.x * 0.5, size.y * 0.5);
    let round = (bevel / x.min(y)).clamp(0.0, 1.0);
    let corner = |x: f32, y: f32| Corner { at: [x, y], round };
    Form::new(Sketch {
        outline: vec![corner(-x, -y), corner(x, -y), corner(x, y), corner(-x, y)],
        holes: Vec::new(),
        make: Make::Standing,
        thick: size.z,
        soft: (bevel / (size.z * 0.5)).clamp(0.0, 1.0),
    })
    .map_err(|e| anyhow!("can't bevel a box of {size}: {e}"))
}

/// Keep the lights that matter most from where the camera is.
pub fn keep_lights(lights: &mut Vec<LocalLight>, camera: &OrbitCamera) -> usize {
    if lights.len() <= MOST_LIGHTS {
        return 0;
    }
    let (eye, target) = (camera.eye(), camera.target);
    let ahead = (target - eye).normalize_or(Vec3::NEG_Z);
    let matters = |light: &LocalLight| {
        let to = light.position - eye;
        let along = to.dot(ahead);
        // What is behind only counts as far as it reaches.
        let behind = if along < -light.range { 0.02 } else { 1.0 };
        let near = to.length().min(light.position.distance(target) + 4.0);
        light.intensity * light.range * behind / (near * near + 20.0)
    };
    let gone = lights.len() - MOST_LIGHTS;
    lights.sort_by(|a, b| matters(b).total_cmp(&matters(a)));
    lights.truncate(MOST_LIGHTS);
    gone
}

/// How much light of which colour there is somewhere in the air.
fn light_at(lights: &[LocalLight], at: Vec3) -> [f32; 3] {
    let mut sum = [0.0; 3];
    for light in lights {
        let far = light.position.distance(at);
        let much = (1.0 - (far / light.range.max(0.1)).powi(4))
            .max(0.0)
            .powi(2);
        let much = light.intensity * much / (far * far + 1.0);
        for (sum, side) in sum
            .iter_mut()
            .zip([light.color.r, light.color.g, light.color.b])
        {
            *sum += side * much;
        }
    }
    sum
}

impl RainSpec {
    /// Hang it in the scene. Drops are only seen where a light is near.
    pub fn fall(&self, scene: &mut Scene3d, at: f32) {
        let eye = scene.camera.eye();
        for drop in 0..self.drops {
            let luck = |what: i32| chance(drop as i32, what, self.seed);
            let fall =
                (luck(1) * self.size.y - at * mix(7.5, 10.0, luck(4))).rem_euclid(self.size.y);
            let place = Vec3::new(
                self.center[0] + (luck(0) - 0.5) * self.size.x,
                self.ground + fall,
                self.center[1] + (luck(2) - 0.5) * self.size.z,
            );
            let far = place.distance(eye);
            if far < 0.6 {
                continue;
            }
            let light = light_at(&scene.lights, place);
            let own = [self.color.r, self.color.g, self.color.b];
            let shade = |side: usize| (own[side] * (0.10 + light[side] * 0.55)).min(1.0);
            let much = light.iter().sum::<f32>() / 3.0;
            // Out of focus and faster past the lens when it is near.
            let near = smooth(0.6, 3.0, far);
            let length = self.length * mix(0.7, 1.35, luck(3));
            let thick = self.thickness * mix(0.7, 1.3, luck(5)) * mix(1.8, 1.0, near);
            scene.cubes.push(Cube {
                shape: Shape::Cube,
                position: place,
                rotation: Quat::from_rotation_z(self.slant.to_radians()),
                scale: Vec3::new(thick, length, thick),
                color: Color::rgb(shade(0), shade(1), shade(2)),
                look: Look {
                    glow: 0.16 + 0.5 * much.min(1.0),
                    opacity: (self.opacity * mix(0.35, 1.0, near) * (0.35 + much).min(1.0))
                        .clamp(0.006, 0.99),
                    roughness: Some(0.3),
                    ..Look::default()
                },
                ..Cube::default()
            });
        }
        let ring = |radius: f32| -> Vec<Corner> {
            (0..20)
                .map(|step| {
                    let angle = step as f32 / 20.0 * TAU;
                    Corner {
                        at: [angle.cos() * radius, angle.sin() * radius],
                        round: 1.0,
                    }
                })
                .collect()
        };
        let Ok(form) = Form::new(Sketch {
            outline: ring(0.5),
            holes: vec![ring(0.46)],
            make: Make::Lying,
            thick: 0.02,
            soft: 0.0,
        }) else {
            return;
        };
        let form = Arc::new(form);
        for splash in 0..self.splashes {
            let luck = |what: i32| chance(splash as i32, what, self.seed ^ 0xabc);
            let place = Vec3::new(
                self.center[0] + (luck(0) - 0.5) * self.size.x,
                self.ground + 0.004,
                self.center[1] + (luck(1) - 0.5) * self.size.z,
            );
            let grown = (luck(2) + at * 2.2).fract();
            let wide = mix(0.02, 0.17, grown);
            let light = light_at(&scene.lights, place + Vec3::Y * 0.3);
            let shade = |side: usize| (0.12 + light[side] * 0.7).min(1.0);
            scene.cubes.push(Cube {
                shape: Shape::Made(Arc::clone(&form)),
                position: place,
                scale: Vec3::new(wide, 0.002, wide),
                color: Color::rgb(shade(0), shade(1), shade(2)),
                look: Look {
                    glow: 0.25,
                    opacity: (0.38 * (1.0 - grown)).max(0.006),
                    roughness: Some(0.1),
                    ..Look::default()
                },
                ..Cube::default()
            });
        }
    }
}

/// Where every bone of a model is when it does something.
#[derive(Debug, Clone)]
pub struct Posed {
    pub bones: Vec<(Vec3, Quat, Vec3)>,
    /// The hand that holds the umbrella up.
    pub hand: Option<Vec3>,
}

impl PoseSpec {
    /// Put `model` in this pose, on the spot.
    pub fn of(&self, model: &Arc<Model>) -> Result<Posed> {
        let named = |clip: &str| clip.eq_ignore_ascii_case(&self.clip);
        let Some(clip) = model.clips().iter().position(|c| named(c.name())) else {
            let known: Vec<&str> = model.clips().iter().map(|clip| clip.name()).collect();
            bail!(
                "unknown pose '{}' (it can: {})",
                self.clip,
                known.join(", ")
            );
        };
        let mut project = Project::default();
        let id = project
            .add_model(Arc::clone(model), "Someone", Vec3::ZERO)
            .map_err(|e| anyhow!("failed to pose a model: {e:?}"))?;
        project
            .edit(Edit::Perform {
                id,
                clip,
                frame: 0,
                repeat: false,
            })
            .map_err(|e| anyhow!("failed to pose a model: {e:?}"))?;
        let document = project.document();
        let long = model.clips()[clip].seconds() * document.fps() as f32;
        let frame = self.phase.rem_euclid(1.0) * long;
        let mut cubes = document.scene(frame, OrbitCamera::default()).cubes;
        let hand = self
            .umbrella
            .and_then(|_| raise(&mut cubes, |at| document.objects()[at].name.as_str()));
        Ok(Posed {
            bones: cubes
                .iter()
                .map(|cube| (cube.position, cube.rotation, cube.scale))
                .collect(),
            hand,
        })
    }
}

/// Bend the right arm so that the hand is in front of the chest, and return where that is.
fn raise<'a>(cubes: &mut [Cube], name: impl Fn(usize) -> &'a str) -> Option<Vec3> {
    let starts = |at: usize| {
        ["RightArm", "RightForeArm", "RightHand"]
            .iter()
            .any(|part| name(at).starts_with(part))
    };
    let arm: Vec<usize> = (0..cubes.len()).filter(|at| starts(*at)).collect();
    let find = |part: &str| arm.iter().copied().find(|at| name(*at) == part);
    let (shoulder, elbow, wrist) = (find("RightArm")?, find("RightForeArm")?, find("RightHand")?);
    for (joint, end, way) in [
        (shoulder, elbow, Vec3::new(-0.25, -0.93, 0.22)),
        (elbow, wrist, Vec3::new(0.3, 0.62, 0.72)),
    ] {
        let from = cubes[joint].position;
        let points = (cubes[end].position - from).normalize_or(Vec3::NEG_Y);
        let bend = Quat::from_rotation_arc(points, way.normalize());
        for at in arm.iter().copied().filter(|at| *at >= joint) {
            let part = &mut cubes[at];
            part.position = from + bend * (part.position - from);
            part.rotation = bend * part.rotation;
        }
    }
    Some(cubes[wrist].position + Vec3::new(0.01, 0.07, 0.02))
}

fn rod(from: Vec3, to: Vec3, thick: f32, color: Color, metallic: f32, roughness: f32) -> Cube {
    let along = to - from;
    Cube {
        shape: Shape::Cylinder,
        position: (from + to) * 0.5,
        rotation: Quat::from_rotation_arc(Vec3::Y, along.normalize_or(Vec3::Y)),
        scale: Vec3::new(thick, along.length(), thick),
        color,
        look: Look {
            metallic,
            roughness: Some(roughness),
            ..Look::default()
        },
        ..Cube::default()
    }
}

/// An umbrella held at `hand`, over someone who looks along `facing`.
pub fn umbrella(hand: Vec3, facing: Quat, lean: f32, color: Color) -> Result<Vec<Cube>> {
    let tilt = facing * Quat::from_rotation_x(lean) * Quat::from_rotation_z(-0.08);
    let up = |high: f32| hand + tilt * (Vec3::Y * high);
    let steel = Color::rgb(0.72, 0.74, 0.77);
    let mut out = vec![
        rod(up(-0.10), up(0.95), 0.014, steel, 1.0, 0.25),
        rod(
            up(-0.14),
            up(0.01),
            0.030,
            Color::rgb(0.12, 0.08, 0.06),
            0.0,
            0.45,
        ),
    ];
    // From the tip to the edge, and back on the inside.
    let edge = |step: f32, wide: f32, high: f32| {
        let turn = step * 1.2;
        Corner {
            at: [(turn.sin() * wide).max(0.0), turn.cos() * high],
            round: 0.8,
        }
    };
    let mut dome: Vec<Corner> = (0..=9).map(|s| edge(s as f32 / 9.0, 0.62, 0.36)).collect();
    dome.extend((0..=7).rev().map(|s| edge(s as f32 / 7.0, 0.612, 0.350)));
    let form = Form::new(Sketch {
        outline: dome,
        holes: Vec::new(),
        make: Make::Spun,
        thick: 0.1,
        soft: 0.0,
    })
    .map_err(|e| anyhow!("umbrella: {e}"))?;
    let size = form.size();
    out.push(Cube {
        shape: Shape::Made(Arc::new(form)),
        position: up(0.93 - size.y * 0.5),
        rotation: tilt,
        scale: size,
        color: Color { a: 1.0, ..color },
        look: Look {
            // Cloth, or the clear vinyl that every convenience store sells.
            opacity: color.a,
            roughness: Some(if color.a < 0.99 { 0.06 } else { 0.38 }),
            clearcoat: 0.55,
            ..Look::default()
        },
        ..Cube::default()
    });
    // Eight ribs under it.
    for rib in 0..8 {
        let turn = Quat::from_rotation_y(rib as f32 / 8.0 * TAU);
        let tip = up(0.90) + tilt * (turn * Vec3::new(0.0, -0.222, 0.575));
        out.push(rod(up(0.905), tip, 0.005, steel, 1.0, 0.35));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_know_their_size_and_place() {
        let wall = Cube {
            position: Vec3::new(5.0, 2.0, 0.0),
            scale: Vec3::new(4.0, 3.0, 0.5),
            ..Cube::default()
        };
        let faces = faces_of(&wall);
        assert_eq!(faces.len(), 6);
        let front = faces.iter().find(|a| a.face == Face::Front).unwrap();
        assert_eq!(front.size, [4.0, 3.0]);
        assert_eq!(front.origin, [3.0, -3.5]);
        let right = faces.iter().find(|a| a.face == Face::Right).unwrap();
        assert_eq!(right.size, [0.5, 3.0]);
        assert_eq!(right.normal, Vec3::X);
    }

    #[test]
    fn bevelled_boxes_keep_their_size() {
        let form = bevelled_box(Vec3::new(0.8, 1.8, 0.7), 0.03).unwrap();
        assert!(form.size().abs_diff_eq(Vec3::new(0.8, 1.8, 0.7), 1e-3));
        assert!(form.soft() > 0.01);
    }

    #[test]
    fn a_crowd_of_lights_keeps_the_near_ones() {
        let light = |z: f32| LocalLight::point(Vec3::new(0.0, 2.0, z), Color::WHITE, 5.0, 8.0);
        let mut lights: Vec<_> = (0..60).map(|at| light(-(at as f32) * 3.0)).collect();
        let camera = OrbitCamera::looking(Vec3::new(0.0, 1.6, 6.0), Vec3::new(0.0, 1.6, 0.0));
        assert_eq!(keep_lights(&mut lights, &camera), 28);
        assert_eq!(lights.len(), MOST_LIGHTS);
        assert!(lights.iter().all(|light| light.position.z > -110.0));
    }
}
