use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_character::{
    Beard, Build, Complexion, Cut, Finish, Garment, Hair, Person, Style, sliders,
};

use crate::helpers::{parse_hex_color, prop_f32, prop_str, slot_f32, slot_str};

/// A compiled procedural 3D character (`rndr_character::Person`) capable of `.to_glb()`.
#[derive(Debug, Clone)]
pub struct CharacterBundle {
    pub name: String,
    pub person: Person,
}

impl CharacterBundle {
    /// Export this character to a standard `.glb` binary asset.
    pub fn to_glb(&self) -> Result<Vec<u8>> {
        self.person
            .to_glb()
            .map_err(|e| anyhow::anyhow!("character '{}' glb export failed: {e}", self.name))
    }
}

/// Resolve a user-supplied slider name against `rndr_character::sliders()` (case-insensitive,
/// allowing underscores in place of spaces), returning the canonical slider name or an error
/// with suggestions.
fn resolve_slider_name(input: &str) -> Result<&'static str> {
    let norm = |s: &str| {
        s.chars()
            .map(|c| {
                if c == '_' || c == '-' {
                    ' '
                } else {
                    c.to_ascii_lowercase()
                }
            })
            .collect::<String>()
    };
    let needle = norm(input.trim());
    let all: Vec<_> = sliders().collect();
    if let Some(found) = all.iter().find(|s| norm(s.name) == needle) {
        return Ok(found.name);
    }
    let suggestions: Vec<&str> = all
        .iter()
        .filter(|s| {
            let candidate = norm(s.name);
            candidate.contains(&needle)
                || needle
                    .split_whitespace()
                    .any(|word| word.len() >= 3 && candidate.contains(word))
        })
        .take(6)
        .map(|s| s.name)
        .collect();
    if suggestions.is_empty() {
        bail!(
            "unknown character slider '{input}' — run `rndr-script sliders` to list all valid anatomy and face sliders"
        );
    }
    bail!(
        "unknown character slider '{input}' (did you mean: {}? Run `rndr-script sliders` to list all)",
        suggestions.join(", ")
    );
}

pub fn lower_character(ext: &MirExtension) -> Result<CharacterBundle> {
    // Default to `Style::Real` (1024px subsurface-blood skin maps, skin pores, strand hair,
    // cloth weave, lip folds, eye sockets) unless the author explicitly requests `simple`.
    let style = match prop_str(&ext.items, "preset").unwrap_or("real") {
        "simple" => Style::Simple,
        "real" => Style::Real,
        other => bail!("unsupported character preset '{other}'"),
    };

    let mut build = Build::default();
    if let Some(v) = prop_f32(&ext.items, "man") {
        build.man = v;
    }
    if let Some(v) = prop_f32(&ext.items, "tall") {
        build.tall = v;
    }
    if let Some(v) = prop_f32(&ext.items, "muscle") {
        build.muscle = v;
    }
    if let Some(v) = prop_f32(&ext.items, "weight") {
        build.weight = v;
    }
    if let Some(v) = prop_f32(&ext.items, "age") {
        build.age = v;
    }
    if let Some(v) = prop_f32(&ext.items, "ideal") {
        build.ideal = v.clamp(0.0, 1.0);
    }
    let african = prop_f32(&ext.items, "african");
    let asian = prop_f32(&ext.items, "asian");
    let european = prop_f32(&ext.items, "european");
    if african.is_some() || asian.is_some() || european.is_some() {
        build.looks = [
            african.unwrap_or(0.0).max(0.0),
            asian.unwrap_or(0.0).max(0.0),
            european.unwrap_or(0.0).max(0.0),
        ];
    }

    let hair = match prop_str(&ext.items, "hair") {
        Some("none") | None => None,
        Some("buzz") => Some(Hair::Buzz),
        Some("short") => Some(Hair::Short),
        Some("swept") => Some(Hair::Swept),
        Some("spiky") => Some(Hair::Spiky),
        Some("bob") => Some(Hair::Bob),
        Some("long") => Some(Hair::Long),
        Some("ponytail") => Some(Hair::Ponytail),
        Some("bun") => Some(Hair::Bun),
        Some(other) => bail!("unsupported hair style '{other}'"),
    };

    let beard = match prop_str(&ext.items, "beard") {
        Some("none") | None => None,
        Some("moustache") => Some(Beard::Moustache),
        Some("goatee") => Some(Beard::Goatee),
        Some("short") => Some(Beard::Short),
        Some("full") => Some(Beard::Full),
        Some(other) => bail!("unsupported beard style '{other}'"),
    };

    let mut complexion = Complexion::default();
    if let Some(v) = prop_f32(&ext.items, "freckles") {
        complexion.freckles = v.clamp(0.0, 1.0);
    }
    if let Some(v) = prop_f32(&ext.items, "blush") {
        complexion.blush = v.clamp(0.0, 1.0);
    }
    if let Some(v) = prop_f32(&ext.items, "liner") {
        complexion.liner = v.clamp(0.0, 1.0);
    }
    if let Some(v) = prop_f32(&ext.items, "lipstick") {
        complexion.lipstick = v.clamp(0.0, 1.0);
    }
    if let Some(hex) = prop_str(&ext.items, "lip_color") {
        let c = parse_hex_color(hex)?;
        complexion.lip_color = [c.r, c.g, c.b];
    }

    let mut clothes = Vec::new();
    for item in &ext.items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        match clause.as_str() {
            "slider" => {
                let raw_name = slot_str(item, "name")?;
                let canonical = resolve_slider_name(raw_name)?;
                let val = slot_f32(item, "value")?;
                build.set(canonical, val);
            }
            "wear" => {
                let cut = match slot_str(item, "cut")? {
                    "tank" => Cut::Tank,
                    "tee" => Cut::Tee,
                    "shirt" => Cut::Shirt,
                    "jacket" => Cut::Jacket,
                    "hoodie" => Cut::Hoodie,
                    "blazer" => Cut::Blazer,
                    "turtleneck" => Cut::Turtleneck,
                    "trousers" => Cut::Trousers,
                    "leggings" => Cut::Leggings,
                    "skirt" => Cut::Skirt,
                    "shoes" => Cut::Shoes,
                    "boots" => Cut::Boots,
                    "gloves" => Cut::Gloves,
                    "belt" => Cut::Belt,
                    "tie" => Cut::Tie,
                    "glasses" => Cut::Glasses,
                    "headphones" => Cut::Headphones,
                    "headband" => Cut::Headband,
                    other => bail!("unsupported garment cut '{other}'"),
                };
                let c = parse_hex_color(slot_str(item, "color")?)?;
                let mut finish = match slot_str(item, "material")? {
                    "cloth" => Finish::cloth(c.r, c.g, c.b),
                    "leather" => Finish::leather(c.r, c.g, c.b),
                    "metal" => Finish::new(c.r, c.g, c.b, 0.90, 0.25),
                    "steel" => Finish::new(c.r, c.g, c.b, 0.94, 0.22),
                    "gold" => Finish::new(c.r, c.g, c.b, 0.96, 0.18),
                    "silk" => Finish::new(c.r, c.g, c.b, 0.0, 0.36),
                    "wool" => Finish::new(c.r, c.g, c.b, 0.0, 0.95),
                    "denim" => Finish::new(c.r, c.g, c.b, 0.0, 0.86),
                    "velvet" => Finish::new(c.r, c.g, c.b, 0.0, 0.82),
                    "rubber" => Finish::new(c.r, c.g, c.b, 0.0, 0.52),
                    other => bail!("unsupported garment material '{other}'"),
                };
                if let Some(r) = prop_f32(children, "roughness") {
                    finish.roughness = r.clamp(0.04, 1.0);
                }
                if let Some(m) = prop_f32(children, "metallic") {
                    finish.metallic = m.clamp(0.0, 1.0);
                }
                let mut garment = Garment::new(cut, finish);
                if let Some(s) = prop_f32(children, "sleeves") {
                    garment.sleeves = s.clamp(0.0, 1.0);
                }
                if let Some(l) = prop_f32(children, "length") {
                    garment.length = l.clamp(0.0, 1.0);
                }
                if let Some(lo) = prop_f32(children, "loose") {
                    garment.loose = lo.clamp(0.0, 1.0);
                }
                clothes.push(garment);
            }
            other => bail!("unexpected character clause '{other}'"),
        }
    }

    let mut person = Person {
        style,
        build,
        hair,
        beard,
        complexion,
        clothes,
        ..Person::default()
    };
    if let Some(hex) = prop_str(&ext.items, "skin_color") {
        let c = parse_hex_color(hex)?;
        person.skin.color = c;
    }
    if let Some(r) = prop_f32(&ext.items, "skin_roughness") {
        person.skin.roughness = r.clamp(0.04, 1.0);
    }
    if let Some(hex) = prop_str(&ext.items, "hair_color") {
        let c = parse_hex_color(hex)?;
        person.hair_color.color = c;
    }
    if let Some(r) = prop_f32(&ext.items, "hair_roughness") {
        person.hair_color.roughness = r.clamp(0.04, 1.0);
    }
    if let Some(hex) = prop_str(&ext.items, "eye_color") {
        person.eyes = parse_hex_color(hex)?;
    }
    if let Some(v) = prop_f32(&ext.items, "fringe") {
        person.fringe = v.clamp(0.0, 1.0);
    }
    if let Some(v) = prop_f32(&ext.items, "locks") {
        person.locks = v.clamp(0.0, 1.0);
    }

    Ok(CharacterBundle {
        name: ext.name.clone(),
        person,
    })
}
