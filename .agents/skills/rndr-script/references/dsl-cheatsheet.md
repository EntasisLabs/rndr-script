# rndr-script DSL Cheatsheet

Quick verified reference for authoring `.gr` files validated by `capabilities/rndr/syntax.gr`.
Run `rndr-script catalog` for the complete machine-readable grammar.

## All 17 Top-Level Declarations

| Keyword | Purpose | Primary `build` Output |
| --- | --- | --- |
| `scene3d <Name>` | Full 3D world (terrain, water, foliage, env_kit, clutter, heroes, GI, TAA) | `<Name>.scene.json`, `env/<Name>/*.glb` + `manifest.json` |
| `asset <Name>` | Procedural SDF sculpted, UV-unwrapped, rigged, LOD-baked 3D model | `<Name>.glb`, `<Name>.bundle.json` |
| `character <Name>` | Parametric humanoid rig with outfits, hair, and shape sliders | `<Name>.glb` |
| `material <Name>` | Layered geometry-aware PBR material stack with smart wear masks | `<Name>.material.json` |
| `screen <Name>` | Native desktop UI window layout & embedded views | Live UI (`run`) |
| `chart <Name> as <kind>` | Bar, line, area, scatter, pie, donut, heatmap charts | Embedded / UI |
| `graph <Name>` | Force-directed node-and-edge diagram | Embedded / UI |
| `space <Name>` | Zoomable spatial canvas with named destinations | Embedded / UI |
| `board <Name>` | Infinite whiteboard canvas | `<Name>.canvas.json` |
| `doc <Name>` | Structured Markdown document | `<Name>.md` |
| `surface <Name>` | Terminal, browser, or media embed panel | Embedded / UI |
| `cutscene <Name>` | Directed 2D/3D shots with dialogue lip-sync, gaze, gestures & hand IK | Performance rig |
| `controls <Name>` | Camera rig, key/gamepad bindings, interaction prompts | Game config |
| `hud <Name>` | Declarative game HUD overlay | `<Name>.hud.json` |
| `world <Name>` | Spatial streaming grid & terrain rules | `<Name>.world.json` |
| `game <Name>` | Playable level wiring hero, vehicles, spawned assets & rules | Game scene |
| `app <Name>` | Top-level project manifest linking capabilities together | `<Name>.app.json` |

---

## Photoreal `scene3d` Template

```grapheme
scene3d HarborShrine {
    sky: day                    // day | sunset | night | space
    floor: none                 // none | plain | grid
    ao: 0.62
    ssr: 0.25
    exposure: 0.02
    soft_penumbra: 1.35
    contact_shadow: 0.80        // 0.0..=1.0 screen-space contact shadows
    shadow_resolution: 2048     // 256..=2048 CSM cascade resolution
    tonemap: agx                // preserve_sdr | agx | aces
    post: neutral               // neutral | cinematic | vintage

    // Omit `ortho_height` for perspective; set `ortho_height` for true orthographic isometric
    camera { yaw: -0.34 pitch: 0.74 distance: 22.0 fov: 32.0 tx: 0.0 ty: 1.0 tz: 0.0 }
    sun { dx: 0.46 dy: 0.72 dz: 0.52 color: "#fff3dd" intensity: 1.56 ambient: 0.22 softness: 0.026 }
    sky_palette { top: "#2670d9" horizon: "#bfe0f7" fog: 0.10 }
    post_fx { vignette: 0.10 contrast: 1.05 saturation: 1.06 }
    taa { enabled: true }

    terrain {
        size: 64.0 resolution: 96 height_scale: 1.1 base_height: 1.2 seed: 101 octaves: 3 frequency: 0.045

        // Sculpt brushes: raise | flatten | smooth | ramp | cliff_drop | cove_shore
        sculpt cove_shore at 4.5 -5.5 {
            dx: -0.65 dz: 0.76 wave_amp: 0.65 beach_slope: 0.24 shallow_slope: 0.20 deep_depth: -3.6 height: 2.2
        }
        sculpt flatten at -1.0 1.5 { radius: 7.5 height: 1.4 strength: 0.92 }

        materials {
            preset: coastal_village
            tile_resolution: 512        // 16..=1024
            splat_resolution: 256       // 16..=512
            parallax_scale: 0.048       // 0.0..=0.12 POM depth
            anti_tiling: 0.85           // 0.0..=1.0 stochastic anti-tiling
            // Layer presets: mossy_grass | sandy_dirt | cobblestone | stratified_cliff_rock | beach_sand
            layer 1 beach_sand { tile_scale: 0.24 }
            paint_circle 2 at -1.0 1.5 { radius: 5.2 falloff: 0.35 strength: 0.88 }
        }
    }

    water {
        preset: tropical_cove           // tropical_cove | alpine_lake | custom
        level: 0.0 min_x: -32.0 min_z: -32.0 max_x: 32.0 max_z: 32.0
        caustics_intensity: 1.15 foam_width: 0.75 wet_band_height: 0.56
        shallow_color: "#0da8a3" deep_color: "#031f4d"
    }

    vegetation {
        preset: coastal_meadow seed: 202
        min_elevation: 0.55 tree_min_elevation: 1.55
        grass_density: 2.4 wildflower_density: 2.2 fern_density: 1.8 shrub_density: 1.3 tree_density: 1.2
        exclude_circle at -1.0 1.5 { radius: 6.2 falloff: 0.30 }
    }

    lightmap { resolution: 64 samples: 16 ao_radius: 4.5 probe_grid_x: 3 probe_grid_z: 3 }

    // Modular Wave 3 environment kit (also exported as standalone .glbs by `rndr-script build`)
    spline_road "MainRoad" { width: 2.8 point -8.0 6.0 point 0.0 2.0 point 8.0 -2.0 }
    spline_stairs "CliffSteps" { width: 2.8 step_rise: 0.22 step_run: 0.42 point -2.0 4.0 point 2.0 -4.0 }
    spline_fence "PastureFence" { post_spacing: 1.6 post_height: 1.2 point -6.0 5.0 point -5.0 -3.0 }
    spline_dock "MainPier" { water_level: 0.0 deck_width: 2.6 deck_elevation: 0.88 point -6.0 4.0 point 4.0 1.0 }
    rock_formation "CoastRocks" at 4.2 -3.2 { sx: 3.0 sy: 2.1 sz: 2.5 boulders: 6 strata: 4 moss: 0.68 sink: -0.35 seed: 404 }
    thatch_cottage "CottageA" at -6.0 -4.0 { width: 4.6 depth: 3.6 wall_height: 2.3 roof_pitch_height: 1.9 ry: 18.0 seed: 4601 }
    timber_structure "StallA" market_stall at 3.5 2.0 { width: 2.8 depth: 2.0 height: 2.4 ry: -25.0 seed: 4702 }
    stone_ruins "ShrineArch" archway at -3.2 -1.2 { width: 4.4 height: 3.8 depth: 1.2 ry: 24.0 seed: 303 }

    // Declarative micro-clutter (12 prop kinds):
    // coiled_rope, hooped_barrel, supply_crate, wicker_basket, scattered_pebbles,
    // fallen_twigs, masonry_rubble, seam_weeds, iron_cauldron, hay_bale,
    // submerged_pebbles, submerged_seaweed
    clutter {
        seed: 505 water_level: 0.0
        seam from -5.0 -1.2 to -1.4 -1.2 { offset: 0.5 density: 1.2 kinds: props("masonry_rubble", "seam_weeds") }
        disc at 2.5 2.5 { radius: 2.0 density: 0.6 kinds: props("hooped_barrel", "supply_crate", "wicker_basket") }
        dock from -5.0 0.89 3.7 to -2.0 0.89 2.8 { half_width: 1.0 count: 3 kinds: props("coiled_rope", "hooped_barrel") }
        seabed at 5.5 -6.5 { radius: 5.5 min_depth: 0.2 max_depth: 1.8 count: 16 kinds: props("submerged_pebbles", "submerged_seaweed") }
    }

    // World-space deferred decals:
    // dirt | moss | wear | cracked_stone | puddle | selection_ring | move_marker | area_indicator
    decal cracked_stone at 0.0 0.0 1.2 { sx: 1.6 sy: 0.5 sz: 1.5 on_terrain: true }

    // Lights & particles
    light "BrazierGlow" point at -1.8 1.5 0.4 { color: "#ff9442" intensity: 6.0 range: 10.0 on_terrain: true }
    emitter "BrazierFire" fire at -1.8 1.0 0.4 { rate: 48.0 steps: 55 on_terrain: true }

    // Playable 32-part geared CRPG heroes:
    // archetypes: knight | ranger | mage | rogue | coastal_raider
    // stances:    natural_idle | stair_climb | combat_ready | dock_guard
    place_hero "Leader" knight at -0.6 0.02 2.2 { stance: natural_idle ry: 210.0 scale: 0.94 ring_color: "#38bdf8" on_terrain: true }
    place_hero "Raider" coastal_raider at 4.0 0.02 0.5 { stance: combat_ready ry: -120.0 ring_color: "#ef4444" on_terrain: true }
}
```

---

## Procedural `.glb` Asset + PBR Material Template

```grapheme
material CobaltArmor {
    preset: worn_robot_armor
    patina: 0.65
    bump_strength: 1.2
    primary_color: "#2a5298"
    secondary_color: "#8c929e"
    accent_color: "#6b3819"

    layer "EdgeChips" {
        color: "#cfd6e0" roughness: 0.25 metallic: 0.95
        mask: chamfer_wear threshold: 0.56 sharpness: 9.0 scale: 8.0 opacity: 0.85
    }
}

asset AxleScout {
    voxel_size: 0.14
    retopo_triangles: 400
    material: "CobaltArmor"
    rig: asymmetric_mech
    lod_ratios: ratios(1.0, 0.5)
    streaming_bundle: true

    sdf union rounded_box { x: 0.0 y: 0.9 z: 0.0 sx: 0.38 sy: 0.45 sz: 0.28 rounding: 0.06 }
    sdf smooth_union sphere { x: 0.0 y: 1.55 z: 0.0 radius: 0.24 blend: 0.08 }
    attach "ShoulderPlate" armor_plate on "Torso" { x: 0.4 y: 0.1 z: 0.0 scale: 0.9 }
}
```

## Loading Exported `.glb` Assets in an `rndr` Rust App

```rust
let bytes = std::fs::read("dist/AxleScout.glb")?; // or dist/env/S04_ThatchVillage/CottageNW_body.glb
let model = std::sync::Arc::new(rndr_motion::Model::read(bytes)?);
project.add_model(model, "AxleScout", glam::Vec3::new(0.0, 0.0, 0.0))?;
```
