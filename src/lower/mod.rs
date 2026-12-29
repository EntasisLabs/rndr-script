pub mod board;
pub mod character;
pub mod chart;
pub mod cutscene;
pub mod doc;
pub mod game;
pub mod graph;
pub mod scene3d;
pub mod screen;
pub mod space;
pub mod surface;

use std::collections::BTreeMap;

use anyhow::{Result, bail};
use grapheme_artifact::MirExtension;
use serde::Serialize;

use board::BoardBundle;
use character::CharacterBundle;
use chart::ChartBundle;
use cutscene::CutsceneBundle;
use doc::DocBundle;
use game::GameBundle;
use graph::GraphBundle;
use scene3d::Scene3dBundle;
use screen::ScreenBundle;
use space::SpaceBundle;
use surface::SurfaceSpec;

/// Complete lowered output of an `rndr-dsl` `.gr` file across all 11 capabilities.
#[derive(Debug, Default)]
pub struct Bundle {
    pub screens: BTreeMap<String, ScreenBundle>,
    pub charts: BTreeMap<String, ChartBundle>,
    pub graphs: BTreeMap<String, GraphBundle>,
    pub spaces: BTreeMap<String, SpaceBundle>,
    pub boards: BTreeMap<String, BoardBundle>,
    pub docs: BTreeMap<String, DocBundle>,
    pub scenes3d: BTreeMap<String, Scene3dBundle>,
    pub cutscenes: BTreeMap<String, CutsceneBundle>,
    pub games: BTreeMap<String, GameBundle>,
    pub characters: BTreeMap<String, CharacterBundle>,
    pub surfaces: BTreeMap<String, SurfaceSpec>,
}

/// Serializable summary of every compiled declaration in a [`Bundle`].
#[derive(Debug, Clone, Serialize)]
pub struct BundleSummary {
    pub screens: Vec<String>,
    pub charts: Vec<String>,
    pub graphs: Vec<String>,
    pub spaces: Vec<String>,
    pub boards: Vec<String>,
    pub docs: Vec<String>,
    pub scenes3d: Vec<String>,
    pub cutscenes: Vec<String>,
    pub games: Vec<String>,
    pub characters: Vec<String>,
    pub surfaces: Vec<String>,
}

impl Bundle {
    pub fn summary(&self) -> BundleSummary {
        BundleSummary {
            screens: self.screens.keys().cloned().collect(),
            charts: self.charts.keys().cloned().collect(),
            graphs: self.graphs.keys().cloned().collect(),
            spaces: self.spaces.keys().cloned().collect(),
            boards: self.boards.keys().cloned().collect(),
            docs: self.docs.keys().cloned().collect(),
            scenes3d: self.scenes3d.keys().cloned().collect(),
            cutscenes: self.cutscenes.keys().cloned().collect(),
            games: self.games.keys().cloned().collect(),
            characters: self.characters.keys().cloned().collect(),
            surfaces: self.surfaces.keys().cloned().collect(),
        }
    }

    pub fn total_declarations(&self) -> usize {
        self.screens.len()
            + self.charts.len()
            + self.graphs.len()
            + self.spaces.len()
            + self.boards.len()
            + self.docs.len()
            + self.scenes3d.len()
            + self.cutscenes.len()
            + self.games.len()
            + self.characters.len()
            + self.surfaces.len()
    }
}

/// Lower verified `MirExtension` nodes into real `rndr` capability objects and verify cross-references.
pub fn lower_extensions(extensions: &[MirExtension]) -> Result<Bundle> {
    let mut bundle = Bundle::default();

    for ext in extensions {
        match ext.keyword.as_str() {
            "screen" => {
                bundle
                    .screens
                    .insert(ext.name.clone(), screen::lower_screen(ext)?);
            }
            "chart" => {
                bundle
                    .charts
                    .insert(ext.name.clone(), chart::lower_chart(ext)?);
            }
            "graph" => {
                bundle
                    .graphs
                    .insert(ext.name.clone(), graph::lower_graph(ext)?);
            }
            "space" => {
                bundle
                    .spaces
                    .insert(ext.name.clone(), space::lower_space(ext)?);
            }
            "board" => {
                bundle
                    .boards
                    .insert(ext.name.clone(), board::lower_board(ext)?);
            }
            "doc" => {
                bundle.docs.insert(ext.name.clone(), doc::lower_doc(ext)?);
            }
            "scene3d" => {
                bundle
                    .scenes3d
                    .insert(ext.name.clone(), scene3d::lower_scene3d(ext)?);
            }
            "cutscene" => {
                bundle
                    .cutscenes
                    .insert(ext.name.clone(), cutscene::lower_cutscene(ext)?);
            }
            "game" => {
                bundle
                    .games
                    .insert(ext.name.clone(), game::lower_game(ext)?);
            }
            "character" => {
                bundle
                    .characters
                    .insert(ext.name.clone(), character::lower_character(ext)?);
            }
            "surface" => {
                bundle
                    .surfaces
                    .insert(ext.name.clone(), surface::lower_surface(ext)?);
            }
            other => bail!("unknown rndr extension keyword '{other}'"),
        }
    }

    // Cross-declaration semantic validation (fail closed on broken references).
    for scr in bundle.screens.values() {
        for emb in &scr.embeds {
            let exists = match emb.kind.as_str() {
                "chart" => bundle.charts.contains_key(&emb.target),
                "graph" => bundle.graphs.contains_key(&emb.target),
                "space" => bundle.spaces.contains_key(&emb.target),
                "board" => bundle.boards.contains_key(&emb.target),
                "doc" => bundle.docs.contains_key(&emb.target),
                "scene3d" => bundle.scenes3d.contains_key(&emb.target),
                "cutscene" => bundle.cutscenes.contains_key(&emb.target),
                "game" => bundle.games.contains_key(&emb.target),
                "surface" => bundle.surfaces.contains_key(&emb.target),
                _ => false,
            };
            if !exists {
                bail!(
                    "screen '{}' embeds unknown {} '{}'",
                    scr.name,
                    emb.kind,
                    emb.target
                );
            }
        }
    }

    for g in bundle.games.values() {
        if let Some(hero) = &g.hero_character
            && !bundle.characters.contains_key(hero)
        {
            bail!("game '{}' references unknown character '{}'", g.name, hero);
        }
    }

    Ok(bundle)
}
