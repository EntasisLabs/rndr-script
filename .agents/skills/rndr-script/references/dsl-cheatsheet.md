# rndr-script DSL Cheatsheet

Verified reference for authoring `.gr` files validated by `capabilities/rndr/syntax.gr`.
Run `rndr-script catalog` for the full grammar JSON, and `rndr-script sliders` for all 63 character sculpt sliders.

## All 18 Top-Level Declarations

| Keyword | Purpose | Primary `build` Output |
| --- | --- | --- |
| `scene3d <Name>` | Full 3D world (terrain, water, foliage, env_kit, clutter, heroes, GI, TAA) | **`<Name>.glb`** (complete unified scene), `<Name>.scene.json`, `env/<Name>/*.glb` + `manifest.json` |
| `asset <Name>` | Multi-lane 3D model (`sdf`, `poly` + `lathe`/`extrude` + `modifier`, `part` kitbash, `multires` `stamp` / `stroke`) | `<Name>.glb` (with PBR extensions), `<Name>.bundle.json` |
| `character <Name>` | Hyper-realistic rigged humanoid (`Style::Real` 1024px skin/pores/strand-hair/cloth-weave) | `<Name>.glb` |
| `canvas3d <Name>` | 2D artwork (signs, windows, shelves, posters) baked onto the faces of a `scene3d` `object` | Baked into the scene and its `.glb` |
| `material <Name>` | Layered geometry-aware PBR smart-material stack + clearcoat/sheen/anisotropy/subsurface | `<Name>.material.json` |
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

## 1. Hyper-Realistic `character` Template

Defaults to `preset: real` (1024px subsurface-blood skin maps, pores, strand hair, woven cloth).
Run `rndr-script sliders` to inspect all 63 valid `slider` names (`Body`, `Head`, `Eyes`, `Nose`, `Mouth`, `Ears`).
Render studio full-body + portrait QA PNGs directly with `rndr-script render <file.gr> --out ./previews --sheet ./previews/sheet.png`.

```grapheme
character ElenaVance {
    preset: real                // real (default) | simple
    man: 0.08                   // 0.0 (female) .. 1.0 (male)
    tall: 1.71                  // metres (1.4 .. 2.2)
    muscle: 0.42
    weight: 0.38
    age: 29.0                   // years (18 .. 90)
    ideal: 0.72                 // sculptural proportion harmony (0 .. 1)
    african: 0.15 asian: 0.20 european: 0.65
    skin_color: "#c89476" skin_roughness: 0.48
    hair: swept                 // none | buzz | short | swept | spiky | bob | long | ponytail | bun
    hair_color: "#2b1912" hair_roughness: 0.40
    eye_color: "#3d6b52"
    beard: none                 // none | moustache | goatee | short | full
    fringe: 0.32 locks: 0.45
    freckles: 0.24 blush: 0.34 liner: 0.28 lipstick: 0.22 lip_color: "#9a4648"

    // Validated against `rndr-script sliders` (case-insensitive)
    slider "Cheekbones" 0.35
    slider "Jaw width" -0.18
    slider "Brow angle" 0.20
    slider "Upper lip" 0.15

    // Garment materials: cloth | leather | metal | silk | wool | denim | velvet | gold | steel | rubber
    wear turtleneck wool "#232832" { sleeves: 1.0 length: 0.55 loose: 0.05 }
    wear jacket leather "#2b1d16" { sleeves: 0.96 length: 0.52 loose: 0.32 roughness: 0.40 }
    wear trousers denim "#1e2736" { length: 1.0 loose: 0.22 }
    wear boots leather "#1a1310" { length: 0.58 roughness: 0.36 }
    wear belt leather "#362015"
}
```

---

## 2. Hyper-Realistic `asset` (All 4 Modeling Lanes) + Photoreal `material` Presets

Material presets:
`forged_steel`, `brushed_brass`, `aged_wood`, `carved_marble`, `oiled_leather`, `glazed_ceramic`, `velvet_cloth`, `human_skin`, `obsidian_glass`, `worn_robot_armor`, `cobalt_axle_mech`, `organic_creature_hide`, `ossified_brute_flesh`, `creature_flesh`, `rusty_chain_metal`, `tactical_woven_cloth`, `custom`.

Geometry masks on `layer`: `full`, `chamfer_wear`, `chipped_paint`, `recess_grime`, `top_dust`, `subsurface_thin`, `triplanar_noise`, `fabric_weave`, `height_band`, `decal`, `cavity`, `convex`, `concave`, `occlusion`, `height`, `voronoi`, `streaks`, `noise`.
Combine extra masks with `with:` / `also:` and `combine: multiply | add | subtract | min | max`. Adjust with `invert`, `breakup`, `levels_low`, `levels_high`, `gamma`.
Layer `finish:` presets: `dried_blood`, `dirt`, `bone`, `flesh`, `wet`, `rust`.

Quality tiers on `asset`:
`quality: draft | standard | hero | ultra | cinematic`.
Existing tiers keep their previous defaults. `cinematic` sculpts at `voxel_size: 0.008`, retopos to `60000` triangles, and bakes `4096` maps with named detail outputs. The bake is tiled and multithreaded so the 4K path stays usable; `supersample: 2` remains available as an override. Override any of those (`bake_size: 4096`, `retopo_triangles: 60000`, `voxel_size`, `export_maps`, `tile_size`).

When `export_maps: true` (default for `cinematic`), `build` writes the maps into the GLB at `materials[0].extras.rndr_bake_maps` and as sidecars `<Name>_ao.png`, `<Name>_cavity.png`, `<Name>_curvature.png`, `<Name>_height.png`, `<Name>_displacement.png`, `<Name>_sculpt_normal.png`, plus `<Name>.maps.json`.
- `cavity`: 0 open, 1 deep cavity — `(0.5 - curvature) * 2`. Material masks for grime/blood should sample this.
- `curvature`: 0.5 flat, >0.5 convex, <0.5 concave.
- `height` / `displacement`: high-to-low sculpt offset; the viewport uses `height` for parallax.

```grapheme
material CobaltCeramic {
    preset: glazed_ceramic
    primary_color: "#1a4d5c"
    secondary_color: "#c4ab87"
    clearcoat: 0.92
    clearcoat_roughness: 0.05
}

material DamascusSteel {
    preset: forged_steel
    primary_color: "#7a828e"
    secondary_color: "#d9e0ea"
    accent_color: "#1d1b19"
    anisotropy: 0.48
    clearcoat: 0.15
    layer "EdgeHighlight" {
        color: "#eef3fa" roughness: 0.14 metallic: 0.98
        color_variation: 0.08 variation_scale: 14.0
        mask: chamfer_wear threshold: 0.56 sharpness: 9.0 scale: 10.0 opacity: 0.85
    }
}

material AncientBrass {
    preset: brushed_brass
    primary_color: "#b9863a"
    secondary_color: "#e6c36c"
    accent_color: "#2b3827"
}

material BruteFlesh {
    preset: creature_flesh
    primary_color: "#8a8478"
    secondary_color: "#cfc6b4"
    accent_color: "#3a1210"
    layer "DriedBlood" {
        finish: dried_blood
        mask: cavity
        with: height
        also: noise
        combine: multiply
        contrast: 1.5
        from_y: 1.2
        to_y: 0.1
        scale: 9.0
        breakup: 0.42
    }
    layer "EdgeWornBone" {
        finish: bone
        mask: convex
        threshold: 0.58
        breakup: 0.30
    }
}

material RustyChain {
    preset: rusty_chain_metal
    primary_color: "#2c2d30"
    secondary_color: "#8b8e93"
    accent_color: "#6b3819"
    layer "DripRust" {
        finish: rust
        mask: cavity
        with: streaks
        combine: add
        stretch: 6.5
        breakup: 0.40
    }
}

// Lane 1: Organic SDF Sculpting + Rigging (`biped | quadruped | winged_dragon | serpentine | asymmetric_mech`)
asset AxleScout {
    quality: standard
    material: "DamascusSteel"
    rig: asymmetric_mech
    lod_ratios: ratios(1.0, 0.5)
    streaming_bundle: true

    sdf union rounded_box { x: 0.0 y: 0.9 z: 0.0 sx: 0.38 sy: 0.45 sz: 0.28 rounding: 0.06 }
    sdf smooth_union sphere { x: 0.0 y: 1.55 z: 0.0 radius: 0.24 blend: 0.08 }
    attach "ShoulderPlate" armor_plate on "Torso" { x: 0.4 y: 0.1 z: 0.0 ry: 15.0 scale: 0.9 }
}

// Lane 2: Hard-Surface Lathe / Extrude + Non-Destructive Modifiers (`PolyStack`)
asset RoyalAmphora {
    quality: hero
    material: "CobaltCeramic"
    auto_smooth: 45.0

    poly lathe {
        pt 0.01 0.0
        pt 0.22 0.02
        pt 0.17 0.12 { round: 0.6 }
        pt 0.36 0.42 { round: 0.9 }
        pt 0.32 0.72 { round: 0.8 }
        pt 0.13 0.92 { round: 0.6 }
        pt 0.19 1.16 { round: 0.3 }
        pt 0.13 1.16
        pt 0.01 0.10
    }
    modifier subdivide { levels: 1 }
}

// Lane 3: Hierarchical Multi-Part Hard-Surface Assembly (`KitbashAssembly`)
asset TemplarSword {
    quality: hero
    material: "DamascusSteel"
    auto_smooth: 35.0

    part "Grip" cylinder { radius: 0.026 height: 0.26 segments: 16 y: 0.15 }
    part "Crossguard" box { parent: "Grip" y: 0.14 sx: 0.19 sy: 0.022 sz: 0.030 bevel: 0.007 }
    part "Blade" extrude {
        parent: "Grip" y: 0.64 thick: 0.018 soft: 0.65
        pt -0.042 -0.48
        pt 0.042 -0.48
        pt 0.028 0.36 { round: 0.2 }
        pt 0.0 0.52
        pt -0.028 0.36 { round: 0.2 }
    }
}

// Cinematic high-to-low bake: fine sculpt source, game retopo, named 4K maps.
asset OssifiedBrute {
    quality: cinematic          // voxel 0.008, 60k retopo, 4096 bakes, export_maps
    bake_size: 4096
    retopo_triangles: 60000
    export_maps: true
    sdf union ellipsoid { x: 0.0 y: 1.15 z: 0.0 sx: 0.42 sy: 0.55 sz: 0.28 }
}

// Lane 4: Multiresolution Loop-Subdivision Sculpt with Displacement Stamps (`MultiresSculpt`)
asset DragonBuckler {
    quality: standard
    material: "AncientBrass"
    subdivision_levels: 2

    poly cylinder { radius: 0.42 height: 0.08 segments: 24 rings: 1 }
    stamp rivet_ring at 0.0 0.04 0.0 { extent: 0.36 strength: 0.018 level: 2 }
    stamp scales at 0.0 0.04 0.0 { extent: 0.22 strength: 0.022 level: 2 }
    stamp soft_dome at 0.0 0.04 0.0 { extent: 0.12 strength: 0.065 level: 1 }
}

// Lane 4b: Curve sculpt strokes on the same multires stack (`stroke` + `pt`)
// `strength` is the stroke total; denser `spacing` does not stack extra displacement.
asset BruteTorso {
    quality: hero
    material: "AncientBrass"
    subdivision_levels: 4

    poly lathe {
        pt 0.03 0.00
        pt 0.30 0.22 { round: 0.45 }
        pt 0.34 0.70 { round: 0.30 }
        pt 0.10 1.12 { round: 0.35 }
        pt 0.03 1.16
    }
    stroke clay {
        radius: 0.11 strength: 0.28 spacing: 0.22 level: 4 mirror: x curve: spline
        pt 0.11 0.20 0.30 { radius: 0.12 pressure: 1.0 }
        pt 0.13 0.10 0.32 { radius: 0.11 pressure: 0.95 }
        pt 0.10 0.00 0.30 { radius: 0.09 pressure: 0.8 }
    }
    stroke crease {
        radius: 0.018 strength: 0.22 spacing: 0.14 level: 4 mirror: none
        pt 0.00 0.28 0.33
        pt 0.00 0.08 0.34
        pt 0.00 -0.12 0.32
    }
    stroke crease {
        radius: 0.010 strength: 0.12 level: 4 mirror: none alpha: scar
        pt 0.18 0.16 0.26
        pt 0.20 0.04 0.25
    }
    // Also: inflate | pinch | smooth | flatten
    // alpha: soft_dome | wrinkle | crack | pore | scar | image
    // image needs alpha_path: "mask.png" (resolved next to the .gr file)
    // mirror: none | x | y | z     curve: polyline | spline
}
```

### SDF anatomy lane (creatures)

Existing shapes stay valid: `sphere`, `ellipsoid`, `capsule`, `rounded_box`, `tapered_limb` (round cone), `curved_horn`, `torus`. Smooth `subtract` / `intersect` were already present.

New shapes:
- `spline_tube` — `pt x y z { radius }` with optional default `thickness`
- `muscle` — origin `x y z`, insertion `ex ey ez`, `thickness` / `tip_thickness` / `belly`
- `long_bone` — `x y z` to `ex ey ez`, shaft `thickness`, condyle `radius`
- `rib` — `radius`, `thickness`, `arc` (degrees), plane `ax ay az`; `ry` is the arc start angle
- `skull` — cranial `sx sy sz`, with brow, jaw, cheekbones, and carved eye sockets
- `spiral_horn` — base `x y z`, tip `ex ey ez`, helix `radius`, `turns`, `thickness` / `tip_thickness`

Per-node pose (identity by default, so existing assets stay unchanged): `rx` `ry` `rz` (degrees), `scale`, `mirror: none|x|y|z`. Mirroring is opt-in.

Surface breakup: `displace fbm|ridged|voronoi { amplitude frequency octaves seed x y z radius falloff }`. Omit `x y z` to apply the noise everywhere.

`rig: biped` still auto-skins by nearest bone segment. Match the template joints (pelvis ~0.94, chest ~1.40, head ~1.64, hands ~±0.68) or a posed preview can tear. Horns near the skull bind to `Head`. Thin bones and ribs need `voxel_size` smaller than their radius; default retopo can drop those extremities, so a blockout can set `retopo_triangles: 0` to keep the extracted mesh. UV unwrap still runs, so the bake does not fall back to spherical UVs.

```grapheme
asset HornedBruteBlockout {
    quality: draft
    rig: biped
    sdf union ellipsoid { x: 0.0 y: 1.15 z: 0.0 sx: 0.28 sy: 0.32 sz: 0.20 }
    sdf smooth_union skull { x: 0.0 y: 1.62 z: 0.02 sx: 0.13 sy: 0.15 sz: 0.14 blend: 0.06 }
    sdf smooth_union spiral_horn { x: 0.10 y: 1.72 z: 0.02 ex: 0.26 ey: 2.05 ez: -0.10 thickness: 0.05 tip_thickness: 0.012 radius: 0.04 turns: 1.25 blend: 0.04 }
    sdf smooth_union muscle { x: 0.28 y: 1.40 z: 0.02 ex: 0.50 ey: 1.10 ez: 0.04 thickness: 0.08 tip_thickness: 0.06 belly: 0.13 blend: 0.05 }
    sdf smooth_union long_bone { x: -0.28 y: 1.40 z: 0.00 ex: -0.50 ey: 1.10 ez: 0.02 thickness: 0.028 radius: 0.048 blend: 0.03 }
    sdf smooth_union rib { x: -0.02 y: 1.28 z: 0.04 radius: 0.18 thickness: 0.020 arc: 150 ry: 200 ax: 0.1 ay: 0.1 az: 1.0 blend: 0.03 }
    displace fbm { amplitude: 0.01 frequency: 5.0 octaves: 3 seed: 7 x: 0.16 y: 1.30 z: 0.06 radius: 0.30 falloff: 0.10 }
}
```

### Hard-surface lane (chains, weather, carve, torn cloth)

```grapheme
// Chains, weathered hard-surface, relief carving, and torn cloth hems
material DamascusSteel { preset: forged_steel primary_color: "#3a3d42" }

asset SkullWarHammer {
    quality: hero
    material: "DamascusSteel"

    part "Haft" cylinder { radius: 0.040 height: 0.98 segments: 24 y: 0.49 }
    part "Head" box { parent: "Haft" y: 0.52 width: 0.40 height: 0.18 depth: 0.16 bevel: 0.028 }
    modifier weather { chip: 0.34 dent: 0.20 rough: 0.0024 seed: 17 }
    modifier carve { pattern: skull mode: emboss x: 0.0 y: 1.01 z: 0.08 extent: 0.13 strength: 0.028 }
}

asset ForearmChainWrap {
    quality: hero
    material: "DamascusSteel"
    part "Forearm" cylinder { radius: 0.07 height: 0.42 segments: 20 y: 0.21 }
    chain "Wrap" links { wrap: "Forearm" turns: 3.2 size: 0.038 thickness: 0.007 twist: 90 hang: 0.22 }
    // also: chain "Strap" rope|strap|belt { pt x y z ... sag hang }
}

asset TornLoincloth {
    quality: standard
    rig: biped
    poly grid { cols: 8 rows: 10 sx: 0.42 sz: 0.55 }
    cloth "Loincloth" on "Pelvis" { cols: 8 rows: 10 width: 0.42 height: 0.55 ragged: 0.78 holes: 0.22 seed: 9 }
}
```

`modifier weather` chips sharp edges, dents the surface, and adds noise roughness.
`modifier carve` accepts `pattern: skull | rivets | runes | noise | height`, `mode: emboss | deboss`, and optional `image: "relief.png"` for a grayscale height map.
`chain` kinds: `links` (interlocking, alternating `twist`), `rope`, `strap`, `belt`. Wrap a named `part` with `wrap` + `turns`, or follow `pt` samples.

---

## 3. Photoreal `scene3d` Template (Exports Complete `<SceneName>.glb` + `env/<SceneName>/*.glb`)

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

    // Modular Wave 3 environment kit (included in `<SceneName>.glb` AND `env/<SceneName>/*.glb`)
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

## 4. Photographs: Signs, Wet Streets, People and Lenses

Everything below is baked or drawn by the engine, so a handful of objects replaces the
thousands of slivers that it takes to build a sign or a lit facade out of cubes.

```grapheme
// Artwork has its own units (centimetres are handy). `resolution` is pixels for each unit.
canvas3d RamenSign {
    width: 90.0 height: 300.0 resolution: 4.0
    background: "#ffb400"
    font: "Noto Sans CJK JP"        // falls back to any installed font that has the letters
    rect 6.0 6.0 78.0 288.0 { color: "#ff3d7f" stroke: 3.0 round: 8.0 neon: 5.0 }
    text "ラーメン" at 45.0 150.0 { size: 60.0 vertical: true weight: 900 color: "#a30b0b" }
    grime 0.2
}
canvas3d Facade {
    width: 600.0 height: 600.0 resolution: 2.0
    background: "#1b1c1f"
    windows 5 4 { lit: 0.6 warmth: 0.7 seed: 3 }    // curtains, blinds, lamps, people
}
canvas3d Shop {
    width: 400.0 height: 220.0 resolution: 3.0
    background: "#f5f6ee"
    shelves 5 { seed: 4 }
    // also: circle, line, image "poster.png" (next to the .gr file)
}
character Mei { preset: simple man: 0.0 }

scene3d WetStreet {
    sky: night floor: none tonemap: aces exposure: 0.5 ao: 0.9
    camera { yaw: 0.1 pitch: 0.05 distance: 8.0 fov: 40.0 ty: 1.6 }
    taa { enabled: true }
    fog { density: 0.02 color: "#40385f" }

    // A true reflection for ground whose top is at `level`, sharp in puddles and long on tar.
    mirror { level: 0.0 strength: 2.0 ripples: 0.3 samples: 48 }
    rain { drops: 3000 width: 9.0 height: 8.0 depth: 24.0 slant: 4.0 splashes: 300 }
    post_fx {
        vignette: 0.25 film_grain: 0.02 chromatic_aberration: 0.1 temperature: -0.05
        gain: rgb(1.02, 1.0, 0.98)
        dof_focus_distance: 7.0 dof_aperture: 1.0 dof_max_blur: 10.0    // in pixels
    }

    // Surfaces at true scale, continuous from one object to the next:
    // asphalt | concrete | plaster | ceramic_tile | pavers | corrugated_metal |
    // roller_shutter | painted_metal, next to the older tiling presets.
    object "Road" cube { y: -0.05 sx: 6.0 sy: 0.1 sz: 20.0 surface: asphalt wetness: 0.9 texture_size: 2048 }
    object "Wall" cube { x: -3.4 y: 3.0 sx: 0.6 sy: 6.0 sz: 12.0 surface: ceramic_tile tint: "#b9a892" grime: 0.5 }

    // `glow` goes past 1 for lamps. `cast_light` lights what is around in the artwork's colour.
    object "Sign" cube {
        x: -2.4 y: 3.4 z: -2.0 sx: 0.9 sy: 3.0 sz: 0.2
        canvas: "RamenSign" canvas_face: front_back glow: 1.2 cast_light: 6.0 cast_range: 8.0
    }
    object "Windows" cube { x: 3.4 y: 4.0 sx: 0.6 sy: 6.0 sz: 6.0 canvas: "Facade" canvas_face: left glow: 1.0 }
    object "Window" cube { x: 0.0 y: 1.1 z: -9.0 sx: 4.0 sy: 2.2 sz: 0.1 canvas: "Shop" glow: 0.6 cast_light: 5.0 }

    object "Vending" cube { x: 2.4 y: 0.93 z: -3.0 sx: 1.0 sy: 1.86 sz: 0.7 bevel: 0.03 color: "#c61e26" clearcoat: 0.6 }
    // Any flat shape with rounded corners and holes: standing | lying | spun
    object "Tyre" outline {
        x: 1.2 y: 0.33 z: -2.0 thickness: 0.05 soft: 0.6 color: "#0c0c0d"
        corner -0.33 -0.33 { round: 1.0 }
        corner 0.33 -0.33 { round: 1.0 }
        corner 0.33 0.33 { round: 1.0 }
        corner -0.33 0.33 { round: 1.0 }
        hole_corner 0 -0.28 -0.28 { round: 1.0 }
        hole_corner 0 0.28 -0.28 { round: 1.0 }
        hole_corner 0 0.28 0.28 { round: 1.0 }
        hole_corner 0 -0.28 0.28 { round: 1.0 }
    }

    // rest | idle (default) | walk | run | jump | cheer | ...   `pose_phase` is 0..1 of the clip.
    place_character "Her" "Mei" at 0.4 0.0 0.0 {
        ry: 176.0 pose: walk pose_phase: 0.1 umbrella: "#e6f0f6" umbrella_opacity: 0.26
    }

    light "Shopfront" area at 0.0 2.3 -8.8 { width: 4.0 height: 0.6 dz: 1.0 dy: -0.5 color: "#eef6ff" intensity: 6.0 range: 9.0 }
    emitter "Grate" steam at 1.6 0.02 -5.0 { extent: 0.3 opacity: 0.9 }     // fire | sparks | smoke | steam | snow | magic
    decal dirt at -3.09 1.0 1.0 { facing: right sx: 1.0 sy: 0.3 sz: 1.0 }   // for walls
}
```

Render the final picture larger than you need and scale it down:

```bash
rndr-script render street.gr --width 1920 --height 1080 --supersample 2 --passes 16
```

What to know:

- **32 lights** shine at once. The ones that matter most from the camera are kept, and
  `check` warns when there are more. `cast_light` counts.
- `mirror` and `--supersample` are for `render`. The interactive window uses `ssr` instead.
- `color`, `roughness` and `metallic` do nothing on an object with a `surface` or `material`;
  use `tint`, `wetness` and `grime`. `check` warns about this too.
- `sx`, `sy`, `sz` of an **object** are its full size. Those of a `poly box` or `part box` in an
  **asset** are half of it; use `width`, `height`, `depth` there for the full size.
- Through anything see-through, depth of field focuses on the see-through thing, so what is
  behind a clear umbrella stays sharp.

## Loading Exported `.glb` Files in an `rndr` Rust App

```rust
// Works for characters, procedural assets, modular env_kit props, AND complete scene3d exports:
let bytes = std::fs::read("dist/HarborShrine.glb")?; // or dist/ElenaVance.glb / dist/TemplarSword.glb
let model = std::sync::Arc::new(rndr_motion::Model::read(bytes)?);
project.add_model(model, "HarborShrine", glam::Vec3::new(0.0, 0.0, 0.0))?;
```
