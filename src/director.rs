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
    /// Named arithmetic functions, e.g. {"wave":{"args":["x","a"],"body":"a*sin(x)"}}.
    pub functions: BTreeMap<String, crate::expression::Function>,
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
    walk(value, "", &|_, value| {
        if let Value::String(s) = value
            && s.contains("${")
        {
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
        Ok(())
    })
}

pub(crate) fn walk(
    v: &mut Value,
    key: &str,
    f: &dyn Fn(&str, &mut Value) -> Result<()>,
) -> Result<()> {
    match v {
        Value::String(_) => f(key, v),
        Value::Array(a) => a.iter_mut().try_for_each(|v| walk(v, key, f)),
        Value::Object(o) => o.iter_mut().try_for_each(|(k, v)| walk(v, k, f)),
        _ => Ok(()),
    }
}

fn transition(spec: Value, library: &Library) -> Result<Transition> {
    if let Some(name) = spec.as_str() {
        return lookup(&library.transitions, name, "transition").copied();
    }
    Ok(serde_json::from_value(spec)?)
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Component {
    /// Defaults overridden by the caller's props.
    #[serde(default)]
    pub props: Params,
    pub nodes: Vec<Value>,
}

struct Expansion<'a> {
    base: &'a Path,
    lib: &'a Library,
    globals: &'a Params,
    remaining: usize,
    serial: usize,
    stack: Vec<String>,
    /// Authored location of the node being expanded, for error messages.
    path: Vec<String>,
    files: BTreeMap<String, Component>,
}

impl<'a> Expansion<'a> {
    fn new(base: &'a Path, lib: &'a Library, globals: &'a Params) -> Self {
        Self {
            base,
            lib,
            globals,
            remaining: 20_000,
            serial: 0,
            stack: vec![],
            path: vec![],
            files: BTreeMap::new(),
        }
    }

    fn component(&mut self, name: &str, object: &mut Object) -> Result<()> {
        ensure!(
            !self.stack.iter().any(|item| item == name),
            "recursive component {name:?}"
        );
        ensure!(
            !object.contains_key("kind") && !object.contains_key("children"),
            "use supplies a group's kind and children"
        );
        let component = if let Some(component) = self.lib.components.get(name) {
            component
        } else {
            // External components are local JSON files relative to the project.
            if !self.files.contains_key(name) {
                let mut file = self.base.join(name);
                if file.extension().is_none() {
                    file.set_extension("json");
                }
                ensure!(
                    file.extension().is_some_and(|e| e == "json"),
                    "expected a JSON component"
                );
                let path = file
                    .canonicalize()
                    .with_context(|| format!("unknown component {name:?}"))?;
                ensure!(
                    path.starts_with(self.base.join(".").canonicalize()?) && path.is_file(),
                    "component must be a local project file"
                );
                self.files
                    .insert(name.into(), serde_json::from_slice(&fs::read(path)?)?);
            }
            &self.files[name]
        };
        let mut params = self.globals.clone();
        params.extend(component.props.clone());
        if let Some(props) = object.remove("props") {
            params.extend(serde_json::from_value::<Params>(props).context("invalid props")?);
        }
        let mut children = Value::Array(component.nodes.clone());
        substitute(&mut children, &params)?;
        object.insert("kind".into(), json!("group"));
        object.insert("children".into(), children);
        Ok(())
    }

    // On failure, path keeps the location for the caller to report.
    fn expand(
        &mut self,
        nodes: &mut Vec<Value>,
        list: &str,
        scope: &str,
        depth: usize,
    ) -> Result<()> {
        ensure!(depth <= 32, "composition nesting exceeds 32 levels");
        let mut expanded = Vec::new();
        for (i, mut item) in std::mem::take(nodes).into_iter().enumerate() {
            self.path.push(if list == "mask" {
                list.into()
            } else {
                format!("{list}[{i}]")
            });
            let object = item.as_object_mut().context("expected a node object")?;
            let repeat = object
                .remove("repeat")
                .map(serde_json::from_value::<u32>)
                .transpose()
                .context("repeat must be a positive integer")?;
            let count = repeat.unwrap_or(1);
            ensure!(count > 0, "repeat must be at least 1");
            ensure!(
                count as usize <= self.remaining,
                "expanded node limit of 20000 exceeded"
            );
            self.remaining -= count as usize;
            let component = object
                .remove("use")
                .map(serde_json::from_value::<String>)
                .transpose()?;
            let interval = if repeat.is_some() {
                object
                    .remove("stagger")
                    .map(serde_json::from_value::<f64>)
                    .transpose()?
                    .unwrap_or(0.)
            } else {
                0.
            };
            if let Some(name) = &component {
                self.component(name, object)
                    .with_context(|| format!("component {name}"))?;
                self.stack.push(name.clone());
            }
            let first = expanded.len();
            let serial = self.serial;
            self.serial += 1;
            for j in 0..count {
                let mut copy = if j + 1 == count {
                    item.take()
                } else {
                    item.clone()
                };
                let node = copy.as_object_mut().unwrap();
                let local = if repeat.is_some() || component.is_some() {
                    format!("{scope}{serial}:{j}.")
                } else {
                    scope.to_owned()
                };
                if repeat.is_some() {
                    ensure!(
                        !node.contains_key("instance"),
                        "repeat already assigns instance"
                    );
                    node.insert("instance".into(), json!([j, count]));
                }
                if let Some(Value::String(id)) = node.get_mut("id") {
                    not_blank(id, "id")?;
                    id.insert_str(0, &local);
                }
                if let Some(children) = node.get_mut("children") {
                    self.expand(
                        children.as_array_mut().context("expected children array")?,
                        "children",
                        &local,
                        depth + 1,
                    )?;
                }
                if let Some(mask) = node.get_mut("mask").filter(|v| !v.is_null()) {
                    let mut masks = vec![mask.take()];
                    self.expand(&mut masks, "mask", &local, depth + 1)?;
                    ensure!(masks.len() == 1, "mask: wrap repeated masks in a group");
                    *mask = masks.pop().unwrap();
                }
                expanded.push(copy);
            }
            if component.is_some() {
                self.stack.pop();
            }
            if interval != 0. {
                motion::stagger(&mut expanded[first..], interval)?;
            }
            self.path.pop();
        }
        *nodes = expanded;
        Ok(())
    }
}

fn expand_nodes(nodes: &mut [Value], lib: &Library, base: &Path, delay: f64) -> Result<()> {
    motion::stagger(nodes, delay)?;
    for (i, item) in nodes.iter_mut().enumerate() {
        let node = item
            .as_object_mut()
            .with_context(|| format!("node {i} must be an object"))?;
        assets::resolve(node, &lib.assets, base, false)?;
        if let Some(name) = node.remove("motion") {
            let key = name.as_str().context("motion must be a name")?;
            lookup(&lib.motions, key, "motion")?.apply(node)?;
        }
        for key in ["enter", "exit"] {
            if let Some(spec) = node.get_mut(key).filter(|v| v.is_string()) {
                *spec = serde_json::to_value(transition(spec.take(), lib)?)?;
            }
        }
        if let Some(mask) = node.get_mut("mask").filter(|m| !m.is_null()) {
            expand_nodes(std::slice::from_mut(mask), lib, base, 0.).context("mask")?;
        }
        let stagger = node.remove("stagger");
        if stagger.is_some() {
            ensure!(
                node.get("kind").and_then(Value::as_str) == Some("group")
                    && node.contains_key("children"),
                "stagger requires a group with children"
            );
        }
        if let Some(children) = node.get_mut("children") {
            let delay = stagger
                .map(serde_json::from_value)
                .transpose()?
                .unwrap_or(0.);
            expand_nodes(
                children.as_array_mut().context("expected children array")?,
                lib,
                base,
                delay,
            )
            .with_context(|| format!("children of node {i}"))?;
        }
    }
    Ok(())
}

fn audio(
    tracks: &mut [Value],
    lib: &Library,
    base: &Path,
    offset: f64,
    duration: f64,
) -> Result<()> {
    for track in tracks {
        let obj = track.as_object_mut().context("expected an audio object")?;
        assets::resolve(obj, &lib.assets, base, true)?;
        let start = number(obj.get("start"), 0., "audio start")?;
        ensure!(
            (0.0..duration).contains(&start),
            "audio starts outside its shot"
        );
        let span = number(
            obj.get("duration").filter(|v| !v.is_null()),
            duration - start,
            "audio duration",
        )?;
        obj.insert("start".into(), json!(offset + start));
        obj.insert("duration".into(), json!(span.min(duration - start)));
    }
    Ok(())
}

impl Entry {
    fn expand(self, lib: &Library, globals: &Params) -> Result<Shot> {
        let mut fields = if let Some(name) = self.template {
            lookup(&lib.templates, &name, "template")?.clone()
        } else {
            Map::new()
        };
        for (name, value) in [
            ("duration", self.duration),
            ("background", self.background),
            ("stagger", self.stagger),
            ("transition", self.transition),
            ("nodes", self.nodes.map(Value::Array)),
            ("audio", self.audio.map(Value::Array)),
        ] {
            if let Some(value) = value {
                fields.insert(name.into(), value);
            }
        }
        let mut scope = globals.clone();
        scope.extend(self.params);
        let mut raw = Value::Object(fields);
        substitute(&mut raw, &scope)?;
        let shot: Shot = serde_json::from_value(raw)?;
        positive(shot.duration, "shot duration")?;
        Ok(shot)
    }
}

fn load_library(source: Option<Source>, base: &Path) -> Result<Library> {
    let file;
    let (mut lib, dir) = match source {
        Some(Source::File(path)) => {
            file = base.join(path);
            let bytes = fs::read(&file).with_context(|| format!("read {}", file.display()))?;
            let lib = serde_json::from_slice(&bytes).context("parse library")?;
            (lib, file.parent().unwrap_or(base))
        }
        Some(Source::Inline(lib)) => (lib, base),
        None => return Ok(Library::default()),
    };
    for (name, f) in &lib.functions {
        f.validate(name, &lib)
            .with_context(|| format!("function {name}"))?;
    }
    assets::prepare(&mut lib.assets, dir)?;
    Ok(lib)
}

impl Project {
    pub fn compile(self, base: &Path) -> Result<Compiled> {
        ensure!(!self.sequence.is_empty(), "empty sequence");
        let mut lib = load_library(self.library, base)?;
        let mut catalog = self.assets;
        assets::prepare(&mut catalog, base)?;
        lib.assets.extend(catalog);
        for (name, preset) in &lib.motions {
            preset
                .validate()
                .with_context(|| format!("motion {name}"))?;
        }
        let mut globals = std::mem::take(&mut lib.tokens);
        globals.extend(self.params);
        let mut out = Map::new();
        for (key, val) in [
            ("width", json!(self.width)),
            ("height", json!(self.height)),
            ("fps", json!(self.fps)),
            ("focal_distance", json!(self.focal_distance)),
            ("background", json!(self.background)),
        ] {
            if !val.is_null() {
                out.insert(key.into(), val);
            }
        }
        let mut root = Value::Object(out);
        substitute(&mut root, &globals)?;
        let mut expansion = Expansion::new(base, &lib, &globals);
        let mut groups = Vec::new();
        let mut timeline = Vec::new();
        let mut tracks = self.audio;
        let global_tracks = tracks.len();
        let (mut end, mut error) = (0.0_f64, 0.0_f64);
        let mut previous = 0.;
        for (i, entry) in self.sequence.into_iter().enumerate() {
            let name = entry.template.clone();
            let mut shot = entry
                .expand(&lib, &globals)
                .with_context(|| format!("sequence[{i}]"))?;
            let mut group = json!({"kind":"group","duration":shot.duration});
            let mut overlap = 0.;
            if let Some(spec) = shot.transition {
                let tr = transition(spec, &lib)?;
                ensure!(i > 0, "first shot cannot overlap a previous shot");
                tr.validate(Some(f64::min(previous, shot.duration)))
                    .with_context(|| {
                        format!("sequence[{i}] transition exceeds available overlap")
                    })?;
                overlap = tr.duration;
                group["enter"] = serde_json::to_value(tr)?;
            }
            // Carry fractional error across cuts without quantizing individual shots.
            let mut advance = |delta: f64| {
                let step = delta - error;
                let next = end + step;
                error = (next - end) - step;
                end = next;
                next
            };
            let start = advance(-overlap).max(0.);
            previous = shot.duration - overlap;
            advance(shot.duration);
            expansion
                .expand(&mut shot.nodes, "nodes", &format!("{i}."), 0)
                .with_context(|| format!("sequence[{i}].{}", expansion.path.join(".")))?;
            expand_nodes(&mut shot.nodes, &lib, base, shot.stagger)
                .with_context(|| format!("sequence[{i}]"))?;
            if let Some(color) = shot.background {
                shot.nodes
                    .insert(0, json!({"kind":"rectangle","fill":color}));
            }
            audio(&mut shot.audio, &lib, base, start, shot.duration)
                .with_context(|| format!("sequence[{i}].audio"))?;
            tracks.extend(shot.audio);
            group["start"] = json!(start);
            group["children"] = Value::Array(shot.nodes);
            groups.push(group);
            timeline
                .push(json!({"index":i,"template":name,"start":start,"end":end,"overlap":overlap}));
        }
        for track in &mut tracks[..global_tracks] {
            substitute(track, &globals)?;
        }
        audio(&mut tracks[..global_tracks], &lib, base, 0., end)?;
        root["duration"] = json!(end);
        root["nodes"] = Value::Array(groups);
        root["audio"] = Value::Array(tracks);
        lib.inline(&mut root)?;
        finish(root, timeline, lib.assets, base)
    }
}

fn finish(json: Value, timeline: Vec<Value>, assets: Catalog, base: &Path) -> Result<Compiled> {
    let scene: Scene = serde_json::from_value(json.clone()).context("parse compiled scene")?;
    scene.validate(base)?;
    Ok(Compiled {
        scene,
        json,
        timeline,
        assets,
    })
}

/// Accept both authoring projects and existing Core scene documents.
pub fn compile(mut document: Value, base: &Path) -> Result<Compiled> {
    if document.get("sequence").is_some() {
        serde_json::from_value::<Project>(document)
            .context("parse project")?
            .compile(base)
    } else {
        // Keep ordinary compiled documents unchanged, including relative sources.
        if !needs_expansion(&document) {
            return finish(document, Vec::new(), Catalog::new(), base);
        }
        let root = document.as_object_mut().context("expected scene object")?;
        let mut lib = load_library(
            root.remove("library")
                .map(serde_json::from_value)
                .transpose()?,
            base,
        )?;
        let mut globals = std::mem::take(&mut lib.tokens);
        if let Some(params) = root.remove("params") {
            globals.extend(serde_json::from_value::<Params>(params)?);
        }
        if !globals.is_empty() {
            substitute(&mut document, &globals)?;
        }
        if let Some(nodes) = document.get_mut("nodes") {
            let nodes = nodes.as_array_mut().context("nodes must be an array")?;
            let mut expansion = Expansion::new(base, &lib, &globals);
            expansion
                .expand(nodes, "nodes", "", 0)
                .with_context(|| expansion.path.join("."))?;
            expand_nodes(nodes, &lib, base, 0.)?;
        }
        if let Some(tracks) = document.get_mut("audio") {
            for item in tracks.as_array_mut().context("audio must be an array")? {
                if let Some(track) = item.as_object_mut() {
                    assets::resolve(track, &lib.assets, base, true)?;
                }
            }
        }
        lib.inline(&mut document)?;
        finish(document, Vec::new(), lib.assets, base)
    }
}

fn needs_expansion(v: &Value) -> bool {
    match v {
        Value::Object(o) => o.iter().any(|(k, v)| {
            matches!(
                k.as_str(),
                "repeat" | "use" | "library" | "params" | "stagger" | "motion" | "asset"
            ) || needs_expansion(v)
        }),
        Value::Array(a) => a.iter().any(needs_expansion),
        _ => false,
    }
}

/// Extend the Core schema with the inputs Director expands before deserialization.
pub fn scene_schema() -> Result<Value> {
    let mut schema = serde_json::to_value(schemars::schema_for!(Scene))?;
    let mut project = serde_json::to_value(schemars::schema_for!(Project))?;
    for field in ["params", "library"] {
        schema["properties"][field] = project["properties"][field].take();
    }
    let defs = schema["$defs"]
        .as_object_mut()
        .context("scene definitions")?;
    for (name, def) in project["$defs"]
        .as_object_mut()
        .context("project definitions")?
    {
        if name != "Entry" {
            defs.entry(name.clone()).or_insert_with(|| def.take());
        }
    }
    let node = defs.get_mut("Node").context("node schema")?;
    node.as_object_mut().unwrap().remove("required");
    node["oneOf"] =
        json!([{"required":["kind"]},{"required":["use"],"not":{"required":["children"]}}]);
    for rule in node["allOf"].as_array_mut().context("node rules")? {
        rule["if"]["required"] = json!(["kind"]);
        if rule["then"]["required"] == json!(["src"]) {
            rule["then"] = json!({"oneOf":[{"required":["src"],"properties":{"src":{"type":"string","minLength":1}}},{"required":["asset"]}]});
        }
    }
    let fields = &mut node["properties"];
    fields["repeat"] = json!({"type":"integer","minimum":1,"maximum":20000,"description":"Create siblings with zero-based index and total count."});
    fields["stagger"] = json!({"type":"number","minimum":0,"description":"Seconds between repeats or group children."});
    fields["props"] = json!({"type":"object"});
    for key in ["use", "asset", "motion"] {
        fields[key] = json!({"type":"string","minLength":1});
    }
    for key in ["enter", "exit"] {
        let old = fields[key].take();
        fields[key] = json!({"anyOf":[old,{"type":"string"}]});
    }
    let audio = defs.get_mut("Audio").context("audio schema")?;
    audio.as_object_mut().unwrap().remove("required");
    audio["oneOf"] = json!([{"required":["src"]},{"required":["asset"]}]);
    audio["properties"]["asset"] = json!({"type":"string","minLength":1});
    Ok(schema)
}
