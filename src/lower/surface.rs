use anyhow::{Result, bail};
use grapheme_artifact::MirExtension;
use rndr_core::SurfaceFit;
use serde::Serialize;

use crate::helpers::{header_str, prop_bool, prop_str, prop_u32};

/// Typed embedded native surface specification (`rndr_term`, `rndr_browser`, `rndr_media`).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SurfaceSpec {
    Terminal {
        name: String,
        title: String,
        shell: Option<String>,
        cwd: Option<String>,
        cols: u32,
        rows: u32,
        scrollback: u32,
    },
    Browser {
        name: String,
        title: String,
        url: String,
        allow_downloads: bool,
    },
    Media {
        name: String,
        title: String,
        src: String,
        media_kind: String,
        autoplay: bool,
        looping: bool,
        fit: String,
    },
}

impl SurfaceSpec {
    pub fn surface_fit(&self) -> Option<SurfaceFit> {
        match self {
            SurfaceSpec::Media { fit, .. } => match fit.as_str() {
                "contain" => Some(SurfaceFit::Contain),
                "cover" => Some(SurfaceFit::Cover),
                "fill" => Some(SurfaceFit::Stretch),
                _ => None,
            },
            _ => None,
        }
    }
}

pub fn lower_surface(ext: &MirExtension) -> Result<SurfaceSpec> {
    let title = prop_str(&ext.items, "title")
        .unwrap_or(&ext.name)
        .to_string();
    match header_str(ext, "as")? {
        "terminal" => Ok(SurfaceSpec::Terminal {
            name: ext.name.clone(),
            title,
            shell: prop_str(&ext.items, "shell").map(str::to_string),
            cwd: prop_str(&ext.items, "cwd").map(str::to_string),
            cols: prop_u32(&ext.items, "cols").unwrap_or(100),
            rows: prop_u32(&ext.items, "rows").unwrap_or(32),
            scrollback: prop_u32(&ext.items, "scrollback").unwrap_or(10_000),
        }),
        "browser" => {
            let url = prop_str(&ext.items, "url")
                .ok_or_else(|| anyhow::anyhow!("browser surface '{}' requires 'url'", ext.name))?
                .to_string();
            Ok(SurfaceSpec::Browser {
                name: ext.name.clone(),
                title,
                url,
                allow_downloads: prop_bool(&ext.items, "allow_downloads").unwrap_or(false),
            })
        }
        "media" => {
            let src = prop_str(&ext.items, "src")
                .ok_or_else(|| anyhow::anyhow!("media surface '{}' requires 'src'", ext.name))?
                .to_string();
            let media_kind = prop_str(&ext.items, "media_kind")
                .unwrap_or("video")
                .to_string();
            let fit = prop_str(&ext.items, "fit").unwrap_or("contain").to_string();
            Ok(SurfaceSpec::Media {
                name: ext.name.clone(),
                title,
                src,
                media_kind,
                autoplay: prop_bool(&ext.items, "autoplay").unwrap_or(false),
                looping: prop_bool(&ext.items, "looping").unwrap_or(false),
                fit,
            })
        }
        other => bail!("unsupported surface kind '{other}'"),
    }
}
