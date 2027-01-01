//! Things a `.gr` file says that the engine won't do. They compile, so `check` points at them
//! instead of letting an author wonder why nothing changed.

use std::collections::BTreeSet;

use crate::lower::Bundle;
use crate::lower::dress::MOST_LIGHTS;
use crate::lower::scene3d::ObjectSurface;

/// Everything worth a warning, in the order of the file's declarations.
pub fn warnings(bundle: &Bundle) -> Vec<String> {
    let mut out = Vec::new();
    for asset in bundle.assets.values() {
        out.extend(
            asset
                .notes
                .iter()
                .map(|note| format!("asset '{}': {note}", asset.name)),
        );
        for path in asset.stroke_alpha_paths() {
            if !std::path::Path::new(path).is_file() {
                out.push(format!(
                    "asset '{}': stroke alpha image {path} doesn't exist",
                    asset.name
                ));
            }
        }
    }
    for canvas in bundle.canvases3d.values() {
        let missing = canvas.missing_letters();
        if !missing.is_empty() {
            out.push(format!(
                "canvas3d '{}': no installed font can draw {missing:?}, so it is left out",
                canvas.name
            ));
        }
        for path in canvas.images() {
            if !path.is_file() {
                out.push(format!(
                    "canvas3d '{}': image {} doesn't exist",
                    canvas.name,
                    path.display()
                ));
            }
        }
    }
    for scene in bundle.scenes3d.values() {
        let mut say = |note: String| out.push(format!("scene3d '{}': {note}", scene.name));
        // The same mistake on a thousand bricks is one mistake.
        let mut said = BTreeSet::new();
        for note in &scene.notes {
            if said.insert(note) {
                say(note.clone());
            }
        }
        let mut told = BTreeSet::new();
        for dress in &scene.dressed {
            if let Some(ObjectSurface::Material(name)) = &dress.surface
                && let Some(material) = bundle.materials.get(name)
                && told.insert(name)
            {
                let hints = &material.pbr_hints;
                let lost: Vec<&str> = [
                    (hints.sheen_color != [0.0; 3], "sheen"),
                    (hints.anisotropy_strength > 0.0, "anisotropy"),
                    (hints.subsurface_strength > 0.0, "subsurface"),
                ]
                .into_iter()
                .filter_map(|(set, what)| set.then_some(what))
                .collect();
                if !lost.is_empty() {
                    say(format!(
                        "material '{name}' has {} which only an `asset` or `character` can show, \
                         not an `object`",
                        lost.join(" and ")
                    ));
                }
            }
        }
        let casts = scene.dressed.iter().filter(|d| d.cast_light.is_some());
        let lights = scene.lights.len() + casts.count();
        if lights > MOST_LIGHTS {
            say(format!(
                "{lights} local lights, but only {MOST_LIGHTS} can shine at once. The ones that \
                 matter most from the camera are kept"
            ));
        }
        if scene.mirror.is_some() && scene.camera.ortho_height.is_some() {
            say("`mirror` needs a perspective camera, so it does nothing here".into());
        }
    }
    out
}
