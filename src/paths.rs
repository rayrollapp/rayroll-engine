//! SVG path data is parsed once. Only changing geometry needs to be remeasured.
use crate::{
    scene::{MAX_COORDINATE, Sample, Track, UNBOUNDED, Value},
    validation::not_blank,
};
use anyhow::{Context, Result, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use skia_safe::{ContourMeasure, ContourMeasureIter, Path, PathBuilder, PathVerb, Point};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MotionPath {
    /// SVG path data in the coordinate system of the containing node or SVG parent.
    pub path: String,
    /// Distance fraction, from 0 to 1.
    pub progress: Value,
    /// Add the forward tangent angle to the animated rotation.
    #[serde(default)]
    pub orient: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Morph {
    /// Destination SVG path data with the same verbs and conic weights.
    pub to: String,
    /// 0 is the original path and 1 is the destination.
    pub progress: Value,
}

pub(crate) fn validate(
    duration: f64,
    motion: Option<&MotionPath>,
    morph: Option<&Morph>,
    reveal: Option<&Value>,
) -> Result<()> {
    if let Some(m) = motion {
        not_blank(&m.path, "motion_path.path")?;
        m.progress
            .validate(duration, "motion_path.progress", &(0.0..=1.0))?;
    }
    if let Some(m) = morph {
        not_blank(&m.to, "morph.to")?;
        m.progress
            .validate(duration, "morph.progress", &(0.0..=1.0))?;
    }
    if let Some(v) = reveal {
        v.validate(duration, "reveal", &(0.0..=1.0))?;
    }
    Ok(())
}

/// Progress tracks are clamped when drawn, so a computed one only has to be finite.
pub(crate) fn tracks<'a>(
    target: &'a str,
    motion: &'a Option<MotionPath>,
    morph: &'a Option<Morph>,
    reveal: &'a Option<Value>,
) -> impl Iterator<Item = Track<'a>> {
    [
        ("motion_path.progress", motion.as_ref().map(|m| &m.progress)),
        ("morph.progress", morph.as_ref().map(|m| &m.progress)),
        ("reveal", reveal.as_ref()),
    ]
    .into_iter()
    .filter_map(move |(name, value)| Some((target, name, UNBOUNDED, value?)))
}

pub(crate) fn parse(data: &str) -> Result<Path> {
    not_blank(data, "SVG path")?;
    let path = Path::from_svg(data)
        .filter(|p| p.is_finite() && !p.is_empty())
        .context("invalid SVG path")?;
    check_bounds(&path)?;
    Ok(path)
}

fn check_bounds(path: &Path) -> Result<()> {
    let b = path.bounds();
    ensure!(
        [b.left, b.top, b.right, b.bottom]
            .iter()
            .all(|v| v.abs() <= MAX_COORDINATE),
        "path exceeds supported coordinate range"
    );
    Ok(())
}
