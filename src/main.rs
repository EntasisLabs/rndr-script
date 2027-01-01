use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rndr_pipeline::PipelineCache;

/// How much work goes into a still.
#[cfg(not(feature = "render"))]
#[derive(Clone, Copy)]
struct Quality {
    passes: u32,
    supersample: u32,
}
#[cfg(feature = "render")]
use rndr_script::render::{Quality, still};

/// Compile a file, and look for the images it uses next to it.
fn compile(path: &Path) -> Result<rndr_script::Bundle> {
    let src =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let mut bundle = rndr_script::compile_source(&src)?;
    bundle.resolve_paths(path);
    Ok(bundle)
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(cmd) = args.next() else {
        print_usage();
        return Ok(());
    };

    match cmd.as_str() {
        "check" => {
            let path = required_arg(&mut args, "file.gr")?;
            let bundle = compile(&path)?;
            for warning in rndr_script::lint::warnings(&bundle) {
                eprintln!("warning: {warning}");
            }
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
        "sliders" => {
            let as_json = args.next().as_deref() == Some("--json");
            print_character_sliders(as_json)?;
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
            let mut include_studio = false;
            let mut quality = Quality {
                passes: 16,
                supersample: 1,
            };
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
                    "--passes" => {
                        quality.passes = args
                            .next()
                            .ok_or_else(|| anyhow::anyhow!("--passes requires a number"))?
                            .parse::<u32>()?
                            .clamp(1, 256);
                    }
                    "--supersample" => {
                        quality.supersample = args
                            .next()
                            .ok_or_else(|| anyhow::anyhow!("--supersample requires a number"))?
                            .parse::<u32>()?
                            .clamp(1, 4);
                    }
                    "--studio" => {
                        include_studio = true;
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
                include_studio,
                quality,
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
                "unknown subcommand '{other}' (expected: run, play, check, ir, build, render, catalog, sliders, version)"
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
    let mut bundle = rndr_script::compile_source(&src)?;
    bundle.resolve_paths(path);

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

    let mut exported_scene_glbs = 0usize;
    let mut exported_env_glbs = 0usize;
    for (name, scene) in &bundle.scenes3d {
        fs::write(
            out_dir.join(format!("{name}.scene.json")),
            serde_json::to_string_pretty(&scene.document)?,
        )?;
        match scene.to_glb(0.0, &bundle.materials, &bundle.characters, &bundle.assets) {
            Ok(glb_bytes) => {
                fs::write(out_dir.join(format!("{name}.glb")), glb_bytes)?;
                exported_scene_glbs += 1;
            }
            Err(err) => {
                eprintln!("note: skipped {name}.glb export ({err})");
            }
        }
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
        let compiled = asset.compile_with_pbr(mat_override, pbr_hints, &mut cache)?;
        if let Some(glb_bytes) = &compiled.glb_bytes {
            fs::write(out_dir.join(format!("{name}.glb")), glb_bytes)?;
        }
        if asset.export_maps
            && let Some(maps) = compiled.detail_maps.as_ref()
        {
            write_bake_map_sidecars(out_dir, name, maps, asset.recipe.bake.displacement_range)?;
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
        "Built {} rndr declarations ({} scene .glb, {} env_kit .glb) into {}",
        bundle.total_declarations(),
        exported_scene_glbs,
        exported_env_glbs,
        out_dir.display()
    );
    Ok(())
}

fn print_character_sliders(as_json: bool) -> Result<()> {
    use std::collections::BTreeMap;

    let mut grouped: BTreeMap<&str, Vec<serde_json::Value>> = BTreeMap::new();
    for s in rndr_character::sliders() {
        grouped.entry(s.group).or_default().push(serde_json::json!({
            "name": s.name,
            "min": s.least,
            "max": 1.0,
        }));
    }
    if as_json {
        println!("{}", serde_json::to_string_pretty(&grouped)?);
        return Ok(());
    }
    for (group, entries) in &grouped {
        println!("[{group}]");
        for entry in entries {
            let name = entry["name"].as_str().unwrap_or("");
            let min = entry["min"].as_f64().unwrap_or(-1.0);
            println!("  {name:<30} ({min:+.1}..=+1.0)");
        }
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
#[allow(clippy::too_many_arguments)]
fn render_scenes(
    path: &Path,
    out_dir: &Path,
    width: u32,
    height: u32,
    frame: f32,
    scene_filter: Option<&str>,
    sheet_path: Option<&Path>,
    include_studio: bool,
    quality: Quality,
) -> Result<()> {
    use std::sync::Arc;
    use std::time::Instant;

    use rndr_core::Color;
    use rndr_motion::glam::Vec3;
    use rndr_motion::{
        Document, Floor, Light, LocalLight, Model, OrbitCamera, PostProcess, Project, Scene3d, Sky,
        SkyKind, TaaConfig, TonemapMode,
    };
    use rndr_render::{Exporter, RgbaImage, encode_png};

    let bundle = compile(path)?;

    let render_studio = include_studio
        || (bundle.scenes3d.is_empty()
            && (!bundle.characters.is_empty() || !bundle.assets.is_empty()));
    if bundle.scenes3d.is_empty() && !render_studio {
        bail!(
            "no `scene3d`, `character`, or `asset` declarations found in {}",
            path.display()
        );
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
        let built = sc.build_still(
            frame,
            height * quality.supersample,
            &bundle.materials,
            &bundle.characters,
            &bundle.assets,
        )?;
        let image = still(
            &mut exporter,
            name,
            built,
            sc.mirror,
            [width, height],
            quality,
        )?;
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

    if render_studio {
        let make_studio_scene =
            |glb: Vec<u8>, label: &str, camera: OrbitCamera| -> Result<Scene3d> {
                let model = Arc::new(
                    Model::read(glb)
                        .map_err(|e| anyhow::anyhow!("failed to read GLB '{label}': {e}"))?,
                );
                let mut project = Project::new(Document::default());
                project.add_model(model, label, Vec3::ZERO).map_err(|e| {
                    anyhow::anyhow!("failed to mount studio model '{label}': {e:?}")
                })?;
                let mut scene = project.document().scene(0.0, camera);
                let mut sky = Sky::new(SkyKind::Day);
                sky.top = Color::rgb(0.11, 0.14, 0.19);
                sky.horizon = Color::rgb(0.24, 0.28, 0.35);
                sky.ground = Color::rgb(0.16, 0.18, 0.22);
                sky.fog = 0.0;
                scene.sky = Some(sky);
                scene.floor = Floor::Plain;
                scene.light = Light {
                    toward: Vec3::new(0.55, 0.72, 0.65).normalize(),
                    color: Color::rgb(1.0, 0.96, 0.90),
                    intensity: 1.55,
                    ambient: 0.22,
                    softness: 0.03,
                };
                scene.lights = vec![
                    LocalLight::point(
                        Vec3::new(-2.2, 2.2, -2.4),
                        Color::rgb(0.62, 0.78, 1.0),
                        5.5,
                        10.0,
                    )
                    .without_shadows(),
                    LocalLight::point(
                        Vec3::new(-2.4, 1.4, 2.2),
                        Color::rgb(1.0, 0.91, 0.83),
                        2.6,
                        9.0,
                    )
                    .without_shadows(),
                ];
                scene.ao_strength = 0.62;
                scene.soft_penumbra = 1.25;
                scene.contact_shadow_strength = 0.72;
                scene.shadow_map_resolution = 2048;
                scene.tonemap = TonemapMode::AgxFilmic;
                scene.post = PostProcess {
                    vignette: 0.12,
                    contrast: 1.04,
                    saturation: 1.03,
                    ..PostProcess::neutral()
                };
                scene.taa = Some(TaaConfig::default());
                Ok(scene)
            };

        for (name, ch) in &bundle.characters {
            if let Some(filter) = scene_filter
                && name != filter
            {
                continue;
            }
            let glb = ch.to_glb()?;
            let tall = ch.person.build.tall.clamp(1.4, 2.2);
            let shots = [
                (
                    format!("{name}_full"),
                    OrbitCamera {
                        target: Vec3::new(0.0, tall * 0.52, 0.0),
                        yaw: 0.42,
                        pitch: 0.14,
                        distance: tall * 1.85,
                        fov_y: 34.0f32.to_radians(),
                        fit: 0.0,
                        ortho_height: None,
                    },
                ),
                (
                    format!("{name}_portrait"),
                    OrbitCamera {
                        target: Vec3::new(0.0, tall * 0.89, 0.04),
                        yaw: 0.22,
                        pitch: 0.06,
                        distance: 0.88,
                        fov_y: 28.0f32.to_radians(),
                        fit: 0.0,
                        ortho_height: None,
                    },
                ),
            ];
            for (shot_name, cam) in shots {
                let t0 = Instant::now();
                let built = make_studio_scene(glb.clone(), &shot_name, cam)?;
                let image = still(
                    &mut exporter,
                    &shot_name,
                    built,
                    None,
                    [width, height],
                    quality,
                )?;
                let png = encode_png(&image)
                    .map_err(|e| anyhow::anyhow!("encode_png failed for '{shot_name}': {e}"))?;
                let out_file = out_dir.join(format!("{shot_name}.png"));
                fs::write(&out_file, png)?;
                println!(
                    "Rendered studio shot {} ({}x{}, {:.2}s)",
                    out_file.display(),
                    width,
                    height,
                    t0.elapsed().as_secs_f32()
                );
                rendered_panels.push(image);
            }
        }

        let mut cache = PipelineCache::new();
        for (name, asset) in &bundle.assets {
            if let Some(filter) = scene_filter
                && name != filter
            {
                continue;
            }
            let linked_mat = asset
                .material_ref
                .as_deref()
                .and_then(|m| bundle.materials.get(m));
            let mat_override = linked_mat.map(|m| &m.stack);
            let pbr_hints = linked_mat.map(|m| m.pbr_hints).unwrap_or_default();
            let compiled = asset.compile_with_pbr(mat_override, pbr_hints, &mut cache)?;
            let Some(glb) = compiled.glb_bytes else {
                continue;
            };
            let shots = [
                (
                    format!("{name}_front"),
                    OrbitCamera {
                        target: Vec3::new(0.0, 0.72, 0.0),
                        yaw: 0.58,
                        pitch: 0.34,
                        distance: 2.85,
                        fov_y: 34.0f32.to_radians(),
                        fit: 0.0,
                        ortho_height: None,
                    },
                ),
                (
                    format!("{name}_back"),
                    OrbitCamera {
                        target: Vec3::new(0.0, 0.72, 0.0),
                        yaw: -2.48,
                        pitch: 0.34,
                        distance: 2.85,
                        fov_y: 34.0f32.to_radians(),
                        fit: 0.0,
                        ortho_height: None,
                    },
                ),
            ];
            for (shot_name, cam) in shots {
                let t0 = Instant::now();
                let built = make_studio_scene(glb.clone(), &shot_name, cam)?;
                let image = still(
                    &mut exporter,
                    &shot_name,
                    built,
                    None,
                    [width, height],
                    quality,
                )?;
                let png = encode_png(&image)
                    .map_err(|e| anyhow::anyhow!("encode_png failed for '{shot_name}': {e}"))?;
                let out_file = out_dir.join(format!("{shot_name}.png"));
                fs::write(&out_file, png)?;
                println!(
                    "Rendered studio shot {} ({}x{}, {:.2}s)",
                    out_file.display(),
                    width,
                    height,
                    t0.elapsed().as_secs_f32()
                );
                rendered_panels.push(image);
            }
        }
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
#[allow(clippy::too_many_arguments)]
fn render_scenes(
    _path: &Path,
    _out_dir: &Path,
    _width: u32,
    _height: u32,
    _frame: f32,
    _scene_filter: Option<&str>,
    _sheet_path: Option<&Path>,
    _include_studio: bool,
    _quality: Quality,
) -> Result<()> {
    bail!(
        "headless PNG rendering requires the `render` feature: run with `cargo run --features render -- render <file.gr> --out <dir>`"
    )
}

#[cfg(feature = "render")]
fn run_interactive(path: &Path, scene_filter: Option<&str>, width: u32, height: u32) -> Result<()> {
    let bundle = compile(path)?;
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

fn write_bake_map_sidecars(
    out_dir: &Path,
    name: &str,
    maps: &rndr_pipeline::BakedMeshMaps,
    displacement_range: f32,
) -> Result<()> {
    let write_png = |suffix: &str, rgba: &[u8]| -> Result<()> {
        let path = out_dir.join(format!("{name}_{suffix}.png"));
        let file = fs::File::create(&path)
            .with_context(|| format!("failed to create {}", path.display()))?;
        let mut encoder = png::Encoder::new(file, maps.width, maps.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(rgba)?;
        Ok(())
    };
    write_png(
        "ao",
        &rndr_pipeline::BakedMeshMaps::grayscale_rgba8(&maps.ambient_occlusion),
    )?;
    write_png(
        "cavity",
        &rndr_pipeline::BakedMeshMaps::grayscale_rgba8(&maps.cavity_channel()),
    )?;
    write_png(
        "curvature",
        &rndr_pipeline::BakedMeshMaps::grayscale_rgba8(&maps.curvature),
    )?;
    write_png(
        "height",
        &rndr_pipeline::BakedMeshMaps::grayscale_rgba8(&maps.height_field),
    )?;
    write_png(
        "displacement",
        &maps.displacement_rgba8(rndr_script::displacement_encode_range(
            displacement_range,
            maps.max_abs_displacement(),
        )),
    )?;
    write_png("sculpt_normal", &maps.tangent_normal_rgba8())?;
    let manifest = serde_json::json!({
        "asset": name,
        "maps": {
            "ao": format!("{name}_ao.png"),
            "cavity": format!("{name}_cavity.png"),
            "curvature": format!("{name}_curvature.png"),
            "height": format!("{name}_height.png"),
            "displacement": format!("{name}_displacement.png"),
            "sculpt_normal": format!("{name}_sculpt_normal.png"),
        },
        "encodings": {
            "ao": "0 occluded, 1 exposed",
            "cavity": "0 open, 1 deep cavity; (0.5 - curvature) * 2",
            "curvature": "0.5 flat, >0.5 convex, <0.5 concave",
            "height": "0.5 zero displacement",
            "displacement": "128 zero; grayscale encodes signed meters",
            "sculpt_normal": "tangent-space n * 0.5 + 0.5",
        },
        "glb_extras": "materials[0].extras.rndr_bake_maps",
    });
    fs::write(
        out_dir.join(format!("{name}.maps.json")),
        serde_json::to_string_pretty(&manifest)?,
    )?;
    Ok(())
}

fn print_usage() {
    println!(
        "rndr-script {} — End-to-end declarative DSL for all rndr capabilities (Grapheme RFC-0021)\n\n\
         USAGE:\n  \
           rndr-script run <file.gr> [--scene <name>] [--width W] [--height H]   Launch interactive playable desktop window (alias: play)\n  \
           rndr-script check <file.gr>                                           Validate syntax + lower all 18 rndr capabilities\n  \
           rndr-script ir <file.gr>                                              Emit portable grapheme-ext/1 JSON IR\n  \
           rndr-script build <file.gr> [--out <dir>]                             Export complete .glb scenes/characters/assets/env_kit + JSON manifests\n  \
           rndr-script render <file.gr> [--out <dir>] [--scene S] [--studio] [--passes N] [--supersample N]  Headlessly render scene3d (or studio turntable QA shots for character/asset) to PNG\n  \
           rndr-script catalog                                                   Emit compiled grapheme-syntax/1 SyntaxCatalog JSON\n  \
           rndr-script sliders [--json]                                          List all valid character anatomy & facial sculpt sliders\n  \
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
