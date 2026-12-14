//! Local motion. Ballistics are analytic and chains retain only the last complete tick.
use crate::scene::{MAX_COORDINATE, SIGNED, Sample, Value};
use anyhow::{Result, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use skia_safe::Point;

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ballistic {
    /// Initial pixels per second. Expressions can use the repeat index.
    #[serde(default)]
    pub velocity: [Value; 2],
    /// Constant pixels per second squared. Positive y points down.
    #[serde(default)]
    pub acceleration: [Value; 2],
    /// Maximum downward displacement from the authored position.
    #[schemars(range(min = 0))]
    pub floor: Option<f32>,
    #[serde(default)]
    #[schemars(range(min = 0, max = 1))]
    pub restitution: f32,
}

impl Ballistic {
    pub(crate) fn validate(&self, t: Sample) -> Result<()> {
        for v in self.velocity.iter().chain(&self.acceleration) {
            ensure!(
                matches!(v, Value::Constant(_) | Value::Expression(_)) && !v.timed(),
                "ballistic parameters must be constant over time"
            );
            v.validate(t.duration, "ballistic", &SIGNED)?;
            v.checked(t, "ballistic", &SIGNED)?;
        }
        ensure!(
            (0.0..=1.).contains(&self.restitution)
                && (self.floor.is_some() || self.restitution == 0.),
            "restitution requires floor and must be in 0..1"
        );
        if let Some(floor) = self.floor {
            ensure!(
                (0.0..=MAX_COORDINATE).contains(&floor) && self.acceleration[1].sample(t) > 0.,
                "floor needs nonnegative distance and downward acceleration"
            );
        }
        Ok(())
    }
    pub(crate) fn offset(&self, t: Sample) -> Result<Point> {
        let time = t.seconds;
        let [vx, vy] = self.velocity.each_ref().map(|v| f64::from(v.sample(t)));
        let [ax, ay] = self.acceleration.each_ref().map(|v| f64::from(v.sample(t)));
        let x = (vx + 0.5 * ax * time) * time;
        let mut y = (vy + 0.5 * ay * time) * time;
        if let Some(floor) = self.floor
            && y >= f64::from(floor)
        {
            let floor = f64::from(floor);
            let speed = (vy * vy + 2. * ay * floor).sqrt();
            let impact = if vy > 0. {
                2. * floor / (speed + vy)
            } else {
                (speed - vy) / ay
            };
            y = floor;
            let bounce = f64::from(self.restitution);
            let period = 2. * speed * bounce / ay;
            let elapsed = time - impact;
            if period > 0. && elapsed > 0. {
                // Subsequent flight durations form a geometric series.
                let (flight, phase) = if bounce == 1. {
                    (period, elapsed % period)
                } else {
                    let total = period / (1. - bounce);
                    if elapsed >= total {
                        (0., 0.)
                    } else {
                        let n = ((-elapsed / total).ln_1p() / bounce.ln()).floor();
                        let log = n * bounce.ln();
                        (period * log.exp(), elapsed + total * log.exp_m1())
                    }
                };
                y -= 0.5 * ay * phase.clamp(0., flight) * (flight - phase).max(0.);
            }
        }
        ensure!(
            x.abs().max(y.abs()) <= f64::from(MAX_COORDINATE) && x.is_finite() && y.is_finite(),
            "ballistic displacement exceeds coordinate limit"
        );
        Ok(Point::new(x as f32, y as f32))
    }
}

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rope {
    /// Constant force per unit mass in local pixels/s².
    pub acceleration: [f32; 2],
    /// Pin the last point as well as the first. Pins follow the curve expressions.
    #[serde(default)]
    pub pin_end: bool,
    /// Velocity loss per 1/120 second tick.
    #[serde(default)]
    #[schemars(range(min = 0, max = 1))]
    pub damping: f32,
}
pub(crate) struct Chain {
    tick: u32,
    points: Vec<Point>,
    prev: Vec<Point>,
    rest: Vec<(f32, Point)>,
}

const HZ: u32 = 120;
impl Rope {
    pub(crate) fn validate(&self, n: usize, t: Sample) -> Result<()> {
        ensure!(
            n <= 64 && t.duration <= 120.,
            "rope supports up to 64 points and 120 seconds per clip"
        );
        ensure!(
            (0.0..=1.).contains(&self.damping)
                && self.acceleration.iter().all(|x| x.abs() <= MAX_COORDINATE),
            "invalid rope acceleration or damping"
        );
        Ok(())
    }
    pub(crate) fn solve(
        &self,
        t: Sample,
        state: &mut Option<Box<Chain>>,
        initial: impl FnOnce() -> Result<Vec<Point>>,
        pin: impl Fn(Sample, f64) -> Result<Point>,
    ) -> Result<Vec<Point>> {
        let tick = t.frame(HZ);
        if state.as_ref().is_none_or(|c| c.tick > tick) {
            let points = initial()?;
            let rest: Vec<_> = points
                .windows(2)
                .map(|p| {
                    let delta = p[1] - p[0];
                    (delta.length(), delta)
                })
                .collect();
            ensure!(
                rest.iter().all(|(l, _)| *l > 0.),
                "rope needs distinct consecutive points"
            );
            *state = Some(Box::new(Chain {
                tick: 0,
                prev: points.clone(),
                points,
                rest,
            }));
        }
        let chain = state.as_mut().unwrap();
        let mut next = Vec::with_capacity(chain.points.len());
        while chain.tick < tick {
            let at = t.at(f64::from(chain.tick + 1) / f64::from(HZ));
            self.step(chain, &mut next, at, 1., &pin)?;
            // Commit only validated ticks. Failed and fractional steps leave history intact.
            std::mem::swap(&mut chain.prev, &mut chain.points);
            std::mem::swap(&mut chain.points, &mut next);
            chain.tick += 1;
        }
        let phase = t.seconds * f64::from(HZ) - f64::from(tick);
        if phase <= 0. || t.at(f64::from(tick) / f64::from(HZ)).reached(t.seconds) {
            next.clone_from(&chain.points);
            return Ok(next);
        }
        // Predict only to the requested time. Looking ahead a whole tick could
        // read a pin outside its clip. Reapply constraints at the exact pin pose.
        self.step(chain, &mut next, t, phase as f32, &pin)?;
        Ok(next)
    }

    fn step(
        &self,
        chain: &Chain,
        p: &mut Vec<Point>,
        at: Sample,
        phase: f32,
        pin: &impl Fn(Sample, f64) -> Result<Point>,
    ) -> Result<()> {
        let end = chain.points.len() - 1;
        let first = pin(at, 0.)?;
        let last = self.pin_end.then(|| pin(at, 1.)).transpose()?;
        let [ax, ay] = self.acceleration;
        let force = Point::new(ax, ay) * (1. / (HZ * HZ) as f32);
        p.clear();
        for (&point, &prev) in chain.points.iter().zip(&chain.prev) {
            let predicted = (point - prev) * (1. - self.damping) + force;
            p.push(point + predicted * phase);
        }
        p[0] = first;
        if let Some(last) = last {
            p[end] = last;
        }
        // Project distance constraints in alternating directions to reduce bias.
        for pass in 0..12 {
            for j in 0..end {
                let i = if pass % 2 == 0 { j } else { end - 1 - j };
                let delta = p[i + 1] - p[i];
                let len = delta.length();
                let (rest, initial) = chain.rest[i];
                let direction = if len > 0. {
                    delta / len
                } else {
                    let old = chain.points[i + 1] - chain.points[i];
                    let norm = old.length();
                    let axis = if norm > 0. {
                        old / norm
                    } else {
                        initial / rest
                    };
                    // A collinear recovery between two pins can simply
                    // collapse the adjacent segment. Break that symmetry.
                    if self.pin_end {
                        Point::new(-axis.y, axis.x)
                    } else {
                        axis
                    }
                };
                let correction = direction * (len - rest);
                let fixed = self.pin_end && i + 1 == end;
                if i > 0 {
                    p[i] += correction * if fixed { 1. } else { 0.5 };
                }
                if !fixed {
                    p[i + 1] -= correction * if i == 0 { 1. } else { 0.5 };
                }
            }
        }
        ensure!(
            p.iter()
                .all(|q| q.x.abs() <= MAX_COORDINATE && q.y.abs() <= MAX_COORDINATE),
            "rope exceeds coordinate limit"
        );
        Ok(())
    }
}
