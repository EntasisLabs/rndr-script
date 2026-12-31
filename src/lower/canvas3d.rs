//! `canvas3d`: 2D artwork that is baked onto the faces of `scene3d` objects.
//!
//! Text in any installed font, neon tubes, shapes, gradients, PNG images, and generated
//! facades and shop shelves. Everything can say how rough, metallic and raised it is, so the
//! glass of a window mirrors the street and its frame catches the light. It all runs on the
//! CPU, so signs also end up in exported `.glb` files.

use std::collections::HashMap;
use std::path::{Path as FilePath, PathBuf};
use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_core::Color;
use rndr_motion::BakedPbrMaps;
use tiny_skia::{
    FillRule, LineCap, LineJoin, Mask, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

use crate::helpers::{
    parse_hex_color, prop_bool, prop_f32, prop_str, prop_u32, slot_f32, slot_str, slot_u32,
};
use crate::lower::paint::{byte, chance, layered, mix, smooth};

/// How something is painted.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Paint {
    color: Color,
    /// The colour at the bottom, when it is a gradient.
    to: Option<Color>,
    opacity: f32,
    blur: f32,
    roughness: Option<f32>,
    metallic: Option<f32>,
    height: Option<f32>,
}

impl Paint {
    fn plain(color: Color) -> Self {
        Self {
            color,
            to: None,
            opacity: 1.0,
            blur: 0.0,
            roughness: None,
            metallic: None,
            height: None,
        }
    }

    fn faded(self, opacity: f32) -> Self {
        Self { opacity, ..self }
    }

    fn blurred(self, blur: f32) -> Self {
        Self { blur, ..self }
    }

    fn surface(self, roughness: f32, height: f32) -> Self {
        Self {
            roughness: Some(roughness),
            height: Some(height),
            ..self
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Align {
    Start,
    Center,
    End,
}

#[derive(Debug, Clone, PartialEq)]
enum Shape {
    Rect {
        at: [f32; 4],
        round: f32,
    },
    Circle {
        at: [f32; 2],
        radius: f32,
    },
    Line {
        from: [f32; 2],
        to: [f32; 2],
    },
    Text {
        words: String,
        at: [f32; 2],
        size: f32,
        family: Option<String>,
        weight: u16,
        spacing: f32,
        align: Align,
        vertical: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
enum Element {
    Drawn {
        shape: Shape,
        paint: Paint,
        /// Draw its outline this wide instead of filling it.
        stroke: Option<f32>,
        /// Draw its outline as a glowing glass tube this wide.
        neon: Option<f32>,
        rotate: f32,
    },
    Image {
        path: PathBuf,
        at: [f32; 4],
        opacity: f32,
    },
    Windows(Windows),
    Shelves {
        at: [f32; 4],
        rows: u32,
        seed: u32,
        opacity: f32,
    },
    Grime {
        amount: f32,
        seed: u32,
    },
}

#[derive(Debug, Clone, PartialEq)]
struct Windows {
    at: [f32; 4],
    columns: u32,
    rows: u32,
    lit: f32,
    seed: u32,
    warmth: f32,
    frame: Color,
    /// Share of a cell that is window.
    fill: [f32; 2],
}

/// A compiled `canvas3d` declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct Canvas3dBundle {
    pub name: String,
    pub width: f32,
    pub height: f32,
    /// Texels per canvas unit.
    pub resolution: f32,
    background: Option<Paint>,
    elements: Vec<Element>,
}

/// Coverage and surface of a canvas, before it goes on anything.
#[derive(Debug, Clone)]
pub struct Artwork {
    pub width: u32,
    pub height: u32,
    /// Red, green, blue, and how much of it there is.
    color: Vec<[f32; 4]>,
    /// Roughness, metallic, height, and how much each of the first two and the last count.
    surface: Vec<[f32; 6]>,
}

/// A letter, in a family, at a weight.
type Wanted = (char, Option<String>, u16);

struct Fonts {
    known: fontdb::Database,
    /// Which face draws a letter.
    found: Mutex<HashMap<Wanted, Option<fontdb::ID>>>,
}

fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut known = fontdb::Database::new();
        known.load_system_fonts();
        Fonts {
            known,
            found: Mutex::default(),
        }
    })
}

impl Fonts {
    /// The face for `letter`: the family that was asked for, else a sans that has it, else
    /// anything that has it, each time the nearest weight.
    fn face(&self, letter: char, family: Option<&str>, weight: u16) -> Option<fontdb::ID> {
        let key = (letter, family.map(str::to_owned), weight);
        if let Some(found) = self.found.lock().expect("fonts").get(&key) {
            return *found;
        }
        let has = |id| {
            self.known.with_face_data(id, |data, index| {
                ttf_parser::Face::parse(data, index)
                    .is_ok_and(|face| face.glyph_index(letter).is_some())
            }) == Some(true)
        };
        let score = |face: &fontdb::FaceInfo| {
            let names = || face.families.iter().map(|(name, _)| name.as_str());
            let asked =
                family.is_some_and(|family| names().any(|n| n.eq_ignore_ascii_case(family)));
            let sans = names().any(|n| n.contains("Sans") || n.contains("Gothic"));
            let japanese = names().any(|n| n.ends_with("JP") || n.contains("Gothic"));
            let odd = face.style != fontdb::Style::Normal || face.monospaced;
            (
                !asked,
                !sans,
                odd,
                !japanese && !letter.is_ascii(),
                face.weight.0.abs_diff(weight),
                face.post_script_name.clone(),
            )
        };
        let mut faces: Vec<_> = self.known.faces().collect();
        faces.sort_by_cached_key(|face| score(face));
        let found = faces.into_iter().map(|face| face.id).find(|id| has(*id));
        self.found.lock().expect("fonts").insert(key, found);
        found
    }
}

/// Turns glyph outlines into a path.
struct Tracer {
    path: PathBuilder,
    scale: f32,
    at: [f32; 2],
}

impl Tracer {
    fn place(&self, x: f32, y: f32) -> (f32, f32) {
        (self.at[0] + x * self.scale, self.at[1] - y * self.scale)
    }
}

impl ttf_parser::OutlineBuilder for Tracer {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.place(x, y);
        self.path.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.place(x, y);
        self.path.line_to(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let ((x1, y1), (x, y)) = (self.place(x1, y1), self.place(x, y));
        self.path.quad_to(x1, y1, x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let ((x1, y1), (x2, y2)) = (self.place(x1, y1), self.place(x2, y2));
        let (x, y) = self.place(x, y);
        self.path.cubic_to(x1, y1, x2, y2, x, y);
    }

    fn close(&mut self) {
        self.path.close();
    }
}

/// Letters that lie on their side in vertical text.
fn turns(letter: char) -> bool {
    matches!(
        letter,
        'ー' | '〜' | '～' | '-' | '–' | '—' | '…' | '(' | ')' | '「' | '」'
    )
}

#[allow(clippy::too_many_arguments)]
fn write(
    words: &str,
    at: [f32; 2],
    size: f32,
    family: Option<&str>,
    weight: u16,
    spacing: f32,
    align: Align,
    vertical: bool,
) -> Option<Path> {
    struct Placed {
        letter: char,
        face: Option<fontdb::ID>,
        advance: f32,
    }
    let fonts = fonts();
    let mut line = Vec::new();
    for letter in words.chars() {
        let face = fonts.face(letter, family, weight);
        let wide = face.and_then(|id| {
            fonts.known.with_face_data(id, |data, index| {
                let face = ttf_parser::Face::parse(data, index).ok()?;
                let glyph = face.glyph_index(letter)?;
                Some(f32::from(face.glyph_hor_advance(glyph)?) / f32::from(face.units_per_em()))
            })?
        });
        let advance = if vertical {
            1.0 + spacing
        } else {
            wide.unwrap_or(0.5) + spacing
        };
        line.push(Placed {
            letter,
            face,
            advance: advance * size,
        });
    }
    let long: f32 = line.iter().map(|at| at.advance).sum::<f32>() - spacing * size;
    let mut along = match align {
        Align::Start => 0.0,
        Align::Center => -long * 0.5,
        Align::End => -long,
    };
    let mut path = PathBuilder::new();
    for Placed {
        letter,
        face,
        advance,
    } in line
    {
        let glyph = face.and_then(|id| {
            fonts.known.with_face_data(id, |data, index| {
                let face = ttf_parser::Face::parse(data, index).ok()?;
                let glyph = face.glyph_index(letter)?;
                let em = f32::from(face.units_per_em());
                let scale = size / em;
                let mut tracer = Tracer {
                    path: PathBuilder::new(),
                    scale,
                    at: [0.0, 0.0],
                };
                face.outline_glyph(glyph, &mut tracer)?;
                // Letters stand on the middle of their capitals, or of the em box of kanji.
                let tall = if letter.is_ascii() {
                    f32::from(face.capital_height().unwrap_or(face.ascender())) * 0.5
                } else {
                    em * 0.38
                };
                Some((
                    tracer.path.finish()?,
                    f32::from(face.glyph_hor_advance(glyph)?) * scale,
                    tall * scale,
                ))
            })?
        });
        if let Some((outline, wide, middle)) = glyph {
            let place = if vertical {
                let center = [at[0], at[1] + along + size * 0.5];
                let own = Transform::from_translate(-wide * 0.5, middle);
                let own = if turns(letter) {
                    own.post_rotate(90.0)
                } else {
                    own
                };
                own.post_translate(center[0], center[1])
            } else {
                Transform::from_translate(at[0] + along, at[1] + middle)
            };
            if let Some(outline) = outline.transform(place) {
                path.push_path(&outline);
            }
        }
        along += advance;
    }
    path.finish()
}

impl Shape {
    fn path(&self) -> Option<Path> {
        match self {
            Self::Rect {
                at: [x, y, w, h],
                round,
            } => {
                let rect = Rect::from_xywh(*x, *y, w.max(1e-3), h.max(1e-3))?;
                let round = round.min(w.min(*h) * 0.5);
                if round <= 0.0 {
                    return Some(PathBuilder::from_rect(rect));
                }
                let (l, t, r, b) = (rect.left(), rect.top(), rect.right(), rect.bottom());
                let mut path = PathBuilder::new();
                path.move_to(l + round, t);
                path.line_to(r - round, t);
                path.quad_to(r, t, r, t + round);
                path.line_to(r, b - round);
                path.quad_to(r, b, r - round, b);
                path.line_to(l + round, b);
                path.quad_to(l, b, l, b - round);
                path.line_to(l, t + round);
                path.quad_to(l, t, l + round, t);
                path.close();
                path.finish()
            }
            Self::Circle { at, radius } => PathBuilder::from_circle(at[0], at[1], *radius),
            Self::Line { from, to } => {
                let mut path = PathBuilder::new();
                path.move_to(from[0], from[1]);
                path.line_to(to[0], to[1]);
                path.finish()
            }
            Self::Text {
                words,
                at,
                size,
                family,
                weight,
                spacing,
                align,
                vertical,
            } => write(
                words,
                *at,
                *size,
                family.as_deref(),
                *weight,
                *spacing,
                *align,
                *vertical,
            ),
        }
    }
}

/// Letters of `words` that no installed font can draw.
fn missing(words: &str, family: Option<&str>, weight: u16) -> Vec<char> {
    words
        .chars()
        .filter(|letter| !letter.is_whitespace())
        .filter(|letter| fonts().face(*letter, family, weight).is_none())
        .collect()
}

fn outline(path: &Path, wide: f32, scale: f32) -> Option<Path> {
    let stroke = Stroke {
        width: wide.max(0.01),
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    path.stroke(&stroke, scale)
}

/// Three box blurs, which is close to a gaussian one.
fn blur(map: &mut [f32], [wide, high]: [usize; 2], radius: f32) {
    let half = (radius * 0.6).round().max(1.0) as usize;
    let mut other = vec![0.0; map.len()];
    let pass =
        |from: &[f32], to: &mut [f32], many: usize, long: usize, step: usize, next: usize| {
            let share = 1.0 / (2 * half + 1) as f32;
            for line in 0..many {
                let start = line * next;
                let at = |along: isize| {
                    if along < 0 || along as usize >= long {
                        0.0
                    } else {
                        from[start + along as usize * step]
                    }
                };
                let mut sum: f32 = (0..=half as isize).map(&at).sum();
                for along in 0..long as isize {
                    to[start + along as usize * step] = sum * share;
                    sum += at(along + half as isize + 1) - at(along - half as isize);
                }
            }
        };
    for _ in 0..3 {
        pass(map, &mut other, high, wide, 1, wide);
        pass(&other, map, wide, high, wide, 1);
    }
}

impl Artwork {
    fn new(width: u32, height: u32) -> Self {
        let many = (width * height) as usize;
        Self {
            width,
            height,
            color: vec![[0.0; 4]; many],
            surface: vec![[0.0; 6]; many],
        }
    }

    fn lay(&mut self, at: usize, much: f32, color: [f32; 3], paint: &Paint) {
        let much = (much * paint.opacity).clamp(0.0, 1.0);
        if much <= 0.0 {
            return;
        }
        let under = self.color[at];
        let all = much + under[3] * (1.0 - much);
        for (side, channel) in self.color[at].iter_mut().enumerate().take(3) {
            *channel = (color[side] * much + under[side] * under[3] * (1.0 - much)) / all;
        }
        self.color[at][3] = all;
        let surface = &mut self.surface[at];
        for (side, value) in [paint.roughness, paint.metallic, paint.height]
            .into_iter()
            .enumerate()
        {
            if let Some(value) = value {
                surface[side] = mix(surface[side], value, much / surface[side + 3].max(much));
                surface[side + 3] = surface[side + 3].max(much);
            }
        }
    }

    /// Paint `path`, in canvas units, `scale` texels each.
    fn fill(&mut self, path: &Path, paint: &Paint, scale: f32) {
        let Some(path) = path.clone().transform(Transform::from_scale(scale, scale)) else {
            return;
        };
        let bounds = path.bounds();
        let spread = paint.blur * scale;
        let room = (spread * 2.4).ceil() + 2.0;
        let left = (bounds.left() - room).floor().max(0.0);
        let top = (bounds.top() - room).floor().max(0.0);
        let right = (bounds.right() + room).ceil().min(self.width as f32);
        let bottom = (bounds.bottom() + room).ceil().min(self.height as f32);
        if right <= left || bottom <= top {
            return;
        }
        let (wide, high) = ((right - left) as u32, (bottom - top) as u32);
        let Some(mut mask) = Mask::new(wide, high) else {
            return;
        };
        let shift = Transform::from_translate(-left, -top);
        mask.fill_path(&path, FillRule::Winding, true, shift);
        let mut cover: Vec<f32> = mask
            .data()
            .iter()
            .map(|at| f32::from(*at) / 255.0)
            .collect();
        if spread > 0.4 {
            blur(&mut cover, [wide as usize, high as usize], spread);
        }
        let (from, tall) = (bounds.top(), bounds.height().max(1e-3));
        for (at, much) in cover.into_iter().enumerate() {
            if much <= 0.0 {
                continue;
            }
            let x = left as usize + at % wide as usize;
            let y = top as usize + at / wide as usize;
            let color = match paint.to {
                Some(to) => {
                    let down = ((y as f32 - from) / tall).clamp(0.0, 1.0);
                    let of = |a: f32, b: f32| mix(a, b, down);
                    let on = paint.color;
                    [of(on.r, to.r), of(on.g, to.g), of(on.b, to.b)]
                }
                None => [paint.color.r, paint.color.g, paint.color.b],
            };
            self.lay(y * self.width as usize + x, much, color, paint);
        }
    }

    /// Put this on `under`, which covers the same face, or on nothing.
    pub fn onto(&self, under: Option<BakedPbrMaps>, roughness: f32, metallic: f32) -> BakedPbrMaps {
        let Some(mut maps) = under else {
            let mut albedo = Vec::with_capacity(self.color.len() * 4);
            let mut surface = Vec::with_capacity(self.color.len() * 4);
            let mut heights = Vec::with_capacity(self.color.len());
            for (color, own) in self.color.iter().zip(&self.surface) {
                albedo.extend(color.map(byte));
                let rough = mix(roughness, own[0], own[3]);
                let metal = mix(metallic, own[1], own[4]);
                surface.extend([255, byte(rough), byte(metal), 255]);
                heights.push(own[2] * own[5]);
            }
            return BakedPbrMaps {
                width: self.width,
                height: self.height,
                albedo_rgba8: albedo,
                metallic_roughness_rgba8: surface,
                height_field: heights,
                normal_strength: 1.0,
            };
        };
        if maps.width < self.width || maps.height < self.height {
            maps = enlarged(&maps, [self.width, self.height]);
        }
        for y in 0..maps.height {
            for x in 0..maps.width {
                let place = [
                    (x as f32 + 0.5) / maps.width as f32,
                    (y as f32 + 0.5) / maps.height as f32,
                ];
                let (color, own) = self.sample(place);
                let at = (y * maps.width + x) as usize;
                for (side, value) in color[..3].iter().enumerate() {
                    let under = f32::from(maps.albedo_rgba8[at * 4 + side]) / 255.0;
                    maps.albedo_rgba8[at * 4 + side] = byte(mix(under, *value, color[3]));
                }
                for side in 0..2 {
                    let under = f32::from(maps.metallic_roughness_rgba8[at * 4 + 1 + side]) / 255.0;
                    maps.metallic_roughness_rgba8[at * 4 + 1 + side] =
                        byte(mix(under, own[side], own[side + 3]));
                }
                maps.height_field[at] += own[2] * own[5];
            }
        }
        maps
    }

    fn sample(&self, [u, v]: [f32; 2]) -> ([f32; 4], [f32; 6]) {
        let x = (u * self.width as f32 - 0.5).clamp(0.0, self.width as f32 - 1.0);
        let y = (v * self.height as f32 - 0.5).clamp(0.0, self.height as f32 - 1.0);
        let (left, top) = (x as usize, y as usize);
        let right = (left + 1).min(self.width as usize - 1);
        let bottom = (top + 1).min(self.height as usize - 1);
        let (fx, fy) = (x.fract(), y.fract());
        let (mut color, mut surface) = ([0.0; 4], [0.0; 6]);
        for (row, column, much) in [
            (top, left, (1.0 - fx) * (1.0 - fy)),
            (top, right, fx * (1.0 - fy)),
            (bottom, left, (1.0 - fx) * fy),
            (bottom, right, fx * fy),
        ] {
            let at = row * self.width as usize + column;
            let alpha = self.color[at][3];
            for (side, channel) in color.iter_mut().enumerate().take(3) {
                *channel += self.color[at][side] * alpha * much;
            }
            color[3] += alpha * much;
            for (sum, own) in surface.iter_mut().zip(self.surface[at]) {
                *sum += own * much;
            }
        }
        if color[3] > 1e-4 {
            let alpha = color[3];
            for channel in color.iter_mut().take(3) {
                *channel /= alpha;
            }
        }
        (color, surface)
    }

    /// The mean colour where there is any, for the light it throws.
    pub fn mean(&self) -> Color {
        let (mut sum, mut all) = ([0.0_f32; 3], 0.0_f32);
        for [r, g, b, a] in &self.color {
            // Bright parts count for more, as they do in the light it gives.
            let much = a * r.max(*g).max(*b).powi(2);
            for (sum, side) in sum.iter_mut().zip([r, g, b]) {
                *sum += side * much;
            }
            all += much;
        }
        let of = |side: usize| sum[side] / all.max(1e-4);
        Color::rgb(of(0), of(1), of(2))
    }
}

fn enlarged(maps: &BakedPbrMaps, [wide, high]: [u32; 2]) -> BakedPbrMaps {
    let (wide, high) = (wide.max(maps.width), high.max(maps.height));
    let grow = wide as f32 / maps.width as f32;
    let mut out = BakedPbrMaps {
        width: wide,
        height: high,
        albedo_rgba8: Vec::with_capacity((wide * high * 4) as usize),
        metallic_roughness_rgba8: Vec::with_capacity((wide * high * 4) as usize),
        height_field: Vec::with_capacity((wide * high) as usize),
        // The same slopes are spread over more texels.
        normal_strength: (maps.normal_strength * grow).min(32.0),
    };
    for y in 0..high {
        for x in 0..wide {
            let from = (y * maps.height / high * maps.width + x * maps.width / wide) as usize;
            out.albedo_rgba8
                .extend(&maps.albedo_rgba8[from * 4..from * 4 + 4]);
            out.metallic_roughness_rgba8
                .extend(&maps.metallic_roughness_rgba8[from * 4..from * 4 + 4]);
            out.height_field.push(maps.height_field[from]);
        }
    }
    out
}

fn hot(color: Color, much: f32) -> Color {
    Color::rgb(
        mix(color.r, 1.0, much),
        mix(color.g, 1.0, much),
        mix(color.b, 1.0, much),
    )
}

fn hex(rgb: u32) -> Color {
    let of = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
    Color::rgb(of(16), of(8), of(0))
}

fn blend(a: Color, b: Color, much: f32) -> Color {
    Color::rgb(
        mix(a.r, b.r, much),
        mix(a.g, b.g, much),
        mix(a.b, b.b, much),
    )
}

/// The things a drawing is made of.
struct Pen<'a> {
    art: &'a mut Artwork,
    scale: f32,
}

impl Pen<'_> {
    fn block(&mut self, x: f32, y: f32, w: f32, h: f32, paint: &Paint) {
        if let Some(path) = (Shape::Rect {
            at: [x, y, w, h],
            round: 0.0,
        })
        .path()
        {
            self.art.fill(&path, paint, self.scale);
        }
    }

    fn windows(&mut self, windows: &Windows) {
        let [x0, y0, wide, high] = windows.at;
        let (cell_w, cell_h) = (
            wide / windows.columns.max(1) as f32,
            high / windows.rows.max(1) as f32,
        );
        let luck = |row: u32, column: u32, what: u32| {
            chance(
                (column + 1) as i32,
                (row + 1) as i32 * 31,
                windows.seed ^ what,
            )
        };
        for row in 0..windows.rows {
            // Offices leave whole floors on.
            let floor = if chance(row as i32, 7, windows.seed) < 0.18 {
                0.35
            } else {
                0.0
            };
            for column in 0..windows.columns {
                let (w, h) = (cell_w * windows.fill[0], cell_h * windows.fill[1]);
                let x = x0 + column as f32 * cell_w + (cell_w - w) * 0.5;
                let y = y0 + row as f32 * cell_h + (cell_h - h) * 0.45;
                let rim = (w.min(h) * 0.045).max(0.6 / self.scale);
                let frame = Paint::plain(windows.frame).surface(0.42, 0.55);
                self.block(x - rim, y - rim, w + rim * 2.0, h + rim * 2.0, &frame);
                let home = luck(row, column, 1) < windows.lit + floor;
                let glass = Paint::plain(hex(0x0a0d13)).surface(0.045, 0.0);
                self.block(x, y, w, h, &glass);
                if home {
                    self.room([x, y, w, h], windows, &|what| luck(row, column, what));
                } else if luck(row, column, 2) < 0.45 {
                    // Curtains that are drawn, in the dark.
                    let cloth = Paint::plain(hex(0x1b1c20)).faded(0.8);
                    let much = mix(0.3, 1.0, luck(row, column, 3));
                    self.block(x, y, w * much, h, &cloth);
                }
                let post = Paint::plain(windows.frame).surface(0.42, 0.55);
                self.block(x + w * 0.5 - rim * 0.4, y, rim * 0.8, h, &post);
                // The sill, and the shade under it.
                let sill = Paint::plain(blend(windows.frame, hex(0x8a8a88), 0.4));
                self.block(
                    x - rim * 1.6,
                    y + h + rim,
                    w + rim * 3.2,
                    rim * 1.2,
                    &sill.surface(0.6, 0.9),
                );
            }
        }
    }

    /// What is behind a window with the light on.
    fn room(&mut self, [x, y, w, h]: [f32; 4], windows: &Windows, luck: &dyn Fn(u32) -> f32) {
        let warm = luck(4) < windows.warmth;
        let lamp = if warm {
            [hex(0xffc887), hex(0xffd9a6), hex(0xffb86c)][(luck(5) * 2.99) as usize]
        } else {
            [hex(0xe4efff), hex(0xd3e6ff), hex(0xf2f6ff)][(luck(5) * 2.99) as usize]
        };
        let much = mix(0.40, 1.0, luck(6));
        let wall = blend(hex(0x100c0a), lamp, much * 0.80);
        let low = blend(hex(0x0c0908), lamp, much * 0.34);
        let mut back = Paint::plain(wall).surface(0.05, 0.0);
        back.to = Some(low);
        self.block(x, y, w, h, &back);
        // The ceiling and its lamp.
        let ceiling = Paint::plain(blend(wall, lamp, 0.55));
        self.block(x, y, w, h * 0.10, &ceiling);
        let tube = Paint::plain(hot(lamp, 0.5)).blurred(h * 0.02);
        let from = mix(0.1, 0.5, luck(7));
        self.block(x + w * from, y + h * 0.085, w * 0.38, h * 0.045, &tube);
        // Furniture and boxes against the wall.
        let dark = blend(hex(0x0b0908), lamp, much * 0.12);
        for thing in 0..3 {
            let wide = w * mix(0.10, 0.34, luck(20 + thing));
            let tall = h * mix(0.14, 0.52, luck(30 + thing));
            let left = x + (w - wide) * luck(40 + thing);
            let tone = Paint::plain(blend(dark, wall, luck(50 + thing) * 0.5)).blurred(h * 0.006);
            self.block(left, y + h - tall, wide, tall, &tone);
        }
        if luck(8) < 0.16 {
            // Someone is standing there.
            let (at, size) = (x + w * mix(0.25, 0.75, luck(9)), h * 0.5);
            let shade = Paint::plain(blend(dark, hex(0x000000), 0.5)).blurred(h * 0.008);
            if let Some(head) = (Shape::Circle {
                at: [at, y + h - size],
                radius: h * 0.075,
            })
            .path()
            {
                self.art.fill(&head, &shade, self.scale);
            }
            if let Some(body) = (Shape::Rect {
                at: [at - h * 0.13, y + h - size + h * 0.07, h * 0.26, size],
                round: h * 0.09,
            })
            .path()
            {
                self.art.fill(&body, &shade, self.scale);
            }
        }
        let style = luck(10);
        if style < 0.42 {
            let cloth = Paint::plain(blend(hex(0x2c1d14), lamp, much * 0.52)).faded(0.93);
            for (from, wide) in [
                (0.0, mix(0.10, 0.34, luck(11))),
                (1.0, mix(0.10, 0.34, luck(12))),
            ] {
                let left = x + from * (w - w * wide);
                self.block(left, y, w * wide, h, &cloth);
                for fold in 0..4 {
                    let shade = Paint::plain(hex(0x120c08)).faded(0.24).blurred(w * 0.008);
                    let at = left + w * wide * (fold as f32 + 0.5) / 4.0;
                    self.block(at, y, w * wide * 0.09, h, &shade);
                }
            }
        } else if style < 0.70 {
            // A blind, part of the way down.
            let down = h * mix(0.2, 0.9, luck(13));
            let slats = 13;
            for slat in 0..slats {
                let at = y + down * slat as f32 / slats as f32;
                let tone = Paint::plain(blend(hex(0x4a453e), lamp, much * 0.62));
                self.block(x, at, w, down / slats as f32 * 0.74, &tone);
            }
        }
    }

    fn shelves(&mut self, [x, y, w, h]: [f32; 4], rows: u32, seed: u32, opacity: f32) {
        const GOODS: [u32; 12] = [
            0xc8303a, 0x2f7fc4, 0xf0b32c, 0x2f9a5c, 0xe9e2d3, 0x7a3f9a, 0xf07a2c, 0x1f3f7a,
            0xd8d8dc, 0x8c5a32, 0xe85a8c, 0x3fb4b0,
        ];
        let tall = h / rows.max(1) as f32;
        for row in 0..rows {
            let floor = y + (row + 1) as f32 * tall;
            let back = Paint {
                to: Some(hex(0x3a352e)),
                ..Paint::plain(hex(0x8f8778))
            };
            self.block(x, floor - tall, w, tall, &back.faded(opacity));
            let mut at = x;
            let mut which = 0;
            while at < x + w {
                let luck = |what: i32| chance(which * 7 + what, row as i32, seed);
                // The same thing stands there a few times.
                let (wide, high) = (
                    tall * mix(0.16, 0.42, luck(0)),
                    tall * mix(0.45, 0.80, luck(1)),
                );
                let color = hex(GOODS[(luck(2) * 11.99) as usize]);
                let label = hex(GOODS[(luck(3) * 11.99) as usize]);
                for _ in 0..(1.0 + luck(4) * 4.0) as u32 {
                    if at + wide > x + w {
                        break;
                    }
                    let mut side = Paint::plain(hot(color, 0.10)).surface(0.30, 0.4);
                    side.to = Some(blend(color, hex(0x000000), 0.35));
                    side.opacity = opacity;
                    self.block(at, floor - high, wide * 0.93, high, &side);
                    let band = Paint::plain(hot(label, 0.25)).faded(opacity * 0.9);
                    self.block(at, floor - high * 0.68, wide * 0.93, high * 0.30, &band);
                    at += wide;
                }
                at += tall * 0.03;
                which += 1;
            }
            let edge = Paint::plain(hex(0xe8e4da)).surface(0.4, 0.8).faded(opacity);
            self.block(x, floor - tall * 0.075, w, tall * 0.075, &edge);
            // Price tags.
            let step = tall * 0.42;
            for tag in 0..(w / step) as u32 {
                let paint = Paint::plain(if chance(tag as i32, row as i32, seed) < 0.25 {
                    hex(0xf4d02c)
                } else {
                    hex(0xffffff)
                });
                let left = x + (tag as f32 + 0.2) * step;
                self.block(
                    left,
                    floor - tall * 0.07,
                    step * 0.4,
                    tall * 0.055,
                    &paint.faded(opacity),
                );
            }
            let shade = Paint::plain(hex(0x000000)).faded(0.45 * opacity);
            self.block(x, floor - tall, w, tall * 0.10, &shade.blurred(tall * 0.06));
        }
    }
}

impl Canvas3dBundle {
    /// Make image paths absolute, seen from the folder of the `.gr` file.
    pub fn resolve_paths(&mut self, base: &FilePath) {
        for element in &mut self.elements {
            if let Element::Image { path, .. } = element
                && path.is_relative()
            {
                *path = base.join(&*path);
            }
        }
    }

    /// The files it shows.
    pub fn images(&self) -> impl Iterator<Item = &FilePath> {
        self.elements.iter().filter_map(|element| match element {
            Element::Image { path, .. } => Some(path.as_path()),
            _ => None,
        })
    }

    /// Letters that no installed font can draw.
    pub fn missing_letters(&self) -> String {
        let mut all: Vec<char> = Vec::new();
        for element in &self.elements {
            if let Element::Drawn {
                shape:
                    Shape::Text {
                        words,
                        family,
                        weight,
                        ..
                    },
                ..
            } = element
            {
                all.extend(missing(words, family.as_deref(), *weight));
            }
        }
        all.sort_unstable();
        all.dedup();
        all.into_iter().collect()
    }

    /// Draw it.
    pub fn draw(&self) -> Result<Artwork> {
        self.draw_at(self.resolution)
    }

    /// Paint it with another number of pixels for each unit.
    pub fn draw_at(&self, resolution: f32) -> Result<Artwork> {
        let scale = resolution.min(4096.0 / self.width.max(self.height).max(1.0));
        let size = [self.width, self.height].map(|side| (side * scale).round().max(4.0) as u32);
        let mut art = Artwork::new(size[0], size[1]);
        if let Some(paint) = &self.background {
            let all = Shape::Rect {
                at: [0.0, 0.0, self.width, self.height],
                round: 0.0,
            };
            if let Some(path) = all.path() {
                art.fill(&path, paint, scale);
            }
        }
        for element in &self.elements {
            match element {
                Element::Drawn {
                    shape,
                    paint,
                    stroke,
                    neon,
                    rotate,
                } => {
                    let Some(mut path) = shape.path() else {
                        continue;
                    };
                    if rotate.abs() > 1e-3 {
                        let bounds = path.bounds();
                        let (x, y) = (
                            (bounds.left() + bounds.right()) * 0.5,
                            (bounds.top() + bounds.bottom()) * 0.5,
                        );
                        let Some(turned) = path.transform(Transform::from_rotate_at(*rotate, x, y))
                        else {
                            continue;
                        };
                        path = turned;
                    }
                    if let Some(tube) = neon {
                        for (wide, color, much, soft) in [
                            (tube * 3.4, paint.color, 0.30, tube * 5.0),
                            (tube * 1.9, paint.color, 0.75, tube * 1.3),
                            (*tube, hot(paint.color, 0.25), 1.0, 0.0),
                            (tube * 0.42, hot(paint.color, 0.85), 1.0, tube * 0.10),
                        ] {
                            if let Some(line) = outline(&path, wide, scale) {
                                let paint = Paint {
                                    color,
                                    to: None,
                                    opacity: paint.opacity * much,
                                    blur: soft,
                                    ..*paint
                                };
                                art.fill(&line, &paint, scale);
                            }
                        }
                    } else if let Some(wide) = stroke {
                        if let Some(line) = outline(&path, *wide, scale) {
                            art.fill(&line, paint, scale);
                        }
                    } else {
                        art.fill(&path, paint, scale);
                    }
                }
                Element::Image { path, at, opacity } => {
                    picture(&mut art, path, *at, *opacity, scale)
                        .with_context(|| format!("canvas3d '{}'", self.name))?;
                }
                Element::Windows(windows) => Pen {
                    art: &mut art,
                    scale,
                }
                .windows(windows),
                Element::Shelves {
                    at,
                    rows,
                    seed,
                    opacity,
                } => Pen {
                    art: &mut art,
                    scale,
                }
                .shelves(*at, *rows, *seed, *opacity),
                Element::Grime { amount, seed } => dirty(&mut art, *amount, *seed),
            }
        }
        Ok(art)
    }
}

fn picture(
    art: &mut Artwork,
    path: &FilePath,
    [x, y, w, h]: [f32; 4],
    opacity: f32,
    scale: f32,
) -> Result<()> {
    let bytes =
        std::fs::read(path).with_context(|| format!("failed to read image {}", path.display()))?;
    let image = Pixmap::decode_png(&bytes)
        .map_err(|e| anyhow::anyhow!("{} is not a readable PNG: {e}", path.display()))?;
    let (left, top) = (x * scale, y * scale);
    let (wide, high) = ((w * scale).max(1.0), (h * scale).max(1.0));
    let paint = Paint::plain(Color::WHITE).faded(opacity);
    for row in top.max(0.0) as u32..((top + high) as u32).min(art.height) {
        for column in left.max(0.0) as u32..((left + wide) as u32).min(art.width) {
            // The mean of the pixels that fall on this one.
            let span = |at: f32, from: f32, long: f32, many: u32| {
                let first = ((at - from) / long * many as f32).max(0.0) as u32;
                let last = ((at + 1.0 - from) / long * many as f32).ceil() as u32;
                first.min(many - 1)..last.clamp(first.min(many - 1) + 1, many)
            };
            let (mut sum, mut many) = ([0.0_f32; 4], 0.0_f32);
            for from_y in span(row as f32, top, high, image.height()) {
                for from_x in span(column as f32, left, wide, image.width()) {
                    if let Some(pixel) = image.pixel(from_x, from_y) {
                        for (sum, side) in sum.iter_mut().zip([
                            pixel.red(),
                            pixel.green(),
                            pixel.blue(),
                            pixel.alpha(),
                        ]) {
                            *sum += f32::from(side) / 255.0;
                        }
                        many += 1.0;
                    }
                }
            }
            let alpha = sum[3] / many.max(1.0);
            if alpha > 0.0 {
                let color = [0, 1, 2].map(|side| sum[side] / sum[3]);
                art.lay((row * art.width + column) as usize, alpha, color, &paint);
            }
        }
    }
    Ok(())
}

/// Dust and rain marks over everything.
fn dirty(art: &mut Artwork, amount: f32, seed: u32) {
    let (wide, high) = (art.width, art.height);
    let unit = 1.0 / wide.max(high) as f32;
    for row in 0..high {
        for column in 0..wide {
            let at = (row * wide + column) as usize;
            let (x, y) = (column as f32 * unit, row as f32 * unit);
            let streak = smooth(0.45, 0.9, layered(x * 46.0, y * 2.6, 4, seed));
            let cloud = smooth(0.35, 0.95, layered(x * 7.0, y * 7.0, 5, seed ^ 0x55));
            let much = (amount * (0.6 * streak + 0.55 * cloud)).clamp(0.0, 0.92);
            let color = &mut art.color[at];
            for (side, dirt) in color[..3].iter_mut().zip([0.075, 0.066, 0.056]) {
                *side = mix(*side, dirt, much);
            }
            let surface = &mut art.surface[at];
            surface[0] = mix(surface[0], 0.85, much);
            surface[3] = surface[3].max(much);
        }
    }
}

fn paint_of(items: &[Item], color: Color) -> Result<Paint> {
    let hex_of = |name: &str| prop_str(items, name).map(parse_hex_color).transpose();
    let color = hex_of("color")?.unwrap_or(color);
    Ok(Paint {
        color,
        to: hex_of("to_color")?,
        opacity: prop_f32(items, "opacity").unwrap_or(1.0).clamp(0.0, 1.0) * color.a,
        blur: prop_f32(items, "blur").unwrap_or(0.0).max(0.0),
        roughness: prop_f32(items, "roughness").map(|v| v.clamp(0.0, 1.0)),
        metallic: prop_f32(items, "metallic").map(|v| v.clamp(0.0, 1.0)),
        height: prop_f32(items, "height").map(|v| v.clamp(-4.0, 4.0)),
    })
}

fn region(items: &[Item], width: f32, height: f32) -> [f32; 4] {
    let x = prop_f32(items, "x").unwrap_or(0.0);
    let y = prop_f32(items, "y").unwrap_or(0.0);
    [
        x,
        y,
        prop_f32(items, "w").unwrap_or(width - x),
        prop_f32(items, "h").unwrap_or(height - y),
    ]
}

pub fn lower_canvas3d(ext: &MirExtension) -> Result<Canvas3dBundle> {
    let width = prop_f32(&ext.items, "width").unwrap_or(256.0);
    let height = prop_f32(&ext.items, "height").unwrap_or(256.0);
    if !(1.0..=8192.0).contains(&width) || !(1.0..=8192.0).contains(&height) {
        bail!(
            "canvas3d '{}' must be 1 to 8192 units wide and high, got {width} x {height}",
            ext.name
        );
    }
    let family = prop_str(&ext.items, "font").map(str::to_owned);
    let background = match prop_str(&ext.items, "background") {
        Some(color) => {
            let mut paint = Paint::plain(parse_hex_color(color)?);
            paint.opacity = paint.color.a;
            paint.to = prop_str(&ext.items, "background_to")
                .map(parse_hex_color)
                .transpose()?;
            paint.roughness = prop_f32(&ext.items, "roughness");
            paint.metallic = prop_f32(&ext.items, "metallic");
            Some(paint)
        }
        None => None,
    };
    let mut elements = Vec::new();
    for item in &ext.items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        let seed = prop_u32(children, "seed").unwrap_or(1);
        let opacity = prop_f32(children, "opacity").unwrap_or(1.0).clamp(0.0, 1.0);
        let shape = match clause.as_str() {
            "rect" => Shape::Rect {
                at: [
                    slot_f32(item, "x")?,
                    slot_f32(item, "y")?,
                    slot_f32(item, "w")?,
                    slot_f32(item, "h")?,
                ],
                round: prop_f32(children, "round").unwrap_or(0.0).max(0.0),
            },
            "circle" => Shape::Circle {
                at: [slot_f32(item, "x")?, slot_f32(item, "y")?],
                radius: slot_f32(item, "radius")?.max(0.01),
            },
            "line" => Shape::Line {
                from: [slot_f32(item, "x0")?, slot_f32(item, "y0")?],
                to: [slot_f32(item, "x1")?, slot_f32(item, "y1")?],
            },
            "text" => Shape::Text {
                words: slot_str(item, "text")?.to_owned(),
                at: [slot_f32(item, "x")?, slot_f32(item, "y")?],
                size: prop_f32(children, "size").unwrap_or(32.0).max(1.0),
                family: prop_str(children, "font")
                    .map(str::to_owned)
                    .or_else(|| family.clone()),
                weight: prop_u32(children, "weight").unwrap_or(700) as u16,
                spacing: prop_f32(children, "spacing").unwrap_or(0.0),
                align: match prop_str(children, "align") {
                    Some("start") => Align::Start,
                    Some("end") => Align::End,
                    _ => Align::Center,
                },
                vertical: prop_bool(children, "vertical").unwrap_or(false),
            },
            "image" => {
                elements.push(Element::Image {
                    path: PathBuf::from(slot_str(item, "path")?),
                    at: region(children, width, height),
                    opacity,
                });
                continue;
            }
            "windows" => {
                elements.push(Element::Windows(Windows {
                    at: region(children, width, height),
                    columns: slot_u32(item, "columns")?,
                    rows: slot_u32(item, "rows")?,
                    lit: prop_f32(children, "lit").unwrap_or(0.35),
                    seed,
                    warmth: prop_f32(children, "warmth").unwrap_or(0.55),
                    frame: match prop_str(children, "frame_color") {
                        Some(color) => parse_hex_color(color)?,
                        None => hex(0x23252a),
                    },
                    fill: [
                        prop_f32(children, "fill_x")
                            .unwrap_or(0.72)
                            .clamp(0.05, 1.0),
                        prop_f32(children, "fill_y")
                            .unwrap_or(0.62)
                            .clamp(0.05, 1.0),
                    ],
                }));
                continue;
            }
            "shelves" => {
                elements.push(Element::Shelves {
                    at: region(children, width, height),
                    rows: slot_u32(item, "rows")?,
                    seed,
                    opacity,
                });
                continue;
            }
            "grime" => {
                elements.push(Element::Grime {
                    amount: slot_f32(item, "amount")?.clamp(0.0, 1.0),
                    seed,
                });
                continue;
            }
            other => bail!("unexpected canvas3d clause '{other}'"),
        };
        let stroke = prop_f32(children, "stroke");
        elements.push(Element::Drawn {
            // A line has nothing to fill.
            stroke: match shape {
                Shape::Line { .. } => Some(stroke.unwrap_or(2.0)),
                _ => stroke,
            },
            shape,
            paint: paint_of(children, Color::WHITE)?,
            neon: prop_f32(children, "neon").filter(|wide| *wide > 0.0),
            rotate: prop_f32(children, "rotate").unwrap_or(0.0),
        });
    }
    Ok(Canvas3dBundle {
        name: ext.name.clone(),
        width,
        height,
        resolution: prop_f32(&ext.items, "resolution")
            .unwrap_or(2.0)
            .clamp(0.05, 32.0),
        background,
        elements,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(elements: Vec<Element>) -> Canvas3dBundle {
        Canvas3dBundle {
            name: "Test".into(),
            width: 100.0,
            height: 60.0,
            resolution: 2.0,
            background: Some(Paint::plain(hex(0x000000))),
            elements,
        }
    }

    fn drawn(shape: Shape, color: Color) -> Element {
        Element::Drawn {
            shape,
            paint: Paint::plain(color),
            stroke: None,
            neon: None,
            rotate: 0.0,
        }
    }

    #[test]
    fn a_rectangle_is_where_it_was_put() {
        let red = hex(0xff0000);
        let art = canvas(vec![drawn(
            Shape::Rect {
                at: [10.0, 10.0, 20.0, 20.0],
                round: 0.0,
            },
            red,
        )])
        .draw()
        .unwrap();
        assert_eq!((art.width, art.height), (200, 120));
        let maps = art.onto(None, 0.5, 0.0);
        let at = |x: usize, y: usize| &maps.albedo_rgba8[(y * 200 + x) * 4..][..4];
        assert_eq!(at(40, 40), [255, 0, 0, 255]);
        assert_eq!(at(100, 40), [0, 0, 0, 255]);
    }

    #[test]
    fn neon_spills_past_its_tube() {
        let mut sign = drawn(
            Shape::Line {
                from: [20.0, 30.0],
                to: [80.0, 30.0],
            },
            hex(0xff2060),
        );
        if let Element::Drawn { neon, .. } = &mut sign {
            *neon = Some(3.0);
        }
        let art = canvas(vec![sign]).draw().unwrap();
        let at = |x: usize, y: usize| art.color[y * 200 + x];
        // White-hot in the middle, coloured next to it, dark far away.
        assert!(at(100, 60)[1] > 0.6);
        assert!(at(100, 72)[0] > at(100, 72)[1] && at(100, 72)[0] > 0.02);
        assert!(at(100, 118)[0] < 0.02);
    }

    #[test]
    fn lit_windows_are_brighter_than_dark_ones() {
        let light = |lit| {
            let windows = Windows {
                at: [0.0, 0.0, 100.0, 60.0],
                columns: 5,
                rows: 3,
                lit,
                seed: 4,
                warmth: 0.5,
                frame: hex(0x202020),
                fill: [0.7, 0.6],
            };
            let art = canvas(vec![Element::Windows(windows)]).draw().unwrap();
            art.color.iter().map(|at| at[0]).sum::<f32>()
        };
        assert!(light(1.0) > light(0.0) * 3.0);
    }
}
