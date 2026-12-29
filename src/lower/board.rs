use std::collections::BTreeMap;

use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_canvas::{
    Binding, CanvasStore, Content, CreateRequest, Document, Line, LinePoint, MemoryStore, Node,
    Operation, Scene, ShapeKind, Transaction, Transform, validate_document,
};

use crate::helpers::{prop_f64, prop_str, slot_str};

/// A compiled and transaction-committed `rndr_canvas::Document`.
#[derive(Debug, Clone)]
pub struct BoardBundle {
    pub name: String,
    pub document: Document,
}

pub fn lower_board(ext: &MirExtension) -> Result<BoardBundle> {
    let title = prop_str(&ext.items, "title")
        .unwrap_or(&ext.name)
        .to_string();

    let store = MemoryStore::new();
    let created = store.create(CreateRequest {
        id: ext.name.clone(),
        title,
        scene: Scene::default(),
    })?;

    let mut ops = Vec::new();
    let mut transforms: BTreeMap<String, Transform> = BTreeMap::new();

    for item in &ext.items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        match clause.as_str() {
            "shape" => {
                let id = slot_str(item, "id")?.to_string();
                let kind = match slot_str(item, "kind")? {
                    "rectangle" => ShapeKind::Rectangle,
                    "ellipse" => ShapeKind::Ellipse,
                    "diamond" => ShapeKind::Diamond,
                    "triangle" => ShapeKind::Triangle,
                    other => bail!("unsupported canvas shape kind '{other}'"),
                };
                let tr = read_transform(children, 160.0, 96.0);
                let fill = prop_str(children, "fill").unwrap_or("#ffd166").to_string();
                let stroke = prop_str(children, "stroke")
                    .unwrap_or("transparent")
                    .to_string();
                let stroke_width = prop_f64(children, "stroke_width").unwrap_or(0.0);
                transforms.insert(id.clone(), tr);
                ops.push(Operation::put(Node::new(
                    id,
                    Content::Shape {
                        shape: kind,
                        fill,
                        stroke,
                        stroke_width,
                        line: None,
                    },
                    tr,
                )));
            }
            "text" => {
                let id = slot_str(item, "id")?.to_string();
                let body = slot_str(item, "body")?.to_string();
                let tr = read_transform(children, 180.0, 40.0);
                let color = prop_str(children, "fill").unwrap_or("#e6edf3").to_string();
                let font_size = prop_f64(children, "font_size").unwrap_or(16.0);
                transforms.insert(id.clone(), tr);
                ops.push(Operation::put(Node::new(
                    id,
                    Content::Text {
                        text: body,
                        color,
                        font_family: "sans-serif".into(),
                        font_size,
                        font_weight: None,
                        font_style: None,
                    },
                    tr,
                )));
            }
            "frame" => {
                let id = slot_str(item, "id")?.to_string();
                let label = slot_str(item, "label")?.to_string();
                let tr = read_transform(children, 400.0, 260.0);
                let background = prop_str(children, "fill").unwrap_or("#181a20").to_string();
                transforms.insert(id.clone(), tr);
                ops.push(Operation::put(Node::new(
                    id,
                    Content::Frame {
                        name: label,
                        background,
                    },
                    tr,
                )));
            }
            "connector" => {
                let id = slot_str(item, "id")?.to_string();
                let from = slot_str(item, "from")?;
                let to = slot_str(item, "to")?;
                let a = transforms.get(from).ok_or_else(|| {
                    anyhow::anyhow!(
                        "board '{}' connector '{id}' references unknown node '{from}'",
                        ext.name
                    )
                })?;
                let b = transforms.get(to).ok_or_else(|| {
                    anyhow::anyhow!(
                        "board '{}' connector '{id}' references unknown node '{to}'",
                        ext.name
                    )
                })?;
                let ax = a.x + a.width * 0.5;
                let ay = a.y + a.height * 0.5;
                let bx = b.x + b.width * 0.5;
                let by = b.y + b.height * 0.5;
                let min_x = ax.min(bx);
                let min_y = ay.min(by);
                let w = (bx - ax).abs().max(1.0);
                let h = (by - ay).abs().max(1.0);
                let stroke = prop_str(children, "stroke")
                    .unwrap_or("#8b949e")
                    .to_string();
                let stroke_width = prop_f64(children, "stroke_width").unwrap_or(2.0);
                let mut line = Line::new(
                    LinePoint {
                        x: ax - min_x,
                        y: ay - min_y,
                    },
                    LinePoint {
                        x: bx - min_x,
                        y: by - min_y,
                    },
                );
                line.end_arrow = true;
                line.start_binding = Some(Binding {
                    node_id: from.to_string(),
                    anchor: LinePoint { x: 0.5, y: 0.5 },
                });
                line.end_binding = Some(Binding {
                    node_id: to.to_string(),
                    anchor: LinePoint { x: 0.5, y: 0.5 },
                });
                ops.push(Operation::put(Node::new(
                    id,
                    Content::Shape {
                        shape: ShapeKind::Line,
                        fill: "transparent".into(),
                        stroke,
                        stroke_width,
                        line: Some(line),
                    },
                    Transform {
                        x: min_x,
                        y: min_y,
                        width: w,
                        height: h,
                        rotation: 0.0,
                    },
                )));
            }
            other => bail!("unexpected board clause '{other}'"),
        }
    }

    let doc = if ops.is_empty() {
        created
    } else {
        store
            .transact(
                &ext.name,
                Transaction {
                    id: "dsl-init".into(),
                    expected_revision: created.revision,
                    label: "Initialize board from DSL".into(),
                    operations: ops,
                },
            )?
            .document
    };

    validate_document(&doc)?;

    Ok(BoardBundle {
        name: ext.name.clone(),
        document: doc,
    })
}

fn read_transform(items: &[Item], default_w: f64, default_h: f64) -> Transform {
    Transform {
        x: prop_f64(items, "x").unwrap_or(0.0),
        y: prop_f64(items, "y").unwrap_or(0.0),
        width: prop_f64(items, "width").unwrap_or(default_w),
        height: prop_f64(items, "height").unwrap_or(default_h),
        rotation: prop_f64(items, "rotation").unwrap_or(0.0),
    }
}
