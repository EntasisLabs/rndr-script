//! PBR surface baking for `scene3d` objects: world-scaled procedural surfaces, geometry-aware
//! `material` stacks (edge wear, cavity grime, top dust), and `canvas3d` artwork on top.
//!
//! Every face is baked at its own size in meters, so a 0.3 m sign and a 12 m wall made of the
//! same material get the same grain size, and edges, corners and the foot of a wall really are
//! where the smart masks think they are.

use rndr_core::Color;
use rndr_motion::glam::Vec3;
use rndr_motion::{BakedPbrMaps, Face, GeometryMasks};

/// Texels per meter that procedural surfaces aim for before `texture_size` limits them.
pub const DETAIL: f32 = 320.0;
const DEFAULT_LONGEST: u32 = 1024;

/// World-scaled procedural surfaces that need no texture files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Procedural {
    Asphalt,
    Concrete,
    Plaster,
    CeramicTile,
    Pavers,
    Corrugated,
    Shutter,
    PaintedMetal,
}

impl Procedural {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "asphalt" => Self::Asphalt,
            "concrete" => Self::Concrete,
            "plaster" => Self::Plaster,
            "ceramic_tile" => Self::CeramicTile,
            "pavers" => Self::Pavers,
            "corrugated_metal" => Self::Corrugated,
            "roller_shutter" => Self::Shutter,
            "painted_metal" => Self::PaintedMetal,
            _ => return None,
        })
    }

    fn default_color(self) -> [f32; 3] {
        match self {
            Self::Asphalt => [0.20, 0.20, 0.21],
            Self::Concrete => [0.50, 0.49, 0.47],
            Self::Plaster => [0.70, 0.67, 0.62],
            Self::CeramicTile => [0.62, 0.55, 0.48],
            Self::Pavers => [0.42, 0.41, 0.40],
            Self::Corrugated => [0.48, 0.50, 0.52],
            Self::Shutter => [0.46, 0.47, 0.48],
            Self::PaintedMetal => [0.30, 0.34, 0.38],
        }
    }
}

/// How an object's surface is laid out and weathered.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SurfaceOptions {
    /// Longest side of the baked texture in texels.
    pub texture_size: Option<u32>,
    /// Meters covered by one repeat of a preset or material.
    pub tile: Option<f32>,
    /// 0 is dry and 1 is soaked, with standing water in the low places.
    pub wetness: f32,
    /// Streaks from the top, and dirt along the foot and in the corners.
    pub grime: f32,
    /// Multiplied into the baked albedo.
    pub tint: Option<Color>,
}

impl SurfaceOptions {
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

/// Where a face is and how large, so grain runs on from one object to the next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceArea {
    pub face: Face,
    /// Width and height in meters.
    pub size: [f32; 2],
    /// Meters from the world origin to the top left corner, along the face.
    pub origin: [f32; 2],
    /// World-space outward direction of the face.
    pub normal: Vec3,
}

/// A number from 0 to 1 that is always the same for the same place.
pub(crate) fn chance(x: i32, y: i32, seed: u32) -> f32 {
    let mut bits = (x as u32).wrapping_mul(0x9e37_79b9)
        ^ (y as u32).wrapping_mul(0x85eb_ca6b)
        ^ seed.wrapping_mul(0xc2b2_ae35);
    bits = (bits ^ (bits >> 15)).wrapping_mul(0x2c1b_3c6d);
    bits = (bits ^ (bits >> 12)).wrapping_mul(0x297a_2d39);
    (bits ^ (bits >> 15)) as f32 / u32::MAX as f32
}

pub(crate) fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub(crate) fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Smooth noise from 0 to 1.
pub(crate) fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (cx, cy) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (tx, ty) = (ease(x - cx), ease(y - cy));
    let at = |dx: i32, dy: i32| chance(cx as i32 + dx, cy as i32 + dy, seed);
    mix(mix(at(0, 0), at(1, 0), tx), mix(at(0, 1), at(1, 1), tx), ty)
}

/// Noise with `octaves` finer layers on it, from 0 to 1.
pub(crate) fn layered(mut x: f32, mut y: f32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut most, mut much) = (0.0, 0.0, 1.0);
    for octave in 0..octaves {
        sum += much * noise(x, y, seed.wrapping_add(octave * 131));
        most += much;
        much *= 0.5;
        // Turned a little each time, so the lattice doesn't show.
        (x, y) = (x * 1.62 + y * 1.18, y * 1.62 - x * 1.18);
    }
    sum / most
}

/// Distance to the nearest and the second nearest of scattered points, and which it was.
fn cells(x: f32, y: f32, seed: u32) -> (f32, f32, f32) {
    let (cx, cy) = (x.floor() as i32, y.floor() as i32);
    let (mut first, mut second, mut which) = (9.0_f32, 9.0_f32, 0.0);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (ix, iy) = (cx + dx, cy + dy);
            let px = ix as f32 + chance(ix, iy, seed);
            let py = iy as f32 + chance(ix, iy, seed ^ 0x5bd1);
            let far = (px - x).hypot(py - y);
            if far < first {
                (second, first, which) = (first, far, chance(ix, iy, seed ^ 0x77));
            } else {
                second = second.min(far);
            }
        }
    }
    (first, second, which)
}

#[derive(Clone, Copy)]
struct Texel {
    color: [f32; 3],
    rough: f32,
    metal: f32,
    /// Meters.
    height: f32,
}

impl Texel {
    fn shade(&mut self, by: f32) {
        for side in &mut self.color {
            *side *= by;
        }
    }

    fn toward(&mut self, color: [f32; 3], much: f32) {
        for (side, to) in self.color.iter_mut().zip(color) {
            *side = mix(*side, to, much);
        }
    }
}

/// A grid of slabs with grooves. Returns which slab, how much groove there is, and the
/// place on the slab from 0 to 1.
fn slabs(
    x: f32,
    y: f32,
    [wide, high]: [f32; 2],
    groove: f32,
    shift: f32,
) -> ([i32; 2], f32, [f32; 2]) {
    let row = (y / high).floor();
    let x = x + if row as i32 % 2 == 0 {
        0.0
    } else {
        shift * wide
    };
    let column = (x / wide).floor();
    let (u, v) = (x / wide - column, y / high - row);
    let edge = (u.min(1.0 - u) * wide).min(v.min(1.0 - v) * high);
    let gap = 1.0 - smooth(groove * 0.35, groove, edge);
    ([column as i32, row as i32], gap, [u, v])
}

fn texel(kind: Procedural, x: f32, y: f32, color: [f32; 3]) -> Texel {
    let mut out = Texel {
        color,
        rough: 0.8,
        metal: 0.0,
        height: 0.0,
    };
    match kind {
        Procedural::Asphalt => {
            // Stones of 5 to 12 mm in black binder, worn pale where wheels go.
            let (near, next, which) = cells(x * 95.0, y * 95.0, 11);
            let stone = smooth(0.06, 0.34, next - near);
            let worn = layered(x * 0.55, y * 0.32, 4, 12);
            out.shade(mix(0.55, 1.0, stone) * mix(0.75, 1.30, which) * mix(0.72, 1.22, worn));
            // Repairs, each with a tone of its own and a sealed seam.
            let (inner, outer, patch) = cells(x * 0.16 + 3.1, y * 0.11 + 7.7, 13);
            out.shade(mix(0.80, 1.12, patch));
            let seam = 1.0 - smooth(0.004, 0.016, outer - inner);
            // Hairline cracks.
            let (a, b, _) = cells(
                x * 0.9 + 0.35 * layered(x * 5.0, y * 5.0, 3, 15),
                y * 0.9 + 0.35 * layered(x * 5.0, y * 5.0, 3, 16),
                17,
            );
            let crack =
                (1.0 - smooth(0.0, 0.007, b - a)) * smooth(0.52, 0.66, noise(x * 0.4, y * 0.4, 18));
            out.shade(1.0 - 0.55 * seam.max(crack));
            out.rough = mix(0.94, 0.78, stone) - 0.18 * seam;
            out.height = 0.0016 * stone * mix(0.5, 1.0, which) - 0.0035 * crack
                + 0.0012 * seam
                + 0.0014 * noise(x * 24.0, y * 24.0, 19);
        }
        Procedural::Concrete => {
            let cloud = layered(x * 1.3, y * 1.3, 5, 21);
            let fine = layered(x * 38.0, y * 38.0, 2, 22);
            out.shade(mix(0.72, 1.18, cloud) * mix(0.94, 1.05, fine));
            // Formwork panels with the holes of their ties.
            let (_, gap, [u, v]) = slabs(x, y, [1.8, 0.9], 0.006, 0.0);
            let tie = [0.18, 0.82].into_iter().fold(9.0_f32, |far, at| {
                far.min(((u - at) * 1.8).hypot(((v * 2.0).fract() - 0.5) * 0.45))
            });
            let hole = 1.0 - smooth(0.012, 0.018, tie);
            // Air bubbles.
            let (near, _, size) = cells(x * 14.0, y * 14.0, 23);
            let bubble = (1.0 - smooth(0.02, 0.06, near)) * smooth(0.6, 0.9, size);
            out.shade(1.0 - 0.35 * gap - 0.6 * hole - 0.4 * bubble);
            out.rough = mix(0.74, 0.92, fine);
            out.height = 0.0006 * fine - 0.0022 * gap - 0.010 * hole - 0.0016 * bubble;
        }
        Procedural::Plaster => {
            let cloud = layered(x * 0.9, y * 0.9, 5, 31);
            let grit = layered(x * 85.0, y * 85.0, 3, 32);
            out.shade(mix(0.86, 1.08, cloud) * mix(0.93, 1.05, grit));
            out.rough = 0.92;
            out.height = 0.0022 * grit;
        }
        Procedural::CeramicTile => {
            let (at, gap, [u, v]) = slabs(x, y, [0.100, 0.050], 0.0045, 0.0);
            let own = chance(at[0], at[1], 41);
            out.shade(mix(0.80, 1.14, own) * mix(0.96, 1.04, noise(x * 60.0, y * 60.0, 42)));
            out.toward([0.30, 0.29, 0.28], gap);
            out.rough = mix(mix(0.13, 0.30, chance(at[0], at[1], 43)), 0.92, gap);
            // No tile sits quite flat, which is what breaks up the reflections.
            let lean = |seed| (chance(at[0], at[1], seed) - 0.5) * 0.0011;
            out.height = -0.0022 * gap + (u - 0.5) * lean(44) + (v - 0.5) * lean(45);
        }
        Procedural::Pavers => {
            let (at, gap, [u, v]) = slabs(x, y, [0.30, 0.30], 0.007, 0.5);
            let grit = layered(x * 70.0, y * 70.0, 2, 51);
            out.shade(mix(0.76, 1.16, chance(at[0], at[1], 52)) * mix(0.88, 1.10, grit));
            out.shade(1.0 - 0.65 * gap);
            out.rough = mix(0.80, 0.95, gap);
            let lean = |seed| (chance(at[0], at[1], seed) - 0.5) * 0.004;
            out.height = 0.0011 * grit - 0.005 * gap + (u - 0.5) * lean(53) + (v - 0.5) * lean(54);
        }
        Procedural::Corrugated => {
            let wave = (x * std::f32::consts::TAU / 0.076).sin();
            let rust = smooth(0.60, 0.80, layered(x * 2.2, y * 0.9, 5, 61));
            out.shade(mix(0.82, 1.06, layered(x * 3.0, y * 1.0, 4, 62)));
            out.toward([0.30, 0.15, 0.08], rust);
            out.rough = mix(0.42, 0.90, rust);
            out.metal = mix(0.85, 0.1, rust);
            out.height = 0.009 * wave;
        }
        Procedural::Shutter => {
            // Rolled slats of 78 mm, each a shallow curve with a lap under it.
            let slat = y / 0.078;
            let v = slat - slat.floor();
            let lap = 1.0 - smooth(0.02, 0.09, v.min(1.0 - v));
            let scuffs = smooth(0.63, 0.82, layered(x * 5.0, y * 9.0, 5, 71));
            out.shade(mix(0.86, 1.06, layered(x * 0.8, y * 2.5, 4, 72)) * (1.0 - 0.45 * lap));
            out.toward([0.27, 0.24, 0.21], scuffs * 0.55);
            out.rough = mix(0.40, 0.72, scuffs);
            out.metal = 0.35 * (1.0 - scuffs);
            out.height = 0.0075 * (v * std::f32::consts::PI).sin() - 0.002 * lap;
        }
        Procedural::PaintedMetal => {
            let chips = smooth(0.70, 0.76, layered(x * 7.0, y * 7.0, 5, 81));
            let peel = layered(x * 130.0, y * 130.0, 2, 82);
            out.shade(mix(0.90, 1.06, layered(x * 1.5, y * 1.5, 4, 83)));
            out.toward([0.26, 0.13, 0.07], chips);
            out.rough = mix(0.34, 0.92, chips);
            out.height = 0.00012 * peel - 0.0005 * chips;
        }
    }
    out
}

/// Where water stands, from 0 to 1.
fn puddle(x: f32, y: f32, wetness: f32) -> f32 {
    let low = layered(x * 0.42, y * 0.30, 3, 91) * 0.8 + 0.2 * layered(x * 2.4, y * 2.4, 3, 92);
    let line = mix(0.92, 0.40, wetness);
    smooth(line, line + 0.075, low)
}

fn weather(at: &mut Texel, [x, y]: [f32; 2], area: &FaceArea, options: &SurfaceOptions) {
    let [wide, high] = area.size;
    let (from_left, from_top) = (x - area.origin[0], y - area.origin[1]);
    let from_foot = high - from_top;
    let flat = area.normal.y > 0.7;
    if options.grime > 0.0 {
        let dirt = if flat {
            layered(x * 0.7, y * 0.7, 5, 95) * 0.55
        } else {
            // Rain washes it down in streaks, and splashes it up from the street.
            let streak = smooth(0.42, 0.85, layered(x * 7.0, y * 0.35, 4, 96));
            let washed = streak * mix(1.0, 0.25, (from_top / 3.0).min(1.0));
            let splash = (-from_foot / 0.28).exp() * mix(0.6, 1.0, noise(x * 5.0, y * 5.0, 97));
            washed.max(splash)
        };
        let corner = (-(from_left.min(wide - from_left)).max(0.0) / 0.035).exp() * 0.5;
        let much = (dirt.max(corner) * options.grime).clamp(0.0, 0.9);
        at.toward([0.055, 0.050, 0.045], much);
        at.rough = mix(at.rough, 0.92, much * 0.8);
        at.metal *= 1.0 - much;
    }
    if let Some(tint) = options.tint {
        for (side, by) in at.color.iter_mut().zip([tint.r, tint.g, tint.b]) {
            *side *= by;
        }
    }
    if options.wetness > 0.0 {
        let wet = options.wetness.clamp(0.0, 1.0);
        if flat {
            let pool = puddle(x, y, wet);
            // Soaked grain is darker, and a film of water over it is smoother.
            at.shade(mix(1.0, 0.50, wet) * mix(1.0, 0.62, pool));
            let film = mix(at.rough, 0.30, wet * 0.92);
            at.rough = mix(film, 0.035, pool);
            at.height *= mix(1.0, 0.55, wet) * (1.0 - pool);
        } else {
            let run = smooth(0.35, 0.75, layered(x * 9.0, y * 0.5, 3, 98));
            at.shade(mix(1.0, 0.72, wet));
            at.rough = mix(at.rough, mix(0.34, 0.12, run), wet * 0.75);
        }
    }
}

/// How many texels a face gets.
pub fn face_texels([wide, high]: [f32; 2], texture_size: Option<u32>, detail: f32) -> [u32; 2] {
    let longest = wide.max(high).max(1e-3);
    let most = texture_size.unwrap_or(DEFAULT_LONGEST).clamp(16, 4096) as f32;
    let per_meter = if texture_size.is_some() {
        most / longest
    } else {
        detail.min(most / longest)
    };
    [wide, high].map(|side| (side * per_meter).round().clamp(4.0, 4096.0) as u32)
}

/// Fill rows of a map on every core.
fn by_rows<T: Send>(rows: &mut [T], wide: usize, fill: impl Fn(usize, &mut [T]) + Sync) {
    let high = rows.len() / wide.max(1);
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    let share = high.div_ceil(workers).max(1);
    if high * wide < 1 << 14 {
        for (y, row) in rows.chunks_mut(wide).enumerate() {
            fill(y, row);
        }
        return;
    }
    std::thread::scope(|scope| {
        for (part, rows) in rows.chunks_mut(share * wide).enumerate() {
            let fill = &fill;
            scope.spawn(move || {
                for (y, row) in rows.chunks_mut(wide).enumerate() {
                    fill(part * share + y, row);
                }
            });
        }
    });
}

pub(crate) fn byte(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn maps_of(texels: &[Texel], [wide, high]: [u32; 2], per_meter: f32) -> BakedPbrMaps {
    let mut albedo = Vec::with_capacity(texels.len() * 4);
    let mut metallic_roughness = Vec::with_capacity(texels.len() * 4);
    let mut heights = Vec::with_capacity(texels.len());
    for at in texels {
        let [r, g, b] = at.color.map(byte);
        albedo.extend([r, g, b, 255]);
        metallic_roughness.extend([255, byte(at.rough), byte(at.metal), 255]);
        // The engine's slope is twice the strength times the step between texels.
        heights.push(at.height * per_meter * 0.5);
    }
    BakedPbrMaps {
        width: wide,
        height: high,
        albedo_rgba8: albedo,
        metallic_roughness_rgba8: metallic_roughness,
        height_field: heights,
        normal_strength: 1.0,
    }
}

/// Bake a world-scaled procedural surface for one face.
pub fn bake_procedural(
    kind: Procedural,
    area: &FaceArea,
    color: Option<Color>,
    options: &SurfaceOptions,
) -> BakedPbrMaps {
    let size = face_texels(area.size, options.texture_size, DETAIL);
    let color = color.map_or(kind.default_color(), |c| [c.r, c.g, c.b]);
    let per_meter = size[0] as f32 / area.size[0].max(1e-3);
    let zoom = options.tile.map_or(1.0, |tile| 1.0 / tile.max(0.01));
    let blank = Texel {
        color,
        rough: 0.8,
        metal: 0.0,
        height: 0.0,
    };
    let mut texels = vec![blank; (size[0] * size[1]) as usize];
    by_rows(&mut texels, size[0] as usize, |row, out| {
        let y = area.origin[1] + (row as f32 + 0.5) / size[1] as f32 * area.size[1];
        for (column, at) in out.iter_mut().enumerate() {
            let x = area.origin[0] + (column as f32 + 0.5) / size[0] as f32 * area.size[0];
            *at = texel(kind, x * zoom, y * zoom, color);
            weather(at, [x, y], area, options);
        }
    });
    maps_of(&texels, size, per_meter)
}

/// What the smart masks of a `material` need to know about a face of a box: its edges are
/// worn, its corners and foot are dirty, and dust settles on what faces up.
pub fn box_masks(area: &FaceArea, [wide, high]: [u32; 2], thickness: f32) -> GeometryMasks {
    let mut masks = GeometryMasks::flat(wide, high);
    let [across, down] = area.size;
    // Not wider than a tenth of a small thing.
    let edge = (across.min(down) * 0.10).clamp(0.002, 0.030);
    let upright = area.normal.y.abs() < 0.5;
    for row in 0..high {
        for column in 0..wide {
            let at = (row * wide + column) as usize;
            let x = (column as f32 + 0.5) / wide as f32 * across;
            let y = (row as f32 + 0.5) / high as f32 * down;
            let near = x.min(across - x).min(y.min(down - y));
            masks.curvature[at] = 0.5 + 0.5 * (-near / edge).exp();
            let foot = if upright {
                0.75 * (-(down - y) / (down * 0.12).clamp(0.02, 0.35)).exp()
            } else {
                0.0
            };
            let inside = 0.35 * smooth(edge * 1.2, edge * 3.0, near) * (-near / (edge * 6.0)).exp();
            masks.ambient_occlusion[at] = (1.0 - foot - inside).clamp(0.05, 1.0);
            let (u, v) = (area.origin[0] + x, area.origin[1] + y);
            masks.world_position[at] = if area.normal.y.abs() > 0.5 {
                [u, 0.0, v]
            } else if area.normal.x.abs() > 0.5 {
                [0.0, -v, u]
            } else {
                [u, -v, 0.0]
            };
            masks.world_normal[at] = area.normal.to_array();
            masks.thickness[at] = (thickness / 0.25).clamp(0.0, 1.0);
        }
    }
    masks
}

/// Same for a ball, whose texture is a globe.
pub fn ball_masks([wide, high]: [u32; 2], size: f32) -> GeometryMasks {
    let mut masks = GeometryMasks::flat(wide, high);
    for row in 0..high {
        let down = (row as f32 + 0.5) / high as f32 * std::f32::consts::PI;
        for column in 0..wide {
            let at = (row * wide + column) as usize;
            let angle = ((column as f32 + 0.5) / wide as f32 * 2.0 - 1.0) * std::f32::consts::PI;
            let normal = [
                angle.sin() * down.sin(),
                down.cos(),
                angle.cos() * down.sin(),
            ];
            masks.world_normal[at] = normal;
            masks.world_position[at] = normal.map(|side| side * size * 0.5);
            masks.curvature[at] = 0.58;
            masks.ambient_occlusion[at] = mix(0.55, 1.0, smooth(-1.0, -0.2, normal[1]));
        }
    }
    masks
}

/// Lay `tile` side by side over a face, `repeat` meters a piece, and weather it.
pub fn spread(tile: &BakedPbrMaps, area: &FaceArea, options: &SurfaceOptions) -> BakedPbrMaps {
    let repeat = options.tile.unwrap_or(1.0).max(0.01);
    // As sharp as the tile is, up to what a texture can hold.
    let per_meter = (tile.width as f32 / repeat).min(4096.0 / area.size[0].max(area.size[1]));
    let size = area
        .size
        .map(|side| (side * per_meter).round().clamp(4.0, 4096.0) as u32);
    let scale = tile.normal_strength * 2.0 / per_meter.max(1e-3);
    let blank = Texel {
        color: [0.0; 3],
        rough: 0.8,
        metal: 0.0,
        height: 0.0,
    };
    let mut texels = vec![blank; (size[0] * size[1]) as usize];
    by_rows(&mut texels, size[0] as usize, |row, out| {
        let y = area.origin[1] + (row as f32 + 0.5) / size[1] as f32 * area.size[1];
        for (column, at) in out.iter_mut().enumerate() {
            let x = area.origin[0] + (column as f32 + 0.5) / size[0] as f32 * area.size[0];
            let wrap = |along: f32, many: u32| {
                ((along / repeat).rem_euclid(1.0) * many as f32) as u32 % many.max(1)
            };
            let from = (wrap(y, tile.height) * tile.width + wrap(x, tile.width)) as usize;
            let of = |map: &[u8], side: usize| f32::from(map[from * 4 + side]) / 255.0;
            *at = Texel {
                color: [0, 1, 2].map(|side| of(&tile.albedo_rgba8, side)),
                rough: of(&tile.metallic_roughness_rgba8, 1),
                metal: of(&tile.metallic_roughness_rgba8, 2),
                height: tile.height_field[from] * scale,
            };
            weather(at, [x, y], area, options);
        }
    });
    maps_of(&texels, size, per_meter)
}

/// Weather maps that already cover the whole face.
pub fn weathered(maps: BakedPbrMaps, area: &FaceArea, options: &SurfaceOptions) -> BakedPbrMaps {
    if options.wetness <= 0.0 && options.grime <= 0.0 && options.tint.is_none() {
        return maps;
    }
    let mut maps = maps;
    for row in 0..maps.height {
        for column in 0..maps.width {
            let at = (row * maps.width + column) as usize;
            let x = area.origin[0] + (column as f32 + 0.5) / maps.width as f32 * area.size[0];
            let y = area.origin[1] + (row as f32 + 0.5) / maps.height as f32 * area.size[1];
            let mut texel = Texel {
                color: [0, 1, 2].map(|side| f32::from(maps.albedo_rgba8[at * 4 + side]) / 255.0),
                rough: f32::from(maps.metallic_roughness_rgba8[at * 4 + 1]) / 255.0,
                metal: f32::from(maps.metallic_roughness_rgba8[at * 4 + 2]) / 255.0,
                height: maps.height_field[at],
            };
            weather(&mut texel, [x, y], area, options);
            for (side, color) in texel.color.into_iter().enumerate() {
                maps.albedo_rgba8[at * 4 + side] = byte(color);
            }
            maps.metallic_roughness_rgba8[at * 4 + 1] = byte(texel.rough);
            maps.metallic_roughness_rgba8[at * 4 + 2] = byte(texel.metal);
            maps.height_field[at] = texel.height;
        }
    }
    maps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(face: Face, size: [f32; 2], normal: Vec3) -> FaceArea {
        FaceArea {
            face,
            size,
            origin: [0.0, 0.0],
            normal,
        }
    }

    #[test]
    fn faces_of_any_size_get_square_texels() {
        assert_eq!(face_texels([1.0, 2.0], None, 320.0), [320, 640]);
        assert_eq!(face_texels([8.0, 4.0], None, 320.0), [1024, 512]);
        assert_eq!(face_texels([8.0, 4.0], Some(2048), 320.0), [2048, 1024]);
    }

    #[test]
    fn neighbours_carry_on_the_same_grain() {
        let options = SurfaceOptions::default();
        let whole = area(Face::Front, [1.0, 0.5], Vec3::Z);
        let whole = bake_procedural(Procedural::Concrete, &whole, None, &options);
        let half = FaceArea {
            origin: [0.5, 0.0],
            ..area(Face::Front, [0.5, 0.5], Vec3::Z)
        };
        let half = bake_procedural(Procedural::Concrete, &half, None, &options);
        let (from, to) = (160 * 4, 0);
        assert_eq!(
            &whole.albedo_rgba8[from..from + 4],
            &half.albedo_rgba8[to..to + 4]
        );
    }

    #[test]
    fn a_soaked_street_has_mirrors_and_a_dry_one_has_none() {
        let street = area(Face::Top, [6.0, 6.0], Vec3::Y);
        let smoothest = |wetness: f32| {
            let options = SurfaceOptions {
                wetness,
                texture_size: Some(256),
                ..SurfaceOptions::default()
            };
            let maps = bake_procedural(Procedural::Asphalt, &street, None, &options);
            let rough = maps.metallic_roughness_rgba8.as_chunks::<4>().0;
            let pools = rough.iter().filter(|at| at[1] < 20).count();
            pools as f32 / rough.len() as f32
        };
        assert!(smoothest(0.0) < 1e-6);
        let pools = smoothest(0.8);
        assert!((0.05..0.7).contains(&pools), "{pools}");
    }

    #[test]
    fn edges_are_convex_and_feet_are_occluded() {
        let masks = box_masks(&area(Face::Front, [1.0, 1.0], Vec3::Z), [64, 64], 0.2);
        let at = |x: usize, y: usize| y * 64 + x;
        assert!(masks.curvature[at(0, 32)] > 0.8);
        assert!((masks.curvature[at(32, 32)] - 0.5).abs() < 0.01);
        assert!(masks.ambient_occlusion[at(32, 63)] < masks.ambient_occlusion[at(32, 20)]);
    }
}
