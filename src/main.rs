use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rndr_pipeline::PipelineCache;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(cmd) = args.next() else {
        print_usage();
        return Ok(());
    };

    match cmd.as_str() {
        "check" => {
            let path = required_arg(&mut args, "file.gr")?;
            let src = fs::read_to_string(&path)
                .with_context(|| format!("failed to read {}", path.display()))?;
            let bundle = rndr_script::compile_source(&src)?;
            println!("{}", serde_json::to_string_pretty(&bundle.summary())?);
        }
        "ir" => {
            let path = required_arg(&mut args, "file.gr")?;
            let src = fs::read_to_string(&path)
                .with_context(|| format!("failed to read {}", path.display()))?;
            let ir = rndr_script::emit_ext_ir(&src)?;
            println!("{}", serde_json::to_string_pretty(&ir)?);
        }
        "catalog" => {
            let (catalog, warnings) = rndr_script::syntax_catalog()?;
            for w in &warnings {
                eprintln!("warning[{}]: {}", w.code, w.message);
            }
            println!("{}", catalog.to_json_pretty()?);
        }
        "build" => {
            let path = required_arg(&mut args, "file.gr")?;
            let out_dir = match (args.next().as_deref(), args.next()) {
                (Some("--out"), Some(dir)) => PathBuf::from(dir),
                (None, None) => PathBuf::from("rndr-out"),
                _ => bail!("usage: rndr-script build <file.gr> [--out <dir>]"),
            };
            build_artifacts(&path, &out_dir)?;
        }
        "render" => {
            let path = required_arg(&mut args, "file.gr")?;
            let mut out_dir = PathBuf::from("rndr-renders");
            let mut width: u32 = 960;
            let mut height: u32 = 640;
            let mut frame: f32 = 0.0;
            while let Some(flag) = args.next() {
                match flag.as_str() {
                    "--out" => {
                        out_dir = PathBuf::from(
                            args.next()
                                .ok_or_else(|| anyhow::anyhow!("--out requires a directory"))?,
                        );
                    }
                    "--width" => {
                        width = args
                            .next()
                            .ok_or_else(|| anyhow::anyhow!("--width requires a number"))?
                            .parse()?;
                    }
                    "--height" => {
                        height = args
                            .next()
                            .ok_or_else(|| anyhow::anyhow!("--height requires a number"))?
                            .parse()?;
                    }
                    "--frame" => {
                        frame = args
                            .next()
                            .ok_or_else(|| anyhow::anyhow!("--frame requires a number"))?
                            .parse()?;
                    }
                    other => bail!("unknown render flag '{other}'"),
                }
            }
            render_scenes(&path, &out_dir, width, height, frame)?;
        }
        "-h" | "--help" | "help" => print_usage(),
        other => {
            bail!("unknown subcommand '{other}' (expected: check, ir, build, render, catalog)")
        }
    }
    Ok(())
}

fn required_arg(args: &mut impl Iterator<Item = String>, name: &str) -> Result<PathBuf> {
    args.next()
        .map(PathBuf::from)
        .ok_or_else(|| anyhow::anyhow!("missing required argument <{name}>"))
}

fn build_artifacts(path: &Path, out_dir: &Path) -> Result<()> {
    let src =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let ir = rndr_script::emit_ext_ir(&src)?;
    let bundle = rndr_script::compile_source(&src)?;

    fs::create_dir_all(out_dir)?;
    fs::write(
        out_dir.join("ext-ir.json"),
        serde_json::to_string_pretty(&ir)?,
    )?;
    fs::write(
        out_dir.join("summary.json"),
        serde_json::to_string_pretty(&bundle.summary())?,
    )?;

    for (name, board) in &bundle.boards {
        fs::write(
            out_dir.join(format!("{name}.canvas.json")),
            serde_json::to_string_pretty(&board.document)?,
        )?;
    }

    for (name, doc) in &bundle.docs {
        fs::write(out_dir.join(format!("{name}.md")), &doc.markdown)?;
    }

    for (name, scene) in &bundle.scenes3d {
        fs::write(
            out_dir.join(format!("{name}.scene.json")),
            serde_json::to_string_pretty(&scene.document)?,
        )?;
    }

    for (name, ch) in &bundle.characters {
        let glb = ch.to_glb()?;
        fs::write(out_dir.join(format!("{name}.glb")), glb)?;
    }

    for (name, mat) in &bundle.materials {
        fs::write(
            out_dir.join(format!("{name}.material.json")),
            serde_json::to_string_pretty(&mat.stack)?,
        )?;
    }

    let mut cache = PipelineCache::new();
    for (name, asset) in &bundle.assets {
        let linked_mat = asset
            .material_ref
            .as_deref()
            .and_then(|m| bundle.materials.get(m));
        let mat_override = linked_mat.map(|m| &m.stack);
        let pbr_hints = linked_mat.map(|m| m.pbr_hints).unwrap_or_default();
        let compiled = asset.compile(mat_override, &mut cache)?;
        if let Some(glb_bytes) = &compiled.glb_bytes {
            fs::write(out_dir.join(format!("{name}.glb")), glb_bytes)?;
        }
        if asset.streaming_bundle {
            let sbundle = compiled
                .to_streaming_bundle(&rndr_pipeline::ProxyBuildConfig::default(), pbr_hints);
            fs::write(
                out_dir.join(format!("{name}.bundle.json")),
                serde_json::to_string_pretty(&sbundle)?,
            )?;
        }
    }

    for (name, hud) in &bundle.huds {
        fs::write(
            out_dir.join(format!("{name}.hud.json")),
            serde_json::to_string_pretty(&hud.to_hud_json())?,
        )?;
    }

    for (name, world) in &bundle.worlds {
        fs::write(
            out_dir.join(format!("{name}.world.json")),
            serde_json::to_string_pretty(world)?,
        )?;
    }

    for (name, app) in &bundle.apps {
        fs::write(
            out_dir.join(format!("{name}.app.json")),
            serde_json::to_string_pretty(app)?,
        )?;
    }

    println!(
        "Built {} rndr declarations into {}",
        bundle.total_declarations(),
        out_dir.display()
    );
    Ok(())
}

#[cfg(feature = "render")]
fn render_scenes(path: &Path, out_dir: &Path, width: u32, height: u32, frame: f32) -> Result<()> {
    use std::sync::Arc;
    use std::time::Duration;

    use rndr_core::clock::ManualClock;
    use rndr_core::{
        Absolute, App, Color, EffectSlot, Input, Layout, Size, Viewport as WindowArea, set_parent,
    };
    use rndr_motion::{SharedScene, Viewport};
    use rndr_render::{Exporter, GpuEffects, encode_png};

    const VIEWPORT_ID: u64 = 1;

    let src =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let bundle = rndr_script::compile_source(&src)?;
    if bundle.scenes3d.is_empty() {
        bail!("no `scene3d` declarations found in {}", path.display());
    }

    fs::create_dir_all(out_dir)?;
    let mut exporter = Exporter::new().map_err(|e| anyhow::anyhow!("Exporter::new failed: {e}"))?;

    for (name, sc) in &bundle.scenes3d {
        let built =
            sc.build_render_scene(frame, &bundle.materials, &bundle.characters, &bundle.assets)?;
        let shared = SharedScene::default();
        *shared.lock().unwrap() = built;

        let mut app = App::new();
        let clock = Arc::new(ManualClock::new());
        app.set_clock(Arc::clone(&clock) as Arc<dyn rndr_core::clock::Clock>);
        {
            let world = app.world_mut();
            world.insert_resource(WindowArea::new(width as f32, height as f32));
            let mut effects = GpuEffects::new();
            effects.insert(VIEWPORT_ID, Viewport::new(Arc::clone(&shared)));
            world.insert_resource(effects);

            let fill = || Layout {
                width: Size::Fill,
                height: Size::Fill,
                ..Layout::column()
            };
            let root = world.spawn((fill(), Color::rgb(0.05, 0.05, 0.08)));
            let view = world.spawn((
                fill(),
                Absolute::fill(0.0),
                EffectSlot::new(VIEWPORT_ID).animated(),
            ));
            set_parent(world, view, root);
        }

        clock.advance(Duration::from_millis(16));
        app.world_mut().insert_resource(Input::default());
        app.update();
        let painted = rndr_paint::frame(&mut app);
        let image = exporter
            .render_frame(Some(app.world()), &painted, width, height, 1.0)
            .map_err(|e| anyhow::anyhow!("render_frame failed for '{name}': {e}"))?;
        let png = encode_png(&image)
            .map_err(|e| anyhow::anyhow!("encode_png failed for '{name}': {e}"))?;
        let out_file = out_dir.join(format!("{name}.png"));
        fs::write(&out_file, png)?;
        println!("Rendered {} ({}x{})", out_file.display(), width, height);
    }

    Ok(())
}

#[cfg(not(feature = "render"))]
fn render_scenes(
    _path: &Path,
    _out_dir: &Path,
    _width: u32,
    _height: u32,
    _frame: f32,
) -> Result<()> {
    bail!(
        "headless PNG rendering requires the `render` feature: run with `cargo run --features render -- render <file.gr> --out <dir>`"
    )
}

fn print_usage() {
    println!(
        "rndr-script — End-to-end declarative DSL for all rndr capabilities (Grapheme RFC-0021)\n\n\
         USAGE:\n  \
           rndr-script check <file.gr>                Validate syntax + lower all 17 rndr capabilities\n  \
           rndr-script ir <file.gr>                   Emit portable grapheme-ext/1 JSON IR\n  \
           rndr-script build <file.gr> [--out <dir>]  Export real rndr artifacts (.glb, .bundle.json, .hud.json, .world.json, .material.json, .canvas.json, .scene.json, .md, .app.json)\n  \
           rndr-script render <file.gr> [--out <dir>] Headlessly render all scene3d declarations to PNG (--features render)\n  \
           rndr-script catalog                        Emit compiled grapheme-syntax/1 SyntaxCatalog JSON"
    );
}
