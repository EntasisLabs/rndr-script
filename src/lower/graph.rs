use std::collections::BTreeSet;

use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_core::Color;
use rndr_graph::{
    Bend, Edge, EdgeStyle, ForceLayout, ForceSettings, Graph, Node, NodeStyle, Shape,
};

use crate::helpers::{
    parse_hex_color, prop_bool, prop_f32, prop_f64, prop_str, prop_u32, slot_str,
};

/// A compiled `rndr_graph::Graph` with headless force-layout parameters.
#[derive(Debug, Clone)]
pub struct GraphBundle {
    pub name: String,
    pub graph: Graph,
    pub settings: ForceSettings,
    pub iterations: u32,
    pub dark: bool,
}

impl GraphBundle {
    /// Run `self.iterations` of headless force-directed layout and return the settled `ForceLayout`.
    pub fn run_layout(&self) -> ForceLayout {
        let mut layout = ForceLayout::new();
        layout.settings = self.settings;
        let nodes = self.graph.layout_nodes();
        let links = self.graph.layout_links();
        layout.set_graph(&nodes, &links, [800.0, 600.0]);
        for _ in 0..self.iterations {
            layout.tick();
        }
        layout
    }
}

pub fn lower_graph(ext: &MirExtension) -> Result<GraphBundle> {
    let mut settings = ForceSettings::default();
    if let Some(rep) = prop_f64(&ext.items, "repulsion") {
        settings.charge = rep;
    }
    if let Some(spring) = prop_f64(&ext.items, "spring") {
        settings.center_strength = spring;
    }
    if let Some(damping) = prop_f64(&ext.items, "damping") {
        settings.velocity_decay = damping;
    }
    let iterations = prop_u32(&ext.items, "iterations").unwrap_or(80);
    let dark = prop_str(&ext.items, "palette").unwrap_or("dark") == "dark";

    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let mut ids = BTreeSet::new();

    for item in &ext.items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        match clause.as_str() {
            "vertex" => {
                let id = slot_str(item, "id")?.to_string();
                let label = slot_str(item, "label")?.to_string();
                let shape = match prop_str(children, "shape").unwrap_or("circle") {
                    "circle" => Shape::Circle,
                    "rounded" => Shape::RoundedSquare,
                    "diamond" => Shape::Diamond,
                    "hexagon" => Shape::Hexagon,
                    other => bail!("unsupported vertex shape '{other}'"),
                };
                let radius = prop_f64(children, "radius").unwrap_or(20.0);
                let mass = prop_f64(children, "mass").unwrap_or(1.0);
                let fill = match prop_str(children, "color") {
                    Some(hex) => parse_hex_color(hex)?,
                    None => Color::rgb(0.35, 0.65, 1.0),
                };
                let stroke = match prop_str(children, "stroke") {
                    Some(hex) => parse_hex_color(hex)?,
                    None => Color::rgb(0.85, 0.90, 0.98),
                };
                let seed = match (prop_f64(children, "x"), prop_f64(children, "y")) {
                    (Some(x), Some(y)) => Some([x, y]),
                    _ => None,
                };
                ids.insert(id.clone());
                nodes.push(Node {
                    id,
                    label,
                    shape,
                    radius,
                    mass,
                    style: NodeStyle {
                        fill,
                        stroke,
                        glow: Color { a: 0.35, ..fill },
                    },
                    seed,
                });
            }
            "edge" => {
                let from = slot_str(item, "from")?.to_string();
                let to = slot_str(item, "to")?.to_string();
                let distance = prop_f64(children, "distance").unwrap_or(110.0);
                let strength = prop_f64(children, "strength").unwrap_or(0.25);
                let width = prop_f32(children, "width").unwrap_or(1.5);
                let color = match prop_str(children, "color") {
                    Some(hex) => parse_hex_color(hex)?,
                    None => Color {
                        r: 0.65,
                        g: 0.72,
                        b: 0.85,
                        a: 0.6,
                    },
                };
                let dash = if prop_bool(children, "dashed").unwrap_or(false) {
                    vec![6.0, 4.0]
                } else {
                    Vec::new()
                };
                edges.push(Edge {
                    from,
                    to,
                    distance,
                    strength,
                    while_dragging: 0.0,
                    style: EdgeStyle {
                        color,
                        width,
                        dash,
                        bend: Bend::Fixed(0.0),
                    },
                });
            }
            other => bail!("unexpected graph clause '{other}'"),
        }
    }

    for edge in &edges {
        if !ids.contains(&edge.from) {
            bail!(
                "graph '{}' edge references unknown vertex '{}'",
                ext.name,
                edge.from
            );
        }
        if !ids.contains(&edge.to) {
            bail!(
                "graph '{}' edge references unknown vertex '{}'",
                ext.name,
                edge.to
            );
        }
    }

    Ok(GraphBundle {
        name: ext.name.clone(),
        graph: Graph { nodes, edges },
        settings,
        iterations,
        dark,
    })
}
