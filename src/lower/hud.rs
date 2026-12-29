use anyhow::Result;
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::helpers::{prop_bool, prop_f32, prop_str, prop_u32, slot_str};

/// Lowered declarative game HUD matching `rndr_motion_ui`'s `.hud.json` format.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HudBundle {
    pub name: String,
    pub look: String,
    pub parts: Vec<Value>,
    pub preview: Map<String, Value>,
}

impl HudBundle {
    /// Serializes this HUD into the exact `.hud.json` schema consumed by `rndr_motion_ui`.
    pub fn to_hud_json(&self) -> Value {
        let mut root = Map::new();
        root.insert("look".into(), json!(self.look));
        root.insert("parts".into(), Value::Array(self.parts.clone()));
        if !self.preview.is_empty() {
            root.insert("try".into(), Value::Object(self.preview.clone()));
        }
        Value::Object(root)
    }
}

fn format_spot(spot: &str) -> &str {
    match spot {
        "top_left" => "top left",
        "top_right" => "top right",
        "bottom_left" => "bottom left",
        "bottom_right" => "bottom right",
        other => other,
    }
}

pub fn lower_hud(ext: &MirExtension) -> Result<HudBundle> {
    let look = prop_str(&ext.items, "look").unwrap_or("arcade").to_string();
    let mut parts = Vec::new();
    let mut preview = Map::new();

    for item in &ext.items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        match clause.as_str() {
            "part" => {
                let kind = slot_str(item, "kind")?;
                let mut obj = Map::new();
                obj.insert("part".into(), json!(kind));
                if let Some(at) = prop_str(children, "at") {
                    obj.insert("at".into(), json!(format_spot(at)));
                }
                if let Some(size) = prop_f32(children, "size") {
                    obj.insert("size".into(), json!(size));
                }
                if let Some(behind) = prop_bool(children, "behind") {
                    obj.insert("behind".into(), json!(behind));
                }
                for key in [
                    "show", "sign", "power", "seconds", "name", "value", "words", "title", "above",
                    "from", "level", "chosen",
                ] {
                    if let Some(val) = prop_str(children, key) {
                        obj.insert(key.into(), json!(val));
                    }
                }
                for key in ["of", "far", "dark"] {
                    if let Some(val) = prop_f32(children, key) {
                        obj.insert(key.into(), json!(val));
                    }
                }
                if let Some(north) = prop_bool(children, "north") {
                    obj.insert("north".into(), json!(north));
                }
                if let Some(places) = prop_u32(children, "places") {
                    obj.insert("places".into(), json!(places));
                }

                let mut goals = Vec::new();
                let mut items = Vec::new();
                for child in children {
                    let Item::Clause { clause: sub, .. } = child else {
                        continue;
                    };
                    match sub.as_str() {
                        "goal" => {
                            goals.push(json!({
                                "words": slot_str(child, "words")?,
                                "done": slot_str(child, "done")?,
                            }));
                        }
                        "item" => {
                            items.push(json!({
                                "name": slot_str(child, "name")?,
                                "sign": slot_str(child, "sign")?,
                            }));
                        }
                        _ => {}
                    }
                }
                if !goals.is_empty() {
                    obj.insert("goals".into(), Value::Array(goals));
                }
                if !items.is_empty() {
                    obj.insert("items".into(), Value::Array(items));
                }

                parts.push(Value::Object(obj));
            }
            "preview" => {
                let key = slot_str(item, "key")?.to_string();
                let raw = slot_str(item, "value")?;
                let val = if let Ok(n) = raw.parse::<i64>() {
                    json!(n)
                } else if let Ok(f) = raw.parse::<f64>() {
                    json!(f)
                } else {
                    json!(raw)
                };
                preview.insert(key, val);
            }
            _ => {}
        }
    }

    Ok(HudBundle {
        name: ext.name.clone(),
        look,
        parts,
        preview,
    })
}
