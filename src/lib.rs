//! Unified declarative DSL for all `rndr` capabilities, built on Grapheme syntax
//! expansion (RFC-0021 / `grapheme-syntax/1` / `grapheme-ext/1`).

pub mod glb_export;
pub mod helpers;
pub mod lint;
pub mod lower;
pub mod play;
#[cfg(feature = "render")]
pub mod render;

use anyhow::{Result, ensure};
use grapheme_artifact::MirExtension;
use grapheme_compiler::{self as compiler, SyntaxCatalog, SyntaxDiagnostic, ast::Definition};
use serde_json::Value;

pub use lower::{Bundle, BundleSummary};

/// Peak absolute meters used to encode a displacement sidecar or GLB map.
///
/// A positive `displacement_range` wins; otherwise the bake's own peak is used.
pub fn displacement_encode_range(displacement_range: f32, bake_peak: f32) -> f32 {
    if displacement_range.is_finite() && displacement_range > 0.0 {
        displacement_range
    } else {
        bake_peak
    }
}

/// Embedded `syntax.gr` grammar for all 11 `rndr` capabilities.
pub const SYNTAX: &str = include_str!("../capabilities/rndr/syntax.gr");

/// Compile and precheck the embedded `syntax.gr` into a [`SyntaxCatalog`] and any warnings.
pub fn syntax_catalog() -> Result<(SyntaxCatalog, Vec<SyntaxDiagnostic>)> {
    let compiled = SyntaxCatalog::compile_source(SYNTAX)?;
    Ok((compiled.catalog, compiled.warnings))
}

/// Parse, statically verify against `syntax.gr`, and return raw `MirExtension` nodes.
pub fn compile_extensions(source: &str) -> Result<Vec<MirExtension>> {
    let ast = compiler::parse(source)?;
    ensure!(
        ast.imports.is_empty()
            && ast
                .definitions
                .iter()
                .all(|d| matches!(d, Definition::Extension(_) | Definition::Const(_))),
        "rndr-dsl source may contain only rndr declarations and const bindings"
    );
    let (catalog, _warnings) = syntax_catalog()?;
    let hir = compiler::hir::lower_from_ast(&ast)?;
    let extensions = compiler::extensions::lower_and_verify(&ast, &hir, &catalog)?;
    ensure!(
        !extensions.is_empty(),
        "expected at least one rndr declaration"
    );
    Ok(extensions)
}

/// Compile `.gr` DSL source into portable `grapheme-ext/1` JSON Extension IR.
pub fn emit_ext_ir(source: &str) -> Result<Value> {
    let extensions = compile_extensions(source)?;
    Ok(grapheme_artifact::ext_ir_document(&extensions))
}

/// Compile `.gr` DSL source and lower every declaration into real `rndr` capability objects.
pub fn compile_source(source: &str) -> Result<Bundle> {
    let extensions = compile_extensions(source)?;
    lower::lower_extensions(&extensions)
}
