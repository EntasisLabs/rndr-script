use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_character::{Beard, Build, Complexion, Cut, Finish, Garment, Hair, Person, Style};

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

pub fn lower_character(ext: &MirExtension) -> Result<CharacterBundle> {
    let style = match prop_str(&ext.items, "preset").unwrap_or("simple") {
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

    let hair = match prop_str(&ext.items, "hair") {
        Some("buzz") => Some(Hair::Buzz),
        Some("short") => Some(Hair::Short),
        Some("swept") => Some(Hair::Swept),
        Some("spiky") => Some(Hair::Spiky),
        Some("bob") => Some(Hair::Bob),
        Some("long") => Some(Hair::Long),
        Some("ponytail") => Some(Hair::Ponytail),
        Some("bun") => Some(Hair::Bun),
        Some(other) => bail!("unsupported hair style '{other}'"),
        None => None,
    };

    let beard = match prop_str(&ext.items, "beard") {
        Some("moustache") => Some(Beard::Moustache),
        Some("goatee") => Some(Beard::Goatee),
        Some("short") => Some(Beard::Short),
        Some("full") => Some(Beard::Full),
        Some(other) => bail!("unsupported beard style '{other}'"),
        None => None,
    };

    let mut complexion = Complexion::default();
    if let Some(v) = prop_f32(&ext.items, "freckles") {
        complexion.freckles = v;
    }
    if let Some(v) = prop_f32(&ext.items, "liner") {
        complexion.liner = v;
    }

    let mut clothes = Vec::new();
    for item in &ext.items {
        let Item::Clause { clause, .. } = item else {
            continue;
        };
        match clause.as_str() {
            "slider" => {
                let name = slot_str(item, "name")?;
                let val = slot_f32(item, "value")?;
                build.set(name, val);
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
                let finish = match slot_str(item, "material")? {
                    "cloth" => Finish::cloth(c.r, c.g, c.b),
                    "leather" => Finish::leather(c.r, c.g, c.b),
                    "metal" => Finish::new(c.r, c.g, c.b, 0.9, 0.25),
                    other => bail!("unsupported garment material '{other}'"),
                };
                clothes.push(Garment::new(cut, finish));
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
    if let Some(v) = prop_f32(&ext.items, "fringe") {
        person.fringe = v;
    }
    if let Some(v) = prop_f32(&ext.items, "locks") {
        person.locks = v;
    }

    Ok(CharacterBundle {
        name: ext.name.clone(),
        person,
    })
}
