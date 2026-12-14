//! Parametric contours in node-local space. No expression strings are evaluated as code.
use crate::{
    expression::Expression,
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
#[serde(deny_unknown_fields)]
#[schemars(extend("if"={"required":["mode"],"properties":{"mode":{"const":"closed"}}},"then"={"properties":{"samples":{"minimum":3}}}))]
pub struct Curve {
    /// Points per edge. Closed curves sample [0,1), others include both ends.
    #[schemars(range(min = 2, max = 4096))]
    pub samples: usize,
    /// Independent sibling path or curve. At distance u, x offsets along its tangent
    /// and y along its normal (-ty,tx) in parent pixels. Expressions can read
    /// gx, gy (position), tx, ty (unit tangent), nx, ny (unit normal) and length.
    pub guide: Option<String>,
    /// Open curve only. Initial samples set segment lengths and the first point is pinned.
    pub rope: Option<Rope>,
    /// Local coordinates. u runs along the curve, side is -1/+1 on ribbon edges.
    #[serde(deserialize_with = "Expression::coordinate")]
    #[schemars(with="String",extend("pattern"="^=", "maxLength"=1024))]
    pub x: Expression,
    #[serde(deserialize_with = "Expression::coordinate")]
    #[schemars(with="String",extend("pattern"="^=", "maxLength"=1024))]
    pub y: Expression,
    #[serde(default)]
    pub mode: Mode,
    /// Interpolate samples with cubic splines. Ribbon ends stay straight.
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
impl Default for Basis {
    fn default() -> Self {
        let unset = Point::new(f32::NAN, f32::NAN);
        Self {
            origin: unset,
            tangent: unset,
            length: f64::NAN,
        }
    }
}
impl Curve {
    pub(crate) fn timed(&self) -> bool {
        self.x.timed() || self.y.timed()
    }

    pub(crate) fn validate(&self, t: Sample) -> Result<()> {
        let n = self.samples;
        let closed = self.mode == Mode::Closed;
        ensure!(
            (2..=4096).contains(&n) && (!closed || n >= 3),
            "curve needs 2–4096 samples (closed: at least 3)"
        );
        self.x.validate()?;
        self.y.validate()?;
        if let Some(rope) = &self.rope {
            ensure!(
                self.guide.is_none() && self.mode == Mode::Open,
                "rope requires an independent open curve"
            );
            rope.validate(n, t)?;
        }
        Ok(())
    }

    fn point(&self, mut t: Sample, u: f64, guide: Option<&Measured>) -> Result<Point> {
        t.u = u;
        if let Some(g) = guide {
            let (origin, tangent) = g.position(u as f32)?;
            t.guide = Basis {
                origin,
                tangent,
                length: g.length,
            };
        }
        let (x, y) = (self.x.sample(t), self.y.sample(t));
        ensure!(
            x.abs() <= f64::from(MAX_COORDINATE) && y.abs() <= f64::from(MAX_COORDINATE),
            "invalid curve point at u={}, side={}",
            t.u,
            t.side
        );
        let p = Point::new(x as f32, y as f32);
        if guide.is_some() {
            let Basis {
                origin, tangent, ..
            } = t.guide;
            Ok(origin + tangent * p.x + Point::new(-tangent.y, tangent.x) * p.y)
        } else {
            Ok(p)
        }
    }

    pub(crate) fn path(
        &self,
        mut t: Sample,
        guide: Option<&Measured>,
        state: &mut Option<Box<Chain>>,
    ) -> Result<Path> {
        let n = self.samples;
        let closed = self.mode == Mode::Closed;
        let ribbon = self.mode == Mode::Ribbon;
        let steps = if closed { n } else { n - 1 };
        let mut builder = PathBuilder::new();
        for edge in 0..=usize::from(ribbon) {
            t.side = if ribbon { 2. * edge as f64 - 1. } else { 0. };
            let sample = |at| {
                (0..n)
                    .map(|i| self.point(at, i as f64 / steps as f64, guide))
                    .collect::<Result<Vec<_>>>()
            };
            let mut points = if let Some(r) = &self.rope {
                r.solve(
                    t,
                    state,
                    || sample(t.at(0.)),
                    |at, u| self.point(at, u, None),
                )?
            } else {
                sample(t)?
            };
            if edge == 0 {
                builder.move_to(points[0]);
            } else {
                points.reverse();
                builder.line_to(points[0]);
            }
            for i in 0..steps {
                let (a, b) = (points[i], points[(i + 1) % n]);
                if self.smooth {
                    // Uniform Catmull-Rom tangents converted to cubic Bezier controls.
                    let prev = if i == 0 && !closed {
                        a
                    } else {
                        points[(i + n - 1) % n]
                    };
                    let next = if i + 2 == n && !closed {
                        b
                    } else {
                        points[(i + 2) % n]
                    };
                    builder.cubic_to(a + (b - prev) * (1. / 6.), b - (next - a) * (1. / 6.), b);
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
