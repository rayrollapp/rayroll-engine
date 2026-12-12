use crate::{
    expression::{Expression, hsl},
    scene::{Easing, Sample},
    validation::{TIME_EPSILON, nonnegative, positive},
};
use anyhow::{Result, ensure};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use skia_safe::Color;
const COLOR_PATTERN: &str = r"^(#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?|=hsl\(.+\))$";

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Spring {
    pub from: f32,
    pub to: f32,
    pub spring: Physics,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Physics {
    pub mass: f64,
    pub stiffness: f64,
    pub damping: f64,
    /// Initial velocity in property units per second.
    #[serde(default)]
    pub velocity: f64,
}

impl Spring {
    pub(crate) fn validate(&self) -> Result<()> {
        let p = &self.spring;
        positive(p.mass, "mass")?;
        positive(p.stiffness, "stiffness")?;
        nonnegative(p.damping, "damping")?;
        ensure!(
            p.velocity.is_finite()
                && (p.stiffness / p.mass).is_finite()
                && (p.damping / p.mass).powi(2).is_finite(),
            "invalid spring parameters"
        );
        Ok(())
    }
    // Closed-form damped oscillator. No previous-frame state is required.
    pub(crate) fn sample(&self, t: f64) -> f32 {
        if t == 0. {
            return self.from;
        }
        let p = &self.spring;
        let x = f64::from(self.from) - f64::from(self.to);
        let b = (p.damping / p.mass) * 0.5;
        let w2 = p.stiffness / p.mass;
        let v = p.velocity + b * x;
        let delta = w2 - b * b;
        let w = delta.abs().sqrt();
        let displacement = if w * t < 1e-7 {
            (x + v * t) * (-b * t).exp()
        } else if delta > 0. {
            let (s, c) = (w * t).sin_cos();
            (x * c + v * s / w) * (-b * t).exp()
        } else {
            let slow = (-w2 * t / (b + w)).exp();
            let fast = (-(b + w) * t).exp();
            (x * (slow + fast) + v * (slow - fast) / w) * 0.5
        };
        (f64::from(self.to) + displacement) as f32
    }
}
