//! Headless still renders of `scene3d` declarations.
//!
//! The engine draws one frame of a game at a time. A still can take longer, so this lets its
//! temporal anti-aliasing converge, can render larger and scale down, and adds a true mirror
//! to wet ground: the scene is drawn once more from below it, and every pixel of the ground
//! gathers what it reflects with its own roughness and normal.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, anyhow};
use rndr_core::clock::ManualClock;
use rndr_core::{
    Absolute, App, Color, EffectSlot, Input, Layout, Size, Viewport as WindowArea, set_parent,
};
use rndr_motion::glam::{Mat3, Quat, Vec3};
use rndr_motion::{
    BakedPbrMaps, Cube, Face, Floor, Fog, Light, Look, PaintCanvas3d, PostProcess, Scene3d, Shape,
    SharedScene, TonemapMode, ViewMode, Viewport,
};
use rndr_render::{Exporter, GpuEffects, RgbaImage};

use crate::lower::dress::MirrorSpec;
use crate::lower::paint::{chance, mix, noise, smooth};

/// How much work goes into a still.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quality {
    /// Frames that temporal anti-aliasing blends. The engine jitters over 16.
    pub passes: u32,
    /// Render this many times as wide and high, and scale down.
    pub supersample: u32,
}

impl Default for Quality {
    fn default() -> Self {
        Self {
            passes: 16,
            supersample: 1,
        }
    }
}

/// The engine multiplies glow by this.
const GLOW: f32 = 3.2;
/// Stops that the mirrored view is darkened by, so lamps don't clip.
const MIRROR_EV: f32 = -3.0;
/// Fog that tells distance in the mirrored view.
const DEPTH_FOG: f32 = 0.03;

/// Draw `scene` and read it back.
pub fn still(
    exporter: &mut Exporter,
    name: &str,
    scene: Scene3d,
    mirror: Option<MirrorSpec>,
    [width, height]: [u32; 2],
    quality: Quality,
) -> Result<RgbaImage> {
    let mut scene = scene;
    let mut studio = Studio::new(exporter, name);
    let times = quality.supersample.clamp(1, 4);
    if let Some(mirror) = mirror.filter(|mirror| mirror.strength > 0.0)
        && scene.camera.ortho_height.is_none()
    {
        // It takes the place of what the engine finds in screen space, which ends at the
        // edges of the picture.
        scene.ssr_strength = 0.0;
        let light = reflect(&mut studio, &scene, mirror, [width, height], quality)?;
        scene.cubes.extend(light);
    }
    // The engine measures this blur in pixels, of which there are more now.
    scene.post.dof_max_blur *= times as f32;
    let image = studio.frames(scene, [width * times, height * times], quality.passes)?;
    Ok(if times > 1 {
        shrink(&image, [width, height])
    } else {
        image
    })
}

/// A window that nobody sees. The engine keeps what it uploaded for as long as it is open,
/// so looking at a scene in several ways costs little more than looking at it once.
struct Studio<'a> {
    exporter: &'a mut Exporter,
    name: &'a str,
    app: App,
    clock: Arc<ManualClock>,
    scene: SharedScene,
}

impl<'a> Studio<'a> {
    fn new(exporter: &'a mut Exporter, name: &'a str) -> Self {
        const VIEWPORT_ID: u64 = 1;

        let scene = SharedScene::default();
        let mut app = App::new();
        let clock = Arc::new(ManualClock::new());
        app.set_clock(Arc::clone(&clock) as Arc<dyn rndr_core::clock::Clock>);
        let world = app.world_mut();
        let mut effects = GpuEffects::new();
        effects.insert(VIEWPORT_ID, Viewport::new(Arc::clone(&scene)));
        world.insert_resource(effects);

        let fill = || Layout {
            width: Size::Fill,
            height: Size::Fill,
            ..Layout::column()
        };
        let root = world.spawn((fill(), Color::rgb(0.05, 0.05, 0.08)));
        let view = world.spawn((
            fill(),
            Absolute::fill(0.0),
            EffectSlot::new(VIEWPORT_ID).animated(),
        ));
        set_parent(world, view, root);
        Self {
            exporter,
            name,
            app,
            clock,
            scene,
        }
    }

    fn frames(
        &mut self,
        scene: Scene3d,
        [width, height]: [u32; 2],
        passes: u32,
    ) -> Result<RgbaImage> {
        let smooth = scene.taa.as_ref().is_some_and(|taa| taa.enabled);
        *self.scene.lock().expect("scene") = scene;
        let area = WindowArea::new(width as f32, height as f32);
        self.app.world_mut().insert_resource(area);

        let mut image = None;
        for pass in 0..if smooth { passes.max(1) } else { 1 } {
            self.scene.lock().expect("scene").camera_cut = pass == 0;
            self.clock.advance(Duration::from_millis(16));
            self.app.world_mut().insert_resource(Input::default());
            self.app.update();
            let painted = rndr_paint::frame(&mut self.app);
            image = Some(
                self.exporter
                    .render_frame(Some(self.app.world()), &painted, width, height, 1.0)
                    .map_err(|e| anyhow!("render_frame failed for '{}': {e}", self.name))?,
            );
        }
        image.ok_or_else(|| anyhow!("nothing was rendered for '{}'", self.name))
    }
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn decode() -> [f32; 256] {
    std::array::from_fn(|byte| to_linear(byte as f32 / 255.0))
}

/// Scale down in linear light.
fn shrink(image: &RgbaImage, [width, height]: [u32; 2]) -> RgbaImage {
    let light = decode();
    let times = image.width / width;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0.0_f32; 3];
            for from_y in y * times..(y + 1) * times {
                for from_x in x * times..(x + 1) * times {
                    let at = ((from_y * image.width + from_x) * 4) as usize;
                    for (sum, side) in sum.iter_mut().zip(&image.rgba[at..at + 3]) {
                        *sum += light[usize::from(*side)];
                    }
                }
            }
            let many = (times * times) as f32;
            rgba.extend(sum.map(|side| (to_srgb(side / many) * 255.0 + 0.5) as u8));
            rgba.push(255);
        }
    }
    RgbaImage {
        width,
        height,
        rgba,
    }
}

/// The engine's ACES curve, undone.
fn undo_aces(shown: Vec3) -> Vec3 {
    let input = Mat3::from_cols(
        Vec3::new(0.59719, 0.07600, 0.02840),
        Vec3::new(0.35458, 0.90834, 0.13383),
        Vec3::new(0.04823, 0.01566, 0.83777),
    );
    let output = Mat3::from_cols(
        Vec3::new(1.60475, -0.10208, -0.00327),
        Vec3::new(-0.53108, 1.10813, -0.07276),
        Vec3::new(-0.07367, -0.00605, 1.07602),
    );
    let bent = output.inverse() * shown;
    let undo = |y: f32| {
        let y = y.clamp(0.0, 0.985);
        let a = 1.0 - 0.983_729 * y;
        let b = 0.024_578_6 - 0.432_951 * y;
        let c = -0.000_090_537 - 0.238_081 * y;
        (-b + (b * b - 4.0 * a * c).max(0.0).sqrt()) / (2.0 * a)
    };
    (input.inverse() * Vec3::new(undo(bent.x), undo(bent.y), undo(bent.z))).max(Vec3::ZERO)
}

/// The highest and lowest point of something.
fn reach(cube: &Cube) -> [f32; 2] {
    let half = cube.scale.abs() * 0.5;
    let up = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| (cube.rotation * axis).y.abs());
    let far = up[0] * half.x + up[1] * half.y + up[2] * half.z;
    let far = if matches!(cube.shape, Shape::Plane) {
        up[0] * half.x + up[2] * half.z
    } else {
        far
    };
    [cube.position.y - far, cube.position.y + far]
}

/// Lies flat with its top where the mirror is.
fn is_ground(cube: &Cube, level: f32) -> bool {
    let [_, top] = reach(cube);
    let flat = (cube.rotation * Vec3::Y).y > 0.99;
    let shows = !matches!(cube.shape, Shape::Bone | Shape::Sphere);
    shows && flat && (level - 0.03..=level + 0.02).contains(&top)
}

/// A copy with nothing in it but the shapes, for measuring.
fn bare(scene: &Scene3d) -> Scene3d {
    let mut scene = scene.clone();
    scene.sky = None;
    scene.fog = None;
    scene.volumetrics = None;
    scene.taa = None;
    scene.post = PostProcess::neutral();
    scene.exposure = 0.0;
    scene.tonemap = TonemapMode::PreserveSdr;
    scene.ssr_strength = 0.0;
    scene.sparks.clear();
    scene.decals.clear();
    scene.lights.clear();
    scene.probes.clear();
    scene.lightmap = None;
    scene.water = None;
    scene.light = Light {
        intensity: 0.0,
        ambient: 0.0,
        ..scene.light
    };
    scene.cubes.iter_mut().for_each(|cube| {
        cube.look.glow = 0.0;
        // Bones have to stay where the skins expect them.
        if cube.look.opacity < 0.99 && !matches!(cube.shape, Shape::Bone) {
            cube.look.opacity = 0.0;
        }
        cube.canvases.clear();
    });
    scene
}

fn paint_all(scene: &mut Scene3d, color: impl Fn(&Cube) -> Color) {
    for cube in &mut scene.cubes {
        cube.color = color(cube);
        cube.surface_paint.clear();
        cube.look = Look {
            roughness: Some(1.0),
            opacity: cube.look.opacity,
            ..Look::default()
        };
    }
}

struct Picture {
    size: [usize; 2],
    texels: Vec<Vec3>,
}

impl Picture {
    fn of(image: &RgbaImage, map: impl Fn(Vec3) -> Vec3) -> Self {
        let light = decode();
        let texel = |at: &[u8; 4]| {
            let [r, g, b, _] = at.map(|side| light[usize::from(side)]);
            map(Vec3::new(r, g, b))
        };
        Self {
            size: [image.width as usize, image.height as usize],
            texels: image.rgba.as_chunks::<4>().0.iter().map(texel).collect(),
        }
    }

    /// At a place from 0 to 1, or the edge nearest to it.
    fn at(&self, u: f32, v: f32) -> Vec3 {
        let [wide, high] = self.size;
        let x = (u * wide as f32 - 0.5).clamp(0.0, wide as f32 - 1.001);
        let y = (v * high as f32 - 0.5).clamp(0.0, high as f32 - 1.001);
        let (left, top) = (x as usize, y as usize);
        let of = |dx: usize, dy: usize| {
            self.texels[(top + dy).min(high - 1) * wide + (left + dx).min(wide - 1)]
        };
        let (fx, fy) = (x.fract(), y.fract());
        of(0, 0)
            .lerp(of(1, 0), fx)
            .lerp(of(0, 1).lerp(of(1, 1), fx), fy)
    }
}

/// Where a camera is and what it sees.
#[derive(Clone, Copy)]
struct Eye {
    at: Vec3,
    right: Vec3,
    up: Vec3,
    ahead: Vec3,
    /// Half as wide and high as what it sees one meter away.
    half: [f32; 2],
}

impl Eye {
    fn of(scene: &Scene3d, aspect: f32) -> Self {
        let at = scene.camera.eye();
        let ahead = (scene.camera.target - at).normalize_or(Vec3::NEG_Z);
        let right = ahead.cross(Vec3::Y).normalize_or(Vec3::X);
        let high = (scene.camera.fov_y * 0.5).tan();
        Self {
            at,
            right,
            up: right.cross(ahead),
            ahead,
            half: [high * aspect, high],
        }
    }

    fn ray(&self, u: f32, v: f32) -> Vec3 {
        (self.ahead
            + self.right * ((u * 2.0 - 1.0) * self.half[0])
            + self.up * ((1.0 - v * 2.0) * self.half[1]))
            .normalize()
    }

    fn place(&self, point: Vec3) -> Option<[f32; 2]> {
        let to = point - self.at;
        let far = to.dot(self.ahead);
        (far > 1e-3).then(|| {
            [
                0.5 + to.dot(self.right) / far / self.half[0] * 0.5,
                0.5 - to.dot(self.up) / far / self.half[1] * 0.5,
            ]
        })
    }
}

/// Work out what the ground mirrors, as a sheet of light right in front of the camera.
fn reflect(
    studio: &mut Studio,
    scene: &Scene3d,
    mirror: MirrorSpec,
    size: [u32; 2],
    quality: Quality,
) -> Result<Vec<Cube>> {
    let level = mirror.level;
    if scene.camera.eye().y <= level + 0.01 {
        return Ok(Vec::new());
    }
    let aspect = size[0] as f32 / size[1] as f32;
    let eye = Eye::of(scene, aspect);

    // Which pixels are ground, and what it is like there.
    let mut stencil = bare(scene);
    let ground: Vec<bool> = (stencil.cubes.iter())
        .map(|cube| is_ground(cube, level))
        .collect();
    let plain_floor = !matches!(stencil.floor, Floor::None) && level.abs() < 0.02;
    if !ground.contains(&true) && !plain_floor {
        return Ok(Vec::new());
    }
    let material = {
        let mut scene = bare(scene);
        scene.view_mode = ViewMode::Material;
        studio.frames(scene, size, 1)?
    };
    let normals = {
        let mut scene = bare(scene);
        scene.view_mode = ViewMode::Normals;
        studio.frames(scene, size, 1)?
    };
    paint_all(&mut stencil, |cube| {
        if is_ground(cube, level) {
            Color::WHITE
        } else {
            Color::rgb(0.0, 0.0, 0.0)
        }
    });
    stencil.view_mode = ViewMode::Unlit;
    let stencil = studio.frames(stencil, size, 1)?;

    // The world seen from below the ground, without the ground.
    let mut below = scene.clone();
    below.camera.pitch = -below.camera.pitch;
    below.camera.target.y = 2.0 * level - below.camera.target.y;
    below.floor = Floor::None;
    below.water = None;
    below.terrain = None;
    below.vegetation = None;
    below.decals.clear();
    for cube in &mut below.cubes {
        if reach(cube)[1] <= level + 0.02 && !matches!(cube.shape, Shape::Bone) {
            cube.look.opacity = 0.0;
        }
    }
    below.post = PostProcess::neutral();
    below.tonemap = TonemapMode::AcesFilmic;
    below.exposure = MIRROR_EV;
    let below_eye = Eye::of(&below, aspect);
    let mut distance = bare(&below);
    paint_all(&mut distance, |_| Color::rgb(0.0, 0.0, 0.0));
    distance.fog = Some(Fog {
        density: DEPTH_FOG,
        height_falloff: 0.0,
        inscattering: 0.0,
        color: Some(Color::WHITE),
        shafts: 0.0,
        ..Fog::default()
    });
    let distance = studio.frames(distance, size.map(|side| side.div_ceil(2)), 1)?;
    let seen = studio.frames(below, size, quality.passes)?;

    let stencil = Picture::of(&stencil, |c| c);
    let material = Picture::of(&material, |c| c);
    let normals = Picture::of(&normals, |c| c * 2.0 - Vec3::ONE);
    let brighter = (-MIRROR_EV).exp2();
    let seen = Picture::of(&seen, |c| undo_aces(c) * brighter);
    let distance = Picture::of(&distance, |c| {
        Vec3::splat(-(1.0 - c.x.min(0.996)).ln() / DEPTH_FOG)
    });

    let [wide, high] = size.map(|side| side as usize);
    let mut light = vec![Vec3::ZERO; wide * high];
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let rows: Vec<_> = light.chunks_mut(wide).map(std::sync::Mutex::new).collect();
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let row = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(out) = rows.get(row) else {
                        return;
                    };
                    let mut out = out.lock().expect("row");
                    for (column, out) in out.iter_mut().enumerate() {
                        let at = row * wide + column;
                        let much = stencil.texels[at].x;
                        if much < 0.004 {
                            continue;
                        }
                        let place = [
                            (column as f32 + 0.5) / wide as f32,
                            (row as f32 + 0.5) / high as f32,
                        ];
                        let wet = Wet {
                            roughness: material.texels[at].y,
                            normal: normals.texels[at],
                            mirror: &mirror,
                        };
                        let seed = [column as i32, row as i32];
                        *out = wet.gather(&eye, &below_eye, place, seed, &seen, &distance)
                            * (much * mirror.strength);
                    }
                }
            });
        }
    });
    drop(rows);
    Ok(sheets(scene, &eye, &light, size, level))
}

/// Ground at one pixel.
struct Wet<'a> {
    roughness: f32,
    normal: Vec3,
    mirror: &'a MirrorSpec,
}

impl Wet<'_> {
    fn gather(
        &self,
        eye: &Eye,
        below: &Eye,
        [u, v]: [f32; 2],
        [x, y]: [i32; 2],
        seen: &Picture,
        distance: &Picture,
    ) -> Vec3 {
        let most = self.mirror.max_roughness;
        let shows = 1.0 - smooth(most * 0.6, most, self.roughness);
        let ray = eye.ray(u, v);
        if shows <= 0.0 || ray.y > -1e-4 {
            return Vec3::ZERO;
        }
        let far = (self.mirror.level - eye.at.y) / ray.y;
        let at = eye.at + ray * far;
        // Water that drops fall into is never quite still.
        let pool = 1.0 - smooth(0.05, 0.22, self.roughness);
        let stir = self.mirror.ripples * mix(0.10, 1.0, pool) * 0.055;
        // How much of the ground a pixel covers. Waves shorter than that blur as well.
        let covers = far * eye.half[1] * 2.0 / seen.size[1] as f32 / -ray.y;
        let calm = smooth(0.03, 0.35, covers);
        let slope = |seed: u32| {
            let fine = noise(at.x * 11.0, at.z * 11.0, seed) - 0.5;
            let broad = noise(at.x * 3.1, at.z * 3.1, seed + 9) - 0.5;
            (fine * 0.7 + broad) * stir * (1.0 - calm)
        };
        // What is finer than a pixel blurs instead of bending.
        let grain = smooth(6.0, 30.0, far);
        let own = Vec3::new(self.normal.x, 0.0, self.normal.z) * mix(0.9, 0.25, grain);
        let normal = (Vec3::Y + own + Vec3::new(slope(1), 0.0, slope(2))).normalize();
        let alpha = (self.roughness * self.roughness).max(0.0012)
            + own.length() * grain * 0.3
            + stir * calm;

        let mirrored = |normal: Vec3| ray - normal * (2.0 * ray.dot(normal));
        let depth = |at: [f32; 2]| (distance.at(at[0], at[1]).x - far).max(0.05);
        let many = if alpha < 0.004 {
            (self.mirror.samples / 4).max(4)
        } else {
            self.mirror.samples.max(1)
        };
        let turn = chance(x, y, 5);
        let (mut sum, mut all) = (Vec3::ZERO, 0.0_f32);
        for step in 0..many {
            // Evenly spread, but turned by another angle at every pixel.
            let share = (step as f32 + chance(x, y, 6)) / many as f32;
            let angle = ((step as f32 * 0.618_034 + turn) % 1.0) * std::f32::consts::TAU;
            // GGX, without the last of its long tail.
            let share = share * 0.94;
            let lean = alpha * (share / (1.0 - share)).sqrt();
            let facet =
                (normal + Vec3::new(angle.cos() * lean, 0.0, angle.sin() * lean)).normalize();
            let to = mirrored(facet);
            let cosine = -ray.dot(facet);
            if to.y <= 0.002 || cosine <= 0.0 {
                all += 1.0;
                continue;
            }
            // How far away what it hits is, first as if it went straight on.
            let start = below.place(at).unwrap_or([0.5, 0.5]);
            let mut long = depth(start);
            let mut hit = start;
            for _ in 0..2 {
                if let Some(place) = below.place(at + to * long) {
                    hit = place;
                    long = mix(long, depth(place), 0.7);
                }
            }
            let fresnel = 0.022 + 0.978 * (1.0 - cosine).clamp(0.0, 1.0).powi(5);
            // Left of the picture there is only what is at its edge, so that fades.
            let past = |along: f32| 1.0 - smooth(0.0, 0.25, (-along).max(along - 1.0));
            let inside = past(hit[0]) * past(hit[1]);
            sum += seen.at(hit[0], hit[1]) * (fresnel * inside);
            all += 1.0;
        }
        // Rough ground hides part of itself.
        sum / all.max(1.0) * (shows * mix(1.0, 0.55, smooth(0.1, 0.7, self.roughness)))
    }
}

/// The light as something the engine can draw, so that it blooms and develops it together
/// with everything else.
///
/// One sheet right in front of the lens will do, unless the lens has a focus. What is seen
/// through counts for that, so then the light hangs in tiles, each as far away as its ground.
fn sheets(
    scene: &Scene3d,
    eye: &Eye,
    light: &[Vec3],
    [wide, high]: [u32; 2],
    level: f32,
) -> Vec<Cube> {
    const NEAR: f32 = 0.12;
    const THIN: f32 = 0.02;
    const TILE: u32 = 40;

    let mut brightest: Vec<f32> = light.iter().map(|at| at.max_element()).collect();
    let last = brightest.len() - 1;
    let (_, top, _) = brightest.select_nth_unstable_by(last - last / 20_000, f32::total_cmp);
    let most = top.clamp(0.0, 60.0);
    if most <= 1e-4 {
        return Vec::new();
    }
    let focused = scene.post.dof_aperture > 0.001 || scene.post.motion_blur > 0.001;
    let tile = if focused { TILE } else { wide.max(high) };
    let across = |x: u32| x as f32 / wide as f32;
    let down = |y: u32| y as f32 / high as f32;
    let turn = Quat::from_mat3(&Mat3::from_cols(eye.right, eye.up, -eye.ahead));
    let mut out = Vec::new();
    for top in (0..high).step_by(tile as usize) {
        for left in (0..wide).step_by(tile as usize) {
            let (right, bottom) = ((left + tile).min(wide), (top + tile).min(high));
            let size = [right - left, bottom - top];
            let mut albedo = Vec::with_capacity((size[0] * size[1] * 4) as usize);
            let mut any = false;
            for y in top..bottom {
                for x in left..right {
                    let half = 0.5 / wide as f32;
                    let ray = eye.ray(across(x) + half, down(y) + 0.5 / high as f32);
                    // The engine dims glow that is seen from the side.
                    let facing = 0.3 + 0.7 * ray.dot(eye.ahead);
                    let dither = chance(x as i32, y as i32, 77) - 0.5;
                    let sum = light[(y * wide + x) as usize] / (most * facing);
                    for side in sum.to_array() {
                        let shown = to_srgb(side.clamp(0.0, 1.0)) * 255.0;
                        any |= shown > 0.5;
                        let dither = if shown > 0.5 { dither } else { 0.0 };
                        albedo.push((shown + dither).round().clamp(0.0, 255.0) as u8);
                    }
                    albedo.push(255);
                }
            }
            if !any {
                continue;
            }
            // How far the ground is at the foot of the tile, where it is nearest.
            let middle = (across(left) + across(right)) * 0.5;
            let ray = eye.ray(middle, down(bottom));
            let far = if focused && ray.y < -1e-4 {
                ((level - eye.at.y) / ray.y * ray.dot(eye.ahead) * 0.999).clamp(NEAR, 150.0)
            } else {
                NEAR
            };
            let many = (size[0] * size[1]) as usize;
            let paint = PaintCanvas3d::from_baked(&BakedPbrMaps {
                width: size[0],
                height: size[1],
                albedo_rgba8: albedo,
                metallic_roughness_rgba8: [255, 255, 0, 255].repeat(many),
                height_field: vec![0.0; many],
                normal_strength: 0.0,
            });
            let place = [middle, (down(top) + down(bottom)) * 0.5];
            let mut cube = Cube {
                shape: Shape::Cube,
                position: eye.at
                    + (eye.ahead
                        + eye.right * ((place[0] * 2.0 - 1.0) * eye.half[0])
                        + eye.up * ((1.0 - place[1] * 2.0) * eye.half[1]))
                        * far
                    + eye.ahead * 5e-4,
                rotation: turn,
                scale: Vec3::new(
                    (across(right) - across(left)) * eye.half[0] * 2.0 * far,
                    (down(bottom) - down(top)) * eye.half[1] * 2.0 * far,
                    1e-3,
                ),
                color: Color::rgb(0.0, 0.0, 0.0),
                look: Look {
                    glow: most / (GLOW * THIN),
                    opacity: THIN,
                    roughness: Some(1.0),
                    ..Look::default()
                },
                ..Cube::default()
            };
            cube.surface_paint.insert(Face::Front, Arc::new(paint));
            out.push(cube);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rndr_motion::OrbitCamera;

    #[test]
    fn the_curve_is_undone() {
        let input = Mat3::from_cols(
            Vec3::new(0.59719, 0.07600, 0.02840),
            Vec3::new(0.35458, 0.90834, 0.13383),
            Vec3::new(0.04823, 0.01566, 0.83777),
        );
        let output = Mat3::from_cols(
            Vec3::new(1.60475, -0.10208, -0.00327),
            Vec3::new(-0.53108, 1.10813, -0.07276),
            Vec3::new(-0.07367, -0.00605, 1.07602),
        );
        for light in [
            Vec3::new(0.02, 0.03, 0.05),
            Vec3::new(1.0, 0.4, 0.2),
            Vec3::new(4.0, 3.0, 2.0),
        ] {
            let v = input * light;
            let a = v * (v + 0.024_578_6) - 0.000_090_537;
            let b = v * (0.983_729 * v + 0.432_951) + 0.238_081;
            let back = undo_aces(output * (a / b));
            assert!(
                (back - light).length() < light.length() * 0.02,
                "{light}: {back}"
            );
        }
    }

    #[test]
    fn what_the_ground_mirrors_is_upside_down_from_below() {
        let mut scene = Scene3d {
            camera: OrbitCamera::looking(Vec3::new(1.0, 1.6, 6.0), Vec3::new(0.0, 1.0, -4.0)),
            ..Scene3d::default()
        };
        let eye = Eye::of(&scene, 1.6);
        scene.camera.pitch = -scene.camera.pitch;
        scene.camera.target.y = -scene.camera.target.y;
        let below = Eye::of(&scene, 1.6);
        assert!(
            below
                .at
                .abs_diff_eq(eye.at * Vec3::new(1.0, -1.0, 1.0), 1e-4)
        );
        let lamp = Vec3::new(-0.7, 3.0, -5.0);
        let direct = eye.place(lamp * Vec3::new(1.0, -1.0, 1.0)).unwrap();
        let flipped = below.place(lamp).unwrap();
        assert!((direct[0] - flipped[0]).abs() < 1e-4);
        assert!((direct[1] + flipped[1] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn ground_is_told_from_what_stands_on_it() {
        let slab = |y: f32, high: f32| Cube {
            position: Vec3::new(0.0, y, 0.0),
            scale: Vec3::new(8.0, high, 8.0),
            ..Cube::default()
        };
        assert!(is_ground(&slab(-0.05, 0.1), 0.0));
        assert!(!is_ground(&slab(0.1, 0.2), 0.0));
    }
}
