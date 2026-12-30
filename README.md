# rndr-script

**rndr-script** is a declarative language for describing complete native applications—user interfaces, charts, whiteboards, documents, 3D scenes, procedural 3D assets, materials, cutscenes, and games—in clean, human-readable `.gr` files.

Built on [Grapheme](https://github.com/EntasisLabs/grapheme)'s extensible syntax compiler and backed by the [`rndr`](https://github.com/EntasisLabs/rndr) native application toolkit, `rndr-script` validates your entire project at compile time and compiles it directly into real runtime structures and exportable assets (`.glb` 3D models, material graphs, scenes, canvases, and app manifests).

## Why rndr-script?

- **One language from UI to 3D**: Describe a dashboard, a custom procedural 3D mech, its weathered PBR armor material, a voiced cutscene, and a playable level in the same file.
- **Compile-time safety**: Typos, out-of-range values, duplicate IDs, and broken references between declarations (such as a screen embedding a missing chart or an asset referencing an unknown material) are caught before anything runs.
- **Real, standard outputs**: Exporting a `.gr` file produces standard binary `.glb` (glTF) 3D assets, JSON material graphs, 3D scenes, whiteboard documents, Markdown, and a top-level app manifest.
- **Headless by default**: Full syntax checking, asset compilation (including 3D sculpting, UV unwrapping, ray baking, rigging, and LOD generation), and testing run without requiring a GPU or display server.

## Quick Start

**Prerequisites:** Rust 1.95 or newer.

```bash
git clone https://github.com/EntasisLabs/rndr-script.git
cd rndr-script

# 1. Validate the full showcase file and print a summary of all declarations
cargo run -- check examples/studio.gr

# 2. Build all artifacts into ./dist
cargo run -- build examples/studio.gr --out dist
```

Running `build` on `examples/studio.gr` compiles all 17 capabilities and writes ready-to-use files to `dist/`:

```text
dist/
├── AxleScout.glb              # Sculpted, rigged, textured 3D mech (glTF binary)
├── AxleScout.bundle.json      # Multi-LOD streaming bundle + collision proxy
├── Nix.glb                    # Stylized procedural character rig (glTF binary)
├── CobaltArmor.material.json  # Compiled PBR material graph
├── HeroStage.scene.json       # Keyframed 3D scene (TAA, probes, volumetric sky)
├── ArcadeHud.hud.json         # Declarative game HUD overlay
├── FrontierWorld.world.json   # Open-world spatial streaming & terrain config
├── Architecture.canvas.json   # Infinite-canvas whiteboard document
├── LaunchNotes.md             # Structured Markdown document
├── RndrStudioApp.app.json     # End-to-end application manifest
├── ext-ir.json                # Verified intermediate representation
└── summary.json               # Declaration inventory
```

---

## Examples

### 1. Desktop UI & Charts

Declare a chart and embed it directly inside a native desktop window with sidebar navigation and translucent glass styling:

```grapheme
chart QuarterlyRevenue as bar {
    title: "Quarterly Revenue ($M)"
    legend: top
    categories values("Q1", "Q2", "Q3", "Q4")
    series "actual" "Actual" values(12.4, 18.2, 24.9, 31.5)
    series "target" "Target" values(10.0, 16.0, 22.0, 28.0)
}

screen Dashboard {
    title: "Revenue Studio"
    width: 1280
    height: 800
    appearance: dark
    glass: true

    row "main" {
        padding: 16
        gap: 12
        sidebar "nav" {
            title: "Workspace"
            selected: "overview"
            item "overview" "Overview"
            item "charts" "Charts"
        }
        column "content" {
            gap: 12
            heading "Quarterly Performance"
            button "export" "Export Report" { variant: primary action: "export_all" }
            embed chart "QuarterlyRevenue"
        }
    }
}
```

### 2. Procedural 3D Assets & PBR Materials

Define a layered, geometry-aware PBR material (with automatic edge wear and patina) and apply it to a procedural 3D asset built from signed-distance shapes. `rndr-script` runs the full asset pipeline—voxel sculpting, retopology, UV packing, ray baking, material cooking, skeleton rigging, and LOD generation—to export a single `.glb`:

```grapheme
material CobaltArmor {
    preset: worn_robot_armor
    patina: 0.65
    bump_strength: 1.2
    primary_color: "#2a5298"
    secondary_color: "#8c929e"
    accent_color: "#6b3819"

    layer "EdgeChips" {
        color: "#cfd6e0"
        roughness: 0.25
        metallic: 0.95
        mask: chamfer_wear
        threshold: 0.56
        sharpness: 9.0
        scale: 8.0
        opacity: 0.85
    }
}

asset AxleScout {
    voxel_size: 0.14
    retopo_triangles: 400
    material: "CobaltArmor"
    rig: asymmetric_mech
    lod_ratios: ratios(1.0, 0.5)

    sdf union rounded_box { x: 0.0 y: 0.9 z: 0.0 sx: 0.38 sy: 0.45 sz: 0.28 rounding: 0.06 }
    sdf smooth_union sphere { x: 0.0 y: 1.55 z: 0.0 radius: 0.24 blend: 0.08 }
    sdf smooth_union capsule { x: -0.22 y: 0.5 z: 0.0 ex: -0.22 ey: 0.0 ez: 0.0 thickness: 0.12 blend: 0.06 }
    sdf smooth_union capsule { x: 0.22 y: 0.5 z: 0.0 ex: 0.22 ey: 0.0 ez: 0.0 thickness: 0.12 blend: 0.06 }
    attach "ShoulderPlate" armor_plate on "Torso" { x: 0.4 y: 0.1 z: 0.0 scale: 0.9 }
}
```

### 3. Characters & Directed Cutscenes

Generate a stylized character rig and direct them in a cutscene with timed dialogue (automatic lip-sync visemes), facial expressions, camera gaze, gestures, hand IK targets, and screen shake:

```grapheme
character Nix {
    preset: simple
    tall: 1.68
    muscle: 0.6
    hair: ponytail
    slider "Jaw width" -0.3
    wear tank cloth "#e64d80"
    wear leggings cloth "#1a1a1f"
    wear boots leather "#1a1a1a"
}

cutscene Intro {
    fps: 24
    width: 1280
    height: 720

    actor "Nix" "Nix" {
        standard: rndr_character
        expression: determined
    }

    shot "opening" frames 48 {
        subtitle 0 24 "Welcome to rndr"
        speak "Nix" 12 44 "All systems online. Ready for launch!"
        express 12 "Nix" happy 0.85
        gaze 16 "Nix" camera
        gesture 20 "Nix" "wave" "right_arm" 0.8 18
        hand_ik 24 "Nix" right 0.4 1.3 0.5 0.9
        shake 24 0.65
    }
}
```

### 4. Open Worlds, HUDs, Games & Complete App Manifests

Wire up camera presets, rebindable controls, a declarative game HUD, an open-world terrain streamer, a playable level with vehicles and spawned assets, and a top-level `app` declaration that ties the whole project together:

```grapheme
controls ThirdPersonRig {
    perspective: third_person
    distance: 3.0
    fov: 64.0
    sensitivity: 1.1

    bind "move_forward" keys("W", "Up")
    bind "jump" keys("Space", "GamepadSouth")
    bind "interact" keys("E", "GamepadWest")
    prompt "interact" "Inspect Mech" { hold_seconds: 0.25 range: 3.0 }
}

hud ArcadeHud {
    look: arcade
    part hero { at: top_left power: "{stamina}" }
    part count { at: top_right sign: "coin" value: "{coins}" }
    part map { at: bottom_right far: 18.0 name: "{place}" north: true }
    part hits
    preview "coins" "12"
}

world FrontierWorld {
    cell_size: 32.0
    active_ring: 48.0
    prefetch_ring: 80.0
    unload_ring: 104.0
    terrain { subdivisions: 16 height_scale: 8.5 seed: 2026 octaves: 4 }
}

game CoinRush {
    title: "Coin Rush"
    sky: day
    lives: 3
    controls: "ThirdPersonRig"
    hud: "ArcadeHud"
    world: "FrontierWorld"
    hero "Nix"
    spawn_asset "ScoutUnit" "AxleScout" at 3 0 6
    vehicle "DuneRunner" buggy at -4 0 8 { mass: 1150.0 max_speed: 32.0 }
    place coin_row at 0 0 5
    place goal at 0 0 14
    rule on coin say("Nice!")
    rule on win celebrate("Victory!")
}

app RndrStudioApp {
    title: "rndr Unified Studio"
    entry_screen: "Dashboard"
    controls: "ThirdPersonRig"
    game: "CoinRush"
    cutscene: "Intro"
    hud: "ArcadeHud"
    world: "FrontierWorld"
    out_dir: "dist"
    include material "CobaltArmor"
    include asset "AxleScout"
    include character "Nix"
}
```

For a complete file exercising all 17 capabilities together, see [`examples/studio.gr`](examples/studio.gr). For a 6-scene isometric CRPG island showcase rendered directly from pure `.gr` declarations, see [`examples/isle_of_embers.gr`](examples/isle_of_embers.gr).

---

## Building Blocks

Every top-level declaration in `rndr-script` maps to a native `rndr` capability:

| Declaration | What It Describes | Primary Output |
| --- | --- | --- |
| `screen` | Native window layout, navigation, controls, glass backdrop, and embedded views | Native UI tree |
| `chart` | Bar, line, area, scatter, pie, donut, and heatmap charts | Interactive chart scene |
| `graph` | Node-and-edge diagrams with automatic force-directed layout | Positioned graph |
| `space` | Zoomable 2D/spatial worlds with named destinations and routes | Spatial viewport |
| `board` | Infinite-canvas whiteboards with shapes, sticky notes, and connectors | `.canvas.json` |
| `doc` | Rich Markdown documents with structured callouts and sections | `.md` |
| `surface` | Embedded terminal, web browser, or video/audio media panels | Surface configuration |
| `scene3d` | Keyframed 3D scenes with TAA, local SH light probes, volumetric clouds, and mist | `.scene.json` |
| `material` | Layered PBR materials with wear masks, patina, clearcoat, sheen, and anisotropy | `.material.json` |
| `asset` | Procedural 3D assets (SDF sculpting, retopo, UVs, baking, rigging, LODs, bundles) | `.glb`, `.bundle.json` |
| `character` | Stylized procedural humanoid characters with hair, outfits, and sliders | `.glb` |
| `cutscene` | 2D cel animation and 3D actor performances (lip-sync, expressions, gaze, IK) | Animation & performance rig |
| `controls` | First/third-person camera presets, input bindings, and interaction prompts | Camera & input config |
| `hud` | Declarative game HUD overlays (health, timers, counters, minimaps, quest goals) | `.hud.json` |
| `world` | Open-world spatial streaming grids, hysteresis residency, and procedural terrain | `.world.json` |
| `game` | Playable 3D levels with heroes, vehicles, ragdolls, spawned assets, and rules | Playable game scene |
| `app` | Top-level project manifest linking screens, HUDs, worlds, controls, games, and assets | `.app.json` |

---

## CLI Reference

```bash
# Parse, validate all cross-references, and print a JSON summary of declarations
cargo run -- check <file.gr>

# Compile and export all artifacts to an output directory
cargo run -- build <file.gr> --out <dir>

# Render every `scene3d` in a `.gr` file headlessly to PNG (requires `--features render`)
cargo run --features render -- render examples/isle_of_embers.gr --out ./renders --width 960 --height 640

# Print the verified intermediate representation as JSON
cargo run -- ir <file.gr>

# Print the full compiled grammar catalog as JSON
cargo run -- catalog
```

---

## How It Works

1. **Grammar (`capabilities/rndr/syntax.gr`)** defines every declaration, property type, allowed enum value, numeric range, and uniqueness rule.
2. **Compiler (`src/lib.rs`)** uses Grapheme's syntax expansion engine to parse `.gr` files against that grammar and verify all structural constraints before lowering.
3. **Lowering (`src/lower/`)** converts each verified declaration into real `rndr` data structures, validates cross-references across the whole file, and exports standard artifacts.

## Platform Notes

- All 17 capabilities compile, validate, and pass the test suite (`cargo test`) headlessly with no GPU or audio device required.
- Enabling direct desktop game runtime execution via the optional `game-runtime` Cargo feature requires system audio/input headers (`alsa` and `udev` development packages on Linux).

## License

MIT
