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

struct Measured {
    contours: Vec<ContourMeasure>,
    dots: Vec<(f32, Point)>,
    length: f32,
}
impl Measured {
    fn measure(path: &Path, resolution: f32) -> Result<Self> {
        ensure!(path.is_finite(), "nonfinite path geometry");
        check_bounds(path)?;
        // Skia's default flatness is half a user unit, larger than some entire icons.
        let contours: Vec<_> = ContourMeasureIter::new(path, false, resolution).collect();
        let length: f32 = contours.iter().map(ContourMeasure::length).sum();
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
                offset += contour.length();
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
        let mut remaining = self.length * fraction;
        for &(offset, point) in &self.dots {
            if offset <= remaining {
                builder.move_to(point).line_to(point);
            }
        }
        for contour in &self.contours {
            if remaining <= 0. {
                break;
            }
            let length = contour.length();
            ensure!(
                contour.segment(0., remaining.min(length), &mut builder, true),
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

pub(crate) struct Route<'a> {
    track: &'a MotionPath,
    measured: Measured,
}
impl<'a> Route<'a> {
    pub fn prepare(track: Option<&'a MotionPath>, resolution: f32) -> Result<Option<Self>> {
        let Some(track) = track else { return Ok(None) };
        let measured = Measured::measure(&parse(&track.path)?, resolution)?;
        ensure!(
            measured.length > 0.,
            "motion path must have positive length"
        );
        Ok(Some(Self { track, measured }))
    }
    pub fn sample(&self, t: Sample) -> Result<(Point, f32)> {
        let mut distance = self.track.progress.unit_sample(t)? * self.measured.length;
        for (i, contour) in self.measured.contours.iter().enumerate() {
            if distance <= contour.length() || i + 1 == self.measured.contours.len() {
                let (point, tangent) = contour
                    .pos_tan(distance.min(contour.length()))
                    .context("cannot sample motion path")?;
                let angle = if self.track.orient {
                    tangent.y.atan2(tangent.x).to_degrees()
                } else {
                    0.
                };
                ensure!(
                    point.is_finite() && angle.is_finite(),
                    "invalid path position"
                );
                return Ok((point, angle));
            }
            distance -= contour.length();
        }
        anyhow::bail!("empty motion path")
    }
}

pub(crate) struct Geometry<'a> {
    original: Path,
    bounds: skia_safe::Rect,
    resolution: f32,
    morph: Option<(&'a Value, Path)>,
    reveal: Option<&'a Value>,
    measured: Option<Measured>,
}

impl<'a> Geometry<'a> {
    pub fn new(
        original: Path,
        morph: Option<&'a Morph>,
        reveal: Option<&'a Value>,
        resolution: f32,
    ) -> Result<Self> {
        check_bounds(&original)?;
        let morph = if let Some(track) = morph {
            let target = parse(&track.to)?;
            ensure!(
                original.is_interpolatable(&target),
                "incompatible morph: path verbs and conic weights must match"
            );
            Some((&track.progress, target))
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
            reveal,
            measured,
        })
    }

    pub fn bounds(&self) -> skia_safe::Rect {
        self.bounds
    }

    pub fn sample(&self, t: Sample) -> Result<Path> {
        let path = if let Some((progress, target)) = &self.morph {
            self.original
                .interpolate(target, 1. - progress.unit_sample(t)?)
                .context("morph interpolation failed")?
        } else {
            self.original.clone()
        };
        if let Some(track) = self.reveal {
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
