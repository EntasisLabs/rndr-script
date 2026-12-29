use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_space::{Point, Route, Scene, Strand};

use crate::helpers::{parse_hex_color, prop_str, slot_f32, slot_str};

/// A compiled and validated `rndr_space::Scene` with its auto-fitted camera `Route`.
#[derive(Debug, Clone)]
pub struct SpaceBundle {
    pub name: String,
    pub title: String,
    pub scene: Scene,
    pub route: Route,
}

pub fn lower_space(ext: &MirExtension) -> Result<SpaceBundle> {
    let title = prop_str(&ext.items, "title")
        .unwrap_or(&ext.name)
        .to_string();

    let mut strands = Vec::new();
    let mut points = Vec::new();

    for item in &ext.items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        match clause.as_str() {
            "strand" => {
                let id = slot_str(item, "id")?;
                let mut pts = Vec::new();
                for child in children {
                    if let Item::Clause { clause: c, .. } = child
                        && c == "point"
                    {
                        pts.push([
                            slot_f32(child, "x")?,
                            slot_f32(child, "y")?,
                            slot_f32(child, "z")?,
                        ]);
                    }
                }
                let mut strand = Strand::new(id, pts);
                if let Some(hex) = prop_str(children, "color") {
                    strand = strand.color(parse_hex_color(hex)?);
                }
                strands.push(strand);
            }
            "marker" => {
                let id = slot_str(item, "id")?;
                let strand_id = slot_str(item, "strand")?;
                let t = slot_f32(item, "t")?;
                let mut pt = Point::on(id, strand_id, t);
                if let Some(label) = prop_str(children, "label") {
                    pt = pt.named(label);
                }
                points.push(pt);
            }
            other => bail!("unexpected space clause '{other}'"),
        }
    }

    let scene = Scene::new(strands, points)
        .map_err(|e| anyhow::anyhow!("space '{}' validation failed: {e:?}", ext.name))?;
    let route = Route::suiting(&scene);

    Ok(SpaceBundle {
        name: ext.name.clone(),
        title,
        scene,
        route,
    })
}
