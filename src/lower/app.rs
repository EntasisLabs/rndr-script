use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use serde::Serialize;

use crate::helpers::{prop_str, slot_str};

/// A typed reference inside an `app` manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppInclude {
    pub kind: String,
    pub target: String,
}

/// Top-level end-to-end application manifest tying screens, controls, games,
/// cutscenes, materials, and compiled 3D assets into a single entry point.
#[derive(Debug, Clone, Serialize)]
pub struct AppManifest {
    pub name: String,
    pub title: String,
    pub entry_screen: Option<String>,
    pub controls: Option<String>,
    pub game: Option<String>,
    pub cutscene: Option<String>,
    pub hud: Option<String>,
    pub world: Option<String>,
    pub out_dir: Option<String>,
    pub includes: Vec<AppInclude>,
}

pub fn lower_app(ext: &MirExtension) -> Result<AppManifest> {
    let title = prop_str(&ext.items, "title")
        .unwrap_or(&ext.name)
        .to_string();
    let entry_screen = prop_str(&ext.items, "entry_screen").map(str::to_string);
    let controls = prop_str(&ext.items, "controls").map(str::to_string);
    let game = prop_str(&ext.items, "game").map(str::to_string);
    let cutscene = prop_str(&ext.items, "cutscene").map(str::to_string);
    let hud = prop_str(&ext.items, "hud").map(str::to_string);
    let world = prop_str(&ext.items, "world").map(str::to_string);
    let out_dir = prop_str(&ext.items, "out_dir").map(str::to_string);

    let mut includes = Vec::new();
    for item in &ext.items {
        let Item::Clause { clause, .. } = item else {
            continue;
        };
        if clause != "include" {
            bail!("unexpected app clause '{clause}'");
        }
        includes.push(AppInclude {
            kind: slot_str(item, "kind")?.to_string(),
            target: slot_str(item, "target")?.to_string(),
        });
    }

    Ok(AppManifest {
        name: ext.name.clone(),
        title,
        entry_screen,
        controls,
        game,
        cutscene,
        hud,
        world,
        out_dir,
        includes,
    })
}
