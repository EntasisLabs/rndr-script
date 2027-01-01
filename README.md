# rndr-script

**Declarative 3D worlds, procedural assets, characters, UI, and playable games in clean `.gr` files — powered by [Grapheme](https://github.com/EntasisLabs/grapheme) & [`rndr`](https://github.com/EntasisLabs/rndr).**

<p align="center">
  <img src="docs/images/isle_of_embers_sheet.jpg" alt="Isle of Embers — 6-zone isometric CRPG showcase authored 100% in rndr-script" width="100%" />
</p>

<p align="center">
  <em>All six zones of <a href="examples/isle_of_embers.gr"><code>examples/isle_of_embers.gr</code></a> — 512px POM terrain with stochastic anti-tiling, Beer-Lambert tropical water with lacy surf foam &amp; refracted seabed clutter, alpha-cutout L-system trees, Voronoi cliffs, ragged-eave HalfEdge cottages, declarative micro-clutter, baked GI + 2048px CSM + screen-space contact shadows, AgX filmic grading, and a clickable 32-part geared hero party — authored 100% declaratively in <code>rndr-script</code>.</em>
</p>

---

## Install (No Rust Toolchain Needed)

Download a prebuilt binary (with full GPU rendering & live playable desktop window enabled) and register the native Grapheme capability in one command:

**macOS (Apple Silicon & Intel) / Linux (`x86_64`):**
```bash
curl -fsSL https://raw.githubusercontent.com/EntasisLabs/rndr-script/main/scripts/install.sh | sh
```

**Windows (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/EntasisLabs/rndr-script/main/scripts/install.ps1 | iex
```

You can also grab archives directly from [GitHub Releases](https://github.com/EntasisLabs/rndr-script/releases) (every release ships `SHA256SUMS`-verified archives for macOS `arm64`/`x86_64`, Linux `x86_64`, and Windows `x86_64`).

### Run Directly or Inside Grapheme

```bash
# Play any .gr scene interactively in a live desktop window
rndr-script run examples/isle_of_embers.gr

# Or invoke it as a native Grapheme capability (`grapheme.capability/v1`)
grapheme rndr-script run examples/isle_of_embers.gr

# Scaffold a new playable project from the bundled Grapheme template
grapheme new my-island --template rndr-script:starter
```

> **Grapheme capability grant:** `rndr-script` ships as a native interactive Grapheme capability (`capabilities/rndr/capability.json`) requiring the `exec.native` grant. Add this once to your project's `grapheme.toml`:
> ```toml
> [capabilities.rndr-script]
> allow = ["exec.native"]
> ```

### Use With AI Coding Agents

This repository ships a ready-to-use **Agent Skill** at [`.agents/skills/rndr-script/SKILL.md`](.agents/skills/rndr-script/SKILL.md) (with [`references/dsl-cheatsheet.md`](.agents/skills/rndr-script/references/dsl-cheatsheet.md)) plus a root [`AGENTS.md`](AGENTS.md) so coding agents can set up the zero-toolchain CLI and produce SDK-ready `.glb` assets or playable `.gr` worlds autonomously:

- **Point any agent at the repo**: tell your agent *"Set up `rndr-script` from `https://github.com/EntasisLabs/rndr-script` and follow `.agents/skills/rndr-script/SKILL.md`."*
- **Install the skill into your agent** (Antigravity, Claude Code, Codex, Cursor, etc.):
  ```bash
  npx skills add EntasisLabs/rndr-script
  ```
  Or copy `.agents/skills/rndr-script/` directly into your workspace's `.agents/skills/` (or `~/.agents/skills/`).

---

## Playable Interactive Controls

Running `rndr-script run <file.gr>` (or `rndr-script play <file.gr>`) opens a native 3D viewport where you can command your party across the terrain, orbit the camera, and jump between every `scene3d` zone in the file:

| Input | Action |
| --- | --- |
| **Left-click** | Click-to-move tactical party formation to terrain or dock point (with animated waypoint decal) |
| **`WASD` / Arrow keys** | Pan camera across the world |
| **Right-drag** or **`Q` / `E`** | Orbit camera yaw & pitch |
| **Scroll wheel** | Zoom in / out (scales `ortho_height` in Ortho mode or `distance` in Perspective) |
| **`1`–`9`** or **`Tab`** | Switch between zones (`S01_StairwayApproach` … `S06_HarborDocks`) |
| **`F`** | Cycle party formation (`Diamond` / `Line` / `Wedge`) |
| **`O`** | Toggle true **Orthographic** vs **Perspective** camera lens |
| **`R`** | Reset camera to the scene's authored framing |
| **`Space`** | Pause / resume water waves, wind sway, and party movement |
| **`H`** | Toggle the on-screen HUD banner |
| **`Esc`** | Quit |

---

## Visual Examples & Code

Every render below was produced directly from [`examples/isle_of_embers.gr`](examples/isle_of_embers.gr) via `rndr-script render`.

### 1. Tropical Cove, Lacy Surf Foam, Seabed Clutter & Driftwood Harbor Docks

<img src="docs/images/harbor_docks.jpg" alt="S06 Harbor Docks — tropical Beer-Lambert water, lacy surf foam, refracted seabed pebbles, driftwood piers, and geared party" width="100%" />

```grapheme
scene3d S06_HarborDocks {
    sky: day floor: none
    contact_shadow: 0.80 shadow_resolution: 2048 tonemap: agx
    camera { yaw: -0.34 pitch: 0.74 distance: 22.0 fov: 32.0 tx: 0.6 ty: 0.60 tz: -0.6 }

    terrain {
        size: 64.0 resolution: 96 base_height: 0.0
        sculpt cove_shore at 0.5 -4.5 {
            dx: 0.68 dz: -0.73 wave_amp: 0.72
            beach_slope: 0.26 shallow_slope: 0.22 deep_depth: -4.15 height: 2.45
        }
        materials {
            preset: coastal_village tile_resolution: 512 parallax_scale: 0.048 anti_tiling: 0.85
            layer 1 beach_sand { tile_scale: 0.24 }
            paint_circle 1 at -2.0 1.5 { radius: 12.5 falloff: 0.35 strength: 1.0 }
        }
    }

    water {
        preset: tropical_cove level: 0.0
        min_x: -32.0 min_z: -32.0 max_x: 32.0 max_z: 32.0
        caustics_intensity: 1.22 foam_width: 0.72 wet_band_height: 0.56
        shallow_color: "#0da8a3" deep_color: "#031f4d"
    }

    clutter {
        seed: 460677 water_level: 0.0
        dock from -7.6 0.89 5.9 to -3.4 0.89 4.7 { half_width: 1.05 count: 4 kinds: props("coiled_rope", "hooped_barrel", "supply_crate") }
        seabed at -1.2 0.8 { radius: 8.5 min_depth: 0.18 max_depth: 1.85 count: 24 kinds: props("submerged_pebbles", "submerged_seaweed") }
    }

    place_hero "DockKael" knight at -0.8 0.90 3.0 { stance: dock_guard ry: 42.0 ring_color: "#38bdf8" }
    place_hero "BeachRaider1" coastal_raider at 5.8 0.02 -4.8 { stance: combat_ready ry: -135.0 ring_color: "#ef4444" on_terrain: true }
}
```

### 2. Sanctuary Courtyard — 512px POM Cobblestones, Braziers, Ruins & Geared Party

<img src="docs/images/sanctuary_courtyard.jpg" alt="S02 Sanctuary Courtyard — 512px POM cobblestone plaza, weathered stone archway, fire emitters, and posed geared hero party" width="100%" />

```grapheme
scene3d S02_SanctuaryCourtyard {
    sky: day floor: none ao: 0.46 contact_shadow: 0.80 shadow_resolution: 2048 tonemap: agx
    camera { yaw: -0.18 pitch: 0.78 distance: 21.8 fov: 31.0 tx: 0.5 ty: 5.75 tz: -1.4 }

    terrain {
        size: 64.0 resolution: 96 base_height: 5.65
        sculpt flatten at 0.0 0.0 { radius: 10.5 height: 5.65 strength: 0.98 }
        materials {
            preset: coastal_village tile_resolution: 512 parallax_scale: 0.048 anti_tiling: 0.85
            paint_circle 2 at 0.4 -0.4 { radius: 7.0 falloff: 0.26 strength: 0.94 }
        }
    }

    stone_ruins "CourtyardArchway" archway at -1.5 -8.6 { width: 4.8 height: 3.9 depth: 1.15 seed: 4801 }
    clutter {
        seed: 420277
        seam from 6.6 -4.6 to 6.2 5.2 { offset: -0.55 density: 1.15 kinds: props("seam_weeds", "scattered_pebbles", "fallen_twigs") }
        disc at 4.0 3.6 { radius: 1.8 density: 0.70 kinds: props("hooped_barrel", "supply_crate", "wicker_basket") }
    }

    place_hero "PartyKael" knight at 1.6 0.02 0.0 { stance: natural_idle ry: 245.0 ring_color: "#38bdf8" on_terrain: true }
    place_hero "PartyLyra" ranger at 2.7 0.02 0.7 { stance: natural_idle ry: 235.0 ring_color: "#38bdf8" on_terrain: true }
    place_hero "PartyOrin" mage at 2.0 0.02 1.8 { stance: natural_idle ry: 255.0 ring_color: "#38bdf8" on_terrain: true }

    lightmap { resolution: 64 samples: 16 ao_radius: 4.5 probe_grid_x: 3 probe_grid_z: 3 }
}
```

### 3. Thatched Village — Procedural HalfEdge Cottages, Timber Kits & Wildflower Meadows

<img src="docs/images/thatch_village.jpg" alt="S04 Thatch Village — HalfEdge thatched cottages, timber market stalls, and multi-species meadow vegetation" width="100%" />

```grapheme
scene3d S04_ThatchVillage {
    sky: day floor: none
    camera { yaw: 0.24 pitch: 0.78 distance: 22.8 fov: 32.0 tx: 0.2 ty: 2.25 tz: 0.6 }

    vegetation {
        preset: coastal_meadow seed: 4404
        grass_density: 3.2 wildflower_density: 3.0 fern_density: 2.4 shrub_density: 1.5
        exclude_circle at -3.6 -3.8 { radius: 4.2 falloff: 0.22 }
        density_circle at -4.4 2.2 { radius: 5.5 density: 1.0 falloff: 0.5 }
    }

    thatch_cottage "WestCottage" at -3.6 -3.8 {
        width: 4.4 depth: 3.6 wall_height: 2.3 roof_pitch_height: 1.6 ry: 18.0 seed: 4601
    }
    timber_structure "MarketStall" market_stall at 4.8 1.6 {
        width: 2.8 depth: 2.0 height: 2.4 ry: -28.0 seed: 4702
    }
}
```

### 4. True Orthographic Coastal Outpost — Triplanar Cliffs & SDF Rock Formations

<img src="docs/images/coastal_outpost.jpg" alt="S05 Coastal Outpost — orthographic isometric camera, sheer coastal cliff drop, and layered SDF rock outcrops" width="100%" />

```grapheme
scene3d S05_CoastalOutpost {
    sky: day floor: none
    camera { yaw: -0.35 pitch: 0.72 distance: 28.0 ortho_height: 15.5 tx: 0.5 ty: 4.8 tz: -0.8 }

    terrain {
        size: 64.0 resolution: 96 base_height: 5.4
        sculpt cliff_drop at 6.2 1.2 { dx: 0.84 dz: 0.54 span: 3.4 height_to: -4.4 wave_amp: 1.25 }
        materials {
            preset: coastal_village cliff_slope_start: 0.26 cliff_slope_end: 0.48 triplanar_sharpness: 4.8
        }
    }

    rock_formation "CliffOutcrop" at 5.2 -2.8 {
        sx: 3.1 sy: 2.5 sz: 2.6 boulders: 8 strata: 4 moss: 0.68 sink: -0.45 seed: 4512
    }
}
```

### 5. Asset & Character Pipeline for `rndr` SDK Apps (Agent-Friendly Production Workflow)

Want autonomous agents or technical artists to build hyper-realistic characters, weapons, vessels, props, materials, or complete 3D scenes without touching your Rust `rndr` SDK codebase?

1. **Author** characters (`preset: real` 1024px skin/pores/strand-hair + 63 validated sculpt `slider`s), multi-lane assets (`sdf`, `poly` with `lathe`/`extrude` + `modifier`, hierarchical `part` kitbash, `multires` `stamp` and `stroke`), photoreal `material`s (`forged_steel`, `brushed_brass`, `glazed_ceramic`, `aged_wood`, `carved_marble`, `oiled_leather`, `velvet_cloth`, `human_skin`, `obsidian_glass`), or complete `scene3d` worlds — see [`examples/photoreal_assets.gr`](examples/photoreal_assets.gr).
2. **Self-QA visually** with headless PNG renders (`rndr-script render <file.gr> --out ./previews --sheet ./previews/sheet.png` — automatically renders 3-point PBR studio full-body + portrait / front + back shots for standalone `character` and `asset` files, or pass `--studio`).
3. **Export SDK-ready glTF `.glb` binaries & manifests** (`rndr-script build <file.gr> --out ./dist`):
   - `scene3d` -> **complete unified `<SceneName>.glb`** (terrain, water, multi-species vegetation, primitives, micro-clutter, 32-part geared heroes, `env_kit` architecture/splines/rocks, and placed characters/assets) + `<SceneName>.scene.json` + modular `env/<SceneName>/{*.glb,manifest.json}`
   - `character` -> rigged, textured `<Name>.glb`
   - `asset` -> baked PBR `<Name>.glb` (preserving `KHR_materials_clearcoat`, `KHR_materials_sheen`, `KHR_materials_anisotropy`, `rndr_subsurface`) + `<Name>.bundle.json` (LODs + collision proxy) — all directly loadable via `rndr_motion::Model::read(...)`.

```grapheme
material DamascusSteel {
    preset: forged_steel
    primary_color: "#7a828e"
    secondary_color: "#d9e0ea"
    anisotropy: 0.48
}

asset TemplarSword {
    quality: hero
    material: "DamascusSteel"
    auto_smooth: 35.0

    part "Grip" cylinder { radius: 0.026 height: 0.26 segments: 16 y: 0.15 }
    part "Crossguard" box { parent: "Grip" y: 0.14 sx: 0.19 sy: 0.022 sz: 0.030 bevel: 0.007 }
    part "Blade" extrude {
        parent: "Grip" y: 0.64 thick: 0.018 soft: 0.65
        pt -0.042 -0.48  pt 0.042 -0.48  pt 0.028 0.36 { round: 0.2 }  pt 0.0 0.52  pt -0.028 0.36 { round: 0.2 }
    }
}
```

For a single file exercising **17 of the 18 `rndr` capabilities** (including native glass desktop UI screens, charts, force-directed graphs, infinite whiteboards, and lip-synced cutscenes), see [`examples/studio.gr`](examples/studio.gr). For `canvas3d`, wet streets and crowds, see [`examples/tokyo`](examples/tokyo).

---

## Building Blocks (18 Capabilities)

| Declaration | What It Describes | Primary Output |
| --- | --- | --- |
| `scene3d` | Playable 3D worlds with PBR terrain, water, vegetation, splines, SDF rocks, cottages, decals, GI lightmaps & TAA | Live viewport / PNG / **`.glb`** / `.scene.json` |
| `character` | Hyper-realistic rigged humans (`Style::Real` 1024px skin/pores/strand-hair, heritage, 63 sculpt sliders, tailored garments) | `.glb` |
| `canvas3d` | 2D artwork baked onto 3D objects: neon signs, lit windows, stocked shelves, posters and Japanese text | Baked into the scene / `.glb` |
| `material` | Layered geometry-aware PBR materials with 14 presets, wear masks, clearcoat, sheen, anisotropy & subsurface | `.material.json` |
| `asset` | Multi-lane 3D assets (`sdf`, `poly` + `lathe`/`extrude` + `modifier`, `part` kitbash, `multires` `stamp` / `stroke`, rigging, LODs) | `.glb`, `.bundle.json` |
| `screen` | Native window layouts, sidebars, controls, glass backdrops, and embedded views | Live native UI window |
| `chart` | Bar, line, area, scatter, pie, donut, and heatmap charts | Interactive chart scene |
| `graph` | Node-and-edge diagrams with force-directed layout | Positioned graph |
| `space` | Zoomable spatial canvases with named destinations and routes | Spatial viewport |
| `board` | Infinite-canvas whiteboards with shapes, sticky notes, and connectors | `.canvas.json` |
| `doc` | Structured Markdown documents with callouts and sections | `.md` |
| `surface` | Embedded terminal, web browser, or video/audio media panels | Surface configuration |
| `cutscene` | Directed 2D/3D cutscenes with lip-sync dialogue, expressions, gaze & hand IK | Performance rig |
| `controls` | Camera rigs, input bindings, and interaction prompts | Camera & input config |
| `hud` | Declarative game HUD overlays (health, timers, counters, minimaps, quests) | `.hud.json` |
| `world` | Open-world spatial streaming grids and procedural terrain rules | `.world.json` |
| `game` | Playable 3D levels with heroes, vehicles, ragdolls, spawned assets & rules | Playable game scene |
| `app` | Top-level project manifest linking screens, scenes, HUDs, worlds, controls & assets | `.app.json` |

---

## CLI Reference

```bash
# Play any .gr file in a live interactive desktop window (alias: `play`)
rndr-script run <file.gr> [--scene <name>] [--width 1280] [--height 720]

# Headlessly render every `scene3d` (or automatic studio QA shots for `character` / `asset`) to PNG
rndr-script render <file.gr> --out ./renders --width 1280 --height 720 --sheet ./renders/sheet.png

# Final quality: 16 blended frames (the default), drawn at twice the size and scaled down
rndr-script render <file.gr> --width 1920 --height 1080 --passes 16 --supersample 2

# Validate syntax, slider names & all cross-references and print a declaration summary
rndr-script check <file.gr>

# List all 63 valid character anatomy & facial sculpt sliders
rndr-script sliders [--json]

# Export complete unified scene/character/asset/env_kit .glb files + JSON manifests
rndr-script build <file.gr> --out ./dist

# Emit portable grapheme-ext/1 Extension IR or compiled SyntaxCatalog JSON
rndr-script ir <file.gr>
rndr-script catalog
```

### Building from Source (Optional)

Requires Rust 1.95+ (and `libfontconfig1-dev libxkbcommon-dev libxcb1-dev pkg-config` on Linux when building with `--features render`):

```bash
# Headless validation, asset building, and tests (zero GPU/display required)
cargo test
cargo run -- check examples/isle_of_embers.gr

# Live interactive gameplay & headless PNG rendering
cargo run --release --features render -- run examples/isle_of_embers.gr
cargo run --release --features render -- render examples/isle_of_embers.gr --out dist/isle --width 1280 --height 720 --sheet dist/isle/contact_sheet.png
```

## License

MIT

### Running multiple asset workers

Builds and renders serialize `quality: cinematic` bakes and bakes of 4096 pixels
or larger per side across processes sharing a home directory. Other bakes
still run concurrently. The OS releases the lock when compilation ends or the
worker exits, including after a crash. Leave `~/.rndr-script/cinematic-bake.lock`
in place. Its presence does not mean a worker is running. A writable home
directory with file locking is required for these bakes.

This limits concurrent baking, not total application memory. RNDR's
`RNDR_BAKE_MEMORY_POOL_BYTES` still controls the pool within each process.
