//! Each layer owns its SVG DOM. Resolve IDs once, then always sample from authored values.
use crate::{
    paths::{self, Geometry, Route},
    scene::{MAX_COORDINATE, Sample, Track, Value, property_range},
    validation::not_blank,
};
use anyhow::{Context, Result, bail, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use skia_safe::{
    self as sk, Matrix,
    svg::{self, TypedNode as T},
};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    ffi::CString,
    ptr,
};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Element {
    /// One literal #id within this SVG instance.
    #[schemars(extend("pattern"="^#[^#\\s]+$"))]
    pub target: String,
    /// Local SVG user units, before the element's own transform.
    #[serde(default)]
    pub pivot: [f32; 2],
    pub x: Option<Value>,
    pub y: Option<Value>,
    pub scale: Option<Value>,
    pub rotation: Option<Value>,
    /// Multiplies the element's authored opacity.
    pub opacity: Option<Value>,
    /// Pivot follows this path in the parent SVG coordinate system.
    pub motion_path: Option<paths::MotionPath>,
    pub morph: Option<paths::Morph>,
    /// Visible fraction of a path. Prefer fill="none" for line drawings.
    pub reveal: Option<Value>,
}

impl Element {
    /// Every animated number with the range its constants must meet.
    pub(crate) fn tracks(&self) -> impl Iterator<Item = Track<'_>> {
        [
            ("x", &self.x),
            ("y", &self.y),
            ("scale", &self.scale),
            ("rotation", &self.rotation),
            ("opacity", &self.opacity),
        ]
        .into_iter()
        .filter_map(|(name, value)| {
            Some((
                &*self.target,
                name,
                property_range(name).ok()?,
                value.as_ref()?,
            ))
        })
        .chain(paths::tracks(
            &self.target,
            &self.motion_path,
            &self.morph,
            &self.reveal,
        ))
    }
}

pub(crate) fn validate(elements: &[Element], duration: f64) -> Result<()> {
    let mut seen = HashSet::new();
    for e in elements {
        let id = e
            .target
            .strip_prefix('#')
            .context("SVG target must start with #")?;
        not_blank(id, "SVG target")?;
        ensure!(
            !id.contains('#') && !id.contains(char::is_whitespace),
            "expected a literal SVG #id"
        );
        ensure!(seen.insert(id), "duplicate SVG target #{}", id);
        ensure!(
            e.pivot.iter().all(|v| v.abs() <= MAX_COORDINATE),
            "invalid pivot for #{}",
            id
        );
        paths::validate(
            duration,
            e.motion_path.as_ref(),
            e.morph.as_ref(),
            e.reveal.as_ref(),
        )
        .with_context(|| format!("SVG target #{id}"))?;
        for (_, name, range, value) in e.tracks() {
            value
                .validate(duration, name, range)
                .with_context(|| format!("SVG target #{id}"))?;
        }
    }
    Ok(())
}
