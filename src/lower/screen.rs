use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_core::{App, Layout, LogicalSize, Size, WindowConfig};
use rndr_ui::UiPlugin;
use rndr_view::{NodeTree, ViewBindings};
use serde::Serialize;

use crate::helpers::{
    call_strings, prop_bool, prop_f32, prop_str, slot_call, slot_call_opt, slot_f32, slot_str,
};

/// A reference from a `screen` to another declared `rndr` capability (`embed <kind> "<name>"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EmbedRef {
    pub kind: String,
    pub target: String,
}

/// Visual filter/backdrop/wipe FX attached to a screen or container.
#[derive(Debug, Clone, Serialize)]
pub struct FxSpec {
    pub layer: String,
    pub name: String,
    pub args: serde_json::Value,
}

/// A compiled desktop UI screen (`WindowConfig` + `rndr_view::NodeTree` + embedded capabilities).
#[derive(Debug, Clone)]
pub struct ScreenBundle {
    pub name: String,
    pub window: WindowConfig,
    pub appearance: String,
    pub glass: bool,
    pub reduced_transparency: bool,
    pub root: NodeTree,
    pub embeds: Vec<EmbedRef>,
    pub fx: Vec<FxSpec>,
}

impl ScreenBundle {
    /// Mount this screen headlessly into an `rndr_core::App` using `UiPlugin` + `ViewBindings`.
    pub fn mount_headless(&self) -> Result<(App, ViewBindings)> {
        let mut app = App::new();
        app.add_plugin(UiPlugin);
        app.world_mut().insert_resource(self.window.clone());
        let parent = app.world_mut().spawn((Layout {
            width: Size::Px(self.window.size.width),
            height: Size::Px(self.window.size.height),
            ..Layout::column()
        },));
        let mut bindings = ViewBindings::new();
        bindings
            .sync(app.world_mut(), parent, &self.root)
            .map_err(|e| anyhow::anyhow!("failed to mount screen '{}': {e:?}", self.name))?;
        Ok((app, bindings))
    }
}

pub fn lower_screen(ext: &MirExtension) -> Result<ScreenBundle> {
    let title = prop_str(&ext.items, "title")
        .unwrap_or(&ext.name)
        .to_string();
    let width = prop_f32(&ext.items, "width").unwrap_or(1024.0);
    let height = prop_f32(&ext.items, "height").unwrap_or(720.0);
    let appearance = prop_str(&ext.items, "appearance")
        .unwrap_or("dark")
        .to_string();
    let glass = prop_bool(&ext.items, "glass").unwrap_or(false);
    let reduced_transparency = prop_bool(&ext.items, "reduced_transparency").unwrap_or(false);

    let window = WindowConfig {
        title,
        size: LogicalSize::new(width, height),
        ..WindowConfig::default()
    };

    let mut embeds = Vec::new();
    let mut fx = Vec::new();
    let mut seq = 0usize;
    let root = build_container(
        "Surface",
        &ext.name,
        &ext.items,
        &mut embeds,
        &mut fx,
        &mut seq,
    )?;

    Ok(ScreenBundle {
        name: ext.name.clone(),
        window,
        appearance,
        glass,
        reduced_transparency,
        root,
        embeds,
        fx,
    })
}

fn build_container(
    element: &str,
    id: &str,
    items: &[Item],
    embeds: &mut Vec<EmbedRef>,
    fx: &mut Vec<FxSpec>,
    seq: &mut usize,
) -> Result<NodeTree> {
    let mut node = NodeTree::new(element, id);
    if let Some(t) = prop_str(items, "title")
        && element == "Card"
    {
        node = node.prop("title", t);
    }

    for item in items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        match clause.as_str() {
            "row" | "column" | "stack" | "scroll" => {
                let cid = slot_str(item, "id")?;
                node = node.child(build_container("Surface", cid, children, embeds, fx, seq)?);
            }
            "card" => {
                let cid = slot_str(item, "id")?;
                node = node.child(build_container("Card", cid, children, embeds, fx, seq)?);
            }
            "sidebar" => {
                let cid = slot_str(item, "id")?;
                let mut sb = NodeTree::new("Surface", cid);
                if let Some(t) = prop_str(children, "title") {
                    *seq += 1;
                    sb = sb.child(
                        NodeTree::new("Text", format!("{cid}-title-{seq}"))
                            .prop("content", t)
                            .prop("role", "heading"),
                    );
                }
                for child in children {
                    if let Item::Clause { clause: c, .. } = child
                        && c == "item"
                    {
                        let iid = slot_str(child, "id")?;
                        let label = slot_str(child, "label")?;
                        sb = sb.child(NodeTree::new("Button", iid).prop("label", label));
                    }
                }
                node = node.child(sb);
            }
            "heading" => {
                *seq += 1;
                let text = slot_str(item, "text")?;
                node = node.child(
                    NodeTree::new("Text", format!("heading-{seq}"))
                        .prop("content", text)
                        .prop("role", "heading"),
                );
            }
            "text" => {
                *seq += 1;
                let content = slot_str(item, "content")?;
                node = node
                    .child(NodeTree::new("Text", format!("text-{seq}")).prop("content", content));
            }
            "button" => {
                let bid = slot_str(item, "id")?;
                let label = slot_str(item, "label")?;
                let mut btn = NodeTree::new("Button", bid).prop("label", label);
                if let Some(v) = prop_str(children, "variant") {
                    btn = btn.prop("variant", v);
                }
                if let Some(d) = prop_bool(children, "disabled") {
                    btn = btn.prop("enabled", !d);
                }
                node = node.child(btn);
            }
            "badge" => {
                *seq += 1;
                let label = slot_str(item, "label")?;
                node =
                    node.child(NodeTree::new("Badge", format!("badge-{seq}")).prop("label", label));
            }
            "input" => {
                let iid = slot_str(item, "id")?;
                let placeholder = slot_str(item, "placeholder")?;
                node = node.child(
                    NodeTree::new("Surface", iid).child(
                        NodeTree::new("Text", format!("{iid}-placeholder"))
                            .prop("content", placeholder),
                    ),
                );
            }
            "segmented" => {
                let sid = slot_str(item, "id")?;
                let opts = call_strings(slot_call(item, "options")?)?;
                let mut row = NodeTree::new("Surface", sid);
                for (idx, opt) in opts.into_iter().enumerate() {
                    row = row
                        .child(NodeTree::new("Button", format!("{sid}-{idx}")).prop("label", opt));
                }
                node = node.child(row);
            }
            "progress" => {
                *seq += 1;
                let val = slot_f32(item, "value")?;
                node = node.child(
                    NodeTree::new("ProgressBar", format!("progress-{seq}"))
                        .prop("value", f64::from(val)),
                );
            }
            "widget" => {
                let kind = slot_str(item, "kind")?;
                let wid = slot_str(item, "id")?;
                let mut w = NodeTree::new(kind, wid);
                if let Some(call) = slot_call_opt(item, "props") {
                    for (k, v) in &call.args {
                        if let Some(s) = v.as_str() {
                            w = w.prop(k.as_str(), s);
                        } else if let Some(b) = v.as_bool() {
                            w = w.prop(k.as_str(), b);
                        } else if let Some(n) = v.as_f64() {
                            w = w.prop(k.as_str(), n);
                        }
                    }
                }
                node = node.child(w);
            }
            "embed" => {
                *seq += 1;
                let kind = slot_str(item, "kind")?.to_string();
                let target = slot_str(item, "target")?.to_string();
                node = node.child(
                    NodeTree::new("Text", format!("embed-{kind}-{target}-{seq}"))
                        .prop("content", format!("[embed {kind}: {target}]")),
                );
                embeds.push(EmbedRef { kind, target });
            }
            "filter" => {
                let call = slot_call(item, "effect")?;
                fx.push(FxSpec {
                    layer: "foreground".into(),
                    name: call.call.clone(),
                    args: serde_json::to_value(&call.args)?,
                });
            }
            "backdrop" => {
                let call = slot_call(item, "effect")?;
                fx.push(FxSpec {
                    layer: "backdrop".into(),
                    name: call.call.clone(),
                    args: serde_json::to_value(&call.args)?,
                });
            }
            "wipe" => {
                let kind = slot_str(item, "kind")?;
                let progress = slot_f32(item, "progress")?;
                fx.push(FxSpec {
                    layer: "wipe".into(),
                    name: kind.into(),
                    args: serde_json::json!({ "progress": progress }),
                });
            }
            other => bail!("unexpected screen clause '{other}'"),
        }
    }

    Ok(node)
}
