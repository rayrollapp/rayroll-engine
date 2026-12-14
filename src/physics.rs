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
