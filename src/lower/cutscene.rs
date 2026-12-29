use std::sync::Arc;

use anyhow::{Result, bail};
use grapheme_artifact::{MirExtension, MirExtensionItem as Item};
use rndr_animation::{
    ActorPerformanceBinding, Cadence, CelFrame, CelShape, Cutscene, CutsceneBridge3d,
    ExpressionPreset, FrameRate, GazeTarget, InkOutline, LayerAnimation, MorphStandard,
    ParallaxDepth, ShakeImpulse, Shot, SubtitleCue, VisemeMorphMap, XSheet, event_expression,
    event_gaze, event_gesture, event_hand_ik,
};
use rndr_paint::Path;

use crate::helpers::{parse_hex_color, prop_f32, prop_str, prop_u32, slot_f32, slot_str, slot_u32};

/// Reference from a cutscene `actor` to a declared `character` or `asset` rig.
#[derive(Debug, Clone)]
pub struct CutsceneActorRef {
    pub name: String,
    pub rig: String,
}

/// A compiled `rndr_animation::Cutscene` + optional `CutsceneBridge3d` for 3D facial
/// lip-sync, gaze tracking, gestures, and hand IK.
#[derive(Debug, Clone)]
pub struct CutsceneBundle {
    pub name: String,
    pub cutscene: Arc<Cutscene>,
    pub bridge_3d: CutsceneBridge3d,
    pub actors: Vec<CutsceneActorRef>,
    pub width: f32,
    pub height: f32,
}

fn parse_expression(raw: &str) -> Result<ExpressionPreset> {
    ExpressionPreset::from_name(raw)
        .ok_or_else(|| anyhow::anyhow!("unsupported expression preset '{raw}'"))
}

pub fn lower_cutscene(ext: &MirExtension) -> Result<CutsceneBundle> {
    let fps = prop_u32(&ext.items, "fps").unwrap_or(24);
    let width = prop_f32(&ext.items, "width").unwrap_or(1280.0);
    let height = prop_f32(&ext.items, "height").unwrap_or(720.0);

    let frame_rate = FrameRate::new(fps, 1)
        .ok_or_else(|| anyhow::anyhow!("cutscene '{}' invalid fps {fps}", ext.name))?;
    let mut cutscene = Cutscene::new(&ext.name).with_frame_rate(frame_rate);
    let mut bindings = Vec::new();
    let mut actors = Vec::new();

    for item in &ext.items {
        let Item::Clause {
            clause, children, ..
        } = item
        else {
            continue;
        };
        match clause.as_str() {
            "actor" => {
                let actor_name = slot_str(item, "name")?.to_string();
                let rig = slot_str(item, "rig")?.to_string();
                let standard = match prop_str(children, "standard").unwrap_or("auto") {
                    "auto" => MorphStandard::Auto,
                    "rndr_character" => MorphStandard::RndrCharacter,
                    "arkit" => MorphStandard::ArKit,
                    "vrm" => MorphStandard::Vrm,
                    other => bail!("unsupported morph standard '{other}'"),
                };
                let mut binding = ActorPerformanceBinding::new(&actor_name)
                    .with_morph_map(VisemeMorphMap::for_standard(standard));
                if let Some(expr) = prop_str(children, "expression") {
                    binding.default_expression = parse_expression(expr)?;
                }
                if let Some(rate) = prop_f32(children, "blink_rate") {
                    binding.blink_track.interval_frames =
                        ((fps as f32) / rate.max(0.05)).round().clamp(12.0, 600.0) as u32;
                }
                bindings.push(binding);
                actors.push(CutsceneActorRef {
                    name: actor_name,
                    rig,
                });
            }
            "shot" => {
                let shot_name = slot_str(item, "name")?;
                let count = slot_u32(item, "count")?;
                let mut shot = Shot::new(shot_name, u64::from(count));

                for child in children {
                    let Item::Clause {
                        clause: c,
                        children: grand,
                        ..
                    } = child
                    else {
                        continue;
                    };
                    match c.as_str() {
                        "layer" => {
                            let layer_name = slot_str(child, "name")?;
                            let depth = match prop_str(grand, "depth").unwrap_or("stage") {
                                "sky" => ParallaxDepth::SKY,
                                "far" => ParallaxDepth::FAR_BG,
                                "mid" => ParallaxDepth::MID_BG,
                                "stage" => ParallaxDepth::STAGE,
                                "near" => ParallaxDepth {
                                    factor: 1.25,
                                    screen_locked: false,
                                },
                                "foreground" => ParallaxDepth::FOREGROUND,
                                other => bail!("unsupported parallax depth '{other}'"),
                            };
                            let cadence = match prop_str(grand, "cadence").unwrap_or("twos") {
                                "ones" => Cadence::OnOnes,
                                "twos" => Cadence::OnTwos,
                                "threes" => Cadence::OnThrees,
                                other => bail!("unsupported cadence '{other}'"),
                            };

                            let mut sheet = XSheet::new();
                            let mut cels = Vec::new();
                            for cel_item in grand {
                                let Item::Clause {
                                    clause: cc,
                                    children: cel_children,
                                    ..
                                } = cel_item
                                else {
                                    continue;
                                };
                                if cc != "cel" {
                                    continue;
                                }
                                let idx = slot_u32(cel_item, "index")? as usize;
                                let hold = slot_u32(cel_item, "frames")?;
                                sheet.push_cel(idx, hold);

                                let mut outline: Option<InkOutline> = None;
                                for o in cel_children {
                                    if let Item::Clause { clause: oc, .. } = o
                                        && oc == "outline"
                                    {
                                        let col = parse_hex_color(slot_str(o, "color")?)?;
                                        let w = slot_f32(o, "width")?;
                                        outline = Some(InkOutline::new(col, w));
                                    }
                                }

                                let mut frame = CelFrame::new();
                                for shape_item in cel_children {
                                    let Item::Clause { clause: sc, .. } = shape_item else {
                                        continue;
                                    };
                                    match sc.as_str() {
                                        "oval" => {
                                            let cx = slot_f32(shape_item, "cx")?;
                                            let cy = slot_f32(shape_item, "cy")?;
                                            let rx = slot_f32(shape_item, "rx")?;
                                            let ry = slot_f32(shape_item, "ry")?;
                                            let fill =
                                                parse_hex_color(slot_str(shape_item, "fill")?)?;
                                            let mut cs =
                                                CelShape::new(Path::ellipse([cx, cy], [rx, ry]))
                                                    .with_fill(fill);
                                            if let Some(ol) = outline {
                                                cs = cs.with_outline(ol);
                                            }
                                            frame = frame.with_shape(cs);
                                        }
                                        "rect" => {
                                            let x = slot_f32(shape_item, "x")?;
                                            let y = slot_f32(shape_item, "y")?;
                                            let w = slot_f32(shape_item, "w")?;
                                            let h = slot_f32(shape_item, "h")?;
                                            let fill =
                                                parse_hex_color(slot_str(shape_item, "fill")?)?;
                                            let mut cs = CelShape::new(Path::round_rect(
                                                rndr_core::Rect { x, y, w, h },
                                                0.0,
                                            ))
                                            .with_fill(fill);
                                            if let Some(ol) = outline {
                                                cs = cs.with_outline(ol);
                                            }
                                            frame = frame.with_shape(cs);
                                        }
                                        "outline" => {}
                                        other => bail!("unexpected cel clause '{other}'"),
                                    }
                                }
                                cels.push(frame);
                            }

                            let layer = LayerAnimation::new(layer_name)
                                .with_depth(depth)
                                .with_cadence(cadence)
                                .with_cels(cels)
                                .with_sheet(sheet);
                            shot = shot.with_layer(layer);
                        }
                        "subtitle" => {
                            let start = slot_u32(child, "start")?;
                            let end = slot_u32(child, "end")?;
                            let text = slot_str(child, "text")?;
                            cutscene = cutscene.add_subtitle(SubtitleCue::new(
                                text,
                                u64::from(start),
                                u64::from(end),
                            ));
                        }
                        "speak" => {
                            let speaker = slot_str(child, "speaker")?;
                            let start = slot_u32(child, "start")?;
                            let end = slot_u32(child, "end")?;
                            let text = slot_str(child, "text")?;
                            cutscene = cutscene.add_subtitle(
                                SubtitleCue::new(text, u64::from(start), u64::from(end))
                                    .with_speaker(speaker),
                            );
                        }
                        "express" => {
                            let frame = u64::from(slot_u32(child, "frame")?);
                            let actor = slot_str(child, "actor")?;
                            let preset = parse_expression(slot_str(child, "preset")?)?;
                            let strength = slot_f32(child, "strength")?;
                            cutscene = cutscene
                                .add_event(event_expression(frame, actor, preset, strength));
                        }
                        "gaze" => {
                            let frame = u64::from(slot_u32(child, "frame")?);
                            let actor = slot_str(child, "actor")?;
                            let target = match slot_str(child, "target")? {
                                "camera" => GazeTarget::Camera,
                                "none" => GazeTarget::None,
                                other => bail!("unsupported gaze target '{other}'"),
                            };
                            cutscene = cutscene.add_event(event_gaze(frame, actor, target));
                        }
                        "gaze_at" => {
                            let frame = u64::from(slot_u32(child, "frame")?);
                            let actor = slot_str(child, "actor")?;
                            let pt = [
                                slot_f32(child, "x")?,
                                slot_f32(child, "y")?,
                                slot_f32(child, "z")?,
                            ];
                            cutscene = cutscene.add_event(event_gaze(
                                frame,
                                actor,
                                GazeTarget::WorldPoint(pt),
                            ));
                        }
                        "gesture" => {
                            let frame = u64::from(slot_u32(child, "frame")?);
                            let actor = slot_str(child, "actor")?;
                            let clip = slot_str(child, "clip")?;
                            let region = slot_str(child, "region")?;
                            let weight = slot_f32(child, "weight")?;
                            let duration = slot_u32(child, "duration")?;
                            cutscene = cutscene.add_event(event_gesture(
                                frame, actor, clip, region, weight, duration,
                            ));
                        }
                        "hand_ik" => {
                            let frame = u64::from(slot_u32(child, "frame")?);
                            let actor = slot_str(child, "actor")?;
                            let right_hand = slot_str(child, "hand")? == "right";
                            let pt = [
                                slot_f32(child, "x")?,
                                slot_f32(child, "y")?,
                                slot_f32(child, "z")?,
                            ];
                            let weight = slot_f32(child, "weight")?;
                            cutscene = cutscene.add_event(event_hand_ik(
                                frame,
                                actor,
                                right_hand,
                                Some(pt),
                                weight,
                            ));
                        }
                        "shake" => {
                            let frame = slot_u32(child, "frame")?;
                            let trauma = slot_f32(child, "trauma")?;
                            shot = shot.with_shake(ShakeImpulse::new(f64::from(frame), trauma));
                        }
                        other => bail!("unexpected shot clause '{other}'"),
                    }
                }

                cutscene = cutscene.add_shot(shot);
            }
            other => bail!("unexpected cutscene clause '{other}'"),
        }
    }

    let bridge_3d = CutsceneBridge3d::from_cutscene(&cutscene, bindings);

    Ok(CutsceneBundle {
        name: ext.name.clone(),
        cutscene: Arc::new(cutscene),
        bridge_3d,
        actors,
        width,
        height,
    })
}
