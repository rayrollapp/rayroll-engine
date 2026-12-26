//! Parametric contours in node-local space. No expression strings are evaluated as code.
use crate::{
    expression::{Bounds, Expression, Target},
    paths::Measured,
    physics::{Chain, Rope},
    scene::{MAX_COORDINATE, Sample},
};
use anyhow::{Result, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use skia_safe::{Path, PathBuilder, Point};

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// A line including both endpoints.
    #[default]
    Open,
    /// A periodic outline with at least three samples.
    Closed,
    /// One edge forwards, the other backwards, with straight end caps.
    Ribbon,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Width {
    Pixels(#[schemars(range(min = 0, max = 16777216))] f64),
    Profile(
        #[serde(deserialize_with = "Expression::coordinate")]
        #[schemars(with="String",extend("pattern"="^=", "maxLength"=16384,"x-coordinate"=true))]
        Expression,
    ),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend(
    "if"={"required":["mode"],"properties":{"mode":{"const":"closed"}}},
    "then"={"properties":{"samples":{"minimum":3}}},
    "not"={"required":["rope","tolerance"],"properties":{"rope":{"type":"object"},"tolerance":{"type":"number"}}},
    "anyOf"=[{"properties":{"width":{"type":"null"}}},{"required":["mode"],"properties":{"mode":{"const":"ribbon"}}}]
))]
pub struct Curve {
    /// Points per edge. Closed curves sample [0,1), others include both ends.
    #[schemars(range(min = 2, max = 4096))]
    pub samples: usize,
    /// Approximate local pixel error. Uses linear segments and caps points at samples per edge. Incompatible with rope.
    #[schemars(extend("exclusiveMinimum" = 0))]
    pub tolerance: Option<f32>,
    /// Sibling path or curve. At distance u, x offsets along its tangent
    /// and y along its normal (-ty,tx) in parent pixels. Expressions can read
    /// gx, gy (position), tx, ty (unit tangent), nx, ny (unit normal) and length.
    pub guide: Option<String>,
    /// Open curve only. Initial samples set segment lengths and the first point is pinned.
    pub rope: Option<Rope>,
    /// Local coordinates. u runs along the curve, side is -1/+1 on explicit ribbon edges.
    /// Sample sibling paths in parent pixels, e.g. =lerp(pointX(a,u),pointX(b,u),progress).
    /// Use (side+1)/2 instead of progress to join two guides with a ribbon.
    #[serde(deserialize_with = "Expression::coordinate")]
    #[schemars(with="String",extend("pattern"="^=", "maxLength"=16384,"x-coordinate"=true))]
    pub x: Expression,
    #[serde(deserialize_with = "Expression::coordinate")]
    #[schemars(with="String",extend("pattern"="^=", "maxLength"=16384,"x-coordinate"=true))]
    pub y: Expression,
    /// Ribbon only. Full width in pixels, e.g. =40*sin(PI*u). The coordinates
    /// define a centerline with side=0. Each edge is offset by half the width.
    pub width: Option<Width>,
    #[serde(default)]
    pub mode: Mode,
    /// Interpolate fixed samples with cubic splines. Ribbon ends stay straight.
    #[serde(default)]
    pub smooth: bool,
}

// Only curve coordinates can read these. NaNs make unbound guide variables fail validation.
#[derive(Clone, Copy)]
pub(crate) struct Basis {
    pub origin: Point,
    pub tangent: Point,
    pub length: f64,
}
impl Curve {
    fn expressions(&self) -> impl Iterator<Item = &Expression> {
        let width = match &self.width {
            Some(Width::Profile(e)) => Some(e),
            _ => None,
        };
        [&self.x, &self.y].into_iter().chain(width)
    }
    pub(crate) fn targets(&self) -> impl Iterator<Item = &Target> {
        self.expressions().flat_map(Expression::targets)
    }
    pub(crate) fn independent(&self) -> bool {
        self.guide.is_none() && self.targets().next().is_none()
    }
    pub(crate) fn timed(&self) -> bool {
        self.expressions().any(Expression::timed)
    }

    pub(crate) fn validate(&self, t: Sample) -> Result<()> {
        let n = self.samples;
        let closed = self.mode == Mode::Closed;
        if let Some(error) = self.tolerance {
            ensure!(
                error > 0. && error.is_finite() && self.rope.is_none(),
                "tolerance must be positive and requires a non-rope curve"
            );
        }
        ensure!(
            (2..=4096).contains(&n) && (!closed || n >= 3),
            "curve needs 2–4096 samples (closed: at least 3)"
        );
        ensure!(
            self.width.is_none() || self.mode == Mode::Ribbon,
            "curve.width requires ribbon mode"
        );
        if let Some(Width::Pixels(w)) = self.width {
            ensure!((0.0..=f64::from(MAX_COORDINATE)).contains(&w), "invalid curve.width");
        }
        for expr in self.expressions() {
            expr.validate_syntax()?;
            expr.scoped(&t)?;
        }
        if let Some(rope) = &self.rope {
            ensure!(
                self.independent() && self.mode == Mode::Open,
                "rope requires an independent open curve"
            );
            rope.validate(n, t)?;
        }
        Ok(())
    }

    fn point(
        &self,
        mut t: Sample,
        u: f64,
        guide: Option<&Measured>,
        views: Option<&Bounds>,
    ) -> Result<(Center, f32)> {
        t.u = u;
        if let Some(g) = guide {
            let (origin, tangent) = g.position(u)?;
            t.guide = Basis { origin, tangent, length: g.length };
        }
        let (x, y) = (self.x.evaluate(t, views), self.y.evaluate(t, views));
        ensure!(
            x.abs() <= f64::from(MAX_COORDINATE) && y.abs() <= f64::from(MAX_COORDINATE),
            "invalid curve point at u={}, side={}",
            t.u,
            t.side
        );
        let mut p = Center(x, y);
        if guide.is_some() {
            let (o, v) = (t.guide.origin, t.guide.tangent);
            let (tx, ty) = (f64::from(v.x), f64::from(v.y));
            p = Center(f64::from(o.x) + tx * x - ty * y, f64::from(o.y) + ty * x + tx * y);
        }
        let width = match &self.width {
            None => return Ok((p, 0.)),
            Some(Width::Pixels(w)) => *w,
            Some(Width::Profile(expr)) => expr.evaluate(t, views),
        };
        ensure!((0.0..=f64::from(MAX_COORDINATE)).contains(&width), "invalid curve.width at u={u}");
        Ok((p, width as f32 * 0.5))
    }

    pub(crate) fn path(
        &self,
        mut t: Sample,
        guide: Option<&Measured>,
        views: Option<&Bounds>,
        state: &mut Option<Box<Chain>>,
    ) -> Result<Path> {
        let n = self.samples;
        let closed = self.mode == Mode::Closed;
        let ribbon = self.mode == Mode::Ribbon;
        let steps = if closed { n } else { n - 1 };
        let mut builder = PathBuilder::new();
        let mut other_edge = None;
        for edge in 0..=usize::from(ribbon) {
            let explicit = ribbon && self.width.is_none();
            t.side = if explicit { 2. * edge as f64 - 1. } else { 0. };
            // Time and siblings stay fixed along one edge. A rope also reads other times.
            // point() sets u and the guide.
            t.u = f64::NAN;
            let mut curve = self.clone();
            if self.rope.is_none() {
                curve.x.hold(&t, views);
                curve.y.hold(&t, views);
                if let Some(Width::Profile(width)) = &mut curve.width {
                    width.hold(&t, views);
                }
            }
            let sample = |time| {
                let at = |u| curve.point(time, u, guide, views);
                if let Some(error) = self.tolerance {
                    let mut v =
                        adaptive(steps, error, |u| at(if closed && u == 1. { 0. } else { u }))?;
                    if closed {
                        v.pop();
                    }
                    Ok(v)
                } else {
                    (0..n).map(|i| at(i as f64 / steps as f64)).collect::<Result<Vec<_>>>()
                }
            };
            let positions =
                |time| sample(time).map(|v| v.into_iter().map(|p| p.0.into()).collect());
            let mut points = if let Some(other) = other_edge.take() {
                other
            } else if self.width.is_some() {
                let (left, right) = ribbon_edges(&sample(t)?);
                other_edge = Some(right);
                left
            } else if let Some(r) = &self.rope {
                r.solve(
                    t,
                    state,
                    || positions(t.at(0.)),
                    |at, u| self.point(at, u, None, None).map(|v| v.0.into()),
                )?
            } else {
                positions(t)?
            };
            if edge == 0 {
                builder.move_to(points[0]);
            } else {
                points.reverse();
                builder.line_to(points[0]);
            }
            let n = points.len();
            for i in 0..n - usize::from(!closed) {
                let (a, b) = (points[i], points[(i + 1) % n]);
                if self.smooth && self.tolerance.is_none() {
                    let prev = points[(i + n - 1) % n];
                    let next = points[(i + 2) % n];
                    let prev = if !closed && i == 0 { a } else { prev };
                    let next = if !closed && i + 2 == n { b } else { next };
                    builder.cubic_to(control(prev, a, b), control(next, b, a), b);
                } else {
                    builder.line_to(b);
                }
            }
        }
        if closed || ribbon {
            builder.close();
        }
        let path = builder.detach(None);
        crate::paths::check_bounds(&path)?;
        Ok(path)
    }
}

// Centripetal Catmull-Rom uses the square root of each chord as its knot interval.
fn control(prev: Point, p: Point, next: Point) -> Point {
    let (a, b) = (p - prev, next - p);
    let (s, t) = (a.length().sqrt(), b.length().sqrt());
    if s == 0. || t == 0. {
        return p;
    }
    p + (a * (t * t / s) + b * s) / (3. * (s + t))
}

// Differencing nearby samples twice magnifies rounding. Keep the centerline
// in expression precision until the final offset has been applied.
#[derive(Clone, Copy, PartialEq)]
struct Center(f64, f64);
impl From<Center> for Point {
    fn from(p: Center) -> Self {
        Point::new(p.0 as f32, p.1 as f32)
    }
}

fn ribbon_edges(centers: &[(Center, f32)]) -> (Vec<Point>, Vec<Point>) {
    let unit = |x: f64, y: f64| {
        let len = x.hypot(y);
        if len == 0. { (0., 0., 0.) } else { (x / len, y / len, len) }
    };
    let mut spine: Vec<_> = centers.iter().map(|v| v.0).collect();
    spine.dedup();
    let segment = |a: Center, b: Center| unit(b.0 - a.0, b.1 - a.1);
    let mut i = 0;
    centers
        .iter()
        .map(|&(p, half)| {
            i += usize::from(spine[i] != p);
            let last = spine.len() - 1;
            let j = i.max(1).min(last.saturating_sub(1));
            let (ax, ay, la) = segment(spine[j.saturating_sub(1)], spine[j]);
            let (bx, by, lb) = segment(spine[j], spine[(j + 1).min(last)]);
            let (mut tx, mut ty, len) = unit(ax + bx, ay + by);
            if len == 0. {
                (tx, ty) = (bx, by);
            }
            let turn = tx * (by - ay) - ty * (bx - ax);
            // Reflect the nearest bisector to keep the ends of circular arcs radial.
            if i != j {
                let (x, y) = if i < j { (ax, ay) } else { (bx, by) };
                let projection = 2. * (x * tx + y * ty);
                (tx, ty) = (x * projection - tx, y * projection - ty);
            }
            let offset = |d: f64| Point::from(Center(p.0 - ty * d, p.1 + tx * d));
            // Allow for rounding before the inner edge collapses.
            let mut widths = [f64::from(half); 2];
            let limit = 0.9999 * la.min(lb);
            if limit > 0. && widths[0] * turn.abs() >= limit {
                widths[usize::from(turn > 0.)] = limit / turn.abs();
            }
            (offset(-widths[0]), offset(widths[1]))
        })
        .unzip()
}

// Breadth-first refinement shares the cap across bends. Two Gauss points catch
// inflections and periodic curves whose midpoint lies on the chord.
pub(crate) fn adaptive<P: Copy + Into<Point>>(
    steps: usize,
    error: f32,
    at: impl Fn(f64) -> Result<(P, f32)>,
) -> Result<Vec<(P, f32)>> {
    let seeds = steps.min(4);
    let mut points = Vec::new();
    for i in 0..=seeds {
        let u = i as f64 / seeds as f64;
        points.push((u, at(u)?));
    }
    let mut queue: std::collections::VecDeque<_> = (0..seeds).map(|i| (i, i + 1)).collect();
    while points.len() <= steps
        && let Some((i, j)) = queue.pop_front()
    {
        let (lo, (a, wa)) = points[i];
        let (hi, (b, wb)) = points[j];
        let a = a.into();
        let d = b.into() - a;
        // Compare at the same parameter. Projecting onto a steep chord can
        // hide a sharp turn near its endpoint.
        let off = |(p, w): (P, f32), f: f64| {
            let f = f as f32;
            Point::distance(p.into(), a + d * f) + (w - wa - (wb - wa) * f).abs() > error
        };
        let u = (lo + hi) * 0.5;
        if u == lo || u == hi {
            continue;
        }
        let mid = at(u)?;
        let probe = |f| at(lo + (hi - lo) * f).map(|v| off(v, f));
        let delta = 0.5 / 3f64.sqrt();
        let mut split = off(mid, 0.5) || probe(0.5 - delta)? || probe(0.5 + delta)?;
        // Check the gaps on long, apparently flat spans without adding vertices
        // to straight lines. Bound the probe grid by the sampling budget.
        if !split {
            let spans = (d.length() / (32. * error).max(1.)).ceil() as usize;
            let grid = spans.min(steps.isqrt()).next_power_of_two();
            for k in 1..grid {
                if k * 2 != grid && probe(k as f64 / grid as f64)? {
                    split = true;
                    break;
                }
            }
        }
        if split {
            let k = points.len();
            points.push((u, mid));
            queue.extend([(i, k), (k, j)]);
        }
    }
    points.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    Ok(points.into_iter().map(|p| p.1).collect())
}
