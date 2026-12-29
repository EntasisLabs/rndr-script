use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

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
            let bundle = rndr_dsl::compile_source(&src)?;
            println!("{}", serde_json::to_string_pretty(&bundle.summary())?);
        }
        "ir" => {
            let path = required_arg(&mut args, "file.gr")?;
            let src = fs::read_to_string(&path)
                .with_context(|| format!("failed to read {}", path.display()))?;
            let ir = rndr_dsl::emit_ext_ir(&src)?;
            println!("{}", serde_json::to_string_pretty(&ir)?);
        }
        "catalog" => {
            let (catalog, warnings) = rndr_dsl::syntax_catalog()?;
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
                _ => bail!("usage: rndr-dsl build <file.gr> [--out <dir>]"),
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
    let ir = rndr_dsl::emit_ext_ir(&src)?;
    let bundle = rndr_dsl::compile_source(&src)?;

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

    println!(
        "Built {} rndr declarations into {}",
        bundle.total_declarations(),
        out_dir.display()
    );
    Ok(())
}

fn print_usage() {
    println!(
        "rndr-dsl — Declarative DSL for all rndr capabilities (Grapheme RFC-0021)\n\n\
         USAGE:\n  \
           rndr-dsl check <file.gr>                Validate syntax + lower all rndr capabilities\n  \
           rndr-dsl ir <file.gr>                   Emit portable grapheme-ext/1 JSON IR\n  \
           rndr-dsl build <file.gr> [--out <dir>]  Export real rndr artifacts (.glb, .canvas.json, .scene.json, .md)\n  \
           rndr-dsl catalog                        Emit compiled grapheme-syntax/1 SyntaxCatalog JSON"
    );
}
