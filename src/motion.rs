use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Number, Value};

use crate::scene::{Easing, Keyframe, PROPERTIES, Transition, property_range};
use crate::validation::{nonnegative, number, positive};

fn property_names() -> Vec<&'static str> {
    PROPERTIES.iter().map(|p| p.0).collect()
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    #[schemars(extend("exclusiveMinimum" = 0))]
    pub duration: f64,
    #[serde(default)]
    pub easing: Easing,
    #[serde(default)]
    #[schemars(extend("propertyNames" = {"enum": property_names()}))]
    pub properties: BTreeMap<String, [f32; 2]>,
    pub enter: Option<Transition>,
    pub exit: Option<Transition>,
}

impl Preset {
    pub fn validate(&self) -> Result<()> {
        positive(self.duration, "motion duration")?;
        for (name, values) in &self.properties {
            let range = property_range(name)?;
            ensure!(
                values.iter().all(|v| range.contains(v)),
                "invalid motion endpoints for {name:?}"
            );
        }
        for (name, transition) in [("enter", &self.enter), ("exit", &self.exit)] {
            if let Some(transition) = transition {
                transition
                    .validate(None)
                    .with_context(|| format!("motion {name}"))?;
            }
        }
        Ok(())
    }

    pub fn apply(&self, node: &mut Map<String, Value>) -> Result<()> {
        self.validate()?;
        let mut generated = Map::new();
        for (name, &[from, to]) in &self.properties {
            ensure!(
                !node.contains_key(name),
                "motion conflicts with explicit node property {name:?}"
            );
            let keyframes = [
                Keyframe {
                    time: 0.0,
                    value: from,
                    easing: self.easing,
                },
                Keyframe {
                    time: self.duration,
                    value: to,
                    easing: Easing::default(),
                },
            ];
            generated.insert(name.clone(), serde_json::to_value(keyframes)?);
        }
        for (name, transition) in [("enter", &self.enter), ("exit", &self.exit)] {
            if let Some(transition) = transition {
                ensure!(
                    !node.contains_key(name),
                    "motion conflicts with explicit node property {name:?}"
                );
                generated.insert(name.into(), serde_json::to_value(transition)?);
            }
        }
        node.extend(generated);
        Ok(())
    }
}

pub fn stagger(nodes: &mut [Value], delay: f64) -> Result<()> {
    nonnegative(delay, "stagger delay")?;
    let mut updates = Vec::with_capacity(nodes.len());
    for (index, node) in nodes.iter_mut().enumerate() {
        let node = node
            .as_object_mut()
            .with_context(|| format!("staggered node {index} must be an object"))?;
        let label = format!("staggered node {index} start");
        let start = number(node.get("start"), 0., &label)?;
        nonnegative(start, &label)?;
        let offset = delay * index as f64;
        if offset > 0.0 {
            let shifted = Number::from_f64(start + offset)
                .with_context(|| format!("staggered node {index} start is too large"))?;
            updates.push((node, shifted));
        }
    }
    for (node, start) in updates {
        node.insert("start".into(), Value::Number(start));
    }
    Ok(())
}
