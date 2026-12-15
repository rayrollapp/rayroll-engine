use crate::{
    expression::{Bounds, Joints},
    scene::{SIGNED, Sample, Track, Value},
    validation::not_blank,
};
use anyhow::{Context, Result, bail, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use skia_safe::{Matrix, Point};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rig {
    /// Parents precede children. All pivots and tips use the same SVG bind coordinates.
    #[schemars(length(min = 1, max = 256))]
    bones: Vec<Bone>,
    /// Solved in order after local animation and poses.
    #[serde(default)]
    #[schemars(length(max = 64))]
    ik: Vec<Ik>,
    #[serde(default)]
    pub poses: crate::pose::Poses,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Bone {
    name: String,
    parent: Option<String>,
    pivot: [f32; 2],
    /// Minimum and maximum local rotation in clockwise degrees.
    limits: Option<[f32; 2]>,
    /// Local rotation that IK chains lean toward. A chain without `bend` takes its elbow
    /// side from the shape its bones make at these angles. Bones without it count as 0.
    prefer: Option<f32>,
    #[serde(default)]
    x: Value,
    #[serde(default)]
    y: Value,
    #[serde(default)]
    rotation: Value,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Ik {
    /// First rotating bone in the chain.
    root: String,
    /// Bone carrying the tip. The target x and y are absolute SVG coordinates.
    bone: String,
    tip: [f32; 2],
    x: Value,
    y: Value,
    /// Bend sign as in ik2X. Defaults to the side of the bones' `prefer` angles, else +1.
    /// The opposite side is used only when limits stop the chain bending this way at all.
    bend: Option<f32>,
    /// Clockwise degrees that the tip bone keeps from its drawn direction, whatever
    /// its parents do. The remaining bones reach so the tip still meets the target.
    angle: Option<Value>,
    /// Read x and y in the node's parent coordinates, like a sibling's x and y.
    #[serde(default)]
    outer: bool,
    /// Fail when the tip misses the target by more than half a unit.
    #[serde(default)]
    strict: bool,
}

#[derive(Clone)]
struct Joint {
    parent: Option<usize>,
    pivot: Point,
    shift: Point,
    rotation: f32,
    limits: [f32; 2],
}

impl Joint {
    fn apply(&self, parent: Matrix) -> Matrix {
        parent * Matrix::translate(self.shift) * Matrix::rotate_deg_pivot(self.rotation, self.pivot)
    }
    fn turn(&mut self, from: Point, to: Point, offset: f32) -> f32 {
        if from == Point::default() || to == Point::default() {
            return 0.;
        }
        let old = self.rotation;
        self.set(old + from.cross(to).atan2(from.dot(to)).to_degrees() - offset);
        self.rotation - old
    }
    fn set(&mut self, rotation: f32) {
        let [lo, hi] = self.limits;
        // Pick the equivalent angle nearest the valid interval before clamping.
        let start = (lo + hi) * 0.5 - 180.;
        self.rotation = ((rotation - start).rem_euclid(360.) + start).clamp(lo, hi);
    }
}

impl Rig {
    pub(crate) fn tracks(&self) -> impl Iterator<Item = Track<'_>> {
        let bones = self.bones.iter().flat_map(|b| {
            let id = b.name.as_str();
            [
                (id, "x", &SIGNED, &b.x),
                (id, "y", &SIGNED, &b.y),
                (id, "rotation", &SIGNED, &b.rotation),
            ]
        });
        bones.chain(self.ik.iter().flat_map(|k| {
            let id = k.bone.as_str();
            let angle = k.angle.as_ref().map(|v| (id, "ik.angle", &SIGNED, v));
            [(id, "ik.x", &SIGNED, &k.x), (id, "ik.y", &SIGNED, &k.y)].into_iter().chain(angle)
        }))
    }
    pub(crate) fn names(&self) -> BTreeSet<String> {
        self.bones.iter().map(|b| b.name.clone()).collect()
    }
    /// Siblings read by IK targets, which must resolve before this rig is solved.
    pub(crate) fn references(&self) -> impl Iterator<Item = &crate::expression::Target> {
        self.ik.iter().flat_map(|k| k.x.targets().iter().chain(k.y.targets()))
    }
    /// Bone matrices from rig units to the node's parent coordinates, with their pivots.
    pub(crate) fn joints(&self, bones: &BTreeMap<String, Matrix>, outward: Matrix) -> Joints {
        let pivot = |b: &Bone| Point::new(b.pivot[0], b.pivot[1]);
        self.bones.iter().map(|b| (b.name.clone(), (outward * bones[&b.name], pivot(b)))).collect()
    }
    fn chain(&self, k: &Ik) -> Result<Vec<usize>> {
        let mut chain = Vec::new();
        let mut name = Some(&k.bone);
        for (i, b) in self.bones.iter().enumerate().rev() {
            if name == Some(&b.name) {
                chain.push(i);
                if b.name == k.root {
                    return Ok(chain);
                }
                name = b.parent.as_ref();
            }
        }
        bail!("invalid IK chain from {} to {}", k.root, k.bone)
    }
    pub(crate) fn validate(&self, duration: f64) -> Result<BTreeSet<String>> {
        let mut names = BTreeSet::new();
        ensure!((1..=256).contains(&self.bones.len()), "rig needs 1 to 256 bones");
        ensure!(self.ik.len() <= 64, "rig accepts up to 64 IK targets");
        for b in &self.bones {
            not_blank(&b.name, "bone name")?;
            if let Some(p) = &b.parent {
                ensure!(names.contains(p), "missing or out-of-order parent bone {p}");
            }
            ensure!(names.insert(b.name.clone()), "duplicate bone {}", b.name);
            ensure!(b.pivot.iter().all(|v| SIGNED.contains(v)), "invalid pivot for {}", b.name);
            if let Some([a, z]) = b.limits {
                ensure!(
                    a <= z && SIGNED.contains(&a) && SIGNED.contains(&z),
                    "invalid limits for {}",
                    b.name
                );
            }
            if let Some(p) = b.prefer {
                let [lo, hi] = b.limits.unwrap_or([f32::MIN, f32::MAX]);
                ensure!((lo..=hi).contains(&p), "prefer for {} must lie within its limits", b.name);
            }
        }
        for k in &self.ik {
            let chain = self.chain(k)?;
            ensure!(k.angle.is_none() || chain.len() > 1, "IK angle needs two or more bones");
            let bend = k.bend.unwrap_or(1.);
            ensure!(bend.is_finite() && bend != 0., "invalid IK bend");
            ensure!(k.tip.iter().all(|v| SIGNED.contains(v)), "invalid IK tip");
        }
        for (id, name, range, v) in self.tracks() {
            let label = format!("bone {id} {name}");
            match v {
                // IK targets may read sibling bones and bounds, which resolve when drawing.
                Value::Expression(e) if matches!(name, "ik.x" | "ik.y") => {
                    e.validate_syntax().context(label)?
                }
                _ => v.validate(duration, &label, range)?,
            }
        }
        Ok(names)
    }
    /// Per link from the root: the elbow side and the share of the remaining distance
    /// in the pose that the bones' `prefer` angles make. Constant for the whole clip.
    fn shape(&self, chain: &[usize], tip: Point) -> Option<Vec<(f32, f64)>> {
        chain.iter().find(|&&i| self.bones[i].prefer.is_some())?;
        let (mut m, mut points) = (Matrix::default(), Vec::new());
        for &i in chain.iter().rev() {
            let b = &self.bones[i];
            let p = Point::new(b.pivot[0], b.pivot[1]);
            m = m * Matrix::rotate_deg_pivot(b.prefer.unwrap_or(0.), p);
            points.push(m.map_point(p));
        }
        let end = m.map_point(tip);
        let link = |n: usize| {
            let (p, next) = (points[n], points.get(n + 1).copied().unwrap_or(end));
            let side = if (end - p).cross(next - p) > 0. { -1. } else { 1. };
            (side, f64::from((end - next).length()) / f64::from((end - p).length()))
        };
        Some((0..points.len()).map(link).collect())
    }
    /// `outer` maps the node's parent coordinates to rig units. `views` holds sibling bounds.
    pub(crate) fn solve(
        &self,
        t: Sample,
        outer: Option<Matrix>,
        views: Option<&Bounds>,
    ) -> Result<BTreeMap<String, Matrix>> {
        let poses = self.poses.blend(t)?;
        let sample = |v: &Value| v.checked(t, "bone", &SIGNED);
        let mut indices = BTreeMap::new();
        let mut joints = Vec::new();
        for (i, b) in self.bones.iter().enumerate() {
            let [x, y, r] = poses.get(&b.name).copied().unwrap_or_default();
            let [px, py] = b.pivot;
            let limits = b.limits.unwrap_or([f32::MIN, f32::MAX]);
            joints.push(Joint {
                parent: b.parent.as_ref().map(|p| indices[p]),
                pivot: Point::new(px, py),
                shift: Point::new(sample(&b.x)? + x, sample(&b.y)? + y),
                rotation: (sample(&b.rotation)? + r).clamp(limits[0], limits[1]),
                limits,
            });
            indices.insert(&b.name, i);
        }
        let mut world = vec![Matrix::default(); joints.len()];
        let parent = |j: &Joint, w: &[Matrix]| j.parent.map(|p| w[p]).unwrap_or_default();
        let forward = |joints: &[Joint], w: &mut [Matrix]| {
            for (i, j) in joints.iter().enumerate() {
                w[i] = j.apply(parent(j, w));
            }
        };
        forward(&joints, &mut world);
        for k in &self.ik {
            // Sibling readers such as boneX see the bounds resolved before this node.
            let read = |v: &Value| match v {
                Value::Expression(e) if !e.targets().is_empty() => {
                    let x = e.evaluate(t, views) as f32;
                    ensure!(
                        SIGNED.contains(&x),
                        "invalid IK target for {} at {}s",
                        k.bone,
                        t.seconds
                    );
                    Ok(x)
                }
                _ => sample(v),
            };
            let mut goal = Point::new(read(&k.x)?, read(&k.y)?);
            if k.outer {
                goal = outer.context("outer IK target needs a visible node")?.map_point(goal);
            }
            let (mut target, mut tip) = (goal, Point::new(k.tip[0], k.tip[1]));
            let full = self.chain(k)?;
            let mut chain = &full[..];
            let angle = k.angle.as_ref().map(sample).transpose()?;
            let mut bind = tip;
            if let Some(a) = angle {
                // A fixed tip rotation makes the tip bone's joint the goal of the other bones.
                let leaf = &joints[chain[0]];
                target -= Matrix::rotate_deg(a).map_vector(tip - leaf.pivot);
                (tip, bind) = (leaf.pivot + leaf.shift, leaf.pivot);
                chain = &chain[1..];
            }
            let base = parent(&joints[*chain.last().unwrap()], &world);
            let shape = self.shape(chain, bind);
            let sides: Vec<f32> = match (k.bend, &shape) {
                (Some(b), _) => vec![b; chain.len()],
                (None, Some(s)) => s.iter().map(|l| l.0).collect(),
                (None, None) => vec![1.; chain.len()],
            };
            let shares: Option<Vec<f64>> = shape.map(|s| s.iter().map(|l| l.1).collect());
            let limited = chain.len() > 1 && chain.iter().any(|&i| self.bones[i].limits.is_some());
            let mut other = limited.then(|| joints.clone());
            let (error, bent) =
                aim(&mut joints, chain, base, tip, target, &sides, shares.as_deref());
            // Take the other side only when limits keep the chain from bending the wanted way.
            // A chain that bends that way and meets a limit keeps it and falls short smoothly.
            let flipped: Vec<f32> = sides.iter().map(|s| -s).collect();
            if error > 0.001
                && !bent
                && let Some(other) = &mut other
                && aim(other, chain, base, tip, target, &flipped, shares.as_deref()).0 < error
            {
                joints = other.clone();
            }
            forward(&joints, &mut world);
            if let Some(a) = angle {
                let m = parent(&joints[full[0]], &world);
                joints[full[0]].set(a - m.skew_y().atan2(m.scale_x()).to_degrees());
                forward(&joints, &mut world);
            }
            // Measure the real tip, which a limit on the tip bone can hold back.
            let miss = (goal - world[full[0]].map_point((k.tip[0], k.tip[1]))).length();
            if k.strict && miss > 0.5 {
                let (mut next, mut span, mut longest) = (tip, 0_f32, 0_f32);
                for &i in chain {
                    let a = (next - joints[i].pivot).length();
                    (span, longest, next) =
                        (span + a, longest.max(a), joints[i].pivot + joints[i].shift);
                }
                let root = &joints[*chain.last().unwrap()];
                let d = (target - base.map_point(root.pivot + root.shift)).length();
                let stuck = full.iter().find(|&&i| {
                    let (j, b) = (&joints[i], &self.bones[i]);
                    b.limits.is_some() && j.limits.iter().any(|l| (j.rotation - l).abs() < 0.01)
                });
                let from = format!("the target is {d:.1} units from the chain root");
                let cause = if d > span + 0.25 {
                    format!(": {from}, beyond its full reach of {span:.1}")
                } else if d + 0.25 < 2. * longest - span {
                    format!(": {from}, inside its minimum reach of {:.1}", 2. * longest - span)
                } else if let Some(&i) = stuck {
                    format!(": bone {} stopped at its joint limit", self.bones[i].name)
                } else {
                    String::new()
                };
                bail!("IK target for {} is out of reach by {miss:.1} units{cause}", k.bone);
            }
        }
        for (b, m) in self.bones.iter().zip(&world) {
            ensure!(
                m.is_finite()
                    && SIGNED.contains(&m.translate_x())
                    && SIGNED.contains(&m.translate_y()),
                "bone {} exceeds coordinate limit",
                b.name
            );
        }
        Ok(self.bones.iter().map(|b| b.name.clone()).zip(world).collect())
    }
}

/// Returns the miss and whether some joint bends to its wanted side. `sides` and the
/// optional preferred `shares` of the remaining distance run from the root link.
fn aim(
    joints: &mut [Joint],
    chain: &[usize],
    base: Matrix,
    tip: Point,
    target: Point,
    sides: &[f32],
    shares: Option<&[f64]>,
) -> (f32, bool) {
    // Suffix reach intervals turn an arbitrary chain into successive two-link problems.
    let (mut next, mut span, mut longest) = (tip, 0_f64, 0_f64);
    let mut links = Vec::new();
    for &i in chain {
        let j = &joints[i];
        let axis = next - j.pivot;
        links.push((i, axis, (2. * longest - span).max(0.), span));
        next = j.pivot + j.shift;
        let a = f64::from(axis.length());
        span += a;
        longest = longest.max(a);
    }
    let mut m = base;
    for (n, &(i, axis, min, max)) in links.iter().rev().enumerate() {
        let j = &mut joints[i];
        let mut goal = target - m.map_point(j.pivot + j.shift);
        let (a, d) = (f64::from(axis.length()), f64::from(goal.length()));
        if a > 0. {
            // Without preferences the remaining links share the distance by length.
            let share = shares.map_or(f64::NAN, |s| s[n]);
            let share = if share.is_finite() { share } else { max / (a + max) };
            let b = (d * share).clamp(min.min(max), max);
            let cos = if d == 0. {
                goal = Point::new(1., 0.);
                if a == b { 0. } else { (a - b).signum() }
            } else {
                (d + (a - b) / d * (a + b)) / (2. * a)
            };
            let bend = cos.clamp(-1., 1.).acos().to_degrees() as f32;
            j.turn(j.apply(m).map_vector(axis), goal, bend.copysign(sides[n]));
        }
        m = j.apply(m);
    }
    // Refine constrained chains by rotating the tip about each joint from leaf to root.
    let mut pivots = vec![Point::default(); joints.len()];
    let mut steps = 0;
    let (error, end) = loop {
        let mut m = base;
        for &i in chain.iter().rev() {
            m = joints[i].apply(m);
            pivots[i] = m.map_point(joints[i].pivot);
        }
        let mut end = m.map_point(tip);
        let error = (target - end).length();
        if error <= 0.001 || steps == 24 {
            break (error, end);
        }
        let mut moved = false;
        for &i in chain {
            let p = pivots[i];
            let delta = joints[i].turn(end - p, target - p, 0.);
            moved |= delta != 0.;
            end = Matrix::rotate_deg_pivot(delta, p).map_point(end);
        }
        if !moved {
            break (error, end);
        }
        steps += 1;
    };
    // A positive side turns each link clockwise from the one before it.
    let mut points: Vec<Point> = chain.iter().rev().map(|&i| pivots[i]).collect();
    points.push(end);
    let bent = points.windows(3).zip(sides).any(|(w, s)| {
        let (a, b) = (w[1] - w[0], w[2] - w[1]);
        a.cross(b) * s > 1e-4 * a.length() * b.length()
    });
    (error, bent)
}
