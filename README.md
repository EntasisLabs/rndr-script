# rndr-dsl

A declarative DSL for composing all `rndr` capabilities, built on **Grapheme RFC-0021 syntax expansion** (`syntax.gr` + `capability.json` + `grapheme-ext/1` Extension IR), following the same architecture as `samsara`.

## Architecture

1. **Declarative grammar (`capabilities/rndr/syntax.gr`)**: defines 11 top-level syntax declarations (`screen`, `chart`, `graph`, `space`, `board`, `doc`, `scene3d`, `cutscene`, `game`, `character`, `surface`) with static types, enums, ranges, required clauses, and uniqueness constraints.
2. **Grapheme compiler front-end (`src/lib.rs`)**: compiles `syntax.gr` into a `SyntaxCatalog` (zero warnings), parses `.gr` files with `grapheme_compiler::parse`, lowers and verifies extensions via `grapheme_compiler::extensions::lower_and_verify`, and emits portable `grapheme-ext/1` JSON IR.
3. **Real `rndr` lowering (`src/lower/`)**: lowers verified `MirExtension` nodes directly into real `rndr_*` domain types with cross-declaration validation (such as `screen` `embed` targets and `game` `hero` character references).

## Supported Capabilities

| Keyword | Target Crate(s) | Artifacts / Runtime |
| --- | --- | --- |
| `screen` | `rndr_view`, `rndr_ui`, `rndr_core` | Headless `App` + `UiPlugin` + `ViewBindings`, window config, FX, embeds |
| `chart` | `rndr_chart` | 10 chart kinds (`bar`, `line`, `area`, `pie`, `donut`, `radar`, `radial`, `scatter`, `combo`, `heatmap`) + `ChartScene` |
| `graph` | `rndr_graph` | Force-directed `Graph` + headless `ForceLayout` |
| `space` | `rndr_space` | 3D strands, markers, `Scene` + `Route` + `SpaceView` |
| `board` | `rndr_canvas` | Validated `Document` (`frame`, `shape`, `text`, `connector`), `.canvas.json`, `SceneIndex` |
| `doc` | `rndr_liquid` | Markdown + Liquid blocks (`callout`, `card`, `plan`), `.md` |
| `scene3d` | `rndr_motion` | Keyframed 3D `Document` + `OrbitCamera` + `Scene3d`, `.scene.json` |
| `cutscene` | `rndr_animation`, `rndr_paint` | `Cutscene`, `Shot`, parallax layers, `XSheet`, cels, subtitles, shake |
| `game` | `rndr_motion` (optional `rndr_game` via `game-runtime`) | Hero, pieces, rules, headless playable level |
| `character` | `rndr_character` | Procedural rigged 3D character exported to binary `.glb` (`glTF`) |
| `surface` | `rndr_term`, `rndr_browser`, `rndr_media` | Terminal, browser, and media surface specs |

## Quick Start

```bash
# Validate a .gr file and print declaration summary
cargo run -- check examples/studio.gr

# Emit portable grapheme-ext/1 Extension IR
cargo run -- ir examples/studio.gr

# Emit the compiled grapheme-syntax/1 catalog JSON
cargo run -- catalog

# Build all artifacts (.glb, .canvas.json, .scene.json, .md, ext-ir.json, summary.json)
cargo run -- build examples/studio.gr --out ./out

# Run tests
cargo test
```

See `examples/studio.gr` for a complete showcase exercising all 11 capability families in one file.
