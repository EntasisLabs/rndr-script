# rndr-script

Unified end-to-end declarative DSL for all 15 [`rndr`](https://github.com/EntasisLabs/rndr) capabilities, built purely on [Grapheme](https://github.com/EntasisLabs/grapheme) RFC-0021 syntax expansion (`syntax.gr` -> `SyntaxCatalog` -> `grapheme-ext/1` IR -> real `rndr_*` lowering).

Follows the same capability architecture as Samsara (`capabilities/rndr/capability.json` + `capabilities/rndr/syntax.gr`).

## Architecture

1. **Grammar (`capabilities/rndr/syntax.gr`)**: Declarative Grapheme syntax blocks for all 15 `rndr` capability families. Validated at compile time with zero `SyntaxCatalog` warnings (enums, ranges, `required`, `at_most_one`, `unique`).
2. **Compiler integration (`src/lib.rs`)**: Runs `SyntaxCatalog::compile_source` -> `grapheme_compiler::parse` -> `hir::lower_from_ast` -> `extensions::lower_and_verify` to emit verified `grapheme-ext/1` IR (`MirExtension`).
3. **Lowering (`src/lower/`)**: Lowers every verified `MirExtension` into real `rndr_*` types with full cross-declaration validation (screen embeds, asset -> material, cutscene actor -> character/asset, game -> hero/controls/spawned assets, app -> entry screen/controls/game/cutscene/includes).
4. **CLI (`rndr-script`)**: `check`, `ir`, `catalog`, and `build` (exports `.glb` characters & 7-stage pipeline assets, `.material.json`, `.canvas.json`, `.scene.json`, `.md`, `.app.json`, `ext-ir.json`).

## Covered Capabilities (15)

| Syntax | `rndr` Crate(s) | Output / Runtime |
| --- | --- | --- |
| `screen` | `rndr_view`, `rndr_ui`, `rndr_core` | Headless `App` + `UiPlugin` + `ViewBindings` + `WindowSpec` |
| `chart` | `rndr_chart` | `Chart` -> `ChartScene` with hit regions |
| `graph` | `rndr_graph` | `Graph` -> headless `ForceLayout` |
| `space` | `rndr_space`, `rndr_core` | `Scene` + `Route` -> `SpacePlugin` / `SpaceView` |
| `board` | `rndr_canvas` | `Document` + `SceneIndex` -> `.canvas.json` |
| `doc` | `rndr_liquid` | `LiquidDocument` (typed Markdown + callouts) -> `.md` |
| `scene3d` | `rndr_motion` | Keyframed `Project` -> `Scene3d` -> `.scene.json` |
| `cutscene` | `rndr_animation` (`scene3d`) | 2D cel `Cutscene` + 3D `CutsceneBridge3d` (lip-sync visemes, expressions, gaze, gestures, hand IK) |
| `material` | `rndr_pipeline`, `rndr_motion` | Substance-style `MaterialStack` (`SmartMask`s, patina, presets) -> `MaterialGraph` -> `.material.json` |
| `asset` | `rndr_pipeline` | 7-stage Merkle-cached DAG (SDF CSG -> retopo/UV -> BVH ray bake -> material cook -> creature/mech rig + anatomy + cloth -> skin-aware LODs -> `.glb`) |
| `controls` | `rndr_motion` | `PerspectivePreset` -> `PresentationCamera` + rebindable action bindings + HUD prompts |
| `game` | `rndr_motion` (+ optional `rndr_game`) | Headless `Play` session with hero, controls, spawned assets, pieces, and rules |
| `character` | `rndr_character` | Stylized procedural rig -> binary `.glb` |
| `surface` | `rndr_view` | Terminal, browser, and media surface specs |
| `app` | All above | Top-level E2E manifest tying screen, controls, game, cutscene, and included assets -> `.app.json` |

## Usage

```bash
# Validate syntax, cross-references, and lower all declarations
cargo run -- check examples/studio.gr

# Build all artifacts (.glb, .material.json, .canvas.json, .scene.json, .md, .app.json, ext-ir.json)
cargo run -- build examples/studio.gr --out dist

# Emit verified grapheme-ext/1 IR
cargo run -- ir examples/studio.gr

# Print compiled SyntaxCatalog JSON
cargo run -- catalog
```

## Notes

- All 15 capabilities compile, lower, and pass tests headlessly with zero GPU or audio dependencies.
- Direct `rndr_game` desktop runtime wiring is gated behind the `game-runtime` Cargo feature (`alsa`/`udev` headers required on Linux).
