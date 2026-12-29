use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_chart::{
    Chart, ChartKind, ChartScene, ChartTheme, Curve, Legend, Matrix, Orientation, Series,
};

use crate::helpers::{
    call_f64s, call_strings, header_str, prop_bool, prop_f32, prop_str, slot_call, slot_str,
};

/// A compiled and validated `rndr_chart::Chart` with layout defaults.
#[derive(Debug, Clone)]
pub struct ChartBundle {
    pub name: String,
    pub chart: Chart,
    pub dark: bool,
    pub width: f32,
    pub height: Option<f32>,
}

impl ChartBundle {
    /// Lay out this chart headlessly into an `rndr_chart::ChartScene`.
    pub fn scene(&self) -> ChartScene {
        let theme = if self.dark {
            ChartTheme::dark()
        } else {
            ChartTheme::light()
        };
        let height = self
            .height
            .unwrap_or_else(|| self.chart.default_height(self.width));
        ChartScene::new(&self.chart, &theme, self.width, height)
    }
}

pub fn lower_chart(ext: &MirExtension) -> Result<ChartBundle> {
    let kind = match header_str(ext, "as")? {
        "bar" => ChartKind::Bar,
        "line" => ChartKind::Line,
        "area" => ChartKind::Area,
        "pie" => ChartKind::Pie,
        "donut" => ChartKind::Donut,
        "radar" => ChartKind::Radar,
        "radial" => ChartKind::Radial,
        "scatter" => ChartKind::Scatter,
        "combo" => ChartKind::Combo,
        "heatmap" => ChartKind::Heatmap,
        other => bail!("unsupported chart kind '{other}'"),
    };

    let mut chart = Chart::new(kind);
    if let Some(title) = prop_str(&ext.items, "title") {
        chart = chart.title(title);
    }
    if let Some(subtitle) = prop_str(&ext.items, "subtitle") {
        chart.description = subtitle.to_string();
    }
    if let Some(ori) = prop_str(&ext.items, "orientation") {
        chart.orientation = match ori {
            "vertical" => Orientation::Vertical,
            "horizontal" => Orientation::Horizontal,
            other => bail!("unsupported chart orientation '{other}'"),
        };
    }
    if let Some(curve) = prop_str(&ext.items, "curve") {
        chart.curve = match curve {
            "linear" => Curve::Linear,
            "smooth" => Curve::Smooth,
            "step" => Curve::Step,
            other => bail!("unsupported chart curve '{other}'"),
        };
    }
    if let Some(stacked) = prop_bool(&ext.items, "stacked") {
        chart.stacked = stacked;
    }
    if let Some(legend) = prop_str(&ext.items, "legend") {
        chart.legend = match legend {
            "auto" => Legend::Auto,
            "top" => Legend::Top,
            "bottom" => Legend::Bottom,
            "hidden" => Legend::Hidden,
            other => bail!("unsupported legend placement '{other}'"),
        };
    }

    let dark = prop_str(&ext.items, "palette").unwrap_or("dark") == "dark";
    let width = prop_f32(&ext.items, "width").unwrap_or(480.0);
    let height = prop_f32(&ext.items, "height");

    let mut col_labels: Vec<String> = Vec::new();
    let mut heat_rows: Vec<String> = Vec::new();
    let mut heat_values: Vec<Vec<f64>> = Vec::new();

    for item in &ext.items {
        let Item::Clause { clause, .. } = item else {
            continue;
        };
        match clause.as_str() {
            "categories" => {
                let labels = call_strings(slot_call(item, "items")?)?;
                col_labels = labels.clone();
                chart = chart.categories(labels);
            }
            "series" => {
                let id = slot_str(item, "id")?;
                let label = slot_str(item, "label")?;
                let values = call_f64s(slot_call(item, "data")?)?;
                chart = chart.series(Series::new(id, label, values));
            }
            "heatmap_row" => {
                let label = slot_str(item, "label")?.to_string();
                let values = call_f64s(slot_call(item, "data")?)?;
                heat_rows.push(label);
                heat_values.push(values);
            }
            other => bail!("unexpected chart clause '{other}'"),
        }
    }

    if !heat_rows.is_empty() {
        chart.matrix = Some(Matrix {
            rows: heat_rows,
            cols: col_labels,
            values: heat_values,
        });
    }

    let chart = chart
        .validate()
        .map_err(|e| anyhow::anyhow!("chart '{}' validation failed: {e}", ext.name))?;

    Ok(ChartBundle {
        name: ext.name.clone(),
        chart,
        dark,
        width,
        height,
    })
}
