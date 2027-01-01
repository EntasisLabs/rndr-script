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
validate, render, play, or export complete `.glb` / JSON assets from `.gr` files.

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
- **Headless Linux visual QA note**: `rndr-script check`, `rndr-script sliders`, and
  `rndr-script build` require **no GPU or display**. If running `rndr-script render`
  on a headless Linux VM without a physical GPU, install Mesa Lavapipe
  (`sudo apt-get install -y mesa-vulkan-drivers`).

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

### A. Asset & Character Production Pipeline (For `rndr` SDK Apps)

Use this loop when generating hyper-realistic humans, sculpted/hard-surface objects,
PBR materials, or complete 3D scenes & modular environment kits for an `rndr` Rust app:

1. **Discover exact grammar & character sculpt sliders**:
   - `rndr-script sliders` — lists all 63 validated anatomy & facial sculpt sliders (`Body`, `Head`, `Eyes`, `Nose`, `Mouth`, `Ears`)
   - `rndr-script catalog` — dumps the full compiled `grapheme-syntax/1` JSON grammar
   - See [references/dsl-cheatsheet.md](./references/dsl-cheatsheet.md) for verified templates across all 18 declarations and all 4 `asset` modeling lanes.
2. **Author `.gr`** using `character`, `material`, `asset`, and/or `scene3d` declarations.
3. **Validate statically** (catches bad enums, misspelled slider names, out-of-range values, duplicate IDs, and broken cross-references in milliseconds):
   ```bash
   rndr-script check <file.gr>
   ```
4. **Self-QA visually** with headless PNG renders (works directly on `scene3d` files AND automatically renders 3-point PBR studio full-body + portrait / front + back turntable shots for standalone `character` and `asset` files; pass `--studio` to include studio shots alongside `scene3d` renders):
   ```bash
   rndr-script render <file.gr> --out ./previews --width 1280 --height 720 --sheet ./previews/sheet.png
   ```
   Inspect the generated PNGs and iterate until silhouettes, facial proportions, materials, and placement match the target art direction.
5. **Export complete SDK-ready glTF 2.0 `.glb` files & manifests**:
   ```bash
   rndr-script build <file.gr> --out ./dist
   ```
   Exported artifacts ready for `rndr` (`rndr_motion::Model::read(bytes)`):
   - `scene3d` -> **complete unified `<SceneName>.glb`** (terrain, water, multi-species vegetation, primitives, painted surfaces, micro-clutter, 32-part geared `place_hero` characters, `env_kit` architecture/splines/rocks, and placed characters/assets) + `<SceneName>.scene.json` + modular `env/<SceneName>/{*.glb,manifest.json}`
   - `character` -> rigged, textured `<Name>.glb` (defaults to `preset: real` 1024px skin/pores/strand-hair/cloth-weave)
   - `asset` -> baked PBR `<Name>.glb` (preserving `KHR_materials_clearcoat`, `KHR_materials_sheen`, `KHR_materials_anisotropy`, `rndr_subsurface`) + `<Name>.bundle.json` (LODs + collision proxy when `streaming_bundle: true`). `quality: cinematic` or `export_maps: true` also writes named bake-map sidecars and `materials[0].extras.rndr_bake_maps` (`ao`, `cavity`, `curvature`, `height`, `displacement`, `sculpt_normal`).
   - `material` -> `<Name>.material.json`
   - `hud`, `world`, `board`, `doc`, `app` -> `.hud.json`, `.world.json`, `.canvas.json`, `.md`, `.app.json`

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

## 3. Authoring Guidelines For Hyper-Realistic Results

- **Hyper-realistic humans (`character`)**:
  - Defaults to `preset: real` (1024px subsurface-blood skin maps, pores, oily T-zone, strand hair, woven cloth). Always set `skin_color`, `hair_color`, `eye_color`, `african`/`asian`/`european` heritage blend, `ideal`, `blush`/`freckles`/`liner`/`lipstick`, facial `slider`s (run `rndr-script sliders` for exact names), and tailored `wear ... { sleeves length loose roughness }`.
- **Pick the right `asset` modeling lane** (avoid low-res voxel potatoes!):
  - **Rotated/turned vessels, bottles, helmets, columns, pommels** -> `poly lathe { pt x y { round: ... } }` + `modifier subdivide`
  - **Crisp blades, shields, architectural trims, mechanical brackets** -> `poly extrude { thick soft pt ... }` or multi-part `part "<Name>" box|cylinder|lathe|extrude { parent x y z rx ry rz bevel subdivide }` (`KitbashAssembly`)
  - **Embossed scales, rivets, leather tooling, surface creases** -> `poly` + `subdivision_levels: 2..=3` + `stamp scales|rivet_ring|crease_line|soft_dome at x y z { extent strength level }` (`MultiresSculpt`)
  - **Muscle masses, tendons, veins, folds, cracks** -> `poly` + `subdivision_levels: 4..=5` + `retopo_triangles: 0` for a high-poly preview + `stroke clay|inflate|pinch|crease|smooth|flatten { radius strength spacing level mirror curve alpha pt x y z { radius pressure } }`
  - **Organic creatures, rocks, melted/blended forms** -> `sdf union|smooth_union|subtract|smooth_subtract|intersect|smooth_intersect ...` with anatomy shapes `spline_tube`, `muscle`, `long_bone`, `rib`, `skull`, `spiral_horn`, optional `rx`/`ry`/`rz`/`scale`/`mirror`, and `displace fbm|ridged|voronoi`. Mirroring is opt-in (`mirror: x|y|z`); leave it off for a skeletal arm on one side and a muscular arm on the other.
  - **Chains, ropes, straps, weathered metal/stone, skull relief, torn hems** -> `chain "<Name>" links|rope|strap|belt { wrap turns hang }`, `modifier weather { chip dent rough seed }`, `modifier carve { pattern: skull mode: deboss }`, `cloth ... { ragged holes }`
  - Always set **`quality: hero`** (or `ultra` for close-up showcase props) — sets crisp `voxel_size`, `retopo_triangles`, `bake_size`, `ao_samples`, and `supersample: 2` (2×2 RGSS anti-aliased baking) in one line.
  - For creature close-ups that need a high-res sculpt baked onto a game mesh, set **`quality: cinematic`**. That keeps the fine voxel sculpt as the bake source, retopos to 60k triangles, and exports 4096 AO/cavity/curvature/height/displacement maps. Override with `bake_size: 4096` and `retopo_triangles: 60000`.
- **Use physically calibrated `material` presets**: `forged_steel`, `brushed_brass`, `aged_wood`, `carved_marble`, `oiled_leather`, `glazed_ceramic`, `velvet_cloth`, `human_skin`, `obsidian_glass`, `worn_robot_armor`, `cobalt_axle_mech`, `organic_creature_hide`, `ossified_brute_flesh`, `creature_flesh`, `rusty_chain_metal`, `tactical_woven_cloth` — each automatically applies geometry-aware wear masks AND glTF PBR extensions (`clearcoat`, `sheen`, `anisotropy`, `subsurface`).
- **Drive creature dirt, blood, bone, wet sheen, and rust from the mesh**: layer `mask: cavity | convex | concave | occlusion | height | streaks | voronoi | noise`, combine with `with` / `also` and `combine: multiply | add | subtract | min | max`, then `invert`, `breakup`, and `levels_low`/`levels_high`.
- **Photoreal defaults for `scene3d`**: Set `contact_shadow: 0.80`, `shadow_resolution: 2048`, `tonemap: agx`, `ao: 0.60`, `exposure: 0.02`, `soft_penumbra: 1.35`, `taa { enabled: true }`, and `terrain { materials { tile_resolution: 512 parallax_scale: 0.048 anti_tiling: 0.85 } }`.
- **Streets, interiors and anything lit by signs**: draw signs, windows and shelves as `canvas3d` and put them on objects with `canvas`, never out of small cubes. Give wet ground `surface: asphalt wetness: 0.9` and the scene a `mirror`, let signs `cast_light`, and render with `--supersample 2`. Section 4 of the cheatsheet has a full example, and [`examples/tokyo`](../../../examples/tokyo) three finished scenes.
- **Read the warnings of `check`**: it names settings that the engine will ignore, letters that no font can draw, and scenes with more than 32 lights.
- **Keep clutter clear of hero spawns**: Leave ~1.5 m clearance around `place_hero` anchors when scattering `clutter { dock ... }` or `clutter { disc ... }`.
- **Detailed DSL syntax & verified templates**: Read [references/dsl-cheatsheet.md](./references/dsl-cheatsheet.md).
