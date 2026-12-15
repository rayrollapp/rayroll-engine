//! SVG path data is parsed once. Only changing geometry needs to be remeasured.
use crate::{
    expression::{Bounds, Expression},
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
    /// ID of a path or curve in this sibling list.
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
    /// Further targets. Each adds its own weighted offset from the original path.
    #[serde(default)]
    pub also: Vec<Morph>,
}

pub(crate) fn validate(
    duration: f64,
    motion: &Option<MotionPath>,
    morph: &Option<Morph>,
    reveal: &Option<Value>,
) -> Result<()> {
    if let Some(m) = motion {
        not_blank(&m.path, "motion_path.path")?;
    }
    if let Some(m) = morph {
        not_blank(&m.to, "morph.to")?;
        for extra in &m.also {
            not_blank(&extra.to, "morph.also.to")?;
            ensure!(extra.also.is_empty(), "morph.also cannot nest");
        }
    }
    for (_, name, _, value) in tracks("", motion, morph, reveal) {
        value.validate(duration, name, &(0.0..=1.0))?;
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
    .chain(
        morph
            .iter()
            .flat_map(|m| &m.also)
            .map(move |m| (target, "morph.progress", UNBOUNDED, &m.progress)),
    )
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
        [b.left, b.top, b.right, b.bottom].iter().all(|v| v.abs() <= MAX_COORDINATE),
        "path exceeds supported coordinate range"
    );
    Ok(())
}

pub(crate) struct Measured {
    contours: Vec<(f64, ContourMeasure)>,
    dots: Vec<(f64, Point)>,
    pub(crate) length: f64,
}

// A cubic A,B,A,B traces a line with derivative 3(B-A)(1-2t)². Remove
// the stationary parameter only for measurement, preserving contour breaks.
fn linearize(path: &Path) -> Option<Path> {
    let line = |s: skia_safe::PathIterRec<'_>| {
        s.verb() == PathVerb::Cubic && matches!(s.points(), [a, b, c, d] if a == c && b == d)
    };
    let cubic = skia_safe::path::SegmentMask::CUBIC;
    if !path.segment_masks().contains(cubic) || !path.iter().any(line) {
        return None;
    }
    let (mut points, mut verbs, mut weights) = (Vec::new(), Vec::new(), Vec::new());
    for s in path.iter() {
        let verb = if line(s) { PathVerb::Line } else { s.verb() };
        verbs.push(verb);
        let p = s.points();
        match verb {
            PathVerb::Move => points.push(p[0]),
            PathVerb::Line => points.push(p[1]),
            PathVerb::Close => (),
            _ => points.extend_from_slice(&p[1..]),
        }
        if verb == PathVerb::Conic {
            weights.push(s.conic_weight());
        }
    }
    let fill = path.fill_type();
    Some(Path::raw(&points, &verbs, &weights, fill, path.is_volatile()))
}
impl Measured {
    pub fn measure(path: &Path, resolution: f32) -> Result<Self> {
        ensure!(path.is_finite(), "nonfinite path geometry");
        check_bounds(path)?;
        let simplified = linearize(path);
        let path = simplified.as_ref().unwrap_or(path);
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
        Ok(Self { contours, dots, length })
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
        ensure!(measured.length > 0., "motion path must have positive length");
        Ok(Some(Self { track: track.clone(), measured }))
    }
    pub fn sample(&self, t: Sample) -> Result<(Point, f32)> {
        self.measured.at(self.track.progress.unit_sample(t)?.into(), self.track.orient)
    }
}
impl Measured {
    pub fn is_empty(&self) -> bool {
        self.length == 0.
    }
    pub fn at(&self, progress: f64, orient: bool) -> Result<(Point, f32)> {
        let (point, tangent) = self.position(progress)?;
        let angle = || tangent.y.atan2(tangent.x).to_degrees();
        Ok((point, if orient { angle() } else { 0. }))
    }
    // Project onto each measured line and bounded subdivisions of curved verbs.
    // Never bridge contours. At a gap the exact boundary belongs to the earlier contour.
    pub fn nearest(&self, q: Point) -> Result<(f64, f64)> {
        ensure!(q.is_finite(), "invalid query point");
        let mut best = (0., f64::INFINITY);
        let mut base = 0.;
        for &(end, ref c) in &self.contours {
            let sample = |d| c.pos_tan(d).context("cannot sample path").map(|v| v.0);
            let mut a = sample(0.)?;
            let mut start = 0.;
            for verb in c.verbs() {
                let span = verb.distance() - start;
                let steps = if verb.verb() == PathVerb::Line {
                    1
                } else {
                    (span * 2.).ceil().clamp(16., 4096.) as usize
                };
                for i in 1..=steps {
                    let b = sample(start + span * (i as f32 / steps as f32))?;
                    let v = b - a;
                    let u = ((q - a).dot(v) / v.dot(v)).clamp(0., 1.).max(0.);
                    let d = (q - (a + v * u)).length() as f64;
                    if d < best.1 {
                        let local = start + span * ((i - 1) as f32 + u) / steps as f32;
                        // Stay on this contour when rounding lands on a gap.
                        let mut f = (base + f64::from(local)) / self.length;
                        while base > 0. && f * self.length <= base {
                            f = f.next_up();
                        }
                        while f * self.length > end {
                            f = f.next_down();
                        }
                        best = (f, d);
                    }
                    a = b;
                }
                start = verb.distance();
            }
            base = end;
        }
        Ok(best)
    }
    pub fn position(&self, progress: f64) -> Result<(Point, Point)> {
        let distance = progress * self.length;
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
        let sample = |d| contour.pos_tan(d).context("cannot sample motion path");
        let (point, mut tangent) = sample(local)?;
        if tangent.is_zero() {
            // A stationary Bézier point can still have a direction. Skia pins
            // both sides to this contour, including at its endpoints.
            let step = (contour.length() / 1024.).min(0.25).max(local * f32::EPSILON);
            let (a, incoming) = sample(local - step)?;
            let (b, outgoing) = sample(local + step)?;
            tangent = b - a;
            // Quantization or a cusp can collapse the secant.
            if !tangent.normalize() {
                tangent = if outgoing.is_zero() { incoming } else { outgoing };
            }
        }
        ensure!(point.is_finite() && tangent.is_finite(), "invalid path position");
        Ok((point, tangent))
    }
}

pub(crate) struct Geometry {
    original: Path,
    warped: Option<Path>,
    bounds: skia_safe::Rect,
    resolution: f32,
    morph: Vec<(Value, Path)>,
    reveal: Option<Value>,
    measured: Option<Box<Measured>>,
}

impl Geometry {
    pub fn new(
        original: Path,
        morph: Option<&Morph>,
        reveal: Option<&Value>,
        resolution: f32,
    ) -> Result<Self> {
        check_bounds(&original)?;
        let mut targets = Vec::new();
        for track in morph.iter().flat_map(|m| std::iter::once(*m).chain(&m.also)) {
            let target = parse(&track.to)?;
            ensure!(
                original.is_interpolatable(&target),
                "incompatible morph: path verbs and conic weights must match"
            );
            targets.push((track.progress.clone(), target));
        }
        let morph = targets;
        let measured = if reveal.is_some() && morph.is_empty() {
            Some(Box::new(Measured::measure(&original, resolution)?))
        } else {
            None
        };
        Ok(Self {
            bounds: original.compute_tight_bounds(),
            original,
            warped: None,
            resolution,
            morph,
            reveal: reveal.cloned(),
            measured,
        })
    }

    pub fn bounds(&self) -> skia_safe::Rect {
        self.bounds
    }

    // Validate additive morphs even without a guide and reuse the result for painting.
    pub fn prepare_morph(&mut self, t: Sample) -> Result<()> {
        self.warped = None;
        self.warped = Some(self.full_path(t)?);
        Ok(())
    }
    pub fn full_path(&self, t: Sample) -> Result<Path> {
        if let Some(p) = &self.warped {
            Ok(p.clone())
        } else if let Some((progress, target)) = self.morph.first() {
            let mut path = self.original.interpolate(target, 1. - progress.unit_sample(t)?);
            for (progress, target) in &self.morph[1..] {
                // path + w * (target - original), as two interpolations.
                let w = progress.unit_sample(t)?;
                path = path
                    .and_then(|p| p.interpolate(target, 1. / (1. + w)))
                    .and_then(|p| p.interpolate(&self.original, 1. + w));
            }
            let path = path.context("morph interpolation failed")?;
            ensure!(path.is_finite(), "nonfinite morph geometry");
            check_bounds(&path)?;
            Ok(path)
        } else {
            Ok(self.original.clone())
        }
    }
    pub fn sample(&self, t: Sample) -> Result<Path> {
        self.revealed(t, self.full_path(t)?, true)
    }
    pub(crate) fn revealed(&self, t: Sample, path: Path, cached: bool) -> Result<Path> {
        let Some(track) = &self.reveal else {
            return Ok(path);
        };
        let fraction = track.unit_sample(t)?;
        if fraction == 0. {
            return Ok(Path::default());
        }
        if fraction >= 1. {
            return Ok(path);
        }
        if cached && let Some(m) = &self.measured {
            return m.prefix(fraction);
        }
        let m = Measured::measure(&path, self.resolution)?;
        if m.is_empty() { Ok(Path::default()) } else { m.prefix(fraction) }
    }
    pub fn deform(&mut self, t: Sample, d: &Deform, views: Option<&Bounds>) -> Result<()> {
        if !d.ready(views) {
            self.warped = Some(Path::default());
            self.measured = None;
            return Ok(());
        }
        let fixed = d.references().next().is_none() && !d.expressions().any(Expression::timed);
        if fixed && self.warped.is_some() && self.morph.is_empty() {
            return Ok(());
        }
        self.warped = None;
        let path = self.full_path(t)?;
        let r = path.compute_tight_bounds();
        let map = |p: Point| d.map(t, r, views, p);
        let mut out = PathBuilder::new();
        out.set_fill_type(path.fill_type());
        for s in path.iter() {
            if s.verb() == PathVerb::Move {
                out.move_to(map(s.points()[0])?);
                continue;
            }
            // Skia exposes close as the implicit final line. Split it too.
            let at = |u: f64| {
                let v = 1. - u;
                let w = if s.verb() == PathVerb::Conic { f64::from(s.conic_weight()) } else { 1. };
                let weights = match s.points().len() {
                    2 => [v, u, 0., 0.],
                    3 => [v * v, 2. * v * u * w, u * u, 0.],
                    4 => [v * v * v, 3. * u * v * v, 3. * v * u * u, u * u * u],
                    _ => unreachable!(),
                };
                // Normalize in f64 before rounding once, including rational arcs.
                let (mut x, mut y, mut sum) = (0., 0., 0.);
                for (p, weight) in s.points().iter().zip(weights) {
                    x += f64::from(p.x) * weight;
                    y += f64::from(p.y) * weight;
                    sum += weight;
                }
                let p = Point::new((x / sum) as f32, (y / sum) as f32);
                Ok((map(p)?, 0.))
            };
            let edge = crate::curve::adaptive(4095, 0.25 / self.resolution, at)?;
            ensure!(out.count_points() + edge.len() <= 1_048_576, "deformed path too large");
            for &(p, _) in &edge[1..] {
                out.line_to(p);
            }
            if s.verb() == PathVerb::Close {
                out.close();
            }
        }
        let path = out.detach(None);
        check_bounds(&path)?;
        self.bounds = path.compute_tight_bounds();
        self.warped = Some(path);
        self.measured = None;
        Ok(())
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
        let result = path.op(&parse(&b.path)?, op).context("path boolean failed")?;
        check_bounds(&result)?;
        Ok(result)
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
struct Formula(
    #[serde(deserialize_with = "Expression::coordinate")]
    #[schemars(with="String",extend("pattern"="^=", "maxLength"=16384,"x-coordinate"=true))]
    Expression,
);

/// Map sourceX, sourceY and u (horizontal fraction; vertical for zero width)
/// in local units. A path moves its outline. Any other node bends the picture
/// inside its box on a grid, so content outside the box is cut off. With guide, x is distance fraction (default u) and y is
/// normal offset (default centered). Guide pixels become local drawing units.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("anyOf"=[{"required":["guide"],"properties":{"guide":{"type":"string"}}},{"required":["x"],"properties":{"x":{"type":"string"}}},{"required":["y"],"properties":{"y":{"type":"string"}}}]))]
pub struct Deform {
    pub guide: Option<String>,
    x: Option<Formula>,
    y: Option<Formula>,
}
impl Deform {
    /// False while a referenced sibling or guide is not resolved yet.
    pub(crate) fn ready(&self, views: Option<&Bounds>) -> bool {
        let missing = |b: &Bounds| {
            self.references().any(|(id, path)| b.get(id).is_none_or(|v| path && v.2.is_none()))
        };
        !views.is_some_and(missing)
    }
    /// Move one point of a shape whose bounds are `r`.
    pub(crate) fn map(
        &self,
        t: Sample,
        r: skia_safe::Rect,
        views: Option<&Bounds>,
        p: Point,
    ) -> Result<Point> {
        let guide = self.guide.as_ref().and_then(|id| views?.get(id)?.2);
        let (u, offset) = if r.width() > 0. {
            ((p.x - r.left) / r.width(), p.y - r.center_y())
        } else {
            let span = r.height().max(f32::MIN_POSITIVE);
            ((p.y - r.top) / span, r.center_x() - p.x)
        };
        let u = u.clamp(0., 1.);
        let mut time = t;
        time.source = p;
        time.u = u.into();
        let value = |e: &Option<Formula>, default| {
            e.as_ref().map_or(default, |v| v.0.evaluate(time, views) as f32)
        };
        let (x, y) = guide.map_or((p.x, p.y), |_| (u, offset));
        let (x, y) = (value(&self.x, x), value(&self.y, y));
        ensure!(
            x.abs() <= MAX_COORDINATE && y.abs() <= MAX_COORDINATE,
            "invalid deform coordinates"
        );
        if let Some(g) = guide {
            let (a, v) = g.position(x.clamp(0., 1.).into())?;
            Ok(a + Point::new(-v.y, v.x) * y)
        } else {
            Ok(Point::new(x, y))
        }
    }
    pub(crate) fn references(&self) -> impl Iterator<Item = (&String, bool)> {
        self.expressions()
            .flat_map(Expression::targets)
            .map(|(id, path)| (id, *path))
            .chain(self.guide.iter().map(|id| (id, true)))
    }
    pub(crate) fn expressions(&self) -> impl Iterator<Item = &Expression> {
        self.x.iter().chain(&self.y).map(|v| &v.0)
    }
}
