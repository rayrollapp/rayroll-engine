use crate::scene::{MAX_COORDINATE, SIGNED, Sample, Track, Value};
use anyhow::{Context, Result, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use skia_safe::{Matrix, Path, PathVerb, Point};
use std::collections::BTreeSet;

/// Bilinear displacement of path endpoints and Bézier controls. Outside the grid,
/// controls inherit the nearest edge displacement. Straight edges are split so they bend.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mesh {
    /// Local [x, y, width, height]. Defaults to the path's control bounds.
    bounds: Option<[f32; 4]>,
    /// Equal length rows, top to bottom, with pins ordered left to right.
    #[schemars(length(min = 2, max = 64))]
    pins: Vec<Row>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
struct Row(#[schemars(length(min = 2, max = 64))] Vec<Pin>);

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
enum Pin {
    /// Displacement [dx, dy] in local units.
    Offset([Value; 2]),
    /// Transform the rest point by this bone, then add the local displacement.
    Bound {
        bone: String,
        #[serde(default)]
        offset: [Value; 2],
    },
}

impl Pin {
    fn offset(&self) -> &[Value; 2] {
        match self {
            Self::Offset(offset) | Self::Bound { offset, .. } => offset,
        }
    }
}

// Clamp the enclosing cell, keeping the last pin at fraction 1.
fn cell(value: f32, start: f32, span: f32, count: usize) -> (usize, f32) {
    let u = if span == 0. { 0.5 } else { ((value - start) / span).clamp(0., 1.) };
    let p = u * (count - 1) as f32;
    let i = (p as usize).min(count - 2);
    (i, p - i as f32)
}

impl Mesh {
    pub(crate) fn tracks(&self) -> impl Iterator<Item = Track<'_>> {
        self.pins.iter().flat_map(|row| &row.0).flat_map(|pin| {
            let [x, y] = pin.offset();
            [("mesh", "offset.x", &SIGNED, x), ("mesh", "offset.y", &SIGNED, y)]
        })
    }

    fn dimensions(&self) -> Result<(usize, usize)> {
        let cols = self.pins.first().map_or(0, |r| r.0.len());
        ensure!(
            (2..=64).contains(&self.pins.len())
                && (2..=64).contains(&cols)
                && self.pins.iter().all(|r| r.0.len() == cols),
            "mesh pins require a rectangular grid with 2–64 rows and columns"
        );
        Ok((self.pins.len(), cols))
    }

    pub(crate) fn validate(&self, duration: f64, bones: &BTreeSet<String>) -> Result<()> {
        self.dimensions()?;
        if let Some([x, y, w, h]) = self.bounds {
            ensure!(
                w > 0.
                    && h > 0.
                    && [x, y, w, h, x + w, y + h].iter().all(|v| v.abs() <= MAX_COORDINATE),
                "invalid mesh bounds"
            );
        }
        for pin in self.pins.iter().flat_map(|r| &r.0) {
            if let Pin::Bound { bone, .. } = pin {
                ensure!(bones.contains(bone), "unknown mesh bone {bone:?}");
            }
        }
        for (_, name, range, value) in self.tracks() {
            value.validate(duration, name, range)?;
        }
        Ok(())
    }

    pub(crate) fn apply(
        &self,
        path: &Path,
        t: Sample,
        transform: impl Fn(&str) -> Option<Matrix>,
    ) -> Result<Path> {
        let b = path.bounds();
        let [x, y, w, h] = self.bounds.unwrap_or([b.left, b.top, b.width(), b.height()]);
        let (rows, cols) = self.dimensions()?;
        let mut offsets = Vec::with_capacity(rows * cols);
        for (j, row) in self.pins.iter().enumerate() {
            for (i, pin) in row.0.iter().enumerate() {
                let rest = Point::new(
                    x + w * (i as f32 / (cols - 1) as f32),
                    y + h * (j as f32 / (rows - 1) as f32),
                );
                let moved = match pin {
                    Pin::Offset(_) => rest,
                    Pin::Bound { bone, .. } => transform(bone)
                        .context("missing bone or singular mesh transform")?
                        .map_point(rest),
                };
                let [dx, dy] = pin.offset();
                let offset = Point::new(
                    dx.checked(t, "mesh offset.x", &SIGNED)?,
                    dy.checked(t, "mesh offset.y", &SIGNED)?,
                );
                let pin = moved + offset;
                ensure!(
                    SIGNED.contains(&pin.x) && SIGNED.contains(&pin.y),
                    "invalid mesh pin [{j}][{i}]"
                );
                offsets.push(moved - rest + offset);
            }
        }
        // Split straight edges so they can bend between pins.
        let pieces = rows + cols;
        let (mut points, mut verbs, mut weights) = (Vec::new(), Vec::new(), Vec::new());
        for s in path.iter() {
            let (verb, p) = (s.verb(), s.points());
            let straight = matches!(verb, PathVerb::Line | PathVerb::Close) && p.len() == 2;
            for k in 1..pieces * usize::from(straight) {
                points.push(p[0] + (p[1] - p[0]) * (k as f32 / pieces as f32));
                verbs.push(PathVerb::Line);
            }
            match verb {
                PathVerb::Move => points.push(p[0]),
                PathVerb::Close => {}
                _ => points.extend(&p[1..]),
            }
            if verb == PathVerb::Conic {
                weights.push(s.conic_weight());
            }
            verbs.push(verb);
        }
        for p in &mut points {
            let (i, u) = cell(p.x, x, w, cols);
            let (j, v) = cell(p.y, y, h, rows);
            let row = |k: usize| offsets[k] * (1. - u) + offsets[k + 1] * u;
            let index = j * cols + i;
            *p += row(index) * (1. - v) + row(index + cols) * v;
            ensure!(SIGNED.contains(&p.x) && SIGNED.contains(&p.y), "invalid mesh path point");
        }
        Ok(Path::raw(&points, &verbs, &weights, path.fill_type(), path.is_volatile()))
    }
}
