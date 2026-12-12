//! Compile authoring documents to ordinary Core scenes. No runtime preset lookup.
use crate::{
    assets::{self, Catalog},
    motion::{self, Preset},
    scene::{Scene, Transition},
    validation::{lookup, not_blank, number, positive},
};
use anyhow::{Context, Result, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, fs, path::Path};

type Params = BTreeMap<String, Value>;
type Object = Map<String, Value>;

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Library {
    pub assets: Catalog,
    pub motions: BTreeMap<String, Preset>,
    pub transitions: BTreeMap<String, Transition>,
    pub tokens: Params,
    /// Shot bodies with textual or typed ${parameter} slots.
    pub templates: BTreeMap<String, Object>,
    pub components: BTreeMap<String, Component>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Source {
    File(String),
    Inline(Library),
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<u32>,
    pub focal_distance: Option<f32>,
    pub background: Option<Value>,
    /// Inline catalogs or a JSON file relative to this project.
    pub library: Option<Source>,
    #[serde(default)]
    pub params: Params,
    /// Project-relative entries override the library catalog by name.
    #[serde(default)]
    pub assets: Catalog,
    /// Global audio tracks in scene time.
    #[serde(default)]
    pub audio: Vec<Value>,
    /// Each entry is a shot or a template invocation. Later shots may overlap via transition.
    #[schemars(length(min = 1))]
    pub sequence: Vec<Entry>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub template: Option<String>,
    #[serde(default)]
    pub params: Params,
    /// Overrides a template's duration, in seconds.
    pub duration: Option<Value>,
    pub background: Option<Value>,
    pub transition: Option<Value>,
    pub stagger: Option<Value>,
    /// Core nodes may also reference an asset, motion, or group stagger.
    pub nodes: Option<Vec<Value>>,
    pub audio: Option<Vec<Value>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Shot {
    duration: f64,
    background: Option<Value>,
    transition: Option<Value>,
    #[serde(default)]
    stagger: f64,
    #[serde(default)]
    nodes: Vec<Value>,
    #[serde(default)]
    audio: Vec<Value>,
}

pub struct Compiled {
    pub scene: Scene,
    pub json: Value,
    pub timeline: Vec<Value>,
    pub assets: Catalog,
}

impl Compiled {
    pub fn inspect(&self) -> Value {
        let s = &self.scene;
        json!({"width":s.width,"height":s.height,"fps":s.fps,"duration":s.duration,
            "frames":s.frames(),"audio_tracks":s.audio.len(),"timeline":self.timeline,"assets":self.assets})
    }
}

// One pass only: strings supplied as parameters are data, never new expressions.
fn substitute(value: &mut Value, params: &Params) -> Result<()> {
    match value {
        Value::String(s) if s.contains("${") => {
            let mut rest = s.as_str();
            let mut result = String::new();
            while let Some((prefix, tail)) = rest.split_once("${") {
                let (key, after) = tail.split_once('}').context("unclosed parameter")?;
                let v = params
                    .get(key)
                    .with_context(|| format!("unknown parameter {key:?}"))?;
                if prefix.is_empty() && rest.len() == s.len() && after.is_empty() {
                    *value = v.clone();
                    return Ok(());
                }
                result.push_str(prefix);
                match v {
                    Value::String(text) => result.push_str(text),
                    Value::Number(_) | Value::Bool(_) => result.push_str(&v.to_string()),
                    _ => anyhow::bail!("parameter {key} must be scalar in text"),
                }
                rest = after;
            }
            result.push_str(rest);
            *s = result;
        }
        Value::Array(items) => {
            for item in items {
                substitute(item, params)?;
            }
        }
        Value::Object(fields) => {
            for item in fields.values_mut() {
                substitute(item, params)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn transition(spec: Value, library: &Library) -> Result<Transition> {
    if let Some(name) = spec.as_str() {
        return lookup(&library.transitions, name, "transition").copied();
    }
    Ok(serde_json::from_value(spec)?)
}
