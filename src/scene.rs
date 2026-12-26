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
    expression::{Expression, Target},
};

const NO_NUL_PATTERN: &str = "^[^\\u0000]*$";

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    /// Core output from compile. Allows internal binding programs in expression fields.
    #[serde(default)]
    pub compiled: bool,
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
    #[serde(default = "normal_speed")]
    pub speed: f64,
    #[serde(default = "default_focal_distance")]
    #[schemars(extend("exclusiveMinimum" = 0))]
    /// Perspective distance in pixels, shared by all layers.
    pub focal_distance: f32,
    #[serde(default = "black")]
    pub background: ColorTrack,
    #[serde(default)]
    pub nodes: Vec<Node>,
    pub camera: Option<Camera>,
    #[serde(default)]
    pub audio: Vec<Audio>,
    #[serde(skip)]
    pub(crate) window: Option<std::ops::Range<u32>>,
    #[serde(skip)]
    pub progress: bool,
    #[serde(skip)]
    pub(crate) segment: bool,
    #[serde(skip)]
    pub(crate) plan: Option<std::sync::Arc<crate::director::Plan>>,
}

pub(crate) fn normal_speed() -> f64 {
    1.
}
pub(crate) fn default_width() -> u32 {
    1920
}
pub(crate) fn default_height() -> u32 {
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
pub(crate) fn center() -> f32 {
    0.5
}
pub(crate) fn one() -> Value {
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

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("allOf" = [
    {"if":{"properties":{"release":{"type":"object"}},"required":["release"]},"then":{"properties":{"ballistic":{"type":"null"},"follow":{"type":"null"},"motion_path":{"type":"null"}}}},
    {"if":{"properties":{"follow":{"type":"object"}},"required":["follow"]},"then":{"properties":{"motion_path":{"type":"null"}}}},
    {"if":{"properties":{"kind":{"const":"text"}}},"then":{"required":["text"],"properties":{"text":{"type":"string"}}}},
    {"if":{"properties":{"kind":{"const":"path"}}},"then":{"required":["path"],"properties":{"path":{"type":"string","minLength":1}}}},
    {"if":{"properties":{"kind":{"enum":["image","svg","video"]}}},"then":{"required":["src"],"properties":{"src":{"type":"string","minLength":1}}}},
    {"if":{"properties":{"kind":{"const":"svg"}}},"else":{"properties":{"elements":{"maxItems":0}}}},
    {"if":{"properties":{"kind":{"enum":["svg","group"]}}},"else":{"properties":{"rig":{"type":"null"}}}},
    {"if":{"properties":{"kind":{"const":"curve"}}},"then":{"required":["curve"],"properties":{"curve":{"type":"object"},"path":{"type":"null"}}},"else":{"properties":{"curve":{"type":"null"}}}},
    {"if":{"properties":{"kind":{"const":"path"}}},"else":{"properties":{"morph":{"type":"null"},"boolean":{"type":"null"}}}},
    {"if":{"properties":{"kind":{"enum":["path","curve"]}}},"else":{"properties":{"reveal":{"type":"null"}}}},
    {"if":{"properties":{"kind":{"const":"group"}}},"else":{"properties":{"children":{"maxItems":0}}}}
]))]
pub struct Node {
    pub id: Option<String>,
    /// Byte length of the scope prefix added by Director to a compiled ID.
    #[serde(default)]
    pub id_prefix: usize,
    pub kind: Kind,
    /// Repetition scope supplied by Director: [zero-based index, count].
    pub instance: Option<[u32; 2]>,
    /// A local node whose alpha clips this layer.
    pub mask: Option<Box<Node>>,
    #[serde(default)]
    pub blend: Blend,
    #[serde(default)]
    pub children: Vec<Node>,
    /// Group camera tracking a direct child.
    pub camera: Option<Camera>,
    #[serde(default)]
    #[schemars(range(min = 0))]
    /// Seconds from the parent start. The end is exclusive.
    pub start: f64,
    pub duration: Option<f64>,
    /// Director sets this on top-level shot groups. Duration stays in authored seconds.
    #[serde(default = "normal_speed")]
    pub speed: f64,
    #[serde(default)]
    /// Position, size and rotation can read sibling bounds, e.g. =ship.centerX or =ship.top-30.
    /// For sibling paths or curves use pathLength(id), pointX(id,t), pointY(id,t),
    /// normalX(id,t), normalY(id,t) and tangentAngle(id,t) in degrees. t is a clamped distance fraction.
    /// nearestU(id,x,y) gives the closest distance fraction. distanceToPath(id,x,y) gives pixels.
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
    #[serde(default)]
    /// Paint order among siblings. Higher values paint later and ties keep document order.
    pub order: Value,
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
    pub stroke_width: Value,
    #[serde(default)]
    pub stroke_cap: crate::paint::Cap,
    #[serde(default)]
    pub stroke_join: crate::paint::Join,
    /// Modulate fill or gradient alpha with seeded fractal noise.
    pub texture: Option<crate::paint::Noise>,
    /// Distort the entire layer before blur.
    pub displacement: Option<Box<crate::paint::Displacement>>,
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
    /// Literal text. {=expr} shows a computed number rounded to an integer and
    /// {=expr:N} keeps N decimals from 0 to 6. Placeholders use this node's clock.
    pub text: Option<Text>,
    #[serde(default = "font_family")]
    #[schemars(extend("pattern" = NO_NUL_PATTERN))]
    pub font: String,
    #[serde(default = "font_size")]
    pub font_size: Value,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub text_align: Align,
    /// Local asset path relative to the scene file.
    pub src: Option<String>,
    #[serde(default)]
    #[schemars(range(min = 0))]
    pub trim: f64,
    #[schemars(extend("pattern" = NO_NUL_PATTERN))]
    pub path: Option<String>,
    /// Combine two static paths before reveal and guide measurement.
    pub boolean: Option<crate::paths::Boolean>,
    pub curve: Option<Box<crate::curve::Curve>>,
    /// The anchor follows this route relative to the layout origin. Unsized paths use their own bounds.
    pub motion_path: Option<crate::paths::MotionPath>,
    pub ballistic: Option<Box<crate::physics::Ballistic>>,
    /// A rigid body among its siblings. Bodies collide with each other and with fixed paths.
    pub body: Option<Box<crate::rigid::Body>>,
    /// Free-layout state stepped from the previous tick. Siblings it reads must hold still.
    pub simulate: Option<Box<crate::physics::Simulate>>,
    /// Free-layout x/y tracks only. Other tracks and children keep their clocks.
    pub release: Option<Box<crate::physics::Release>>,
    /// Overlay pinned by its anchor to a sibling. x/y offset it in parent pixels.
    /// Hidden while the target is inactive or collapsed. A transparent guide still works.
    pub follow: Option<crate::paths::Follow>,
    pub morph: Option<crate::paths::Morph>,
    pub deform: Option<Box<crate::paths::Deform>>,
    /// Visible path-length fraction. Use a transparent fill for a stroke reveal.
    pub reveal: Option<Value>,
    #[serde(default)]
    pub elements: Vec<crate::svg::Element>,
    /// Skeleton of an SVG in root user units, or of a group in its local pixels.
    pub rig: Option<Box<crate::rig::Rig>>,
    /// Follow a bone of the parent group's rig, about this node's anchor.
    pub attach: Option<Box<crate::constraints::Attach>>,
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
    Curve,
    Text,
    Image,
    Video,
    Svg,
}

crate::paint::skia_enum!(#[derive(Serialize)] Blend => skia_safe::BlendMode {
    Normal => SrcOver, Multiply => Multiply, Screen => Screen, Overlay => Overlay,
    Add => Plus, Difference => Difference, DestinationIn => DstIn,
});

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

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Gradient {
    pub from: ColorTrack,
    pub to: ColorTrack,
    #[serde(default)]
    pub angle: Value,
    /// If supplied, use radial geometry instead of the linear angle.
    pub radial: Option<crate::paint::Radial>,
    #[serde(default)]
    pub stops: Vec<crate::paint::Stop>,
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

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Value {
    Constant(f32),
    /// Arithmetic starting with =. Variables are time, duration, progress, index, count, width, height, PI and TAU.
    /// bounceTime is seconds since the latest contact of the nearest ballistic.floor, negative before the first.
    /// nth(i,v0,v1,...) picks a value by floored index. Functions include asin(x), acos(x), exp(x), log(x) (natural), lerp(a,b,t), clamp(x,lo,hi),
    /// map(x,in0,in1,out0,out1), smoothstep(lo,hi,x) and deterministic random(seed) in [0,1) or random(seed,lo,hi).
    /// Use length(x,y), dot(x,y,a,b), cross(x,y,a,b), distance(x,y,a,b) and angle(x,y,a,b) in degrees from (x,y) to (a,b).
    Expression(#[schemars(extend("pattern"="^=", "maxLength"=16384))] Expression),
    Spring(Spring),
    Keyframes(#[schemars(length(min = 1))] Vec<Keyframe>),
}

impl Default for Value {
    fn default() -> Self {
        Self::Constant(0.0)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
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

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(from = "String")]
#[schemars(with = "String")]
pub struct Text {
    source: String,
    /// Literal text before each placeholder, its value and decimal places.
    parts: Vec<(String, Value, usize)>,
    tail: String,
    error: Option<String>,
}

impl std::ops::Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        &self.source
    }
}

impl From<String> for Text {
    fn from(source: String) -> Self {
        let (mut parts, mut error) = (Vec::new(), None);
        let mut rest = source.as_str();
        while let Some((literal, tail)) = rest.split_once("{=") {
            let Some((body, after)) = tail.split_once('}') else {
                error = Some(format!("unclosed placeholder in {source:?}"));
                break;
            };
            let (formula, digits) = match body.rsplit_once(':') {
                Some((f, n)) => (f, n.parse().ok().filter(|n| *n <= 6)),
                None => (body, Some(0)),
            };
            let value = Expression::try_from(format!("={formula}"));
            let (Some(digits), Ok(value)) = (digits, value) else {
                let shown = format!("{{={body}}}");
                error = Some(format!("placeholder {shown:?} needs decimals from 0 to 6"));
                break;
            };
            parts.push((literal.to_owned(), Value::Expression(value), digits));
            rest = after;
        }
        let tail = rest.to_owned();
        Self { source, parts, tail, error }
    }
}

impl Text {
    /// The displayed string. Text without placeholders is unchanged.
    pub(crate) fn at(&self, t: Sample) -> Result<std::borrow::Cow<'_, str>> {
        if self.parts.is_empty() {
            return Ok(self.source.as_str().into());
        }
        let mut out = String::new();
        for (literal, value, digits) in &self.parts {
            let x = value.precise(t);
            ensure!(x.is_finite(), "invalid text value {x} at {}s", t.seconds as f32);
            let scale = 10_f64.powi(*digits as i32);
            // Round half away from zero and never show -0.
            out += &format!("{literal}{:.*}", digits, (x * scale).round() / scale + 0.);
        }
        out += &self.tail;
        Ok(out.into())
    }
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
    pub u: f64,
    pub source: skia_safe::Point,
    pub guide: crate::curve::Basis,
    pub side: f64,
    pub seconds: f64,
    pub speed: f64,
    pub viewport: (f32, f32),
    tolerance: f64,
    pub duration: f64,
    pub canvas: (u32, u32),
    pub instance: [u32; 2],
    pub bounce: Option<crate::physics::Contact>,
    pub state: [f64; 8],
}

impl Sample {
    pub fn new(seconds: f64) -> Self {
        let unset = skia_safe::Point::new(f32::NAN, f32::NAN);
        Self {
            u: 0.,
            source: unset,
            guide: crate::curve::Basis { origin: unset, tangent: unset, length: f64::NAN },
            side: 0.,
            seconds,
            speed: 1.,
            viewport: (f32::NAN, f32::NAN),
            duration: 1.,
            canvas: (1, 1),
            instance: [0, 1],
            bounce: None,
            state: [f64::NAN; 8],
            tolerance: 8.0 * f64::EPSILON * seconds.abs(),
        }
    }

    pub(crate) fn at(self, seconds: f64) -> Self {
        Self { seconds, ..self }
    }

    pub fn reached(self, boundary: f64) -> bool {
        self.seconds >= boundary || boundary - self.seconds <= self.tolerance
    }

    pub fn playback_frame(mut self, fps: u32) -> u32 {
        self.seconds /= self.speed;
        self.tolerance /= self.speed;
        self.frame(fps)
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
type Property = (&'static str, RangeInclusive<f32>, fn(&Node) -> Option<&Value>);
// Beyond 2^24, adjacent pixel coordinates are indistinguishable in Skia's f32 geometry.
pub(crate) const MAX_COORDINATE: f32 = (1 << 24) as f32;
pub(crate) const SIGNED: RangeInclusive<f32> = -MAX_COORDINATE..=MAX_COORDINATE;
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
    ("order", SIGNED, |n| Some(&n.order)),
    ("scale", NONNEGATIVE, |n| Some(&n.scale)),
    ("opacity", 0.0..=1.0, |n| Some(&n.opacity)),
    ("radius", NONNEGATIVE, |n| Some(&n.radius)),
    ("stroke_width", NONNEGATIVE, |n| Some(&n.stroke_width)),
    ("blur", NONNEGATIVE, |n| Some(&n.blur)),
    ("font_size", f32::MIN_POSITIVE..=MAX_COORDINATE, |n| Some(&n.font_size)),
];

pub(crate) fn property_range(name: &str) -> Result<&'static RangeInclusive<f32>> {
    PROPERTIES
        .iter()
        .find(|p| p.0 == name)
        .map(|p| &p.1)
        .with_context(|| format!("unsupported motion property {name:?}"))
}

impl Value {
    pub(crate) fn targets(&self) -> &[Target] {
        match self {
            Self::Expression(e) => e.targets(),
            _ => &[],
        }
    }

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
            Self::Expression(e) => e.timed() && e.targets().is_empty(),
            Self::Spring(_) => true,
            _ => false,
        }
    }

    pub(crate) fn varies(&self) -> bool {
        match self {
            Self::Expression(e) => e.timed(),
            Self::Keyframes(k) => k.windows(2).any(|p| p[0].value != p[1].value),
            Self::Spring(s) => s.from != s.to || s.spring.velocity != 0.,
            Self::Constant(_) => false,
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
            e.validate().and_then(|_| e.scoped(&t)).with_context(|| name.to_string())?;
        }
        ensure!(valid, "invalid {name} value {x} at {}s", t.seconds as f32);
        Ok(x)
    }

    pub(crate) fn unit_sample(&self, time: Sample) -> Result<f32> {
        let x = self.sample(time);
        ensure!(x.is_finite(), "nonfinite animation value at {}s", time.seconds);
        Ok(x.clamp(0., 1.))
    }

    pub(crate) fn sample(&self, time: Sample) -> f32 {
        self.precise(time) as f32
    }
    pub(crate) fn precise(&self, time: Sample) -> f64 {
        let keys = match self {
            Self::Constant(value) => return f64::from(*value),
            Self::Expression(e) => return e.sample(time),
            Self::Spring(s) => return s.sample(time.seconds).into(),
            Self::Keyframes(keys) => keys,
        };
        let right = keys.partition_point(|key| time.reached(key.time));
        if right == 0 {
            return keys.first().map_or(0.0, |key| key.value.into());
        }
        let a = &keys[right - 1];
        let Some(b) = keys.get(right) else {
            return a.value.into();
        };
        let progress = a.easing.sample((time.seconds - a.time).max(0.) / (b.time - a.time));
        f64::from(a.value) * (1.0 - progress) + f64::from(b.value) * progress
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

impl Scene {
    pub fn playback_duration(&self) -> f64 {
        self.duration / self.speed
    }
    pub(crate) fn clock(&self, seconds: f64) -> Sample {
        Sample {
            duration: self.duration,
            canvas: (self.width, self.height),
            speed: self.speed,
            ..Sample::new(seconds * self.speed)
        }
    }
    // The renderer's clock on every frame that draws the last node of a chain.
    fn samples<'a>(&'a self, chain: &'a [&'a Node]) -> impl Iterator<Item = (u32, Sample)> + 'a {
        let fps = f64::from(self.fps);
        let (mut start, mut end, mut rate) = (0., self.playback_duration(), self.speed);
        for node in chain {
            start += node.start / rate;
            rate *= node.speed;
            end = node.duration.map_or(end, |d| end.min(start + d / rate));
        }
        let first = ((start * fps) as u32).saturating_sub(1);
        let last = ((end * fps).ceil() as u32).saturating_add(1);
        let window = self.output_frames();
        (first.max(window.start)..last.min(window.end)).filter_map(move |i| {
            let mut local = self.clock(f64::from(i) / fps);
            for node in chain {
                local = node.local_sample(local)?;
            }
            Some((i, local))
        })
    }

    /// Output covers [from, to) in seconds. The scene clock stays absolute.
    pub fn select(&mut self, from: f64, to: f64) -> Result<()> {
        ensure!(
            0. <= from && from < to && to <= self.playback_duration(),
            "invalid render interval"
        );
        let boundary = |t: f64| {
            let x = t * f64::from(self.fps);
            let floor = x.floor() as u32;
            if Sample::new(f64::from(floor) / f64::from(self.fps)).reached(t) {
                floor
            } else {
                floor.saturating_add(1)
            }
        };
        let range = boundary(from)..boundary(to).min(self.frames());
        ensure!(!range.is_empty(), "interval contains no frames");
        self.window = Some(range);
        Ok(())
    }

    pub fn output_frames(&self) -> std::ops::Range<u32> {
        self.window.clone().unwrap_or_else(|| 0..self.frames())
    }

    pub(crate) fn shots(&self) -> std::ops::Range<usize> {
        let Some(r) = &self.window else {
            return 0..self.nodes.len();
        };
        let at = |i| self.active(self.clock(f64::from(i) / f64::from(self.fps)));
        at(r.start).start..at(r.end - 1).end
    }

    pub(crate) fn report(&self, i: u32) {
        if self.progress {
            let range = self.output_frames();
            let done = i - range.start + 1;
            if done == 1 || done.is_multiple_of(self.fps) || i + 1 == range.end {
                eprintln!("{}", serde_json::json!({"rendered":done,"total":range.len()}));
            }
        }
    }

    pub fn frames(&self) -> u32 {
        let frames = self.playback_duration() * f64::from(self.fps);
        // Round only floating-point noise at a frame boundary.
        let nearest = frames.round();
        if nearest > 0. && (frames - nearest).abs() <= 4. * f64::EPSILON * frames {
            nearest as u32
        } else {
            frames.ceil() as u32
        }
    }

    pub fn validate(&self, base: &Path) -> Result<()> {
        self.inspect(base, false)
    }

    /// Validate, then sample computed values on every frame, as an export draws them.
    pub fn validate_frames(&self, base: &Path) -> Result<()> {
        // An empty or invalid range has no frames to check.
        self.inspect(base, false)?;
        let range = self.output_frames();
        let size = range.len().div_ceil(crate::media::workers(0)).max(8);
        std::thread::scope(|scope| {
            let mut parts = Vec::new();
            for start in range.clone().step_by(size) {
                let mut part = self.clone();
                part.window = Some(start..range.end.min(start.saturating_add(size as u32)));
                parts.push(scope.spawn(move || part.inspect(base, true)));
            }
            // Report the earliest part that fails.
            parts.into_iter().try_for_each(|part| part.join().unwrap())
        })
    }
    pub(crate) fn shot(&self, i: usize, base: &Path, frames: bool) -> Result<Node> {
        let mut root = self.nodes[i].clone();
        root.children =
            self.plan.as_ref().unwrap().load(i, base).with_context(|| format!("sequence[{i}]"))?;
        self.validate_nodes(base, frames, std::slice::from_ref(&root))
            .with_context(|| format!("sequence[{i}]"))?;
        Ok(root)
    }
    pub(crate) fn active(&self, t: Sample) -> std::ops::Range<usize> {
        let end = self.nodes.partition_point(|n| t.reached(n.start));
        let first = self.nodes[..end].partition_point(|n| n.local_sample(t).is_none());
        first..end
    }

    fn inspect(&self, base: &Path, frames: bool) -> Result<()> {
        ensure!(
            [self.width, self.height]
                .into_iter()
                .all(|side| (2..=MAX_SIDE).contains(&side) && side.is_multiple_of(2)),
            "width and height must be even numbers between 2 and {MAX_SIDE}"
        );
        ensure!(self.width * self.height <= MAX_PIXELS, "canvas area exceeds {MAX_PIXELS} pixels");
        ensure!((1..=MAX_FPS).contains(&self.fps), "fps must be between 1 and {MAX_FPS}");
        positive(self.speed, "speed")?;
        ensure!(
            self.playback_duration() > 0.0
                && self.playback_duration() * f64::from(self.fps) <= f64::from(u32::MAX),
            "duration must be positive and fit within the frame limit"
        );
        positive(self.focal_distance, "focal_distance")?;
        if let Some(c) = &self.camera {
            c.validate(self.duration)?;
        }
        self.background.validate(self.clock(0.)).context("background")?;
        if frames && self.background.timed() {
            for (frame, t) in self.samples(&[]) {
                self.background.sample(t).with_context(|| format!("background: frame {frame}"))?;
            }
        }
        for (i, audio) in self.audio.iter().enumerate() {
            validate_audio(audio, base, self).with_context(|| format!("audio[{i}]"))?;
        }
        if self.plan.is_some() {
            for i in self.shots() {
                self.shot(i, base, frames)?;
            }
            return Ok(());
        }
        self.validate_nodes(base, frames, &self.nodes)
    }
    pub(crate) fn validate_nodes(&self, base: &Path, frames: bool, nodes: &[Node]) -> Result<()> {
        check_links(nodes, self.camera.as_ref(), None)?;
        ensure!(nodes.iter().all(|n| n.attach.is_none()), "attach requires a parent group rig");
        let mut pass = Pass { ids: HashSet::new(), chain: Vec::new(), frames };
        let size = (self.width as f32, self.height as f32);
        for (i, node) in nodes.iter().enumerate() {
            node.validate(self, base, self.clock(0.), size, &mut pass)
                .with_context(|| format!("nodes[{i}]"))?;
        }
        if frames && (self.camera.is_some() || nodes.iter().any(Node::needs_geometry_pass)) {
            // A deferred shot must only visit its own interval, including overlaps.
            let root = self.plan.as_ref().map(|_| &nodes[0]);
            let chain = root.as_slice();
            crate::render::check_geometry(self, base, nodes, self.samples(chain).map(|(i, _)| i))?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    /// Center this direct child's transformed bounds in the viewport.
    pub follow: Option<String>,
    pub x: Option<Value>,
    pub y: Option<Value>,
    #[serde(default = "one")]
    pub zoom: Value,
}
impl Camera {
    fn validate(&self, duration: f64) -> Result<()> {
        if let Some(id) = &self.follow {
            not_blank(id, "camera.follow")?;
            ensure!(self.x.is_none() && self.y.is_none(), "choose camera.follow or x/y");
        }
        for v in self.x.iter().chain(&self.y) {
            v.validate(duration, "camera center", &SIGNED)?;
        }
        self.zoom.validate(duration, "camera zoom", &(f32::MIN_POSITIVE..=MAX_COORDINATE))
    }
}

// Indices always refer to authored siblings, even during pruned geometry checks.
#[derive(Clone, Default)]
pub(crate) struct Links {
    pub watched: bool,
    pub guiding: bool,
    pub guide: Option<usize>,
    pub paths: Vec<usize>,
}

pub(crate) fn check_links(
    nodes: &[Node],
    camera: Option<&Camera>,
    parent: Option<(&[&Node], f64)>,
) -> Result<(Vec<usize>, Vec<Links>)> {
    let mut links = vec![Links::default(); nodes.len()];

    if camera.is_none()
        && !nodes.iter().any(|n| n.references().next().is_some() || n.guide().is_some())
    {
        return Ok((Vec::new(), links));
    }
    let mut ids = std::collections::HashMap::new();
    let mut full = std::collections::HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if let (Some(key), Some(id)) = (&n.id, n.local_id()) {
            ids.entry(id).and_modify(|v| *v = None).or_insert(Some(i));
            full.insert(key.as_str(), i);
        }
    }
    let lookup = |id: &str, path: bool| -> Result<usize> {
        let i = ids
            .get(id)
            .copied()
            .flatten()
            .with_context(|| format!("spatial target {id:?} must be a unique sibling"))?;
        ensure!(
            !path || matches!(nodes[i].kind, Kind::Path | Kind::Curve),
            "{id:?} must be a sibling path or curve"
        );
        Ok(i)
    };
    if let Some(id) = camera.and_then(|c| c.follow.as_deref()) {
        lookup(id, false)?;
    }
    let mut deps = vec![vec![]; nodes.len()];
    let mut stationary = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        let mut read = |id: &str, path: bool| -> Result<usize> {
            let j = lookup(id, path)?;
            links[j].watched = true;
            if path {
                links[i].paths.push(j);
            }
            Ok(j)
        };
        for (id, path) in n.layer_references().chain(n.rig_references()) {
            deps[i].push(read(id, path)?);
        }
        if let Some(s) = &n.simulate {
            for (id, path) in s.step.values().flat_map(Value::targets) {
                stationary.push(lookup(id, *path)?);
            }
        }
        // SVG elements deform at paint time, independently of their enclosing box.
        for d in n.elements.iter().filter_map(|e| e.deform.as_ref()) {
            for (id, path) in d.references() {
                read(id, path)?;
            }
        }
        if let Some(id) = n.guide() {
            let j = full
                .get(id)
                .copied()
                .filter(|&j| matches!(nodes[j].kind, Kind::Path | Kind::Curve))
                .with_context(|| {
                    format!("node {i}: follow target {id:?} must be a sibling path or curve")
                })?;
            deps[i].push(j);
            links[j].guiding = true;
            links[i].guide = Some(j);
        }
    }

    // A step replays against one snapshot, including indirect inputs such as a guide.
    // A static node can also move when it inherits an animated size or its row reflows.
    let (ancestors, duration) = parent.unwrap_or_default();
    let size_changes = |axis: fn(&Node) -> &Option<Value>| {
        ancestors
            .iter()
            .rev()
            .find_map(|p| axis(p).as_ref())
            .is_some_and(|v| v.varies() || !v.targets().is_empty())
    };
    let (width, height) = (size_changes(|p| &p.width), size_changes(|p| &p.height));
    let reflows = !stationary.is_empty()
        && ancestors.last().is_some_and(|p| p.layout != Layout::Free)
        && (width
            || height
            || nodes.iter().any(|n| {
                n.in_flow()
                    && (n.start > 0. || n.duration.is_some_and(|d| d < duration) || n.resizes())
            }));
    let mut seen = HashSet::new();
    while let Some(i) = stationary.pop() {
        if seen.insert(i) {
            let n = &nodes[i];
            let inherited = width && n.width.is_none() || height && n.height.is_none();
            ensure!(
                !(n.moving() || inherited || reflows && n.in_flow()),
                "simulate.step requires stationary siblings, node {i} ({}) can move",
                n.local_id().unwrap_or("?")
            );
            stationary.extend(&deps[i]);
        }
    }
    // Walk iteratively so long chains don't consume the call stack.
    let mut state = vec![0; nodes.len()];
    let mut stack = vec![];
    let mut order = Vec::with_capacity(nodes.len());
    for root in 0..nodes.len() {
        if state[root] != 0 {
            continue;
        }
        stack.push(root);
        while let Some(&i) = stack.last() {
            state[i] = 1;
            match deps[i].pop() {
                Some(j) if state[j] == 0 => stack.push(j),
                Some(j) if state[j] == 1 => {
                    let names = stack
                        .iter()
                        .copied()
                        .skip_while(|&k| k != j)
                        .chain([j])
                        .map(|k| nodes[k].id.as_deref().unwrap_or("?"))
                        .collect::<Vec<_>>();
                    anyhow::bail!("spatial dependency cycle: {}", names.join(" -> "));
                }
                Some(_) => (),
                None => {
                    state[i] = 2;
                    order.push(i);
                    stack.pop();
                }
            }
        }
    }
    Ok((order, links))
}

/// State shared by one validation pass.
struct Pass<'a> {
    ids: HashSet<&'a str>,
    /// The node being validated and its ancestors, which define its clock.
    chain: Vec<&'a Node>,
    /// Sample computed values on every frame instead of only at time 0.
    frames: bool,
}

pub(crate) fn inner_size((w, h): (f32, f32), padding: f32) -> (f32, f32) {
    ((w - 2. * padding).max(0.), (h - 2. * padding).max(0.))
}

impl Node {
    fn in_flow(&self) -> bool {
        !self.overlay() && self.guide().is_none()
    }
    fn resizes(&self) -> bool {
        let auto_text = self.kind == Kind::Text && (self.width.is_none() || self.height.is_none());
        self.width.iter().chain(&self.height).any(Value::varies)
            || auto_text
                && (self.font_size.varies()
                    || self.text.iter().any(|t| t.parts.iter().any(|p| p.1.varies())))
    }

    // Step rules read the full geometry, independent of paint, opacity or reveal.
    fn moving(&self) -> bool {
        let pose =
            [&self.x, &self.y, &self.rotation, &self.scale, &self.tilt_x, &self.tilt_y, &self.z];
        let slide = |t: &Transition| !matches!(t.kind, Effect::Fade | Effect::Wipe);
        pose.into_iter().any(Value::varies)
            || self.resizes()
            || self.kind == Kind::Rectangle && self.radius.varies()
            || self.enter.iter().chain(&self.exit).any(slide)
            || crate::paths::tracks("", &self.motion_path, &self.morph, &None).any(|t| t.3.varies())
            || self.follow.as_ref().is_some_and(|f| f.progress.varies())
            || self.curve.as_ref().is_some_and(|c| c.timed() || c.rope.is_some())
            || self.deform.iter().any(|d| d.expressions().any(Expression::timed))
            || self.body.as_ref().is_some_and(|b| !b.fixed)
            || self.ballistic.is_some()
            || self.release.is_some()
            || self.rig.iter().any(|r| r.poses.varies() || r.tracks().any(|t| t.3.varies()))
    }

    pub(crate) fn local_id(&self) -> Option<&str> {
        self.id.as_deref()?.get(self.id_prefix..)
    }
    pub(crate) fn deforms(&self) -> impl Iterator<Item = &crate::paths::Deform> {
        self.deform
            .as_deref()
            .into_iter()
            .chain(self.elements.iter().filter_map(|e| e.deform.as_deref()))
    }
    pub(crate) fn references(&self) -> impl Iterator<Item = (&String, bool)> {
        let elements = self.elements.iter().filter_map(|e| e.deform.as_deref());
        self.layer_references()
            .chain(self.rig_references())
            .chain(elements.flat_map(|d| d.references()))
    }
    pub(crate) fn rig_references(&self) -> impl Iterator<Item = (&String, bool)> {
        self.rig.iter().flat_map(|r| r.references()).map(|(id, path)| (id, *path))
    }
    pub(crate) fn layer_references(&self) -> impl Iterator<Item = (&String, bool)> {
        [&self.x, &self.y, &self.rotation]
            .into_iter()
            .chain(&self.width)
            .chain(&self.height)
            .chain(self.simulate.iter().flat_map(|s| s.step.values()))
            .flat_map(Value::targets)
            .chain(self.curve.iter().flat_map(|c| c.targets()))
            .map(|(id, path)| (id, *path))
            .chain(self.deform.iter().flat_map(|d| d.references()))
    }
    pub(crate) fn overlay(&self) -> bool {
        self.simulate.is_some() || self.body.is_some() || self.layer_references().next().is_some()
    }

    pub(crate) fn tilted(&self) -> bool {
        [&self.tilt_x, &self.tilt_y].iter().any(|v| !matches!(v, Value::Constant(0.)))
    }
    pub(crate) fn svg_geometry(&self) -> bool {
        self.deforms().next().is_some()
            || self.rig.is_some()
            || self
                .elements
                .iter()
                .any(|e| e.mesh.is_some() || e.morph.as_ref().is_some_and(|m| !m.also.is_empty()))
    }
    pub(crate) fn needs_geometry_pass(&self) -> bool {
        self.guide().is_some()
            || self.overlay()
            || self.svg_geometry()
            || self.morph.as_ref().is_some_and(|m| !m.also.is_empty())
            || self.camera.is_some()
            || self.tilted()
            || matches!(self.z, Value::Keyframes(_))
            || self.curve.as_ref().is_some_and(|c| c.rope.is_some())
            || self.children.iter().any(Self::needs_geometry_pass)
            || self.mask.as_deref().is_some_and(Self::needs_geometry_pass)
    }
    pub(crate) fn guide(&self) -> Option<&str> {
        self.follow
            .as_ref()
            .map(|f| f.target.as_str())
            .or_else(|| self.curve.as_ref()?.guide.as_deref())
    }
    pub(crate) fn position_time(&self, t: Sample) -> Sample {
        self.release.as_ref().map_or(t, |r| if t.reached(r.at) { t.at(r.at) } else { t })
    }
    pub(crate) fn displacement_at(&self, t: Sample) -> Result<skia_safe::Point> {
        if let Some(r) = &self.release
            && t.reached(r.at)
        {
            return r.flight(self, t)?.offset(t.at((t.seconds - r.at).max(0.)));
        }
        self.ballistic.as_ref().map_or(Ok(skia_safe::Point::default()), |b| b.offset(t))
    }
    fn property_time(&self, t: Sample, owner: &str, name: &str) -> Sample {
        if owner.is_empty() && matches!(name, "x" | "y") { self.position_time(t) } else { t }
    }
    pub(crate) fn check_dynamic(&self, t: Sample) -> Result<()> {
        for (name, range, field) in PROPERTIES {
            if let Some(v @ (Value::Expression(_) | Value::Spring(_))) = field(self)
                && v.targets().is_empty()
            {
                v.checked(self.property_time(t, "", name), name, range)?;
            }
        }
        if let Some(g) = &self.gradient {
            g.angle.checked(t, "gradient angle", UNBOUNDED)?;
        }
        if self.simulate.is_some() {
            for track in self.outer_tracks().filter(|v| v.3.timed()) {
                check_track(&track, t)?;
            }
            for (name, color) in self.timed_colors() {
                color.sample(t).context(name)?;
            }
        }
        Ok(())
    }

    pub(crate) fn size_with(
        &self,
        (w, h): (f32, f32),
        sample: impl Fn(&Value) -> f32,
    ) -> (f32, f32) {
        (
            self.width.as_ref().map_or(w, &sample).max(0.),
            self.height.as_ref().map_or(h, sample).max(0.),
        )
    }

    pub(crate) fn media_path(&self, base: &Path) -> Result<std::path::PathBuf> {
        let src = self.src.as_deref().context("missing src")?;
        not_blank(src, "src")?;
        local_file(&base.join(src))
    }

    pub(crate) fn local_sample(&self, parent: Sample) -> Option<Sample> {
        if !parent.reached(self.start) || parent.reached(parent.duration) {
            return None;
        }
        let duration = self.duration.unwrap_or((parent.duration - self.start) * self.speed);
        let local = Sample {
            seconds: (parent.seconds - self.start).max(0.) * self.speed,
            tolerance: parent.tolerance * self.speed,
            speed: parent.speed * self.speed,
            duration,
            instance: self.instance.unwrap_or(parent.instance),
            ..parent
        };
        (!local.reached(duration)).then(|| self.contact(local))
    }

    // Nested clocks share the floor contact of the nearest ballistic node.
    fn contact(&self, mut t: Sample) -> Sample {
        t.state = [f64::NAN; 8];
        let own = self.ballistic.as_ref().and_then(|b| b.floor_clock(t));
        t.bounce = own.or_else(|| t.bounce.map(|c| c.delay(self.start)));
        t
    }

    // Layout, projection and the camera-plane check must agree on the anchor box.
    pub(crate) fn anchor_box(
        &self,
        (w, h): (f32, f32),
        path: Option<skia_safe::Rect>,
    ) -> skia_safe::Rect {
        let mut rect = skia_safe::Rect::from_wh(w, h);
        if (self.motion_path.is_some() || self.follow.is_some())
            && let Some(bounds) = path
        {
            if self.width.is_none() {
                rect.left = bounds.left;
                rect.right = bounds.right;
            }
            if self.height.is_none() {
                rect.top = bounds.top;
                rect.bottom = bounds.bottom;
            }
        }
        rect
    }

    // Project a plane centered at the anchor. Rotate X then Y, with positive Z
    // toward the viewer. The homogeneous denominator is affine, so its minimum
    // on a rectangle occurs at a corner. Keep at least 1/1024 of the focal distance.
    pub(crate) fn projection(
        &self,
        t: Sample,
        focal: f32,
        (w, h): (f32, f32),
        scale: f32,
    ) -> Result<Option<[f32; 9]>> {
        let (x, y, z) = (self.tilt_x.sample(t), self.tilt_y.sample(t), self.z.sample(t));
        if x == 0. && y == 0. && z == 0. {
            return Ok(None);
        }
        let (sx, cx) = x.to_radians().sin_cos();
        let (sy, cy) = y.to_radians().sin_cos();
        let distance = focal - z;
        let minimum = |slope: f32, extent: f32, anchor: f32| {
            let delta = slope * scale * extent;
            delta.min(0.) - delta * anchor
        };
        let nearest =
            distance + minimum(sy, w, self.anchor_x) + minimum(-sx * cy, h, self.anchor_y);
        ensure!(
            nearest.is_finite() && nearest > 0. && nearest >= focal / 1024.,
            "projection reaches the near plane at {:.4}s, reduce z or tilt, or increase focal_distance",
            t.seconds
        );
        let zoom = focal / distance;
        let (px, py) = (sy / distance, -sx * cy / distance);
        let matrix = [cy * zoom, sx * sy * zoom, 0., 0., cx * zoom, 0., px, py, 1.];
        ensure!(matrix.iter().all(|v| v.is_finite()), "invalid projection");
        Ok(Some(matrix))
    }

    // Path and SVG element tracks, which lie outside the property table.
    fn outer_tracks(&self) -> impl Iterator<Item = Track<'_>> {
        crate::paths::tracks("", &self.motion_path, &self.morph, &self.reveal)
            .chain(self.follow.iter().map(|f| ("", "follow.progress", UNBOUNDED, &f.progress)))
            .chain(self.displacement.iter().map(|d| ("", "displacement.scale", &SIGNED, &d.scale)))
            .chain(self.elements.iter().flat_map(|e| e.tracks()))
            .chain(self.rig.iter().flat_map(|r| r.tracks()))
            .chain(self.attach.iter().flat_map(|a| a.tracks()))
            .chain(
                self.text
                    .iter()
                    .flat_map(|t| t.parts.iter().map(|p| ("", "text", UNBOUNDED, &p.1))),
            )
    }

    fn timed_colors(&self) -> impl Iterator<Item = (&'static str, &ColorTrack)> {
        let gradient = self.gradient.as_ref();
        [
            ("fill", Some(&self.fill)),
            ("stroke", self.stroke.as_ref()),
            ("gradient.from", gradient.map(|g| &g.from)),
            ("gradient.to", gradient.map(|g| &g.to)),
        ]
        .into_iter()
        .chain(
            gradient
                .into_iter()
                .flat_map(|g| g.stops.iter().map(|stop| ("gradient stop", Some(&stop.color)))),
        )
        .filter_map(|(name, color)| Some((name, color.filter(|c| c.timed())?)))
    }

    // Simulated nodes are checked in dependency order after their state has advanced.
    fn sweep(
        &self,
        scene: &Scene,
        chain: &[&Node],
        mut project: impl FnMut(Sample) -> Result<()>,
    ) -> Result<()> {
        let tracks: Vec<Track> = PROPERTIES
            .iter()
            .filter_map(|(name, range, field)| Some(("", *name, range, field(self)?)))
            .chain(self.gradient.as_ref().map(|g| ("", "gradient angle", UNBOUNDED, &g.angle)))
            .chain(self.outer_tracks())
            .filter(|track| track.3.timed())
            .collect();
        let colors: Vec<_> = self.timed_colors().collect();
        let projected = tracks.iter().any(|track| {
            track.0.is_empty()
                && ["tilt_x", "tilt_y", "z", "scale", "width", "height"].contains(&track.1)
        });
        let animated_curve =
            self.curve.as_ref().is_some_and(|c| c.timed() && c.independent() && c.rope.is_none());
        if !animated_curve
            && self.ballistic.is_none()
            && self.release.is_none()
            && tracks.is_empty()
            && colors.is_empty()
        {
            return Ok(());
        }
        for (frame, t) in scene.samples(chain) {
            let mut drawn = || -> Result<()> {
                for track in &tracks {
                    check_track(track, self.property_time(t, track.0, track.1))?;
                }
                for (name, color) in &colors {
                    color.sample(t).context(*name)?;
                }
                self.displacement_at(t)?;
                if projected || animated_curve { project(t) } else { Ok(()) }
            };
            drawn().with_context(|| format!("frame {frame}"))?;
        }
        Ok(())
    }

    fn validate<'a>(
        &'a self,
        scene: &Scene,
        base: &Path,
        parent: Sample,
        available: (f32, f32),
        pass: &mut Pass<'a>,
    ) -> Result<()> {
        let parent_duration = parent.duration;
        if let Some([i, count]) = self.instance {
            ensure!(i < count, "invalid repeat instance");
        }
        if self.id_prefix != 0 {
            ensure!(
                self.id
                    .as_ref()
                    .and_then(|id| id.get(..self.id_prefix))
                    .is_some_and(|s| s.ends_with('.')
                        && s.bytes().all(|c| c.is_ascii_digit() || matches!(c, b':' | b'.')))
                    && self.local_id().is_some_and(|s| !s.trim().is_empty()),
                "invalid compiled id prefix"
            );
        }
        if let Some(id) = &self.id {
            not_blank(id, "id")?;
            ensure!(pass.ids.insert(id), "duplicate node id {id:?}");
        }
        ensure!(
            self.start >= 0.0 && self.start < parent_duration,
            "start must be within parent duration"
        );
        positive(self.speed * scene.speed, "shot speed")?;
        ensure!(
            self.speed == 1.
                || (pass.chain.is_empty()
                    && self.kind == Kind::Group
                    && self.duration.is_some()
                    && self.body.is_none()),
            "speed requires a timed top-level group"
        );
        let duration = self.duration.unwrap_or(parent_duration - self.start);
        if let Some(c) = &self.camera {
            c.validate(duration)?;
        }
        ensure!(
            duration > 0.0 && self.start + duration / self.speed <= parent_duration + TIME_EPSILON,
            "duration must be positive and fit within parent"
        );
        let mut clock = self.contact(Sample {
            duration,
            instance: self.instance.unwrap_or(parent.instance),
            ..parent
        });
        if let Some(s) = &self.simulate {
            clock.state = s.initial(clock)?;
        }
        for (name, transition) in [("enter", &self.enter), ("exit", &self.exit)] {
            if let Some(transition) = transition {
                transition
                    .validate(Some(duration))
                    .with_context(|| format!("{name} transition"))?;
            }
        }
        for (name, range, field) in PROPERTIES {
            if let Some(value) = field(self)
                && (value.targets().is_empty()
                    || !matches!(*name, "x" | "y" | "width" | "height" | "rotation"))
            {
                value.validate(duration, name, range)?;
            }
        }
        ensure!(self.kind == Kind::Group || self.camera.is_none(), "camera requires a group");
        if let Some(r) = &self.release {
            ensure!(
                self.ballistic.is_none()
                    && self.follow.is_none()
                    && self.motion_path.is_none()
                    && self.x.targets().is_empty()
                    && self.y.targets().is_empty()
                    && pass.chain.last().is_none_or(|p| p.layout == Layout::Free),
                "release requires independent x/y tracks in free layout without ballistic or routes"
            );
            r.flight(self, clock)?;
            self.x.checked(clock.at(r.at), "release x", &SIGNED)?;
            self.y.checked(clock.at(r.at), "release y", &SIGNED)?;
        }
        self.check_dynamic(clock)?;
        if let Some(b) = &self.ballistic {
            b.validate(clock)?;
        }
        if let Some(b) = &self.body {
            let free = pass.chain.last().is_none_or(|p| p.layout == Layout::Free);
            b.validate(self, clock.at(0.), parent_duration, free)?;
        }
        for (name, value) in [("anchor_x", self.anchor_x), ("anchor_y", self.anchor_y)] {
            ensure!((0.0..=1.0).contains(&value), "{name} must be between 0 and 1");
        }
        for (name, value) in [("gap", self.gap), ("padding", self.padding)] {
            nonnegative(value, name)?;
            ensure!(value <= MAX_COORDINATE, "{name} exceeds the coordinate limit");
        }
        self.fill.validate(clock).context("fill")?;
        if let Some(stroke) = &self.stroke {
            stroke.validate(clock).context("stroke")?;
        }
        if let Some(gradient) = &self.gradient {
            gradient.validate(clock)?;
        }
        if let Some(noise) = &self.texture {
            ensure!(
                matches!(self.kind, Kind::Rectangle | Kind::Ellipse | Kind::Path | Kind::Curve),
                "texture requires a shape"
            );
            noise.validate()?;
        }
        if let Some(d) = &self.displacement {
            d.noise.validate()?;
            d.scale.validate(duration, "displacement.scale", &SIGNED)?;
        }
        nonnegative(self.trim, "trim")?;
        ensure!(
            self.elements.is_empty() || self.kind == Kind::Svg,
            "elements requires an SVG node"
        );
        ensure!(
            self.rig.is_none() || matches!(self.kind, Kind::Svg | Kind::Group),
            "rig requires an SVG or group node"
        );
        crate::svg::validate(&self.elements, self.rig.as_deref(), duration)?;
        for d in self.deforms() {
            ensure!(
                d.guide.is_some() || d.expressions().next().is_some(),
                "deform needs a guide or expression"
            );
            for e in d.expressions() {
                e.validate_syntax()?;
                e.scoped(&clock)?;
            }
        }
        ensure!(
            (self.kind == Kind::Curve) == self.curve.is_some()
                && !(self.curve.is_some() && self.path.is_some()),
            "curve nodes require curve geometry instead of path"
        );
        ensure!(
            self.kind == Kind::Path
                || (self.morph.is_none() && (self.kind == Kind::Curve || self.reveal.is_none())),
            "morph requires a path, reveal requires a path or curve"
        );
        ensure!(
            self.boolean.is_none() || (self.kind == Kind::Path && self.morph.is_none()),
            "boolean requires a static path without morph"
        );
        if let Some(curve) = &self.curve {
            curve.validate(clock)?;
            ensure!(
                curve.guide.is_none() || (self.follow.is_none() && self.motion_path.is_none()),
                "guided curves cannot also follow a route"
            );
        }
        if let Some(f) = &self.follow {
            not_blank(&f.target, "follow.target")?;
            ensure!(self.motion_path.is_none(), "choose either follow or motion_path");
            f.progress.validate(duration, "follow.progress", &(0.0..=1.0))?;
        }
        crate::paths::validate(duration, &self.motion_path, &self.morph, &self.reveal)?;
        // IK targets that read siblings resolve only while drawing.
        let drawn = |t: &Track| matches!(t.1, "ik.x" | "ik.y") && !t.3.targets().is_empty();
        for track in self.outer_tracks().filter(|t| !drawn(t)) {
            check_track(&track, clock)?;
        }
        match self.kind {
            Kind::Image | Kind::Video | Kind::Svg => {
                self.media_path(base)?;
            }
            Kind::Text => {
                let text = self.text.as_ref().context("missing text")?;
                if let Some(e) = &text.error {
                    anyhow::bail!("text: {e}");
                }
                not_blank(&self.font, "font")?;
            }
            Kind::Path => {
                not_blank(self.path.as_deref().context("missing path")?, "SVG path")?;
            }
            _ => {}
        }
        ensure!(
            self.kind == Kind::Group || self.children.is_empty(),
            "only groups can contain children"
        );
        // Preflight authored poses. Auto text metrics, animated parent sizes and
        // intermediate poses are checked with exact bounds after layout.
        let fallback = if self.kind == Kind::Text { (0., 0.) } else { available };
        let auto_anchor = (self.motion_path.is_some() || self.follow.is_some())
            && (self.width.is_none() || self.height.is_none());
        let mut moving_path = if self.kind == Kind::Path && auto_anchor {
            let path = self.local_path()?;
            Some(crate::paths::Geometry::new(path, self.morph.as_ref(), None, 1.)?)
        } else {
            None
        };
        let mut check = |t: Sample| {
            // Only the geometry pass knows the simulated bounds after tick zero.
            if t.seconds > 0.
                && self.curve.as_ref().is_some_and(|c| c.rope.is_some())
                && auto_anchor
            {
                return Ok(());
            }
            let size = self.size_with(fallback, |v| v.sample(t));
            let path = if let Some(curve) = &self.curve {
                // Spatial curves have no bounds until their sibling inputs resolve.
                if curve.independent() && (curve.rope.is_none() || t.seconds == 0.) {
                    Some(curve.path(t, None, None, &mut None)?.compute_tight_bounds())
                } else {
                    Some(skia_safe::Rect::default())
                }
            } else if let (Some(g), Some(d)) = (&mut moving_path, &self.deform) {
                // Check guide-dependent extents in the post-layout geometry pass.
                if d.references().next().is_some() || t.reached(duration) {
                    Some(skia_safe::Rect::default())
                } else {
                    g.deform(t, d, None)?;
                    Some(g.bounds())
                }
            } else {
                moving_path.as_ref().map(|g| g.bounds())
            };
            let rect = self.anchor_box(size, path);
            let size = (rect.width(), rect.height());
            let scale = self.scale.sample(t).max(0.);
            self.projection(t, scene.focal_distance, size, scale).map(|_| ())
        };
        check(clock)?;
        let pose = [&self.tilt_x, &self.tilt_y, &self.z, &self.scale];
        for track in pose.into_iter().chain(&self.width).chain(&self.height) {
            if self.simulate.is_none()
                && let Value::Keyframes(keys) = track
            {
                for key in keys {
                    check(clock.at(key.time))?;
                }
            }
        }
        pass.chain.push(self);
        if pass.frames && self.simulate.is_none() {
            self.sweep(scene, &pass.chain, check)?;
        }
        // Animated extents are unknown until layout. Check them again when painting.
        let fixed = self.size_with(fallback, |v| match v {
            Value::Constant(size) => *size,
            _ => 0.,
        });
        if let Some(mask) = &self.mask {
            ensure!(mask.attach.is_none(), "mask root cannot attach to a bone");
            ensure!(
                mask.guide().is_none() && mask.references().next().is_none(),
                "mask root cannot follow a sibling"
            );
            mask.validate(scene, base, clock, fixed, pass).context("mask")?;
        }
        check_links(&self.children, self.camera.as_ref(), Some((&pass.chain, duration)))?;
        let child_size = inner_size(fixed, self.padding);
        let bones = self.rig.as_ref().map(|r| r.names()).unwrap_or_default();
        for (i, child) in self.children.iter().enumerate() {
            if let Some(a) = &child.attach {
                let life = child.duration.unwrap_or(duration - child.start);
                a.validate(life, &bones).with_context(|| format!("children[{i}]"))?;
            }
            child
                .validate(scene, base, clock, child_size, pass)
                .with_context(|| format!("children[{i}]"))?;
        }
        pass.chain.pop();
        Ok(())
    }
}
