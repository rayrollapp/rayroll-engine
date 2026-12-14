//! SVG path data is parsed once. Only changing geometry needs to be remeasured.
use crate::{
    scene::{MAX_COORDINATE, Sample, Track, UNBOUNDED, Value},
    validation::not_blank,
};
use anyhow::{Context, Result, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use skia_safe::{ContourMeasure, ContourMeasureIter, Path, PathBuilder, PathVerb, Point};

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Follow {
    /// ID of an independent path or curve in this sibling list.
    pub target: String,
    /// Distance fraction along the full geometry, before stroke reveal.
    pub progress: Value,
    /// Add the path tangent angle to the follower's rotation.
    #[serde(default)]
    pub orient: bool,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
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

#[derive(Debug, Clone, Deserialize, JsonSchema)]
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

pub(crate) fn check_bounds(path: &Path) -> Result<()> {
    let b = path.bounds();
    ensure!(
        [b.left, b.top, b.right, b.bottom]
            .iter()
            .all(|v| v.abs() <= MAX_COORDINATE),
        "path exceeds supported coordinate range"
    );
    Ok(())
}

pub(crate) struct Measured {
    contours: Vec<(f64, ContourMeasure)>,
    dots: Vec<(f64, Point)>,
    pub(crate) length: f64,
}
impl Measured {
    pub fn measure(path: &Path, resolution: f32) -> Result<Self> {
        ensure!(path.is_finite(), "nonfinite path geometry");
        check_bounds(path)?;
        // Skia's default flatness is half a user unit, larger than some entire icons.
        let mut length = 0_f64;
        let contours: Vec<_> = ContourMeasureIter::new(path, false, resolution)
            .map(|c| {
                length += f64::from(c.length());
                (length, c)
            })
            .collect();
        ensure!(length.is_finite(), "nonfinite path length");
        // Skia omits zero-length contours. Retain their position in the drawing
        // order so round/square stroke caps appear as the reveal passes them.
        let mut dots = Vec::new();
        let mut measured = contours.iter();
        let mut offset = 0.;
        let mut verbs = path.iter().peekable();
        while let Some(start) = verbs.next() {
            if start.verb() != PathVerb::Move {
                continue;
            }
            let point = start.points()[0];
            let mut drawn = false;
            let mut dot = true;
            while let Some(step) = verbs.next_if(|r| r.verb() != PathVerb::Move) {
                drawn = true;
                if step.verb() != PathVerb::Close {
                    dot &= step.points().iter().all(|p| *p == point);
                }
            }
            if drawn && dot {
                dots.push((offset, point));
            } else if drawn && let Some(contour) = measured.next() {
                offset = contour.0;
            }
        }
        Ok(Self {
            contours,
            dots,
            length,
        })
    }

    fn prefix(&self, fraction: f32) -> Result<Path> {
        let mut builder = PathBuilder::new();
        let mut remaining = self.length * f64::from(fraction);
        for &(offset, point) in &self.dots {
            if offset <= remaining {
                builder.move_to(point).line_to(point);
            }
        }
        for (_, contour) in &self.contours {
            if remaining <= 0. {
                break;
            }
            let length = f64::from(contour.length());
            ensure!(
                contour.segment(0., remaining.min(length) as f32, &mut builder, true),
                "cannot extract path segment"
            );
            if remaining >= length && contour.is_closed() {
                builder.close();
            }
            remaining -= length;
        }
        Ok(builder.detach(None))
    }
}

pub(crate) struct Route {
    track: MotionPath,
    measured: Measured,
}
impl Route {
    pub fn prepare(track: Option<&MotionPath>, resolution: f32) -> Result<Option<Self>> {
        let Some(track) = track else { return Ok(None) };
        let measured = Measured::measure(&parse(&track.path)?, resolution)?;
        ensure!(
            measured.length > 0.,
            "motion path must have positive length"
        );
        Ok(Some(Self {
            track: track.clone(),
            measured,
        }))
    }
    pub fn sample(&self, t: Sample) -> Result<(Point, f32)> {
        self.measured
            .at(self.track.progress.unit_sample(t)?, self.track.orient)
    }
}
impl Measured {
    pub fn is_empty(&self) -> bool {
        self.length == 0.
    }
    pub fn at(&self, progress: f32, orient: bool) -> Result<(Point, f32)> {
        let (point, tangent) = self.position(progress)?;
        Ok((
            point,
            if orient {
                tangent.y.atan2(tangent.x).to_degrees()
            } else {
                0.
            },
        ))
    }
    pub fn position(&self, progress: f32) -> Result<(Point, Point)> {
        let distance = f64::from(progress) * self.length;
        // Preserve the previous contour at exact internal boundaries, but always
        // sample the final endpoint even if the last span was lost to rounding.
        let (contour, local) = if progress >= 1. {
            let (_, last) = self.contours.last().context("empty motion path")?;
            (last, last.length())
        } else {
            let i = self.contours.partition_point(|(end, _)| *end < distance);
            let (_, c) = self.contours.get(i).context("empty motion path")?;
            let start = if i == 0 { 0. } else { self.contours[i - 1].0 };
            (c, ((distance - start) as f32).clamp(0., c.length()))
        };
        let (point, tangent) = contour
            .pos_tan(local)
            .context("cannot sample motion path")?;
        ensure!(
            point.is_finite() && tangent.is_finite(),
            "invalid path position"
        );
        Ok((point, tangent))
    }
}

pub(crate) struct Geometry {
    original: Path,
    bounds: skia_safe::Rect,
    resolution: f32,
    morph: Option<(Value, Path)>,
    reveal: Option<Value>,
    measured: Option<Measured>,
}

impl Geometry {
    pub fn new(
        original: Path,
        morph: Option<&Morph>,
        reveal: Option<&Value>,
        resolution: f32,
    ) -> Result<Self> {
        check_bounds(&original)?;
        let morph = if let Some(track) = morph {
            let target = parse(&track.to)?;
            ensure!(
                original.is_interpolatable(&target),
                "incompatible morph: path verbs and conic weights must match"
            );
            Some((track.progress.clone(), target))
        } else {
            None
        };
        let measured = if reveal.is_some() && morph.is_none() {
            Some(Measured::measure(&original, resolution)?)
        } else {
            None
        };
        Ok(Self {
            bounds: original.compute_tight_bounds(),
            original,
            resolution,
            morph,
            reveal: reveal.cloned(),
            measured,
        })
    }

    pub fn bounds(&self) -> skia_safe::Rect {
        self.bounds
    }

    pub fn full_path(&self, t: Sample) -> Result<Path> {
        if let Some((progress, target)) = &self.morph {
            self.original
                .interpolate(target, 1. - progress.unit_sample(t)?)
                .context("morph interpolation failed")
        } else {
            Ok(self.original.clone())
        }
    }
    pub fn sample(&self, t: Sample) -> Result<Path> {
        let path = self.full_path(t)?;
        if let Some(track) = &self.reveal {
            let fraction = track.unit_sample(t)?;
            if fraction == 0. {
                return Ok(Path::default());
            }
            if fraction < 1. {
                return match &self.measured {
                    Some(m) => m.prefix(fraction),
                    None => {
                        let measured = Measured::measure(&path, self.resolution)?;
                        if measured.length == 0. {
                            Ok(Path::default())
                        } else {
                            measured.prefix(fraction)
                        }
                    }
                };
            }
        }
        Ok(path)
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Boolean {
    pub op: Operation,
    /// Second SVG path in the same local coordinates.
    pub path: String,
}
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Union,
    Intersect,
    Difference,
}

impl crate::scene::Node {
    pub(crate) fn local_path(&self) -> Result<Path> {
        let path = parse(self.path.as_deref().context("missing path")?)?;
        let Some(b) = &self.boolean else {
            return Ok(path);
        };
        use skia_safe::PathOp;
        let op = match b.op {
            Operation::Union => PathOp::Union,
            Operation::Intersect => PathOp::Intersect,
            Operation::Difference => PathOp::Difference,
        };
        let result = path
            .op(&parse(&b.path)?, op)
            .context("path boolean failed")?;
        check_bounds(&result)?;
        Ok(result)
    }
}
