use std::{collections::HashSet, ops::RangeInclusive, path::Path};

use anyhow::{Context, Result, ensure};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::media::{Audio, validate_audio};
use crate::validation::{
    MAX_FPS, MAX_PIXELS, MAX_SIDE, TIME_EPSILON, local_file, nonnegative, not_blank, positive,
};
use crate::{
    animation::{ColorTrack, Ink, Spring},
    expression::Expression,
};

const NO_NUL_PATTERN: &str = "^[^\\u0000]*$";

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    #[serde(default = "default_width")]
    #[schemars(range(min = 2, max = MAX_SIDE), extend("multipleOf" = 2))]
    pub width: u32,
    #[serde(default = "default_height")]
    #[schemars(range(min = 2, max = MAX_SIDE), extend("multipleOf" = 2))]
    pub height: u32,
    #[serde(default = "default_fps")]
    #[schemars(range(min = 1, max = MAX_FPS))]
    pub fps: u32,
    #[schemars(extend("exclusiveMinimum" = 0))]
    pub duration: f64,
    #[serde(default = "default_focal_distance")]
    #[schemars(extend("exclusiveMinimum" = 0))]
    /// Perspective distance in pixels, shared by all layers.
    pub focal_distance: f32,
    #[serde(default = "black")]
    pub background: ColorTrack,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub audio: Vec<Audio>,
}

fn default_width() -> u32 {
    1920
}
fn default_height() -> u32 {
    1080
}
fn default_fps() -> u32 {
    30
}
fn default_focal_distance() -> f32 {
    1200.0
}
fn black() -> ColorTrack {
    ColorTrack::Solid(Ink::Rgba(skia_safe::Color::BLACK))
}
fn white() -> ColorTrack {
    ColorTrack::Solid(Ink::Rgba(skia_safe::Color::WHITE))
}
fn center() -> f32 {
    0.5
}
fn one() -> Value {
    Value::Constant(1.0)
}
fn font_family() -> String {
    "Arial".into()
}
fn font_size() -> Value {
    Value::Constant(48.0)
}
fn transition_duration() -> f64 {
    0.5
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("allOf" = [
    {"if":{"properties":{"kind":{"const":"text"}}},"then":{"required":["text"],"properties":{"text":{"type":"string"}}}},
    {"if":{"properties":{"kind":{"const":"path"}}},"then":{"required":["path"],"properties":{"path":{"type":"string","minLength":1}}}},
    {"if":{"properties":{"kind":{"enum":["image","svg","video"]}}},"then":{"required":["src"],"properties":{"src":{"type":"string","minLength":1}}}},
    {"if":{"properties":{"kind":{"const":"svg"}}},"else":{"properties":{"elements":{"maxItems":0}}}},
    {"if":{"properties":{"kind":{"const":"path"}}},"else":{"properties":{"morph":{"type":"null"},"reveal":{"type":"null"}}}},
    {"if":{"properties":{"kind":{"const":"group"}}},"else":{"properties":{"children":{"maxItems":0}}}}
]))]
pub struct Node {
    pub id: Option<String>,
    pub kind: Kind,
    /// Repetition scope supplied by Director: [zero-based index, count].
    pub instance: Option<[u32; 2]>,
    /// A local node whose alpha clips this layer.
    pub mask: Option<Box<Node>>,
    #[serde(default)]
    pub blend: Blend,
    #[serde(default)]
    pub children: Vec<Node>,
    #[serde(default)]
    #[schemars(range(min = 0))]
    /// Seconds from the parent start. The end is exclusive.
    pub start: f64,
    pub duration: Option<f64>,
    #[serde(default)]
    pub x: Value,
    #[serde(default)]
    pub y: Value,
    pub width: Option<Value>,
    pub height: Option<Value>,
    #[serde(default = "one")]
    pub scale: Value,
    #[serde(default)]
    /// Clockwise degrees around the normalized anchor.
    pub rotation: Value,
    #[serde(default)]
    /// Degrees about the X axis. Positive angles bring the bottom edge forward.
    pub tilt_x: Value,
    #[serde(default)]
    /// Degrees about the Y axis. Positive angles bring the left edge forward.
    pub tilt_y: Value,
    #[serde(default)]
    /// Depth in pixels toward the viewer. Siblings still paint in document order.
    pub z: Value,
    #[serde(default = "one")]
    pub opacity: Value,
    #[serde(default = "center")]
    #[schemars(range(min = 0, max = 1))]
    pub anchor_x: f32,
    #[serde(default = "center")]
    #[schemars(range(min = 0, max = 1))]
    pub anchor_y: f32,
    #[serde(default = "white")]
    pub fill: ColorTrack,
    pub gradient: Option<Gradient>,
    pub stroke: Option<ColorTrack>,
    #[serde(default)]
    #[schemars(range(min = 0))]
    pub stroke_width: f32,
    #[serde(default)]
    pub radius: Value,
    #[serde(default)]
    pub blur: Value,
    #[serde(default)]
    pub clip: bool,
    #[serde(default)]
    pub layout: Layout,
    #[serde(default)]
    #[schemars(range(min = 0))]
    pub gap: f32,
    #[serde(default)]
    #[schemars(range(min = 0))]
    pub padding: f32,
    #[serde(default)]
    pub align: Align,
    #[serde(default)]
    pub justify: Align,
    pub text: Option<String>,
    #[serde(default = "font_family")]
    #[schemars(extend("pattern" = NO_NUL_PATTERN))]
    pub font: String,
    #[serde(default = "font_size")]
    pub font_size: Value,
    #[serde(default)]
    pub bold: bool,
    /// Local asset path relative to the scene file.
    pub src: Option<String>,
    #[serde(default)]
    #[schemars(range(min = 0))]
    pub trim: f64,
    #[schemars(extend("pattern" = NO_NUL_PATTERN))]
    pub path: Option<String>,
    /// The anchor follows this route relative to the layout origin. Unsized paths use their own bounds.
    pub motion_path: Option<crate::paths::MotionPath>,
    pub morph: Option<crate::paths::Morph>,
    /// Visible path-length fraction. Use a transparent fill for a stroke reveal.
    pub reveal: Option<Value>,
    #[serde(default)]
    pub elements: Vec<crate::svg::Element>,
    pub enter: Option<Transition>,
    pub exit: Option<Transition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Group,
    Rectangle,
    Ellipse,
    Path,
    Text,
    Image,
    Video,
    Svg,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Blend {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Add,
    Difference,
    DestinationIn,
}
impl Blend {
    pub(crate) fn skia(self) -> skia_safe::BlendMode {
        use skia_safe::BlendMode as B;
        match self {
            Self::Normal => B::SrcOver,
            Self::Multiply => B::Multiply,
            Self::Screen => B::Screen,
            Self::Overlay => B::Overlay,
            Self::Add => B::Plus,
            Self::Difference => B::Difference,
            Self::DestinationIn => B::DstIn,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    #[default]
    Free,
    Row,
    Column,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Gradient {
    pub from: ColorTrack,
    pub to: ColorTrack,
    #[serde(default)]
    pub angle: Value,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub kind: Effect,
    #[serde(default = "transition_duration")]
    #[schemars(extend("exclusiveMinimum" = 0))]
    pub duration: f64,
}

impl Transition {
    pub(crate) fn validate(&self, available: Option<f64>) -> Result<()> {
        positive(self.duration, "transition duration")?;
        if let Some(limit) = available {
            ensure!(
                self.duration <= limit + TIME_EPSILON,
                "transition duration exceeds {limit} seconds"
            );
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Fade,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    Wipe,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Value {
    Constant(f32),
    /// Arithmetic starting with =. Variables are time, duration, progress, index, count, width, height, PI and TAU.
    Expression(#[schemars(extend("pattern"="^=", "maxLength"=1024))] Expression),
    Spring(Spring),
    Keyframes(#[schemars(length(min = 1))] Vec<Keyframe>),
}

impl Default for Value {
    fn default() -> Self {
        Self::Constant(0.0)
    }
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Keyframe {
    #[schemars(range(min = 0))]
    /// Seconds from this node’s start, strictly increasing.
    pub time: f64,
    pub value: f32,
    #[serde(default)]
    /// Curve leading from this keyframe to the next.
    pub easing: Easing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    Spring,
    Step,
}

impl Easing {
    pub(crate) fn sample(self, t: f64) -> f64 {
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t,
            Self::EaseOut => t * (2.0 - t),
            Self::EaseInOut => t * t * (3.0 - 2.0 * t),
            Self::Spring => 1.0 - (1.0 - t).powi(3) * (10.0 * t).cos(),
            Self::Step => 0.0,
        }
    }
}

// Carry the clock's original precision into nested clips. Subtracting a
// large start time can leave a small local time with a much larger error.
#[derive(Clone, Copy)]
pub(crate) struct Sample {
    pub seconds: f64,
    tolerance: f64,
    pub duration: f64,
    pub canvas: (u32, u32),
    pub instance: [u32; 2],
}

impl Sample {
    pub fn new(seconds: f64) -> Self {
        Self {
            seconds,
            duration: 1.,
            canvas: (1, 1),
            instance: [0, 1],
            tolerance: 8.0 * f64::EPSILON * seconds.abs(),
        }
    }

    pub fn reached(self, boundary: f64) -> bool {
        self.seconds >= boundary || boundary - self.seconds <= self.tolerance
    }

    pub fn frame(self, fps: u32) -> u32 {
        let frames = self.seconds * f64::from(fps);
        let nearest = frames.round();
        if (frames - nearest).abs() <= self.tolerance * f64::from(fps) {
            nearest as u32
        } else {
            frames.floor() as u32
        }
    }
}

// The selector binds each preset name and range to its actual scene field.
type Property = (
    &'static str,
    RangeInclusive<f32>,
    fn(&Node) -> Option<&Value>,
);
// Beyond 2^24, adjacent pixel coordinates are indistinguishable in Skia's f32 geometry.
pub(crate) const MAX_COORDINATE: f32 = (1 << 24) as f32;
const SIGNED: RangeInclusive<f32> = -MAX_COORDINATE..=MAX_COORDINATE;
const NONNEGATIVE: RangeInclusive<f32> = 0.0..=MAX_COORDINATE;
pub(crate) const UNBOUNDED: &RangeInclusive<f32> = &(f32::MIN..=f32::MAX);
/// An animated number: its SVG target or "", its name, the range of a constant and the value.
pub(crate) type Track<'a> = (&'a str, &'static str, &'a RangeInclusive<f32>, &'a Value);

fn check_track((owner, name, range, value): &Track, t: Sample) -> Result<f32> {
    let space = if owner.is_empty() { "" } else { " " };
    value.checked(t, format_args!("{owner}{space}{name}"), range)
}
pub(crate) const PROPERTIES: &[Property] = &[
    ("x", SIGNED, |n| Some(&n.x)),
    ("y", SIGNED, |n| Some(&n.y)),
    ("width", NONNEGATIVE, |n| n.width.as_ref()),
    ("height", NONNEGATIVE, |n| n.height.as_ref()),
    ("rotation", f32::MIN..=f32::MAX, |n| Some(&n.rotation)),
    ("tilt_x", f32::MIN..=f32::MAX, |n| Some(&n.tilt_x)),
    ("tilt_y", f32::MIN..=f32::MAX, |n| Some(&n.tilt_y)),
    ("z", SIGNED, |n| Some(&n.z)),
    ("scale", NONNEGATIVE, |n| Some(&n.scale)),
    ("opacity", 0.0..=1.0, |n| Some(&n.opacity)),
    ("radius", NONNEGATIVE, |n| Some(&n.radius)),
    ("blur", NONNEGATIVE, |n| Some(&n.blur)),
    ("font_size", f32::MIN_POSITIVE..=MAX_COORDINATE, |n| {
        Some(&n.font_size)
    }),
];

pub(crate) fn property_range(name: &str) -> Result<&'static RangeInclusive<f32>> {
    PROPERTIES
        .iter()
        .find(|p| p.0 == name)
        .map(|p| &p.1)
        .with_context(|| format!("unsupported motion property {name:?}"))
}

impl Value {
    pub(crate) fn maximum(&self, fallback: f32) -> f32 {
        match self {
            Self::Constant(v) => *v,
            Self::Expression(_) => fallback,
            Self::Spring(s) => s.from.max(s.to),
            Self::Keyframes(keys) => keys.iter().map(|k| k.value).fold(0., f32::max),
        }
    }

    pub fn at(&self, t: f64) -> f32 {
        self.sample(Sample::new(t))
    }

    /// Whether validity can change between frames of one node.
    pub(crate) fn timed(&self) -> bool {
        match self {
            Self::Expression(e) => e.timed(),
            Self::Spring(_) => true,
            _ => false,
        }
    }

    /// Sample for drawing. An expression must stay within the range of a
    /// constant. A spring may overshoot it within the coordinate limit.
    pub(crate) fn checked(
        &self,
        t: Sample,
        name: impl std::fmt::Display,
        range: &RangeInclusive<f32>,
    ) -> Result<f32> {
        let x = self.sample(t);
        let valid = match self {
            Self::Expression(_) => range.contains(&x),
            Self::Spring(_) => range.contains(&x) || x.abs() <= MAX_COORDINATE,
            _ => x.is_finite(),
        };
        if let (false, Self::Expression(e)) = (valid, self) {
            e.validate().with_context(|| name.to_string())?;
        }
        ensure!(valid, "invalid {name} value {x} at {}s", t.seconds as f32);
        Ok(x)
    }

    pub(crate) fn unit_sample(&self, time: Sample) -> Result<f32> {
        let x = self.sample(time);
        ensure!(
            x.is_finite(),
            "nonfinite animation value at {}s",
            time.seconds
        );
        Ok(x.clamp(0., 1.))
    }

    pub(crate) fn sample(&self, time: Sample) -> f32 {
        let keys = match self {
            Self::Constant(value) => return *value,
            Self::Expression(e) => return e.sample(time) as f32,
            Self::Spring(s) => return s.sample(time.seconds),
            Self::Keyframes(keys) => keys,
        };
        let right = keys.partition_point(|key| time.reached(key.time));
        if right == 0 {
            return keys.first().map_or(0.0, |key| key.value);
        }
        let a = &keys[right - 1];
        let Some(b) = keys.get(right) else {
            return a.value;
        };
        let progress = a
            .easing
            .sample((time.seconds - a.time).max(0.) / (b.time - a.time));
        (f64::from(a.value) * (1.0 - progress) + f64::from(b.value) * progress) as f32
    }

    pub(crate) fn validate(
        &self,
        duration: f64,
        name: &str,
        range: &RangeInclusive<f32>,
    ) -> Result<()> {
        let check = |v: f32| -> Result<()> {
            ensure!(range.contains(&v), "invalid {name} value {v}");
            Ok(())
        };
        match self {
            Self::Constant(value) => check(*value)?,
            Self::Expression(e) => e.validate().with_context(|| name.to_owned())?,
            Self::Spring(s) => {
                s.validate()?;
                check(s.from)?;
                check(s.to)?;
            }
            Self::Keyframes(keys) => {
                ensure!(!keys.is_empty(), "{name} needs at least one keyframe");
                let mut previous = -1.0;
                for key in keys {
                    ensure!(
                        key.time >= 0.0
                            && key.time <= duration + TIME_EPSILON
                            && key.time > previous,
                        "{name} keyframe times must increase strictly from 0 to {duration}"
                    );
                    check(key.value)?;
                    previous = key.time;
                }
            }
        }
        Ok(())
    }
}
