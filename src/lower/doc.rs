use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_liquid::{LiquidBlock, LiquidDocument, Segment};

use crate::helpers::{prop_str, slot_str, slot_u32};

/// A compiled Live Markdown + Liquid Markdown document (`rndr_liquid::LiquidDocument`).
#[derive(Debug, Clone)]
pub struct DocBundle {
    pub name: String,
    pub title: String,
    pub mode: String,
    pub markdown: String,
    pub liquid: LiquidDocument,
}

impl DocBundle {
    /// Return all parsed Liquid UI blocks in document order.
    pub fn blocks(&self) -> Vec<&LiquidBlock> {
        self.liquid
            .segments()
            .into_iter()
            .filter_map(|seg| match seg {
                Segment::Block(i) => self.liquid.block(i),
                Segment::Markdown(_) => None,
            })
            .collect()
    }
}

pub fn lower_doc(ext: &MirExtension) -> Result<DocBundle> {
    let title = prop_str(&ext.items, "title")
        .unwrap_or(&ext.name)
        .to_string();
    let mode = prop_str(&ext.items, "mode").unwrap_or("live").to_string();

    let mut md = String::new();
    for item in &ext.items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        match clause.as_str() {
            "heading" => {
                let level = slot_u32(item, "level")?.clamp(1, 6) as usize;
                let text = slot_str(item, "text")?;
                md.push_str(&"#".repeat(level));
                md.push(' ');
                md.push_str(text);
                md.push_str("\n\n");
            }
            "paragraph" => {
                md.push_str(slot_str(item, "text")?);
                md.push_str("\n\n");
            }
            "callout" => {
                let tone = slot_str(item, "tone")?;
                let ctitle = slot_str(item, "title")?;
                let body = slot_str(item, "body")?;
                md.push_str("```callout\n");
                md.push_str(&format!("tone: {tone}\ntitle: {ctitle}\nbody: {body}\n"));
                md.push_str("```\n\n");
            }
            "card" => {
                let ctitle = slot_str(item, "title")?;
                md.push_str("```card\n");
                md.push_str(&format!("title: {ctitle}\n"));
                if let Some(sub) = prop_str(children, "subtitle") {
                    md.push_str(&format!("subtitle: {sub}\n"));
                }
                if let Some(body) = prop_str(children, "body") {
                    md.push_str(&format!("body: {body}\n"));
                }
                if let Some(badge) = prop_str(children, "badge") {
                    md.push_str(&format!("badge: {badge}\n"));
                }
                md.push_str("```\n\n");
            }
            "plan" => {
                let ptitle = slot_str(item, "title")?;
                md.push_str("```plan\n");
                md.push_str(&format!("title: {ptitle}\n"));
                for child in children {
                    if let Item::Clause { clause: c, .. } = child
                        && c == "step"
                    {
                        let status = slot_str(child, "status")?;
                        let label = slot_str(child, "label")?;
                        md.push_str(&format!("---\nstatus: {status}\ntitle: {label}\n"));
                    }
                }
                md.push_str("```\n\n");
            }
            "fence" => {
                let lang = slot_str(item, "lang")?;
                let body = slot_str(item, "body")?;
                md.push_str(&format!("```{lang}\n{body}\n```\n\n"));
            }
            other => bail!("unexpected doc clause '{other}'"),
        }
    }

    let liquid = LiquidDocument::parse(&md);

    Ok(DocBundle {
        name: ext.name.clone(),
        title,
        mode,
        markdown: md,
        liquid,
    })
}
