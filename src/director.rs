//! Compile authoring documents to ordinary Core scenes. No runtime preset lookup.
use crate::{
    assets::{self, Catalog},
    motion::{self, Preset},
    scene::{Node, Sample, Scene, Transition},
    validation::{lookup, not_blank, number, positive},
};
use anyhow::{Context, Result, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::{Arc, Mutex},
};

type Params = BTreeMap<String, Value>;
type Object = Map<String, Value>;

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Library {
    pub assets: Catalog,
    pub motions: BTreeMap<String, Preset>,
    /// Named SVG pose clips. Bone names map to [dx, dy, rotation] tracks.
    pub poses: BTreeMap<String, BTreeMap<String, [Value; 3]>>,
    pub transitions: BTreeMap<String, Transition>,
    pub tokens: Params,
    /// Named arithmetic functions, e.g. {"wave":{"args":["x","a"],"body":"a*sin(x)"}}.
    pub functions: BTreeMap<String, crate::expression::Function>,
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
    #[serde(default = "crate::scene::normal_speed")]
    pub speed: f64,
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
    pub sequence: Vec<Part>,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum Part {
    Include { include: String },
    Shot(Box<Entry>),
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Chapter {
    sequence: Vec<Entry>,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub template: Option<String>,
    #[serde(default)]
    pub params: Params,
    /// Overrides a template's duration, in seconds.
    pub duration: Option<Value>,
    pub speed: Option<Value>,
    pub background: Option<Value>,
    /// Aim in shot coordinates or follow a direct child, keeping the background fixed.
    pub camera: Option<Value>,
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
    #[serde(default = "crate::scene::normal_speed")]
    speed: f64,
    background: Option<Value>,
    camera: Option<Value>,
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
    /// Validate before emitting bytes, then expand just one shot at a time.
    pub fn write_core(mut self, base: &Path, mut out: impl std::io::Write) -> Result<()> {
        let Some(plan) = &self.scene.plan else {
            return Ok(writeln!(out, "{}", self.json)?);
        };
        self.scene.validate(base)?;
        let fields = self.json.as_object_mut().context("expected project")?;
        let groups = fields.remove("nodes").context("expected shots")?;
        write!(out, "{{")?;
        for (key, value) in fields {
            write!(out, "{}:{value},", json!(key))?;
        }
        write!(out, "\"nodes\":[")?;
        let groups = groups.as_array().context("expected shots")?;
        for (i, group) in groups.iter().enumerate() {
            let mut group = group.clone();
            group["children"] = plan.expanded(i, base)?;
            let separator = if i == 0 { "" } else { "," };
            write!(out, "{separator}{group}")?;
        }
        writeln!(out, "]}}")?;
        Ok(())
    }

    pub fn at(&self, t: f64) -> Result<Value> {
        let s = &self.scene;
        ensure!((0.0..s.playback_duration()).contains(&t), "time outside scene");
        ensure!(!self.timeline.is_empty(), "--at requires a sequence");
        let rows = &self.timeline[s.active(s.clock(t))];
        Ok(json!({"time":t,"timeline":rows}))
    }
    pub fn inspect(&self) -> Value {
        let s = &self.scene;
        json!({"width":s.width,"height":s.height,"fps":s.fps,"duration":s.playback_duration(),
            "frames":s.frames(),"audio_tracks":s.audio.len(),"timeline":self.timeline,"assets":self.scene.plan.as_ref().map_or(&self.assets, |p| &p.lib.assets)})
    }
}

// One pass only: strings supplied as parameters are data, never new expressions.
fn substitute(value: &mut Value, params: &Params) -> Result<()> {
    match value {
        Value::Array(a) => a.iter_mut().try_for_each(|v| substitute(v, params)),
        Value::Object(o) => o.values_mut().try_for_each(|v| substitute(v, params)),
        Value::String(s) if s.contains("${") => {
            let mut rest = s.as_str();
            let mut result = String::new();
            while let Some((prefix, tail)) = rest.split_once("${") {
                let (key, after) = tail.split_once('}').context("unclosed parameter")?;
                let v = params.get(key).with_context(|| format!("unknown parameter {key:?}"))?;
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
            Ok(())
        }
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

const NODE_LIMIT: usize = 20_000;
struct Expansion<'a> {
    base: &'a Path,
    lib: &'a Library,
    remaining: usize,
    serial: usize,
    impacts: bool,
    stack: Vec<String>,
    /// Authored location of the node being expanded, for error messages.
    path: Vec<String>,
    files: &'a mut BTreeMap<String, Component>,
}

impl<'a> Expansion<'a> {
    fn new(base: &'a Path, lib: &'a Library, files: &'a mut BTreeMap<String, Component>) -> Self {
        Self {
            base,
            lib,
            remaining: NODE_LIMIT,
            serial: 0,
            impacts: false,
            stack: vec![],
            path: vec![],
            files,
        }
    }

    fn component(&mut self, name: &str, object: &mut Object, instance: [u32; 2]) -> Result<()> {
        ensure!(!self.stack.iter().any(|item| item == name), "recursive component {name:?}");
        ensure!(
            !object.contains_key("kind") && !object.contains_key("children"),
            "use supplies a group's kind and children"
        );
        let component = if let Some(component) = self.lib.components.get(name) {
            component
        } else {
            // External components are local JSON files relative to the project.
            if let std::collections::btree_map::Entry::Vacant(slot) = self.files.entry(name.into())
            {
                slot.insert(
                    read_local(self.base, name)
                        .with_context(|| format!("unknown component {name:?}"))?,
                );
            }
            &self.files[name]
        };
        let mut params = self.lib.tokens.clone();
        params.extend(component.props.clone());
        let mut children = Value::Array(component.nodes.clone());
        let props = take::<Object>(object, "props").context("invalid props")?.unwrap_or_default();
        self.lib.locals(object, Some((&mut children, &props, instance)))?;
        params.extend(props);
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
        parent: [u32; 2],
    ) -> Result<()> {
        ensure!(self.path.len() <= 32, "composition nesting exceeds 32 levels");
        let mut expanded = Vec::new();
        for (i, mut item) in std::mem::take(nodes).into_iter().enumerate() {
            self.path.push(if list == "mask" { list.into() } else { format!("{list}[{i}]") });
            let node = item.as_object_mut().context("expected a node object")?;
            let repeat =
                take::<u32>(node, "repeat").context("repeat must be a positive integer")?;
            let pieces =
                take::<String>(node, "split")?.map(|mode| split(node, &mode)).transpose()?;
            ensure!(repeat.is_none() || pieces.is_none(), "split cannot combine with repeat");
            let repeat = repeat.or(pieces.as_ref().map(|p| p.len() as u32));
            let count = repeat.unwrap_or(1);
            ensure!(count > 0, "repeat must be at least 1");
            ensure!(count as usize <= self.remaining, "expanded node limit of 20000 exceeded");
            self.remaining -= count as usize;
            let component = take::<String>(node, "use")?;
            let stagger = take::<f64>(node, "stagger")?;
            // Import only referenced clips, before resolving the receiving node's vars.
            if let Some(poses) =
                node.get_mut("rig").and_then(|r| r.get_mut("poses")).and_then(Value::as_object_mut)
                && let Some(layers) = poses.get("layers").and_then(Value::as_array)
            {
                let imports: Vec<_> = layers
                    .iter()
                    .filter_map(|layer| {
                        let key = layer["clip"].as_str()?;
                        self.lib.poses.get_key_value(key)
                    })
                    .collect();
                for (key, clip) in imports {
                    let clips = poses
                        .entry("clips")
                        .or_insert_with(|| json!({}))
                        .as_object_mut()
                        .context("expected pose clips object")?;
                    if !clips.contains_key(key) {
                        clips.insert(key.clone(), serde_json::to_value(clip)?);
                    }
                }
            }
            if component.is_none() {
                self.lib.locals(node, None)?;
            }
            if stagger.is_some() && repeat.is_none() && component.is_none() {
                ensure!(
                    node.get("kind").is_some_and(|k| k == "group") && node.contains_key("children"),
                    "stagger requires a group with children"
                );
            }
            assets::resolve(node, &self.lib.assets, self.base, false)?;
            if let Some(name) = node.remove("motion") {
                let key = name.as_str().context("motion must be a name")?;
                lookup(&self.lib.motions, key, "motion")?.apply(node)?;
            }
            for key in ["enter", "exit"] {
                if let Some(spec) = node.get_mut(key).filter(|v| v.is_string()) {
                    *spec = serde_json::to_value(transition(spec.take(), self.lib)?)?;
                }
            }
            // Each repeated follower references the guide in its enclosing scope.
            for (field, key) in [("follow", "target"), ("curve", "guide")] {
                if let Some(Value::String(target)) =
                    node.get_mut(field).and_then(|f| f.get_mut(key))
                {
                    not_blank(target, "guide target")?;
                    target.insert_str(0, scope);
                }
            }
            let first = expanded.len();
            let serial = self.serial;
            self.serial += 1;
            for j in 0..count {
                let mut copy = if j + 1 == count { item.take() } else { item.clone() };
                let node = copy.as_object_mut().unwrap();
                if let Some(pieces) = &pieces {
                    node.insert("text".into(), json!(pieces[j as usize]));
                }
                let instance = if let Some(n) = repeat {
                    ensure!(
                        node.insert("instance".into(), json!([j, n])).is_none(),
                        "repeat already assigns instance"
                    );
                    [j, n]
                } else {
                    parent
                };
                if let Some(name) = &component {
                    self.component(name, node, instance)
                        .with_context(|| format!("component {name}"))?;
                    self.stack.push(name.clone());
                }
                let local = if repeat.is_some() || component.is_some() {
                    format!("{scope}{serial}:{j}.")
                } else {
                    scope.to_owned()
                };
                if let Some(Value::String(id)) = node.get_mut("id") {
                    not_blank(id, "id")?;
                    id.insert_str(0, &local);
                    if !local.is_empty() {
                        node.insert("id_prefix".into(), json!(local.len()));
                    }
                }
                if let Some(children) = node.get_mut("children") {
                    let children = children.as_array_mut().context("expected children array")?;
                    self.expand(children, "children", &local, instance)?;
                    if repeat.is_none() {
                        motion::stagger(children, stagger.unwrap_or(0.))?;
                    }
                }
                if let Some(mask) = node.get_mut("mask").filter(|v| !v.is_null()) {
                    let mut masks = vec![mask.take()];
                    self.expand(&mut masks, "mask", &local, instance)?;
                    ensure!(masks.len() == 1, "mask: wrap repeated masks in a group");
                    *mask = masks.pop().unwrap();
                }
                if component.is_some() {
                    self.stack.pop();
                }
                if let Some(spec) = copy.get_mut("on_impact") {
                    ensure!(list != "mask", "mask root cannot emit an impact");
                    let event = spec.as_object_mut().context("invalid on_impact")?;
                    let name = take::<String>(event, "use")?.context("on_impact requires use")?;
                    let props = take::<Params>(event, "props")?.unwrap_or_default();
                    let valid = |k: &String| matches!(k.as_str(), "boundary_y" | "point");
                    ensure!(event.keys().all(valid), "unknown on_impact field");
                    let mut action = vec![json!({"use":name,"props":props})];
                    self.expand(&mut action, "on_impact", scope, instance)?;
                    event.insert("action".into(), action.remove(0));
                    self.impacts = true;
                }
                expanded.push(copy);
            }
            if let Some(interval) = stagger.filter(|_| repeat.is_some()) {
                motion::stagger(&mut expanded[first..], interval)?;
            }
            self.path.pop();
        }
        *nodes = expanded;
        Ok(())
    }
}

// One text node per letter or word. A plain space would measure as zero width in a row.
fn split(node: &Object, mode: &str) -> Result<Vec<String>> {
    let text = node
        .get("text")
        .and_then(Value::as_str)
        .filter(|_| node.get("kind").is_some_and(|k| k == "text"))
        .context("split requires a text node")?;
    ensure!(!text.contains("{="), "split cannot divide placeholders in {text:?}");
    let pieces: Vec<String> = match mode {
        "letters" => {
            text.chars().map(|c| if c.is_whitespace() { '\u{a0}' } else { c }.into()).collect()
        }
        "words" => text.split_whitespace().map(str::to_owned).collect(),
        _ => anyhow::bail!("split must be \"letters\" or \"words\", not {mode:?}"),
    };
    ensure!(!pieces.is_empty(), "split needs visible text, found {text:?}");
    Ok(pieces)
}

fn canvas(root: &Value) -> (u32, u32) {
    let dim = |v: &Value, default| v.as_u64().map_or(default, |n| n as u32);
    (
        dim(&root["width"], crate::scene::default_width()),
        dim(&root["height"], crate::scene::default_height()),
    )
}

// Run after expansion and staggering. Generated siblings never consume stagger slots.
fn schedule(nodes: &mut Vec<Value>, parent: Sample, free: bool) -> Result<()> {
    for (i, mut item) in std::mem::take(nodes).into_iter().enumerate() {
        let mut t = parent;
        let start = item["start"].as_f64().unwrap_or(0.);
        t.duration = item["duration"].as_f64().unwrap_or(parent.duration - start);
        if !item["instance"].is_null() {
            t.instance = Deserialize::deserialize(&item["instance"])?;
        }
        let n = item.as_object_mut().context("expected node")?;
        let child_free = n.get("layout").is_none_or(|v| v == "free");
        if let Some(Value::Array(children)) = n.get_mut("children") {
            schedule(children, t, child_free)?;
        }
        if let Some(mask) = n.get_mut("mask").filter(|v| !v.is_null()) {
            let mut one = vec![mask.take()];
            schedule(&mut one, t, true)?;
            *mask = one.remove(0);
        }
        let Some(event) = n.remove("on_impact") else {
            nodes.push(item);
            continue;
        };
        ensure!(free, "on_impact requires free layout");
        let hit = impact(&item, event, t, parent.duration)
            .with_context(|| format!("node {i} on_impact"))?;
        nodes.push(item);
        if let Some(action) = hit {
            let mut effects = vec![action];
            schedule(&mut effects, parent, true)?;
            nodes.extend(effects);
        }
    }
    Ok(())
}

fn impact(item: &Value, mut event: Value, t: Sample, end: f64) -> Result<Option<Value>> {
    use crate::scene::{Effect, Value as Track};
    let n = Node::deserialize(item)?;
    let (delay, b) = if let Some(r) = &n.release {
        (r.at, r.flight(&n, t)?)
    } else {
        (0., *n.ballistic.context("on_impact requires ballistic motion or release")?)
    };
    let slides =
        n.enter.iter().chain(&n.exit).any(|tr| !matches!(tr.kind, Effect::Fade | Effect::Wipe));
    ensure!(
        n.follow.is_none() && n.motion_path.is_none() && !slides,
        "impact cannot also follow a route or slide"
    );
    let fixed = |v: &Track| crate::physics::Ballistic::fixed(v, t);
    let boundary = fixed(&Track::deserialize(&event["boundary_y"]).context("invalid boundary_y")?)?;
    let [dx, dy] = take::<[Track; 2]>(event.as_object_mut().unwrap(), "point")?.unwrap_or_default();
    let origin = |v: &Track| {
        if delay == 0. {
            fixed(v)
        } else {
            Ok(f64::from(v.checked(t.at(delay), "release", &crate::scene::SIGNED)?))
        }
    };
    let (x, y) = (origin(&n.x)? + fixed(&dx)?, origin(&n.y)? + fixed(&dy)?);
    let Some((time, travel)) = b.impact(t, boundary - y)? else {
        return Ok(None);
    };
    if delay + time > t.duration {
        return Ok(None);
    }
    let start = n.start + delay + time;
    if start >= end {
        return Ok(None);
    }
    let mut action = event["action"].take();
    action["start"] = json!(start);
    action["x"] = json!(x + f64::from(travel));
    action["y"] = json!(boundary);
    action["instance"] = json!(t.instance);
    Ok(Some(action))
}

fn audio(
    tracks: &mut [Value],
    lib: &Library,
    base: &Path,
    offset: f64,
    duration: f64,
    speed: f64,
) -> Result<()> {
    for track in tracks {
        let obj = track.as_object_mut().context("expected an audio object")?;
        assets::resolve(obj, &lib.assets, base, true)?;
        let start = number(obj.get("start"), 0., "audio start")?;
        ensure!((0.0..duration).contains(&start), "audio starts outside its shot");
        let span = number(
            obj.get("duration").filter(|v| !v.is_null()),
            duration - start,
            "audio duration",
        )?;
        ensure!(!obj.contains_key("speed"), "set speed on the shot or project");
        if speed != 1. {
            obj.insert("speed".into(), json!(speed));
        }
        obj.insert("start".into(), json!(offset + start / speed));
        obj.insert("duration".into(), json!(span.min(duration - start)));
    }
    Ok(())
}

impl Entry {
    fn expand(self, lib: &Library) -> Result<Shot> {
        let mut fields = match self.template {
            Some(name) => lookup(&lib.templates, &name, "template")?.clone(),
            None => Map::new(),
        };
        for (name, value) in [
            ("duration", self.duration),
            ("speed", self.speed),
            ("background", self.background),
            ("stagger", self.stagger),
            ("camera", self.camera),
            ("transition", self.transition),
            ("nodes", self.nodes.map(Value::Array)),
            ("audio", self.audio.map(Value::Array)),
        ] {
            if let Some(value) = value {
                fields.insert(name.into(), value);
            }
        }
        let mut scope = lib.tokens.clone();
        scope.extend(self.params);
        let mut raw = Value::Object(fields);
        substitute(&mut raw, &scope)?;
        let shot: Shot = serde_json::from_value(raw)?;
        positive(shot.duration, "shot duration")?;
        positive(shot.speed, "shot speed")?;
        positive(shot.duration / shot.speed, "shot playback duration")?;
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
        f.validate(name, &lib).with_context(|| format!("function {name}"))?;
    }
    assets::prepare(&mut lib.assets, dir)?;
    Ok(lib)
}

fn take<T: serde::de::DeserializeOwned>(map: &mut Object, key: &str) -> Result<Option<T>> {
    Ok(map.remove(key).map(serde_json::from_value).transpose()?)
}
fn read_local<T: serde::de::DeserializeOwned>(base: &Path, name: &str) -> Result<T> {
    let mut file = base.join(name);
    if file.extension().is_none() {
        file.set_extension("json");
    }
    ensure!(file.extension().is_some_and(|e| e == "json"), "expected a JSON file");
    let path = file.canonicalize()?;
    ensure!(
        path.starts_with(base.join(".").canonicalize()?) && path.is_file(),
        "expected a local project file"
    );
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

#[derive(Debug)]
pub(crate) struct Plan {
    lib: Library,
    canvas: (u32, u32),
    bodies: Vec<Arc<[u8]>>,
    files: Mutex<BTreeMap<String, Component>>,
}

impl Plan {
    pub fn load(&self, i: usize, base: &Path) -> Result<Vec<Node>> {
        Ok(serde_json::from_value(self.expanded(i, base)?)?)
    }
    pub(crate) fn expanded(&self, i: usize, base: &Path) -> Result<Value> {
        let entry: Entry = serde_json::from_slice(&self.bodies[i])?;
        let shot = entry.expand(&self.lib)?;
        // The cache key, validation and drawing must all see the same components.
        let mut files =
            self.files.lock().map_err(|_| anyhow::anyhow!("component cache poisoned"))?;
        Expansion::new(base, &self.lib, &mut files).children(i, shot, self.canvas)
    }
}
impl Expansion<'_> {
    fn children(mut self, i: usize, mut shot: Shot, canvas: (u32, u32)) -> Result<Value> {
        let mut nodes = shot.nodes;
        self.expand(&mut nodes, "nodes", &format!("{i}."), [0, 1])
            .with_context(|| format!("sequence[{i}].{}", self.path.join(".")))?;
        motion::stagger(&mut nodes, shot.stagger)?;
        if let Some(camera) = &mut shot.camera {
            self.lib.scene_field("camera", camera)?;
        }
        // Keep a shot's background outside the siblings being reordered or tracked.
        if shot.camera.is_some()
            || shot.background.is_some() && nodes.iter().any(|n| n.get("order").is_some())
        {
            nodes = vec![json!({"kind":"group","camera":shot.camera,"children":nodes})];
        }
        if let Some(mut color) = shot.background {
            self.lib.scene_field("background", &mut color)?;
            nodes.insert(0, json!({"kind":"rectangle","fill":color}));
        }
        let mut result = Value::Array(nodes);
        if self.impacts {
            let mut t = Sample::new(0.);
            t.canvas = canvas;
            t.duration = shot.duration;
            schedule(result.as_array_mut().unwrap(), t, true)?;
        }
        Ok(result)
    }
}

impl Project {
    pub fn compile(self, base: &Path) -> Result<Compiled> {
        self.build(base, false)
    }

    /// Deferred plans hold timing and audio in the root. Use compile for full Core JSON.
    pub fn build(self, base: &Path, defer: bool) -> Result<Compiled> {
        self.assemble(base, defer, false)
    }

    pub fn at(self, base: &Path, t: f64) -> Result<Value> {
        self.assemble(base, true, true)?.at(t)
    }
    fn assemble(self, base: &Path, defer: bool, timing: bool) -> Result<Compiled> {
        ensure!(!self.sequence.is_empty(), "empty sequence");
        let mut lib = load_library(self.library, base)?;
        let mut catalog = self.assets;
        assets::prepare(&mut catalog, base)?;
        lib.assets.extend(catalog);
        for (name, preset) in &lib.motions {
            preset.validate().with_context(|| format!("motion {name}"))?;
        }
        lib.tokens.extend(self.params);
        positive(self.speed, "speed")?;
        let mut root = json!({"width":self.width,"height":self.height,"fps":self.fps,
            "focal_distance":self.focal_distance,"background":self.background});
        if self.speed != 1. {
            root["speed"] = json!(self.speed);
        }
        root.as_object_mut().unwrap().retain(|_, v| !v.is_null());
        substitute(&mut root, &lib.tokens)?;
        if let Some(v) = root.get_mut("background") {
            lib.scene_field("background", v)?;
        }
        let canvas = canvas(&root);
        let mut files = BTreeMap::new();
        let mut groups = Vec::new();
        let mut timeline = Vec::new();
        let mut tracks = self.audio;
        let global_tracks = tracks.len();
        let mut bodies = vec![];
        let (mut end, mut error) = (0.0_f64, 0.0_f64);
        let mut previous = 0.;
        let mut chapters = BTreeMap::new();
        let prepare = |mut entry: Entry| -> Result<_> {
            let body: Arc<[u8]> =
                if defer && !timing { serde_json::to_vec(&entry)?.into() } else { Arc::default() };
            if defer {
                entry.nodes = Some(vec![]);
            }
            Ok((entry, body))
        };
        for part in self.sequence {
            let (source, entries) = match part {
                Part::Shot(entry) => (None, vec![prepare(*entry)?]),
                Part::Include { include } => {
                    if !chapters.contains_key(&include) {
                        let chapter: Chapter = read_local(base, &include)
                            .with_context(|| format!("chapter {include}"))?;
                        ensure!(!chapter.sequence.is_empty(), "empty chapter {include}");
                        let entries = chapter
                            .sequence
                            .into_iter()
                            .map(prepare)
                            .collect::<Result<Vec<_>>>()?;
                        chapters.insert(include.clone(), entries);
                    }
                    let entries = chapters[&include].clone();
                    (Some(include), entries)
                }
            };
            for (local, (entry, body)) in entries.into_iter().enumerate() {
                let i = groups.len();
                if defer && !timing {
                    bodies.push(body);
                }
                let name = entry.template.clone();
                let mut shot = entry.expand(&lib).with_context(|| format!("sequence[{i}]"))?;
                let mut group = json!({"kind":"group","duration":shot.duration});
                let span = shot.duration / shot.speed;
                if shot.speed != 1. {
                    group["speed"] = json!(shot.speed);
                }
                let mut overlap = 0.;
                if let Some(spec) = shot.transition.take() {
                    let tr = transition(spec, &lib)?;
                    ensure!(i > 0, "first shot cannot overlap a previous shot");
                    tr.validate(Some(f64::min(previous * shot.speed, shot.duration)))
                        .with_context(|| {
                            format!("sequence[{i}] transition exceeds available overlap")
                        })?;
                    overlap = tr.duration / shot.speed;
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
                previous = span - overlap;
                advance(span);
                audio(&mut shot.audio, &lib, base, start, shot.duration, shot.speed)
                    .with_context(|| format!("sequence[{i}].audio"))?;
                tracks.append(&mut shot.audio);
                if !defer {
                    group["children"] =
                        Expansion::new(base, &lib, &mut files).children(i, shot, canvas)?;
                }
                group["start"] = json!(start);

                groups.push(group);
                let mut row = json!({"index":i,"template":name,"start":start/self.speed,
                    "end":end/self.speed,"overlap":overlap/self.speed});
                if let Some(file) = &source {
                    row["source"] = json!(file);
                    row["local_index"] = json!(local);
                }
                timeline.push(row);
            }
        }
        for track in &mut tracks[..global_tracks] {
            substitute(track, &lib.tokens)?;
        }
        audio(&mut tracks[..global_tracks], &lib, base, 0., end, 1.)?;
        root["compiled"] = json!(true);
        root["duration"] = json!(end);
        root["nodes"] = Value::Array(groups);
        root["audio"] = Value::Array(tracks);
        if !defer || timing {
            return finish(root, timeline, lib.assets, base);
        }
        let mut compiled = finish(root, timeline, Catalog::new(), base)?;
        compiled.scene.plan = Some(Arc::new(Plan { lib, canvas, bodies, files: Mutex::default() }));
        Ok(compiled)
    }
}

fn finish(json: Value, timeline: Vec<Value>, assets: Catalog, base: &Path) -> Result<Compiled> {
    let scene: Scene = Scene::deserialize(&json).context("parse compiled scene")?;
    scene.validate(base)?;
    Ok(Compiled { scene, json, timeline, assets })
}

/// Accept both authoring projects and existing Core scene documents.
pub fn compile(mut document: Value, base: &Path) -> Result<Compiled> {
    if document.get("sequence").is_some() {
        serde_json::from_value::<Project>(document).context("parse project")?.compile(base)
    } else {
        // Keep ordinary and compiled documents unchanged, including relative sources.
        // A compiled file keeps Core fields such as simulate. Stale authoring keys
        // still fail, because Core rejects unknown fields.
        if document["compiled"] == true || !needs_expansion(&document) {
            if document["compiled"] != true {
                crate::expression::check_source(&mut document)?;
            }
            return finish(document, Vec::new(), Catalog::new(), base);
        }
        let root = document.as_object_mut().context("expected scene object")?;
        let mut lib = load_library(take(root, "library")?, base)?;
        if let Some(params) = take::<Params>(root, "params")? {
            lib.tokens.extend(params);
        }
        if !lib.tokens.is_empty() {
            substitute(&mut document, &lib.tokens)?;
        }
        let mut impacts = false;
        if let Some(nodes) = document.get_mut("nodes") {
            let nodes = nodes.as_array_mut().context("nodes must be an array")?;
            let mut files = BTreeMap::new();
            let mut expansion = Expansion::new(base, &lib, &mut files);
            expansion
                .expand(nodes, "nodes", "", [0, 1])
                .with_context(|| expansion.path.join("."))?;
            motion::stagger(nodes, 0.)?;
            impacts = expansion.impacts;
        }
        if let Some(tracks) = document.get_mut("audio") {
            for item in tracks.as_array_mut().context("audio must be an array")? {
                if let Some(track) = item.as_object_mut() {
                    assets::resolve(track, &lib.assets, base, true)?;
                }
            }
        }
        for name in ["background", "camera"] {
            if let Some(v) = document.get_mut(name) {
                lib.scene_field(name, v)?;
            }
        }
        if impacts {
            let mut t = Sample::new(0.);
            t.canvas = canvas(&document);
            t.duration = document["duration"].as_f64().context("missing duration")?;
            schedule(document["nodes"].as_array_mut().unwrap(), t, true)?;
        }
        document["compiled"] = json!(true);
        finish(document, Vec::new(), lib.assets, base)
    }
}

fn needs_expansion(v: &Value) -> bool {
    match v {
        Value::Object(o) => o.iter().any(|(k, v)| {
            matches!(
                k.as_str(),
                "repeat"
                    | "split"
                    | "use"
                    | "library"
                    | "params"
                    | "stagger"
                    | "motion"
                    | "asset"
                    | "vars"
                    | "simulate"
            ) || k == "on_impact"
                || needs_expansion(v)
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
    let defs = schema["$defs"].as_object_mut().context("scene definitions")?;
    let extra = project["$defs"].as_object_mut().context("project definitions")?;
    for (name, def) in extra {
        if !matches!(name.as_str(), "Entry" | "Part") {
            defs.entry(name.clone()).or_insert_with(|| def.take());
        }
    }
    let node = defs.get_mut("Node").context("node schema")?;
    node.as_object_mut().unwrap().remove("required");
    node["oneOf"] =
        json!([{"required":["kind"]},{"required":["use"],"not":{"required":["children"]}}]);
    for rule in node["allOf"].as_array_mut().context("node rules")? {
        if rule["if"]["properties"].get("kind").is_some() {
            rule["if"]["required"] = json!(["kind"]);
        }
        if rule["then"]["required"] == json!(["src"]) {
            rule["then"] = json!({"oneOf":[{"required":["src"],"properties":{"src":{"type":"string","minLength":1}}},{"required":["asset"]}]});
        }
    }
    node["dependentSchemas"] = json!({"on_impact":{"oneOf":[{"required":["ballistic"],"properties":{"ballistic":{"type":"object"}}},{"required":["release"],"properties":{"release":{"type":"object"}}}]}});
    let fields = &mut node["properties"];
    let fixed =
        json!({"anyOf":[{"type":"number"},{"type":"string","pattern":"^=","maxLength":1024}]});
    fields["on_impact"] = json!({
        "description":"In free layout, start a component at the first downward ballistic contact with boundary_y. Track fixed x/y or the release position plus an optional pixel offset point in parent content coordinates. The response uses the contact as its origin and its own local clock.",
        "type":"object","required":["boundary_y","use"],"additionalProperties":false,
        "properties":{
            "boundary_y":fixed, "point":{"type":"array","minItems":2,"maxItems":2,"items":fixed},
            "use":{"type":"string","minLength":1},"props":{"type":"object"}
        }
    });
    fields["repeat"] = json!({"type":"integer","minimum":1,"maximum":20000,"description":"Create siblings with zero-based index and total count."});
    fields["split"] = json!({"enum":["letters","words"],"description":"Text node only. Expand into one text node per letter or word with index and count, like repeat. Place it in a row group. Letters turn whitespace into no-break spaces. Words drop whitespace, so use the row gap. Use words for joined scripts and combining marks."});
    fields["stagger"] = json!({"type":"number","minimum":0,"description":"Seconds between repeats, split pieces or group children."});
    fields["props"] = json!({"type":"object"});
    fields["vars"] = json!({
        "description":"Node-local numbers or =expressions. Refer to a variable by name in this node's expressions. Children and masks have separate scopes.",
        "type":"object","maxProperties":96,"propertyNames":{"pattern":"^[A-Za-z_][A-Za-z0-9_]*$"},
        "additionalProperties":fixed
    });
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
