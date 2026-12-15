//! Local motion. Ballistics are analytic and chains retain only the last complete tick.
use crate::expression::Bounds;
use crate::scene::{MAX_COORDINATE, SIGNED, Sample, Value};
use anyhow::{Result, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use skia_safe::Point;
use std::collections::BTreeMap;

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

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Release {
    /// Node-local seconds. Freeze x/y here and inherit their incoming velocity in pixels/s.
    #[schemars(extend("exclusiveMinimum" = 0))]
    pub at: f64,
    pub velocity: Option<[Value; 2]>,
    #[serde(default)]
    pub acceleration: [Value; 2],
    #[schemars(range(min = 0))]
    pub floor: Option<f32>,
    #[serde(default)]
    #[schemars(range(min = 0, max = 1))]
    pub restitution: f32,
}

impl Release {
    pub(crate) fn flight(&self, n: &crate::scene::Node, t: Sample) -> Result<Ballistic> {
        ensure!(
            self.at > 0. && self.at < t.duration,
            "release.at must be inside the node duration"
        );
        // One-sided difference keeps a change of direction after release out of the launch.
        let speed = |v: &Value| {
            let h = self.at.min(0.003) / 3.;
            let sample = |i: f64| v.precise(t.at(self.at - i * h));
            Value::Constant(
                ((5. * sample(1.) - 8. * sample(2.) + 3. * sample(3.)) / (2. * h)) as f32,
            )
        };
        let fixed = |v: &Value| Ballistic::fixed(v, t).map(|x| Value::Constant(x as f32));
        let b = Ballistic {
            velocity: match &self.velocity {
                Some([x, y]) => [fixed(x)?, fixed(y)?],
                None => [speed(&n.x), speed(&n.y)],
            },
            acceleration: [fixed(&self.acceleration[0])?, fixed(&self.acceleration[1])?],
            floor: self.floor,
            restitution: self.restitution,
        };
        b.validate(t)?;
        Ok(b)
    }
}

impl Ballistic {
    // First downward contact with a horizontal line, in node-local seconds.
    // Use the conjugate root for positive velocity to avoid cancellation.
    fn contact(v: f64, a: f64, distance: f64) -> Option<(f64, f64)> {
        let speed = (v * v + 2. * a * distance).sqrt();
        let time = if v > 0. {
            2. * distance / (speed + v)
        } else if a > 0. {
            (speed - v) / a
        } else {
            return None;
        };
        (time.is_finite() && time >= 0.).then_some((time, speed))
    }

    pub(crate) fn impact(&self, t: Sample, distance: f64) -> Result<Option<(f64, f32)>> {
        self.validate(t)?;
        let vy = f64::from(self.velocity[1].sample(t));
        let ay = f64::from(self.acceleration[1].sample(t));
        let Some((time, _)) = Self::contact(vy, ay, distance) else {
            return Ok(None);
        };
        if time > t.duration || self.floor.is_some_and(|f| distance > f64::from(f)) {
            return Ok(None);
        }
        Ok(Some((time, self.offset(t.at(time))?.x)))
    }

    pub(crate) fn fixed(v: &Value, t: Sample) -> Result<f64> {
        ensure!(
            matches!(v, Value::Constant(_) | Value::Expression(_)) && !v.timed(),
            "ballistic parameters must be constant over time"
        );
        v.validate(t.duration, "ballistic", &SIGNED)?;
        Ok(v.checked(t, "ballistic", &SIGNED)?.into())
    }

    pub(crate) fn validate(&self, t: Sample) -> Result<()> {
        for v in self.velocity.iter().chain(&self.acceleration) {
            Self::fixed(v, t)?;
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
            let (impact, speed) = Self::contact(vy, ay, floor)
                .ok_or_else(|| anyhow::anyhow!("invalid floor contact"))?;
            y = floor;
            let (flight, phase) = rebound(time - impact, speed, ay, self.restitution);
            y -= 0.5 * ay * phase.clamp(0., flight) * (flight - phase).max(0.);
        }
        ensure!(
            x.abs().max(y.abs()) <= f64::from(MAX_COORDINATE) && x.is_finite() && y.is_finite(),
            "ballistic displacement exceeds coordinate limit"
        );
        Ok(Point::new(x as f32, y as f32))
    }

    pub(crate) fn floor_clock(&self, t: Sample) -> Option<Contact> {
        let [vy, ay] = [&self.velocity[1], &self.acceleration[1]].map(|v| v.sample(t).into());
        Some(Contact {
            shift: 0.,
            vy,
            ay,
            floor: self.floor?.into(),
            restitution: self.restitution,
        })
    }
}

// Seconds after the first contact give the current flight's duration and the
// time into it. Later flight durations form a geometric series.
fn rebound(elapsed: f64, speed: f64, ay: f64, restitution: f32) -> (f64, f64) {
    let bounce = f64::from(restitution);
    let period = 2. * speed * bounce / ay;
    if period <= 0. || elapsed <= 0. {
        return (0., elapsed);
    }
    if bounce == 1. {
        return (period, elapsed % period);
    }
    let total = period / (1. - bounce);
    if elapsed >= total {
        return (0., elapsed - total);
    }
    let log = ((-elapsed / total).ln_1p() / bounce.ln()).floor() * bounce.ln();
    (period * log.exp(), elapsed + total * log.exp_m1())
}

/// The floor of the nearest ballistic node. Its clock is local time plus shift.
#[derive(Clone, Copy)]
pub(crate) struct Contact {
    shift: f64,
    vy: f64,
    ay: f64,
    floor: f64,
    restitution: f32,
}
impl Contact {
    pub(crate) fn delay(self, start: f64) -> Self {
        Self { shift: self.shift + start, ..self }
    }
    /// Seconds since the latest floor contact, negative before the first.
    pub(crate) fn since(self, seconds: f64) -> f64 {
        let Some((first, speed)) = Ballistic::contact(self.vy, self.ay, self.floor) else {
            return f64::NAN;
        };
        let elapsed = seconds + self.shift - first;
        if elapsed < 0. { elapsed } else { rebound(elapsed, speed, self.ay, self.restitution).1 }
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
    /// Velocity loss over 1/120 second, applied exponentially for the elapsed time.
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
            let mut rest = Vec::with_capacity(points.len() - 1);
            for pair in points.windows(2) {
                let mut axis = pair[1] - pair[0];
                let length = Point::normalize_vector(&mut axis);
                ensure!(length > 0., "rope needs distinct consecutive points");
                rest.push((length, axis));
            }
            *state = Some(Box::new(Chain { tick: 0, prev: points.clone(), points, rest }));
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
        let [ax, ay] = self.acceleration;
        let dt = phase / HZ as f32;
        let force = Point::new(ax, ay) * (dt * dt);
        let drift = phase * (1. - self.damping).powf(120. * dt);
        p.clear();
        for (&point, &prev) in chain.points.iter().zip(&chain.prev) {
            p.push(point + ((point - prev) * drift + force));
        }
        p[0] = pin(at, 0.)?;
        if self.pin_end {
            p[end] = pin(at, 1.)?;
        }
        // Project distance constraints in alternating directions to reduce bias.
        let passes = 12.max(2 * (end * end / 64));
        for pass in 0..passes + usize::from(!self.pin_end) {
            for j in 0..end {
                let i = if pass % 2 == 0 { j } else { end - 1 - j };
                let mut direction = p[i + 1] - p[i];
                let len = Point::normalize_vector(&mut direction);
                let (rest, initial) = chain.rest[i];
                if len == 0. {
                    direction = chain.points[i + 1] - chain.points[i];
                    if !direction.normalize() {
                        direction = initial;
                    }
                    // Break the collinear symmetry between two pins.
                    if self.pin_end {
                        direction = Point::new(-direction.y, direction.x);
                    }
                }
                let correction = direction * (len - rest);
                let fixed = self.pin_end && i + 1 == end;
                // A final outward sweep can preserve every length exactly with one pin.
                let pinned = i == 0 || pass == passes;
                if !pinned {
                    p[i] += correction * if fixed { 1. } else { 0.5 };
                }
                if !fixed {
                    p[i + 1] -= correction * if pinned { 1. } else { 0.5 };
                }
            }
        }
        ensure!(
            p.iter().all(|q| q.x.abs() <= MAX_COORDINATE && q.y.abs() <= MAX_COORDINATE),
            "rope exceeds coordinate limit"
        );
        Ok(())
    }
}

/// State stepped at 120 Hz. A rule reads the previous tick and sibling geometry at its current pose.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Simulate {
    /// One to eight named values and where each starts. This node's expressions read them by name.
    pub state: BTreeMap<String, Value>,
    /// The next value of a state after one tick of `dt` seconds. A state without a rule holds.
    #[serde(default)]
    pub step: BTreeMap<String, Value>,
}
pub(crate) struct Stepper {
    tick: u32,
    state: [f64; 8],
}
impl Simulate {
    pub(crate) fn validate(&self, t: Sample) -> Result<()> {
        ensure!(
            (1..=8).contains(&self.state.len()) && t.duration <= 120.,
            "simulate supports 1 to 8 states and 120 seconds per clip"
        );
        for (name, slot) in self.state.keys().zip(self.initial(t)) {
            ensure!(slot.abs() <= f64::from(MAX_COORDINATE), "simulate.state.{name} is invalid");
        }
        let unknown = self.step.keys().find(|k| !self.state.contains_key(*k));
        ensure!(unknown.is_none(), "simulate.step.{} has no state", unknown.unwrap());
        Ok(())
    }
    pub(crate) fn initial(&self, t: Sample) -> [f64; 8] {
        let mut state = [f64::NAN; 8];
        for (slot, v) in state.iter_mut().zip(self.state.values()) {
            let mut start = t.at(0.);
            start.state = [f64::NAN; 8];
            *slot = read(v, start, None);
        }
        state
    }
    /// Replay from the start after a backward seek. Commit only complete, valid ticks.
    pub(crate) fn advance(
        &self,
        t: Sample,
        bounds: &Bounds,
        held: &mut Option<Stepper>,
    ) -> Result<[f64; 8]> {
        let tick = t.frame(HZ);
        if held.as_ref().is_none_or(|s| s.tick > tick) {
            *held = Some(Stepper { tick: 0, state: self.initial(t) });
        }
        let s = held.as_mut().unwrap();
        while s.tick < tick {
            let mut at = t.at(f64::from(s.tick) / f64::from(HZ));
            at.state = s.state;
            let mut next = s.state;
            for (slot, name) in next.iter_mut().zip(self.state.keys()) {
                if let Some(rule) = self.step.get(name) {
                    *slot = read(rule, at, Some(bounds));
                    ensure!(
                        slot.abs() <= f64::from(MAX_COORDINATE),
                        "simulate.step.{name} is invalid at {}s",
                        at.seconds
                    );
                }
            }
            (s.state, s.tick) = (next, s.tick + 1);
        }
        Ok(s.state)
    }
}
fn read(v: &Value, t: Sample, bounds: Option<&Bounds>) -> f64 {
    match v {
        Value::Expression(e) => e.evaluate(t, bounds),
        _ => v.sample(t).into(),
    }
}
