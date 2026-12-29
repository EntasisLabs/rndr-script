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
        "-h" | "--help" | "help" => print_usage(),
        other => bail!("unknown subcommand '{other}' (expected: check, ir, build, catalog)"),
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

fn print_usage() {
    println!(
        "rndr-script — End-to-end declarative DSL for all rndr capabilities (Grapheme RFC-0021)\n\n\
         USAGE:\n  \
           rndr-script check <file.gr>                Validate syntax + lower all 15 rndr capabilities\n  \
           rndr-script ir <file.gr>                   Emit portable grapheme-ext/1 JSON IR\n  \
           rndr-script build <file.gr> [--out <dir>]  Export real rndr artifacts (.glb, .material.json, .canvas.json, .scene.json, .md, .app.json)\n  \
           rndr-script catalog                        Emit compiled grapheme-syntax/1 SyntaxCatalog JSON"
    );
}
