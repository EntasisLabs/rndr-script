pub mod app;
pub mod asset;
pub mod board;
pub mod canvas3d;
pub mod character;
pub mod chart;
pub mod controls;
pub mod cutscene;
pub mod doc;
pub mod dress;
pub mod game;
pub mod graph;
pub mod hud;
pub mod material;
pub mod paint;
pub mod scene3d;
pub mod screen;
pub mod space;
pub mod surface;
pub mod world;

use std::collections::BTreeMap;

use anyhow::{Result, bail};
use grapheme_artifact::MirExtension;
use serde::Serialize;

use app::AppManifest;
use asset::AssetBundle;
use board::BoardBundle;
use canvas3d::Canvas3dBundle;
use character::CharacterBundle;
use chart::ChartBundle;
use controls::ControlsBundle;
use cutscene::CutsceneBundle;
use doc::DocBundle;
use game::GameBundle;
use graph::GraphBundle;
use hud::HudBundle;
use material::MaterialBundle;
use scene3d::Scene3dBundle;
use screen::ScreenBundle;
use space::SpaceBundle;
use surface::SurfaceSpec;
use world::WorldBundle;

/// Complete lowered output of an `rndr-script` `.gr` file across all 17 capabilities.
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
    pub materials: BTreeMap<String, MaterialBundle>,
    pub canvases3d: BTreeMap<String, Canvas3dBundle>,
    pub assets: BTreeMap<String, AssetBundle>,
    pub controls: BTreeMap<String, ControlsBundle>,
    pub huds: BTreeMap<String, HudBundle>,
    pub worlds: BTreeMap<String, WorldBundle>,
    pub apps: BTreeMap<String, AppManifest>,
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
    pub materials: Vec<String>,
    pub canvases3d: Vec<String>,
    pub assets: Vec<String>,
    pub controls: Vec<String>,
    pub huds: Vec<String>,
    pub worlds: Vec<String>,
    pub apps: Vec<String>,
}

impl Bundle {
    /// Look for image files next to the `.gr` file at `source`, rather than in the working
    /// directory.
    pub fn resolve_paths(&mut self, source: &std::path::Path) {
        let base = source.parent().unwrap_or(std::path::Path::new("."));
        for canvas in self.canvases3d.values_mut() {
            canvas.resolve_paths(base);
        }
        for asset in self.assets.values_mut() {
            asset.resolve_paths(base);
        }
        self.share_canvases();
    }

    /// Scenes bake artwork that is declared next to them.
    fn share_canvases(&mut self) {
        let shared = std::sync::Arc::new(self.canvases3d.clone());
        for scene in self.scenes3d.values_mut() {
            scene.canvases = std::sync::Arc::clone(&shared);
        }
    }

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
            materials: self.materials.keys().cloned().collect(),
            canvases3d: self.canvases3d.keys().cloned().collect(),
            assets: self.assets.keys().cloned().collect(),
            controls: self.controls.keys().cloned().collect(),
            huds: self.huds.keys().cloned().collect(),
            worlds: self.worlds.keys().cloned().collect(),
            apps: self.apps.keys().cloned().collect(),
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
            + self.materials.len()
            + self.canvases3d.len()
            + self.assets.len()
            + self.controls.len()
            + self.huds.len()
            + self.worlds.len()
            + self.apps.len()
    }

    pub fn has_declaration(&self, kind: &str, target: &str) -> bool {
        match kind {
            "screen" => self.screens.contains_key(target),
            "chart" => self.charts.contains_key(target),
            "graph" => self.graphs.contains_key(target),
            "space" => self.spaces.contains_key(target),
            "board" => self.boards.contains_key(target),
            "doc" => self.docs.contains_key(target),
            "scene3d" => self.scenes3d.contains_key(target),
            "cutscene" => self.cutscenes.contains_key(target),
            "game" => self.games.contains_key(target),
            "character" => self.characters.contains_key(target),
            "surface" => self.surfaces.contains_key(target),
            "material" => self.materials.contains_key(target),
            "canvas3d" => self.canvases3d.contains_key(target),
            "asset" => self.assets.contains_key(target),
            "controls" => self.controls.contains_key(target),
            "hud" => self.huds.contains_key(target),
            "world" => self.worlds.contains_key(target),
            "app" => self.apps.contains_key(target),
            _ => false,
        }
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
            "material" => {
                bundle
                    .materials
                    .insert(ext.name.clone(), material::lower_material(ext)?);
            }
            "canvas3d" => {
                bundle
                    .canvases3d
                    .insert(ext.name.clone(), canvas3d::lower_canvas3d(ext)?);
            }
            "asset" => {
                bundle
                    .assets
                    .insert(ext.name.clone(), asset::lower_asset(ext)?);
            }
            "controls" => {
                bundle
                    .controls
                    .insert(ext.name.clone(), controls::lower_controls(ext)?);
            }
            "hud" => {
                bundle.huds.insert(ext.name.clone(), hud::lower_hud(ext)?);
            }
            "world" => {
                bundle
                    .worlds
                    .insert(ext.name.clone(), world::lower_world(ext)?);
            }
            "app" => {
                bundle.apps.insert(ext.name.clone(), app::lower_app(ext)?);
            }
            other => bail!("unknown rndr extension keyword '{other}'"),
        }
    }

    // Cross-declaration semantic validation (fail closed on broken references).
    for scr in bundle.screens.values() {
        for emb in &scr.embeds {
            if !bundle.has_declaration(&emb.kind, &emb.target) {
                bail!(
                    "screen '{}' embeds unknown {} '{}'",
                    scr.name,
                    emb.kind,
                    emb.target
                );
            }
        }
    }

    for ast in bundle.assets.values() {
        if let Some(mat) = &ast.material_ref
            && !bundle.materials.contains_key(mat)
        {
            bail!("asset '{}' references unknown material '{}'", ast.name, mat);
        }
    }

    for sc in bundle.scenes3d.values() {
        for dress in &sc.dressed {
            if let Some(scene3d::ObjectSurface::Material(mat)) = &dress.surface
                && !bundle.materials.contains_key(mat)
            {
                bail!("scene3d '{}' references unknown material '{mat}'", sc.name);
            }
            if let Some(canvas) = &dress.canvas
                && !bundle.canvases3d.contains_key(canvas)
            {
                bail!(
                    "scene3d '{}' references unknown canvas3d '{canvas}'",
                    sc.name
                );
            }
        }
        for placed in &sc.placed_models {
            if placed.is_character {
                if !bundle.characters.contains_key(&placed.target) {
                    bail!(
                        "scene3d '{}' places unknown character '{}'",
                        sc.name,
                        placed.target
                    );
                }
            } else if !bundle.assets.contains_key(&placed.target) {
                bail!(
                    "scene3d '{}' places unknown asset '{}'",
                    sc.name,
                    placed.target
                );
            }
        }
    }

    for cs in bundle.cutscenes.values() {
        for actor in &cs.actors {
            let exists = bundle.characters.contains_key(&actor.rig)
                || bundle.assets.contains_key(&actor.rig);
            if !exists {
                bail!(
                    "cutscene '{}' actor '{}' references unknown character/asset '{}'",
                    cs.name,
                    actor.name,
                    actor.rig
                );
            }
        }
    }

    for g in bundle.games.values() {
        if let Some(hero) = &g.hero_character
            && !bundle.characters.contains_key(hero)
            && !bundle.assets.contains_key(hero)
        {
            bail!("game '{}' references unknown character '{}'", g.name, hero);
        }
        if let Some(ctrl) = &g.controls
            && !bundle.controls.contains_key(ctrl)
        {
            bail!("game '{}' references unknown controls '{}'", g.name, ctrl);
        }
        if let Some(hud) = &g.hud
            && !bundle.huds.contains_key(hud)
        {
            bail!("game '{}' references unknown hud '{}'", g.name, hud);
        }
        if let Some(world) = &g.world
            && !bundle.worlds.contains_key(world)
        {
            bail!("game '{}' references unknown world '{}'", g.name, world);
        }
        for sa in &g.spawned_assets {
            if !bundle.assets.contains_key(&sa.asset) {
                bail!(
                    "game '{}' spawns unknown asset '{}' as '{}'",
                    g.name,
                    sa.asset,
                    sa.name
                );
            }
        }
        for rd in &g.ragdolls {
            let exists =
                bundle.characters.contains_key(&rd.rig) || bundle.assets.contains_key(&rd.rig);
            if !exists {
                bail!(
                    "game '{}' ragdoll '{}' references unknown character/asset '{}'",
                    g.name,
                    rd.name,
                    rd.rig
                );
            }
        }
    }

    for app in bundle.apps.values() {
        if let Some(scr) = &app.entry_screen
            && !bundle.screens.contains_key(scr)
        {
            bail!(
                "app '{}' references unknown entry_screen '{}'",
                app.name,
                scr
            );
        }
        if let Some(ctrl) = &app.controls
            && !bundle.controls.contains_key(ctrl)
        {
            bail!("app '{}' references unknown controls '{}'", app.name, ctrl);
        }
        if let Some(game) = &app.game
            && !bundle.games.contains_key(game)
        {
            bail!("app '{}' references unknown game '{}'", app.name, game);
        }
        if let Some(cs) = &app.cutscene
            && !bundle.cutscenes.contains_key(cs)
        {
            bail!("app '{}' references unknown cutscene '{}'", app.name, cs);
        }
        if let Some(hud) = &app.hud
            && !bundle.huds.contains_key(hud)
        {
            bail!("app '{}' references unknown hud '{}'", app.name, hud);
        }
        if let Some(world) = &app.world
            && !bundle.worlds.contains_key(world)
        {
            bail!("app '{}' references unknown world '{}'", app.name, world);
        }
        for inc in &app.includes {
            if !bundle.has_declaration(&inc.kind, &inc.target) {
                bail!(
                    "app '{}' includes unknown {} '{}'",
                    app.name,
                    inc.kind,
                    inc.target
                );
            }
        }
    }

    bundle.share_canvases();
    Ok(bundle)
}
