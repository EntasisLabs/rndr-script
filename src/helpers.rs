use anyhow::{Context, Result, anyhow, bail};
use grapheme_artifact::{
    MirCallValue, MirExtension, MirExtensionItem as Item, MirExtensionSlotValue as Slot,
};
use rndr_core::Color;
use serde_json::Value;

/// Extract a string literal from a named slot on a clause.
pub fn slot_str<'a>(item: &'a Item, key: &str) -> Result<&'a str> {
    let Item::Clause { slots, clause, .. } = item else {
        bail!("expected clause");
    };
    match slots.get(key) {
        Some(Slot::Literal(Value::String(s))) => Ok(s.as_str()),
        Some(Slot::Variant { variant }) => Ok(variant.as_str()),
        Some(other) => bail!("clause '{clause}' slot '{key}' expected string, got {other:?}"),
        None => bail!("clause '{clause}' missing slot '{key}'"),
    }
}

/// Extract an optional string literal from a named slot on a clause.
pub fn slot_str_opt<'a>(item: &'a Item, key: &str) -> Option<&'a str> {
    let Item::Clause { slots, .. } = item else {
        return None;
    };
    match slots.get(key) {
        Some(Slot::Literal(Value::String(s))) => Some(s.as_str()),
        Some(Slot::Variant { variant }) => Some(variant.as_str()),
        _ => None,
    }
}

/// Extract an `f64` from a named slot on a clause.
pub fn slot_f64(item: &Item, key: &str) -> Result<f64> {
    let Item::Clause { slots, clause, .. } = item else {
        bail!("expected clause");
    };
    match slots.get(key) {
        Some(Slot::Literal(v)) => v
            .as_f64()
            .ok_or_else(|| anyhow!("clause '{clause}' slot '{key}' expected number, got {v}")),
        Some(other) => bail!("clause '{clause}' slot '{key}' expected number, got {other:?}"),
        None => bail!("clause '{clause}' missing slot '{key}'"),
    }
}

pub fn slot_f32(item: &Item, key: &str) -> Result<f32> {
    Ok(slot_f64(item, key)? as f32)
}

pub fn slot_u32(item: &Item, key: &str) -> Result<u32> {
    let Item::Clause { slots, clause, .. } = item else {
        bail!("expected clause");
    };
    match slots.get(key) {
        Some(Slot::Literal(v)) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| anyhow!("clause '{clause}' slot '{key}' expected u32, got {v}")),
        Some(other) => bail!("clause '{clause}' slot '{key}' expected u32, got {other:?}"),
        None => bail!("clause '{clause}' missing slot '{key}'"),
    }
}

pub fn slot_call<'a>(item: &'a Item, key: &str) -> Result<&'a MirCallValue> {
    let Item::Clause { slots, clause, .. } = item else {
        bail!("expected clause");
    };
    match slots.get(key) {
        Some(Slot::Call(c)) => Ok(c),
        Some(other) => bail!("clause '{clause}' slot '{key}' expected call, got {other:?}"),
        None => bail!("clause '{clause}' missing slot '{key}'"),
    }
}

pub fn slot_call_opt<'a>(item: &'a Item, key: &str) -> Option<&'a MirCallValue> {
    let Item::Clause { slots, .. } = item else {
        return None;
    };
    match slots.get(key) {
        Some(Slot::Call(c)) => Some(c),
        _ => None,
    }
}

/// Extract a header modifier value as a string.
pub fn header_str<'a>(ext: &'a MirExtension, key: &str) -> Result<&'a str> {
    match ext.headers.get(key) {
        Some(Slot::Literal(Value::String(s))) => Ok(s.as_str()),
        Some(Slot::Variant { variant }) => Ok(variant.as_str()),
        Some(other) => bail!(
            "{} '{}' header '{key}' expected string/variant, got {other:?}",
            ext.keyword,
            ext.name
        ),
        None => bail!("{} '{}' missing header '{key}'", ext.keyword, ext.name),
    }
}

/// Extract a `prop` value from a slice of items.
pub fn prop_slot<'a>(items: &'a [Item], name: &str) -> Option<&'a Slot> {
    items.iter().find_map(|item| match item {
        Item::Prop {
            name: prop_name,
            value,
            ..
        } if prop_name == name => Some(value),
        _ => None,
    })
}

pub fn prop_str<'a>(items: &'a [Item], name: &str) -> Option<&'a str> {
    match prop_slot(items, name) {
        Some(Slot::Literal(Value::String(s))) => Some(s.as_str()),
        Some(Slot::Variant { variant }) => Some(variant.as_str()),
        _ => None,
    }
}

pub fn prop_f64(items: &[Item], name: &str) -> Option<f64> {
    match prop_slot(items, name) {
        Some(Slot::Literal(v)) => v.as_f64(),
        _ => None,
    }
}

pub fn prop_f32(items: &[Item], name: &str) -> Option<f32> {
    prop_f64(items, name).map(|v| v as f32)
}

pub fn prop_u32(items: &[Item], name: &str) -> Option<u32> {
    match prop_slot(items, name) {
        Some(Slot::Literal(v)) => v.as_u64().and_then(|n| u32::try_from(n).ok()),
        _ => None,
    }
}

pub fn prop_i64(items: &[Item], name: &str) -> Option<i64> {
    match prop_slot(items, name) {
        Some(Slot::Literal(v)) => v.as_i64(),
        _ => None,
    }
}

pub fn prop_bool(items: &[Item], name: &str) -> Option<bool> {
    match prop_slot(items, name) {
        Some(Slot::Literal(Value::Bool(b))) => Some(*b),
        _ => None,
    }
}

pub fn prop_call<'a>(items: &'a [Item], name: &str) -> Option<&'a MirCallValue> {
    match prop_slot(items, name) {
        Some(Slot::Call(c)) => Some(c),
        _ => None,
    }
}

/// Collect positional arguments (`$0`, `$1`, ...) from a `MirCallValue` in order.
pub fn call_positional(call: &MirCallValue) -> Vec<&Value> {
    let mut indexed: Vec<(usize, &Value)> = call
        .args
        .iter()
        .filter_map(|(k, v)| {
            k.strip_prefix('$')
                .and_then(|n| n.parse::<usize>().ok())
                .map(|i| (i, v))
        })
        .collect();
    indexed.sort_by_key(|(i, _)| *i);
    indexed.into_iter().map(|(_, v)| v).collect()
}

pub fn call_strings(call: &MirCallValue) -> Result<Vec<String>> {
    let pos = call_positional(call);
    if pos.is_empty() {
        bail!("{}() requires at least one string argument", call.call);
    }
    pos.into_iter()
        .map(|v| match v {
            Value::String(s) => Ok(s.clone()),
            other => bail!("{}() expected string argument, got {other}", call.call),
        })
        .collect()
}

pub fn call_f64s(call: &MirCallValue) -> Result<Vec<f64>> {
    let pos = call_positional(call);
    if pos.is_empty() {
        bail!("{}() requires at least one numeric argument", call.call);
    }
    pos.into_iter()
        .map(|v| {
            v.as_f64()
                .ok_or_else(|| anyhow!("{}() expected number argument, got {v}", call.call))
        })
        .collect()
}

pub fn call_f32s(call: &MirCallValue) -> Result<Vec<f32>> {
    Ok(call_f64s(call)?.into_iter().map(|n| n as f32).collect())
}

/// Parse `#RRGGBB` or `#RRGGBBAA` into an `rndr_core::Color`.
pub fn parse_hex_color(hex: &str) -> Result<Color> {
    let raw = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    let byte = |range: std::ops::Range<usize>| -> Result<f32> {
        let s = raw
            .get(range)
            .with_context(|| format!("invalid hex color '{hex}'"))?;
        let n = u8::from_str_radix(s, 16).with_context(|| format!("invalid hex color '{hex}'"))?;
        Ok(f32::from(n) / 255.0)
    };
    match raw.len() {
        6 => Ok(Color {
            r: byte(0..2)?,
            g: byte(2..4)?,
            b: byte(4..6)?,
            a: 1.0,
        }),
        8 => Ok(Color {
            r: byte(0..2)?,
            g: byte(2..4)?,
            b: byte(4..6)?,
            a: byte(6..8)?,
        }),
        _ => bail!("expected #RRGGBB or #RRGGBBAA color, got '{hex}'"),
    }
}
