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
