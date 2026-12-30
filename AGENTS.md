# AGENTS.md — rndr-script

This repository ships a ready-to-use Agent Skill at [`.agents/skills/rndr-script/SKILL.md`](.agents/skills/rndr-script/SKILL.md) (with syntax reference in [`.agents/skills/rndr-script/references/dsl-cheatsheet.md`](.agents/skills/rndr-script/references/dsl-cheatsheet.md)).

## For Agents Setting Up or Using `rndr-script`

Read [`.agents/skills/rndr-script/SKILL.md`](.agents/skills/rndr-script/SKILL.md) first. Quick summary:

1. **Install without Rust/Cargo**:
   - macOS / Linux: `curl -fsSL https://raw.githubusercontent.com/EntasisLabs/rndr-script/main/scripts/install.sh | sh`
   - Windows: `irm https://raw.githubusercontent.com/EntasisLabs/rndr-script/main/scripts/install.ps1 | iex`
2. **Validate, QA-render, export `.glb` assets, or play interactively**:
   - `rndr-script check <file.gr>` — compile-time syntax, slider-name & cross-reference validation
   - `rndr-script sliders` — list all 63 validated character anatomy & facial sculpt sliders
   - `rndr-script render <file.gr> --out ./previews --width 1280 --height 720 --sheet ./previews/sheet.png` — headless PNG renders for visual self-QA (automatically renders 3-point PBR studio full-body + portrait / front + back shots for standalone `character`/`asset` files)
   - `rndr-script build <file.gr> --out ./dist` — exports complete unified `<SceneName>.glb` scenes, rigged `<CharacterName>.glb`, multi-lane PBR `<AssetName>.glb` + `.bundle.json`, modular `env/<SceneName>/{*.glb,manifest.json}`, `.material.json`, `.scene.json`, `.hud.json`, `.world.json`, `.canvas.json`, `.md`, `.app.json`
   - `rndr-script run <file.gr>` (or `grapheme rndr-script run <file.gr>`) — interactive playable 3D desktop window
   - `rndr-script catalog` — dump the compiled `grapheme-syntax/1` grammar JSON

## For Contributors Modifying This Repository

- Default build (`cargo test`) is **100% headless** (no GPU/display required).
- Full rendering & interactive desktop window live behind `--features render` (on Linux, requires `libfontconfig1-dev libxkbcommon-dev libxcb1-dev pkg-config`).
- Before pushing changes, always verify:
  ```bash
  cargo fmt --all -- --check
  cargo clippy --all-targets -- -D warnings
  cargo clippy --all-targets --features render -- -D warnings
  cargo test --features render
  ```
- Keep `capabilities/rndr/syntax.gr` at **zero errors and zero warnings** (`syntax_catalog_prechecks_with_zero_errors_and_zero_warnings`).
