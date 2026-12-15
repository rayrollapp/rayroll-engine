//! Shape styling and layer effects shared by both backends.
use crate::{
    animation::ColorTrack,
    scene::{Gradient, MAX_COORDINATE, Sample, Value},
};
use anyhow::{Context, Result, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use skia_safe::{self as sk, Rect, Shader, TileMode};

// A snake_case scene enum and its Skia counterpart. The first variant is the default.
macro_rules! skia_enum {
    ($(#[$m:meta])* $name:ident => $target:ty { $first:ident => $f:ident, $($v:ident => $t:ident),* $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize, JsonSchema)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            #[default]
            $first,
            $($v),*
        }
        impl $name {
            pub(crate) fn skia(self) -> $target {
                match self {
                    Self::$first => <$target>::$f,
                    $(Self::$v => <$target>::$t),*
                }
            }
        }
    };
}
pub(crate) use skia_enum;
skia_enum!(Cap => sk::paint::Cap { Butt => Butt, Round => Round, Square => Square });
skia_enum!(Join => sk::paint::Join { Miter => Miter, Round => Round, Bevel => Bevel });

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    /// Strictly increasing interior fraction between from and to.
    #[schemars(extend("exclusiveMinimum"=0,"exclusiveMaximum"=1))]
    pub at: f32,
    pub color: ColorTrack,
}
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Radial {
    /// Center and radius in local pixels.
    pub center: [f32; 2],
    #[schemars(extend("exclusiveMinimum"=0))]
    pub radius: f32,
}
impl Gradient {
    pub(crate) fn validate(&self, t: Sample) -> Result<()> {
        self.from.validate(t).context("gradient.from")?;
        self.to.validate(t).context("gradient.to")?;
        self.angle.validate(t.duration, "gradient angle", crate::scene::UNBOUNDED)?;
        if let Some(r) = &self.radial {
            ensure!(
                r.center.iter().all(|x| x.abs() <= MAX_COORDINATE)
                    && r.radius > 0.
                    && r.radius <= MAX_COORDINATE,
                "invalid radial gradient"
            );
        }
        let mut previous = 0.;
        for stop in &self.stops {
            ensure!(
                stop.at > previous && stop.at < 1.,
                "gradient stops must increase strictly between 0 and 1"
            );
            stop.color.validate(t).context("gradient stop")?;
            previous = stop.at;
        }
        Ok(())
    }
    pub(crate) fn shader(&self, bounds: Rect, t: Sample) -> Result<Shader> {
        let endpoints = [self.from.sample(t)?, self.to.sample(t)?];
        let mut colors = Vec::new();
        let mut positions = Vec::new();
        let (colors, pos) = if self.stops.is_empty() {
            (endpoints.as_slice(), None)
        } else {
            colors.push(endpoints[0]);
            positions.push(0.);
            for stop in &self.stops {
                colors.push(stop.color.sample(t)?);
                positions.push(stop.at);
            }
            colors.push(endpoints[1]);
            positions.push(1.);
            (colors.as_slice(), Some(positions.as_slice()))
        };
        if let Some(r) = &self.radial {
            let [x, y] = r.center;
            sk::gradient_shader::radial((x, y), r.radius, colors, pos, TileMode::Clamp, None, None)
        } else {
            let (sin, cos) = self.angle.sample(t).to_radians().sin_cos();
            let (x, y) = (bounds.width() / 2., bounds.height() / 2.);
            let len = x * cos.abs() + y * sin.abs();
            let (dx, dy) = (len * cos, len * sin);
            sk::gradient_shader::linear(
                ((x - dx, y - dy), (x + dx, y + dy)),
                colors,
                pos,
                TileMode::Clamp,
                None,
                None,
            )
        }
        .context("invalid gradient shader")
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Noise {
    /// Horizontal and vertical cycles per local pixel.
    pub frequency: [f32; 2],
    #[schemars(range(min = 1, max = 8))]
    pub octaves: usize,
    #[serde(default)]
    pub seed: u16,
}
impl Noise {
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            (1..=8).contains(&self.octaves)
                && self.frequency.iter().all(|v| (0.0..=1.).contains(v))
                && self.frequency != [0., 0.],
            "noise needs 1–8 octaves and nonzero frequency in 0..1"
        );
        Ok(())
    }
    pub(crate) fn shader(&self) -> Result<Shader> {
        let [x, y] = self.frequency;
        sk::shaders::fractal_noise((x, y), self.octaves, self.seed.into(), None)
            .context("invalid noise shader")
    }
}
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Displacement {
    pub noise: Noise,
    /// Total displacement span in local pixels.
    pub scale: Value,
}
impl Displacement {
    pub(crate) fn field(&self) -> Result<sk::ImageFilter> {
        sk::image_filters::shader(self.noise.shader()?, None).context("invalid displacement noise")
    }
    pub(crate) fn filter(
        &self,
        t: Sample,
        field: &sk::ImageFilter,
    ) -> Result<Option<sk::ImageFilter>> {
        let scale = self.scale.checked(t, "displacement.scale", &crate::scene::SIGNED)?;
        if scale == 0. {
            return Ok(None);
        }
        sk::image_filters::displacement_map(
            (sk::ColorChannel::R, sk::ColorChannel::G),
            scale,
            field.clone(),
            None,
            None,
        )
        .context("invalid displacement filter")
        .map(Some)
    }
}
