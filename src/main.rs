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
            let mut scene_filter: Option<String> = None;
            let mut sheet_path: Option<PathBuf> = None;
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
                    "--scene" => {
                        scene_filter = Some(
                            args.next()
                                .ok_or_else(|| anyhow::anyhow!("--scene requires a scene name"))?,
                        );
                    }
                    "--sheet" => {
                        sheet_path =
                            Some(PathBuf::from(args.next().ok_or_else(|| {
                                anyhow::anyhow!("--sheet requires a PNG path")
                            })?));
                    }
                    other => bail!("unknown render flag '{other}'"),
                }
            }
            render_scenes(
                &path,
                &out_dir,
                width,
                height,
                frame,
                scene_filter.as_deref(),
                sheet_path.as_deref(),
            )?;
        }
        "run" | "play" => {
            let path = required_arg(&mut args, "file.gr")?;
            let mut width: u32 = 1280;
            let mut height: u32 = 720;
            let mut scene_filter: Option<String> = None;
            while let Some(flag) = args.next() {
                match flag.as_str() {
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
                    "--scene" => {
                        scene_filter = Some(
                            args.next()
                                .ok_or_else(|| anyhow::anyhow!("--scene requires a scene name"))?,
                        );
                    }
                    other => bail!("unknown {cmd} flag '{other}'"),
                }
            }
            run_interactive(&path, scene_filter.as_deref(), width, height)?;
        }
        "-V" | "--version" | "version" => {
            println!("rndr-script {}", env!("CARGO_PKG_VERSION"));
        }
        "-h" | "--help" | "help" => print_usage(),
        other => {
            bail!(
                "unknown subcommand '{other}' (expected: run, play, check, ir, build, render, catalog, version)"
            )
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

    let mut exported_env_glbs = 0usize;
    for (name, scene) in &bundle.scenes3d {
        fs::write(
            out_dir.join(format!("{name}.scene.json")),
            serde_json::to_string_pretty(&scene.document)?,
        )?;
        if scene.has_env_kit_assets() {
            let env_kit = scene.cook_env_kit();
            let env_dir = out_dir.join("env").join(sanitize_filename(name));
            fs::create_dir_all(&env_dir)?;
            let mut seen_names: std::collections::HashMap<String, usize> =
                std::collections::HashMap::new();
            let mut manifest_entries = Vec::with_capacity(env_kit.assets.len());
            for cooked in &env_kit.assets {
                let base = sanitize_filename(&cooked.asset.name);
                let count = seen_names.entry(base.clone()).or_insert(0);
                *count += 1;
                let file_stem = if *count == 1 {
                    base
                } else {
                    format!("{base}_{count}")
                };
                let glb_name = format!("{file_stem}.glb");
                fs::write(env_dir.join(&glb_name), &cooked.asset.glb_bytes)?;
                exported_env_glbs += 1;
                manifest_entries.push(serde_json::json!({
                    "name": cooked.asset.name,
                    "kind": cooked.kind,
                    "glb": glb_name,
                    "anchor": [cooked.anchor.x, cooked.anchor.y, cooked.anchor.z],
                    "yaw_rad": cooked.yaw_rad,
                    "vertex_count": cooked.asset.vertex_count,
                    "triangle_count": cooked.asset.triangle_count,
                    "bounds_min": [
                        cooked.asset.bounds_min.x,
                        cooked.asset.bounds_min.y,
                        cooked.asset.bounds_min.z,
                    ],
                    "bounds_max": [
                        cooked.asset.bounds_max.x,
                        cooked.asset.bounds_max.y,
                        cooked.asset.bounds_max.z,
                    ],
                }));
            }
            let manifest = serde_json::json!({
                "scene": name,
                "assets": manifest_entries,
            });
            fs::write(
                env_dir.join("manifest.json"),
                serde_json::to_string_pretty(&manifest)?,
            )?;
        }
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

    if exported_env_glbs > 0 {
        println!(
            "Built {} rndr declarations (+ {} env_kit .glb assets) into {}",
            bundle.total_declarations(),
            exported_env_glbs,
            out_dir.display()
        );
    } else {
        println!(
            "Built {} rndr declarations into {}",
            bundle.total_declarations(),
            out_dir.display()
        );
    }
    Ok(())
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "asset".to_string()
    } else {
        cleaned
    }
}

#[cfg(feature = "render")]
fn render_scenes(
    path: &Path,
    out_dir: &Path,
    width: u32,
    height: u32,
    frame: f32,
    scene_filter: Option<&str>,
    sheet_path: Option<&Path>,
) -> Result<()> {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use rndr_core::clock::ManualClock;
    use rndr_core::{
        Absolute, App, Color, EffectSlot, Input, Layout, Size, Viewport as WindowArea, set_parent,
    };
    use rndr_motion::{SharedScene, Viewport};
    use rndr_render::{Exporter, GpuEffects, RgbaImage, encode_png};

    const VIEWPORT_ID: u64 = 1;

    let src =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let bundle = rndr_script::compile_source(&src)?;
    if bundle.scenes3d.is_empty() {
        bail!("no `scene3d` declarations found in {}", path.display());
    }

    fs::create_dir_all(out_dir)?;
    let mut exporter = Exporter::new().map_err(|e| anyhow::anyhow!("Exporter::new failed: {e}"))?;
    let mut rendered_panels: Vec<RgbaImage> = Vec::new();

    for (name, sc) in &bundle.scenes3d {
        if let Some(filter) = scene_filter
            && name != filter
        {
            continue;
        }
        let t0 = Instant::now();
        let built =
            sc.build_render_scene(frame, &bundle.materials, &bundle.characters, &bundle.assets)?;
        let taa_enabled = built.taa.as_ref().is_some_and(|t| t.enabled);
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

        let passes = if taa_enabled { 2 } else { 1 };
        let mut final_image = None;
        for pass_idx in 0..passes {
            {
                let mut guard = shared.lock().unwrap();
                guard.camera_cut = pass_idx == 0;
            }
            clock.advance(Duration::from_millis(16));
            app.world_mut().insert_resource(Input::default());
            app.update();
            let painted = rndr_paint::frame(&mut app);
            final_image = Some(
                exporter
                    .render_frame(Some(app.world()), &painted, width, height, 1.0)
                    .map_err(|e| anyhow::anyhow!("render_frame failed for '{name}': {e}"))?,
            );
        }

        let image = final_image.expect("at least one rendered pass");
        let png = encode_png(&image)
            .map_err(|e| anyhow::anyhow!("encode_png failed for '{name}': {e}"))?;
        let out_file = out_dir.join(format!("{name}.png"));
        fs::write(&out_file, png)?;
        println!(
            "Rendered {} ({}x{}, {:.2}s)",
            out_file.display(),
            width,
            height,
            t0.elapsed().as_secs_f32()
        );
        rendered_panels.push(image);
    }

    if let Some(sheet_file) = sheet_path
        && !rendered_panels.is_empty()
    {
        let sheet = build_contact_sheet(&rendered_panels);
        if let Some(parent) = sheet_file.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let png = encode_png(&sheet)
            .map_err(|e| anyhow::anyhow!("encode_png failed for contact sheet: {e}"))?;
        fs::write(sheet_file, png)?;
        println!(
            "Composited contact sheet {} ({}x{})",
            sheet_file.display(),
            sheet.width,
            sheet.height
        );
    }

    Ok(())
}

#[cfg(feature = "render")]
fn build_contact_sheet(panels: &[rndr_render::RgbaImage]) -> rndr_render::RgbaImage {
    let cols = if panels.len() <= 1 { 1 } else { 2 };
    let rows = panels.len().div_ceil(cols) as u32;
    let pw = (panels[0].width / 2).max(64);
    let ph = (panels[0].height / 2).max(64);
    let gap = 4u32;
    let sheet_w = pw * (cols as u32) + gap * (cols as u32 + 1);
    let sheet_h = ph * rows + gap * (rows + 1);

    let mut rgba = vec![0u8; (sheet_w * sheet_h * 4) as usize];
    let (sheet_px, _) = rgba.as_chunks_mut::<4>();
    for px in sheet_px.iter_mut() {
        *px = [19, 23, 30, 255];
    }

    for (idx, panel) in panels.iter().enumerate() {
        let col = (idx % cols) as u32;
        let row = (idx / cols) as u32;
        let thumb = downsample_box(panel, pw, ph);
        let (thumb_px, _) = thumb.rgba.as_chunks::<4>();
        let ox = gap + col * (pw + gap);
        let oy = gap + row * (ph + gap);
        for y in 0..ph {
            let dst_row = ((oy + y) * sheet_w + ox) as usize;
            let src_row = (y * pw) as usize;
            sheet_px[dst_row..dst_row + pw as usize]
                .copy_from_slice(&thumb_px[src_row..src_row + pw as usize]);
        }
    }

    rndr_render::RgbaImage {
        width: sheet_w,
        height: sheet_h,
        rgba,
    }
}

#[cfg(feature = "render")]
fn downsample_box(src: &rndr_render::RgbaImage, dst_w: u32, dst_h: u32) -> rndr_render::RgbaImage {
    let mut rgba = vec![0u8; (dst_w * dst_h * 4) as usize];
    let (dst_px, _) = rgba.as_chunks_mut::<4>();
    let (src_px, _) = src.rgba.as_chunks::<4>();
    let sw = src.width as usize;
    let sh = src.height as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;

    for dy in 0..dh {
        let y0 = (dy * sh) / dh;
        let y1 = (((dy + 1) * sh) / dh).max(y0 + 1).min(sh);
        for dx in 0..dw {
            let x0 = (dx * sw) / dw;
            let x1 = (((dx + 1) * sw) / dw).max(x0 + 1).min(sw);
            let mut sum = [0u32; 4];
            let mut count = 0u32;
            for sy in y0..y1 {
                let row = sy * sw;
                for sx in x0..x1 {
                    let p = src_px[row + sx];
                    sum[0] += u32::from(p[0]);
                    sum[1] += u32::from(p[1]);
                    sum[2] += u32::from(p[2]);
                    sum[3] += u32::from(p[3]);
                    count += 1;
                }
            }
            let c = count.max(1);
            dst_px[dy * dw + dx] = [
                (sum[0] / c) as u8,
                (sum[1] / c) as u8,
                (sum[2] / c) as u8,
                (sum[3] / c) as u8,
            ];
        }
    }

    rndr_render::RgbaImage {
        width: dst_w,
        height: dst_h,
        rgba,
    }
}

#[cfg(not(feature = "render"))]
fn render_scenes(
    _path: &Path,
    _out_dir: &Path,
    _width: u32,
    _height: u32,
    _frame: f32,
    _scene_filter: Option<&str>,
    _sheet_path: Option<&Path>,
) -> Result<()> {
    bail!(
        "headless PNG rendering requires the `render` feature: run with `cargo run --features render -- render <file.gr> --out <dir>`"
    )
}

#[cfg(feature = "render")]
fn run_interactive(path: &Path, scene_filter: Option<&str>, width: u32, height: u32) -> Result<()> {
    let src =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let bundle = rndr_script::compile_source(&src)?;
    rndr_script::play::launch_interactive(bundle, scene_filter, width, height)
}

#[cfg(not(feature = "render"))]
fn run_interactive(
    _path: &Path,
    _scene_filter: Option<&str>,
    _width: u32,
    _height: u32,
) -> Result<()> {
    bail!(
        "interactive desktop play requires the `render` feature: run with `cargo run --features render -- run <file.gr>` (or download a prebuilt release binary)"
    )
}

fn print_usage() {
    println!(
        "rndr-script {} — End-to-end declarative DSL for all rndr capabilities (Grapheme RFC-0021)\n\n\
         USAGE:\n  \
           rndr-script run <file.gr> [--scene <name>] [--width W] [--height H]   Launch interactive playable desktop window (alias: play)\n  \
           rndr-script check <file.gr>                                           Validate syntax + lower all 17 rndr capabilities\n  \
           rndr-script ir <file.gr>                                              Emit portable grapheme-ext/1 JSON IR\n  \
           rndr-script build <file.gr> [--out <dir>]                             Export real rndr artifacts (.glb, .bundle.json, .hud.json, .world.json, .material.json, .canvas.json, .scene.json, .md, .app.json)\n  \
           rndr-script render <file.gr> [--out <dir>] [--scene S] [--sheet P]    Headlessly render scene3d declarations to PNG\n  \
           rndr-script catalog                                                   Emit compiled grapheme-syntax/1 SyntaxCatalog JSON\n  \
           rndr-script version                                                   Print version\n\n\
         INTERACTIVE CONTROLS (in `run` / `play`):\n  \
           Left-click        Move party formation to terrain/dock point\n  \
           WASD / Arrows     Pan camera\n  \
           Right-drag / Q E  Orbit camera\n  \
           Scroll wheel      Zoom in / out\n  \
           1-9 / Tab         Switch scenes / zones\n  \
           F                 Cycle party formation (Diamond / Line / Wedge)\n  \
           O                 Toggle Orthographic vs Perspective lens\n  \
           R                 Reset camera\n  \
           Space             Pause / resume animation\n  \
           H                 Toggle HUD overlay\n  \
           Esc               Quit",
        env!("CARGO_PKG_VERSION")
    );
}
