---
name: rndr-script
description: >-
  Install, set up, author, validate, visually QA, and export 3D assets, characters,
  materials, UI screens, and playable CRPG scenes using the rndr-script CLI or
  Grapheme native capability (`grapheme rndr-script`). Use when a user points you
  at EntasisLabs/rndr-script, asks to set up rndr-script, wants to generate .glb
  assets or environment kits for an rndr SDK app, or wants to build/render/play
  declarative .gr worlds.
---

# rndr-script Agent Skill

Use this skill to set up `rndr-script` (no Rust toolchain required) and author,
validate, render, play, or export `.glb` / JSON assets from `.gr` files.

## 1. Zero-Toolchain Setup

First check whether `rndr-script` is already installed:

```bash
rndr-script --version
```

If not installed, run the prebuilt release installer (downloads a `SHA256SUMS`-verified
binary with full `--features render` GPU/headless support AND installs the native
Grapheme capability under `~/.grapheme/capabilities/rndr-script`):

- **macOS (Apple Silicon & Intel) / Linux (`x86_64`)**:
  ```bash
  curl -fsSL https://raw.githubusercontent.com/EntasisLabs/rndr-script/main/scripts/install.sh | sh
  export PATH="$HOME/.local/bin:$PATH"
  rndr-script --version
  ```
- **Windows (PowerShell)**:
  ```powershell
  irm https://raw.githubusercontent.com/EntasisLabs/rndr-script/main/scripts/install.ps1 | iex
  rndr-script --version
  ```
- **Headless Linux visual QA note**: `rndr-script check` and `rndr-script build`
  require **no GPU or display**. If running `rndr-script render` on a headless
  Linux VM without a physical GPU, install Mesa Lavapipe (`sudo apt-get install -y mesa-vulkan-drivers`).

### Using Inside a Grapheme Project

To invoke `grapheme rndr-script <subcommand> ...`, ensure the project's
`grapheme.toml` grants native execution to the capability:

```toml
[capabilities.rndr-script]
allow = ["exec.native"]
```

To scaffold a starter playable 3D coastal shrine project from the bundled template:

```bash
grapheme new my-world --template rndr-script:starter
```

## 2. Core Workflows

### A. Asset Production Pipeline (For `rndr` SDK Apps)

Use this loop when generating standalone 3D assets, characters, materials, or
modular environment kits that engineers will load directly into an `rndr` Rust app:

1. **Author `.gr`** using `material`, `asset`, `character`, and/or `scene3d`
   declarations — see [references/dsl-cheatsheet.md](./references/dsl-cheatsheet.md)
   for exact verified syntax across all 17 capabilities.
2. **Validate statically** (catches bad enums, out-of-range values, duplicate IDs,
   and broken cross-references in milliseconds):
   ```bash
   rndr-script check <file.gr>
   ```
3. **Self-QA visually** with headless PNG renders (optional multi-panel contact sheet):
   ```bash
   rndr-script render <file.gr> --out ./previews --width 1280 --height 720 --sheet ./previews/sheet.png
   ```
   Inspect the generated PNGs and iterate until silhouettes, framing, materials,
   and prop placement match the target art direction.
4. **Export SDK-ready glTF 2.0 `.glb` files & manifests**:
   ```bash
   rndr-script build <file.gr> --out ./dist
   ```
   Exported artifacts ready for `rndr`:
   - `asset` -> `<Name>.glb` + `<Name>.bundle.json` (LODs + collision proxy when `streaming_bundle: true`)
   - `character` -> `<Name>.glb`
   - `material` -> `<Name>.material.json`
   - `scene3d` Wave 3 environment kits -> `env/<SceneName>/<PropName>.glb` (cottages, cutaway roofs, Voronoi rocks, stone ruins, timber structures, spline roads/stairs/fences/docks) + `env/<SceneName>/manifest.json` (world `anchor`, `yaw_rad`, `bounds_min`/`bounds_max`, vertex & triangle counts)
   - `hud`, `world`, `board`, `doc`, `scene3d`, `app` -> `.hud.json`, `.world.json`, `.canvas.json`, `.md`, `.scene.json`, `.app.json`

Every exported `.glb` is directly readable in `rndr` via `rndr_motion::Model::read(bytes)`.

### B. Playable 3D Scenes & Live Desktop Preview

Launch any `.gr` file containing `scene3d` (or `screen`) declarations in a live
interactive desktop window:

```bash
rndr-script run <file.gr> [--scene <SceneName>] [--width 1280] [--height 720]
# or inside Grapheme:
grapheme rndr-script run <file.gr>
```

Interactive controls: `Left-click` click-to-move party formation, `WASD`/Arrows pan,
`Right-drag`/`Q`/`E` orbit, `Scroll` zoom, `1–9`/`Tab` switch zones, `F` cycle
formation (`Diamond`/`Line`/`Wedge`), `O` toggle Ortho vs. Perspective, `R` reset
camera, `Space` pause/resume, `H` toggle HUD, `Esc` quit.

## 3. Authoring Guidelines & Gotchas

- **Photoreal defaults for `scene3d`**: Set `contact_shadow: 0.80`,
  `shadow_resolution: 2048`, `tonemap: agx`, `ao: 0.60`, `exposure: 0.02`,
  `soft_penumbra: 1.35`, `taa { enabled: true }`, and under `terrain { materials { ... } }`
  use `tile_resolution: 512`, `parallax_scale: 0.048`, `anti_tiling: 0.85`.
- **Use `place_hero` for medieval CRPG characters**: Generates posed 32-part
  geared rigs (`knight | ranger | mage | rogue | coastal_raider`) in stances
  (`natural_idle | stair_climb | combat_ready | dock_guard`) that cast live
  shadows and automatically wire into click-to-move party control.
- **Avoid primitive sphere/cylinder trees**: Let `vegetation { preset: coastal_meadow ... }`
  generate real alpha-cutout branching L-system trees and meadow flora.
- **Keep clutter clear of hero spawns**: When placing `clutter { dock ... }` or
  `clutter { disc ... }`, leave a ~1.5 m clearance around `place_hero` anchors so
  barrels/crates never overlap character feet.
- **Inspect exact grammar anytime**: Run `rndr-script catalog` to dump the full
  compiled `grapheme-syntax/1` catalog JSON with every valid keyword, slot, enum,
  and numeric range.
- **Detailed DSL syntax & examples**: Read [references/dsl-cheatsheet.md](./references/dsl-cheatsheet.md)
  whenever writing non-trivial `.gr` files.
