use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_core::Color;
use rndr_motion::glam::Vec3;
use rndr_motion::{Document, Edit, Object, Play, Project, Role, Shape, Track};
use serde::Serialize;

use crate::helpers::{
    call_positional, parse_hex_color, prop_f32, prop_str, prop_u32, slot_call, slot_f32, slot_str,
};
use crate::lower::scene3d::{parse_role, parse_sky_kind};

/// A declarative game event rule lowered from `rule on <event> <action>`.
#[derive(Debug, Clone, Serialize)]
pub struct GameRule {
    pub event: String,
    pub action: String,
    pub args: Vec<serde_json::Value>,
}

/// A placed piece in a game level.
#[derive(Debug, Clone, Serialize)]
pub struct PlacedPiece {
    pub piece: String,
    pub position: [f32; 3],
}

/// A spawned 3D asset reference placed inside a game level.
#[derive(Debug, Clone, Serialize)]
pub struct SpawnedAsset {
    pub name: String,
    pub asset: String,
    pub position: [f32; 3],
}

/// A vehicle placed in a game level (backed by `rndr_game::vehicle`).
#[derive(Debug, Clone, Serialize)]
pub struct VehicleSpec {
    pub name: String,
    pub kind: String,
    pub position: [f32; 3],
    pub mass: f32,
    pub max_speed: f32,
    pub suspension_stiffness: f32,
}

/// A ragdoll actor placed in a game level (backed by `rndr_game::ragdoll`).
#[derive(Debug, Clone, Serialize)]
pub struct RagdollSpec {
    pub name: String,
    pub rig: String,
    pub position: [f32; 3],
}

/// A compiled 3D game level backed by `rndr_motion::Document` (the same scene
/// representation used by `rndr_game::Level` and playable via `rndr_motion::Play`).
#[derive(Debug, Clone)]
pub struct GameBundle {
    pub name: String,
    pub title: String,
    pub lives: u32,
    pub controls: Option<String>,
    pub hud: Option<String>,
    pub world: Option<String>,
    pub hero_character: Option<String>,
    pub spawned_assets: Vec<SpawnedAsset>,
    pub vehicles: Vec<VehicleSpec>,
    pub ragdolls: Vec<RagdollSpec>,
    pub document: Document,
    pub pieces: Vec<PlacedPiece>,
    pub rules: Vec<GameRule>,
}

impl GameBundle {
    /// Start a headless playable session (`rndr_motion::Play`) at frame 0.
    pub fn start_play(&self) -> Option<Play> {
        Play::new(&self.document, None, 0.0)
    }
}

pub fn lower_game(ext: &MirExtension) -> Result<GameBundle> {
    let title = prop_str(&ext.items, "title")
        .unwrap_or(&ext.name)
        .to_string();
    let lives = prop_u32(&ext.items, "lives").unwrap_or(3);
    let controls = prop_str(&ext.items, "controls").map(str::to_string);
    let hud = prop_str(&ext.items, "hud").map(str::to_string);
    let world = prop_str(&ext.items, "world").map(str::to_string);
    let mut project = Project::new(Document::default());

    if let Some(sky) = prop_str(&ext.items, "sky") {
        project
            .edit(Edit::PickSky(Some(parse_sky_kind(sky)?)))
            .map_err(|e| anyhow::anyhow!("game '{}' set sky failed: {e:?}", ext.name))?;
    }

    // Spawn default hero stand-in at origin so `Play::new` always has a playable hero.
    let mut hero = Object::new(Shape::Cube, "Hero", Color::rgb(0.36, 0.55, 0.94));
    hero.role = Role::Hero;
    hero.position = Track::new(Vec3::new(0.0, 1.0, 0.0));
    hero.scale = Track::new(Vec3::new(0.8, 1.8, 0.8));
    project
        .edit(Edit::Add(Box::new(hero)))
        .map_err(|e| anyhow::anyhow!("game '{}' add hero failed: {e:?}", ext.name))?;

    let mut hero_character = None;
    let mut spawned_assets = Vec::new();
    let mut vehicles = Vec::new();
    let mut ragdolls = Vec::new();
    let mut rules = Vec::new();
    let mut pieces = Vec::new();

    for item in &ext.items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        match clause.as_str() {
            "hero" => {
                hero_character = Some(slot_str(item, "character")?.to_string());
            }
            "spawn_asset" => {
                let name = slot_str(item, "name")?.to_string();
                let asset = slot_str(item, "asset")?.to_string();
                let pos = [
                    slot_f32(item, "x")?,
                    slot_f32(item, "y")?,
                    slot_f32(item, "z")?,
                ];
                let mut obj = Object::new(Shape::Cube, &name, Color::rgb(0.45, 0.52, 0.68));
                obj.role = Role::Scenery;
                obj.position = Track::new(Vec3::from_array(pos));
                project.edit(Edit::Add(Box::new(obj))).map_err(|e| {
                    anyhow::anyhow!("game '{}' spawn_asset '{name}' failed: {e:?}", ext.name)
                })?;
                spawned_assets.push(SpawnedAsset {
                    name,
                    asset,
                    position: pos,
                });
            }
            "place" => {
                let piece = slot_str(item, "piece")?;
                let pos = [
                    slot_f32(item, "x")?,
                    slot_f32(item, "y")?,
                    slot_f32(item, "z")?,
                ];
                let (role, shape, color, scale) = match piece {
                    "wall" => (
                        Role::Solid,
                        Shape::Cube,
                        Color::rgb(0.55, 0.58, 0.65),
                        [4.0, 3.0, 0.6],
                    ),
                    "floor" => (
                        Role::Solid,
                        Shape::Cube,
                        Color::rgb(0.44, 0.60, 0.42),
                        [6.0, 0.3, 6.0],
                    ),
                    "ramp" => (
                        Role::Solid,
                        Shape::Cube,
                        Color::rgb(0.44, 0.50, 0.71),
                        [3.0, 1.0, 4.0],
                    ),
                    "stairs" => (
                        Role::Solid,
                        Shape::Cube,
                        Color::rgb(0.55, 0.58, 0.65),
                        [3.0, 1.5, 4.0],
                    ),
                    "platform" => (
                        Role::Solid,
                        Shape::Cube,
                        Color::rgb(0.31, 0.70, 0.60),
                        [3.0, 0.5, 3.0],
                    ),
                    "mover" => (
                        Role::Solid,
                        Shape::Cube,
                        Color::rgb(0.31, 0.70, 0.60),
                        [2.5, 0.4, 2.5],
                    ),
                    "crates" => (
                        Role::Loose,
                        Shape::Cube,
                        Color::rgb(0.75, 0.54, 0.33),
                        [1.0, 1.0, 1.0],
                    ),
                    "coin_row" | "coin_arc" => (
                        Role::Coin,
                        Shape::Cylinder,
                        Color::rgb(0.95, 0.76, 0.24),
                        [0.5, 0.15, 0.5],
                    ),
                    "hammer" | "lava" => (
                        Role::Danger,
                        Shape::Cube,
                        Color::rgb(0.88, 0.28, 0.24),
                        [2.5, 0.5, 1.5],
                    ),
                    "door" => (
                        Role::Door,
                        Shape::Cube,
                        Color::rgb(0.54, 0.35, 0.23),
                        [2.0, 3.0, 0.4],
                    ),
                    "checkpoint" => (
                        Role::Checkpoint,
                        Shape::Cylinder,
                        Color::rgb(0.25, 0.62, 0.85),
                        [0.4, 2.0, 0.4],
                    ),
                    "goal" => (
                        Role::Goal,
                        Shape::Cube,
                        Color::rgb(0.30, 0.68, 0.36),
                        [2.5, 3.0, 0.5],
                    ),
                    other => bail!("unsupported game piece '{other}'"),
                };
                let mut obj = Object::new(shape, piece, color);
                obj.role = role;
                obj.position = Track::new(Vec3::from_array(pos));
                obj.scale = Track::new(Vec3::from_array(scale));
                project.edit(Edit::Add(Box::new(obj))).map_err(|e| {
                    anyhow::anyhow!("game '{}' place '{piece}' failed: {e:?}", ext.name)
                })?;
                pieces.push(PlacedPiece {
                    piece: piece.to_string(),
                    position: pos,
                });
            }
            "block_obj" => {
                let obj_name = slot_str(item, "name")?;
                let role = parse_role(slot_str(item, "role")?)?;
                let color = match prop_str(children, "color") {
                    Some(hex) => parse_hex_color(hex)?,
                    None => Color::rgb(0.85, 0.35, 0.25),
                };
                let pos = [
                    prop_f32(children, "x").unwrap_or(0.0),
                    prop_f32(children, "y").unwrap_or(0.5),
                    prop_f32(children, "z").unwrap_or(0.0),
                ];
                let mut obj = Object::new(Shape::Cube, obj_name, color);
                obj.role = role;
                obj.position = Track::new(Vec3::from_array(pos));
                project.edit(Edit::Add(Box::new(obj))).map_err(|e| {
                    anyhow::anyhow!("game '{}' add '{obj_name}' failed: {e:?}", ext.name)
                })?;
                pieces.push(PlacedPiece {
                    piece: obj_name.to_string(),
                    position: pos,
                });
            }
            "vehicle" => {
                let name = slot_str(item, "name")?.to_string();
                let kind = slot_str(item, "kind")?.to_string();
                let pos = [
                    slot_f32(item, "x")?,
                    slot_f32(item, "y")?,
                    slot_f32(item, "z")?,
                ];
                vehicles.push(VehicleSpec {
                    name,
                    kind,
                    position: pos,
                    mass: prop_f32(children, "mass").unwrap_or(1200.0),
                    max_speed: prop_f32(children, "max_speed").unwrap_or(28.0),
                    suspension_stiffness: prop_f32(children, "suspension_stiffness")
                        .unwrap_or(35.0),
                });
            }
            "ragdoll" => {
                let name = slot_str(item, "name")?.to_string();
                let rig = slot_str(item, "rig")?.to_string();
                let pos = [
                    slot_f32(item, "x")?,
                    slot_f32(item, "y")?,
                    slot_f32(item, "z")?,
                ];
                ragdolls.push(RagdollSpec {
                    name,
                    rig,
                    position: pos,
                });
            }
            "rule" => {
                let event = slot_str(item, "event")?.to_string();
                let call = slot_call(item, "action")?;
                let args = call_positional(call).into_iter().cloned().collect();
                rules.push(GameRule {
                    event,
                    action: call.call.clone(),
                    args,
                });
            }
            other => bail!("unexpected game clause '{other}'"),
        }
    }

    Ok(GameBundle {
        name: ext.name.clone(),
        title,
        lives,
        controls,
        hud,
        world,
        hero_character,
        spawned_assets,
        vehicles,
        ragdolls,
        document: project.document().clone(),
        pieces,
        rules,
    })
}
