//! Clip time starts at the layer start. Layers are evaluated in author order.
use crate::scene::{SIGNED, Sample, Value};
use anyhow::{Result, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Poses {
    /// Clip name -> bone name -> local [dx, dy, clockwise degrees].
    clips: BTreeMap<String, BTreeMap<String, [Value; 3]>>,
    layers: Vec<PoseLayer>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PoseLayer {
    clip: String,
    /// Seconds from the start of the SVG. Clip values and weight use layer time.
    #[serde(default)]
    start: f64,
    weight: Value,
    /// Add a weighted offset instead of blending toward this clip.
    #[serde(default)]
    additive: bool,
}

impl Poses {
    pub(crate) fn varies(&self) -> bool {
        self.layers.iter().any(|l| {
            l.start > 0.
                || l.weight.varies()
                || self
                    .clips
                    .get(&l.clip)
                    .is_some_and(|clip| clip.values().flatten().any(Value::varies))
        })
    }

    pub(crate) fn validate(&self, duration: f64, bones: &BTreeSet<String>) -> Result<()> {
        for (name, clip) in &self.clips {
            crate::validation::not_blank(name, "clip")?;
            for (bone, values) in clip {
                for v in values {
                    v.validate(duration, "pose", &SIGNED)?;
                }
                ensure!(bones.contains(bone), "unknown pose bone {bone}");
            }
        }
        for l in &self.layers {
            crate::validation::lookup(&self.clips, &l.clip, "pose clip")?;
            ensure!((0.0..duration).contains(&l.start), "pose start outside SVG duration");
            l.weight.validate(duration - l.start, "pose weight", &(0.0..=1.0))?;
        }
        Ok(())
    }

    pub(crate) fn blend(&self, t: Sample) -> Result<BTreeMap<String, [f32; 3]>> {
        let mut result = BTreeMap::new();
        for l in &self.layers {
            if !t.reached(l.start) {
                continue;
            }
            let mut t = t.at((t.seconds - l.start).max(0.));
            t.duration -= l.start;
            let w = l.weight.checked(t, "pose weight", &(0.0..=1.0))?.clamp(0., 1.);
            for (name, values) in &self.clips[&l.clip] {
                let pose = result.entry(name.clone()).or_insert([0.; 3]);
                for (out, v) in pose.iter_mut().zip(values) {
                    let x = v.checked(t, name, &SIGNED)?;
                    *out += w * if l.additive { x } else { x - *out };
                    ensure!(SIGNED.contains(out), "pose exceeds coordinate limit for {name}");
                }
            }
        }
        Ok(result)
    }
}
