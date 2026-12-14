use crate::{
    expression::Expression,
    scene::{Easing, Sample},
    validation::{TIME_EPSILON, nonnegative, positive},
};
use anyhow::{Result, ensure};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use skia_safe::Color;
const COLOR_PATTERN: &str = r"^(#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?|=hsl\(.+\))$";

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Spring {
    pub from: f32,
    pub to: f32,
    pub spring: Physics,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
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

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ColorTrack {
    /// #RRGGBB, #RRGGBBAA or =hsl(hue_degrees,saturation_percent,lightness_percent).
    Solid(#[schemars(extend("pattern" = COLOR_PATTERN))] Ink),
    Keys(#[schemars(length(min = 1))] Vec<ColorKey>),
}
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ColorKey {
    time: f64,
    #[schemars(extend("pattern" = COLOR_PATTERN))]
    value: Ink,
    #[serde(default)]
    easing: Easing,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String")]
pub enum Ink {
    Rgba(Color),
    /// The message to report at validation with the node's location.
    Invalid(String),
    Hsl(Box<Expression>),
}

impl TryFrom<String> for Ink {
    type Error = anyhow::Error;
    fn try_from(s: String) -> Result<Self> {
        if let Some(body) = s.strip_prefix("=hsl(").and_then(|s| s.strip_suffix(')')) {
            return Ok(match Expression::program(body, false, true) {
                Ok(parts) => Self::Hsl(Box::new(parts)),
                Err(e) => Self::Invalid(format!("invalid color {s:?}: {e}")),
            });
        }
        let Some(hex) = s
            .strip_prefix('#')
            .filter(|hex| matches!(hex.len(), 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        else {
            return Ok(Self::Invalid(format!(
                "invalid color {s:?}, expected #RRGGBB, #RRGGBBAA or =hsl(...)"
            )));
        };
        let n = u32::from_str_radix(hex, 16)?;
        Ok(Self::Rgba(Color::from(if hex.len() == 6 {
            n | 0xff000000
        } else {
            n.rotate_right(8)
        })))
    }
}

impl Ink {
    fn color(&self, t: Sample) -> Result<Color> {
        match self {
            Self::Rgba(c) => Ok(*c),
            Self::Invalid(message) => anyhow::bail!("{message}"),
            Self::Hsl(parts) => {
                let [h, s, l] = parts.run(t, None);
                ensure!(
                    h.is_finite() && (0.0..=100.).contains(&s) && (0.0..=100.).contains(&l),
                    "invalid HSL components ({}, {}, {}) at {}s, saturation and lightness range from 0 to 100",
                    h as f32,
                    s as f32,
                    l as f32,
                    t.seconds as f32
                );
                let l = l / 100.;
                let a = s / 100. * l.min(1. - l);
                let channel = |n: f64| {
                    let k = (n + h / 30.).rem_euclid(12.);
                    ((l - a * (k - 3.).min(9. - k).clamp(-1., 1.)) * 255.).round() as u8
                };
                Ok(Color::from_rgb(channel(0.), channel(8.), channel(4.)))
            }
        }
    }
}

impl ColorTrack {
    /// Whether the color can change validity between frames of one node.
    pub(crate) fn timed(&self) -> bool {
        let timed = |ink: &Ink| matches!(ink, Ink::Hsl(parts) if parts.timed());
        match self {
            Self::Solid(ink) => timed(ink),
            Self::Keys(keys) => keys.iter().any(|key| timed(&key.value)),
        }
    }

    pub(crate) fn validate(&self, t: Sample) -> Result<()> {
        if let Self::Keys(keys) = self {
            ensure!(!keys.is_empty(), "empty color keyframes");
            let mut previous = -1.;
            for k in keys {
                ensure!(
                    k.time >= 0. && k.time <= t.duration + TIME_EPSILON && k.time > previous,
                    "invalid color keyframe time"
                );
                previous = k.time;
                k.value.color(t)?;
            }
        }
        self.sample(t)?;
        Ok(())
    }

    pub(crate) fn sample(&self, t: Sample) -> Result<Color> {
        let keys = match self {
            Self::Solid(v) => return v.color(t),
            Self::Keys(keys) => keys,
        };
        let i = keys.partition_point(|key| t.reached(key.time));
        if i == 0 {
            return keys[0].value.color(t);
        }
        let a = &keys[i - 1];
        let Some(b) = keys.get(i) else {
            return a.value.color(t);
        };
        let fraction = (t.seconds - a.time).max(0.) / (b.time - a.time);
        let p = a.easing.sample(fraction).clamp(0., 1.);
        let (a, b) = (a.value.color(t)?, b.value.color(t)?);
        // Interpolate premultiplied light, then return straight sRGB to Skia.
        let (wa, wb) = (a.a() as f64 * (1. - p), b.a() as f64 * p);
        let alpha = wa + wb;
        let linear = |c: u8| {
            let s = f64::from(c) / 255.;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        let mix = |x, y| {
            let l = (wa * linear(x) + wb * linear(y)) / alpha;
            let s = if l <= 0.0031308 {
                12.92 * l
            } else {
                1.055 * l.powf(1. / 2.4) - 0.055
            };
            (255. * s).round() as u8
        };
        if alpha == 0. {
            return Ok(Color::TRANSPARENT);
        }
        let (r, g, b) = (mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()));
        Ok(Color::from_argb(alpha.round() as u8, r, g, b))
    }
}
