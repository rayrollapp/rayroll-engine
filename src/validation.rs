use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub const MAX_PIXELS: u32 = 33_554_432;
pub const MAX_SIDE: u32 = 16_384;
pub const MAX_FPS: u32 = 240;
pub const TIME_EPSILON: f64 = 1e-9;

pub fn nonnegative(value: impl Into<f64>, name: &str) -> Result<()> {
    let v = value.into();
    ensure!(
        v.is_finite() && v >= 0.,
        "{name} must be finite and nonnegative"
    );
    Ok(())
}

pub fn positive(value: impl Into<f64>, name: &str) -> Result<()> {
    let v = value.into();
    ensure!(
        v.is_finite() && v > 0.,
        "{name} must be finite and positive"
    );
    Ok(())
}

/// Text that names something: not whitespace-only and free of NUL characters.
pub fn not_blank(value: &str, name: &str) -> Result<()> {
    ensure!(!value.trim().is_empty(), "{name} must not be blank");
    ensure!(!value.contains('\0'), "{name} contains a NUL character");
    Ok(())
}

pub fn local_file(path: &Path) -> Result<PathBuf> {
    let file = path
        .canonicalize()
        .with_context(|| format!("locate media {}", path.display()))?;
    ensure!(
        file.is_file(),
        "media path is not a file: {}",
        path.display()
    );
    Ok(file)
}

pub fn number(value: Option<&Value>, default: f64, field: &str) -> Result<f64> {
    value.map_or(Ok(default), |v| {
        v.as_f64()
            .with_context(|| format!("{field} must be a number"))
    })
}

pub fn lookup<'a, T>(map: &'a BTreeMap<String, T>, name: &str, kind: &str) -> Result<&'a T> {
    map.get(name)
        .with_context(|| format!("unknown {kind} {name:?}"))
}
