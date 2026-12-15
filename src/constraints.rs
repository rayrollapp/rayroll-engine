//! Constrain an SVG pivot to a bone in the root SVG's bind coordinates.
use crate::scene::{MAX_COORDINATE, Sample, Track, Value};
use anyhow::{Result, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use skia_safe::Matrix;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Attach {
    pub bone: String,
    /// Bind point in SVG user units. Omit to keep the authored offset.
    at: Option<[f32; 2]>,
    /// 0 releases to ordinary element motion, 1 pins the pivot.
    weight: Option<Value>,
    #[serde(default = "orient")]
    orient: bool,
}

fn orient() -> bool {
    true
}

impl Attach {
    pub(crate) fn tracks(&self) -> impl Iterator<Item = Track<'_>> {
        self.weight.iter().map(|v| (self.bone.as_str(), "attach.weight", &(0.0..=1.0), v))
    }

    pub(crate) fn validate(&self, duration: f64, bones: &BTreeSet<String>) -> Result<()> {
        ensure!(bones.contains(&self.bone), "unknown attachment bone {}", self.bone);
        if let Some(p) = self.at {
            ensure!(p.iter().all(|x| x.abs() <= MAX_COORDINATE), "invalid attachment point");
        }
        for (_, name, range, v) in self.tracks() {
            v.validate(duration, name, range)?;
        }
        Ok(())
    }

    pub(crate) fn delta(
        &self,
        t: Sample,
        bone: Matrix,
        inherited: Matrix,
        pivot: skia_safe::Point,
        from: skia_safe::Point,
    ) -> Result<Matrix> {
        let w = self
            .weight
            .as_ref()
            .map_or(Ok(1.), |v| v.checked(t, "attach.weight", &(0.0..=1.0)))?
            .clamp(0., 1.);
        let to = bone.map_point(self.at.map_or(pivot, |[x, y]| skia_safe::Point::new(x, y)));
        let angle = |m: Matrix| m[3].atan2(m[0]).to_degrees();
        let rotation = if self.orient {
            (angle(bone) - angle(inherited) + 180.).rem_euclid(360.) - 180.
        } else {
            0.
        };
        Ok(Matrix::translate((from.x + w * (to.x - from.x), from.y + w * (to.y - from.y)))
            * Matrix::rotate_deg(w * rotation)
            * Matrix::translate((-from.x, -from.y)))
    }
}
