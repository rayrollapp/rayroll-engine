//! Rigid bodies among siblings, stepped by Rapier at 120 Hz. A backward seek replays from tick zero.
use crate::scene::{Kind, MAX_COORDINATE, Node, SIGNED, Sample, Value, center};
use anyhow::{Context, Result, ensure};
use rapier2d::prelude::*;
use schemars::JsonSchema;
use serde::Deserialize;
use skia_safe::{ContourMeasureIter, Point};

fn unit() -> f32 {
    1.
}
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Body {
    /// Hold still, or follow animated x, y and rotation and push moving bodies. A path collides along its outline.
    #[serde(default)]
    pub fixed: bool,
    /// Collide as a circle of the node's width. Needs equal width and height.
    #[serde(default)]
    pub ball: bool,
    /// Restitution. A contact uses the average of both bodies.
    #[serde(default = "center")]
    #[schemars(range(min = 0, max = 1))]
    pub bounce: f32,
    /// Coulomb friction. A contact uses the average of both bodies.
    #[serde(default = "center")]
    #[schemars(range(min = 0))]
    pub friction: f32,
    /// Mass per square pixel relative to other bodies.
    #[serde(default = "unit")]
    #[schemars(extend("exclusiveMinimum" = 0))]
    pub density: f32,
    /// Multiplier on the downward gravity of 900 pixels/s².
    #[serde(default = "unit")]
    pub gravity: f32,
    /// Starting pixels per second, read when the body starts. Expressions can use the repeat index.
    #[serde(default)]
    pub velocity: [Value; 2],
    /// Starting clockwise degrees per second, read when the body starts.
    #[serde(default)]
    pub spin: Value,
    /// Linear damping rate per second, in the air and in contact.
    #[serde(default)]
    #[schemars(range(min = 0))]
    pub drag: f32,
    /// Angular damping rate per second, in the air and in contact. Not rolling resistance.
    #[serde(default)]
    #[schemars(range(min = 0))]
    pub rolling: f32,
}

// A body's pose is its anchor point. Values read at the start must hold still.
fn still(v: &Value, t: Sample, name: &str) -> Result<f32> {
    ensure!(
        matches!(v, Value::Constant(_) | Value::Expression(_)) && !v.timed(),
        "body reads {name} when it starts, so {name} cannot change over time"
    );
    v.checked(t, name, &SIGNED)
}
fn pose(n: &Node, t: Sample, (w, h): (f32, f32)) -> Pose {
    let (x, y) = (n.x.sample(t) + n.anchor_x * w, n.y.sample(t) + n.anchor_y * h);
    Pose::new(Vector::new(x, y), n.rotation.sample(t).to_radians())
}

type Start = ((f32, f32), Vec<ColliderBuilder>, RigidBodyBuilder);
impl Body {
    pub(crate) fn validate(&self, n: &Node, t: Sample, parent: f64, free: bool) -> Result<()> {
        ensure!(free && parent <= 120., "body needs free layout and at most 120 seconds per clip");
        ensure!(
            n.ballistic.is_none()
                && n.release.is_none()
                && n.motion_path.is_none()
                && n.follow.is_none()
                && n.simulate.is_none()
                && n.layer_references().next().is_none(),
            "body cannot read siblings or combine with ballistic, release, motion_path, follow or simulate"
        );
        let rates = [self.friction, self.drag, self.rolling, self.gravity.abs()];
        ensure!(
            (0.0..=1.).contains(&self.bounce)
                && rates.iter().all(|r| (0.0..=MAX_COORDINATE).contains(r))
                && self.density > 0.,
            "body needs bounce from 0 to 1, nonnegative friction, drag and rolling and positive density"
        );
        self.start(n, t).map(|_| ())
    }
    /// The size, colliders and dynamics at the node's start time.
    fn start(&self, n: &Node, t: Sample) -> Result<Start> {
        let size = |v: &Option<Value>, name| v.as_ref().map_or(Ok(0.), |v| still(v, t, name));
        let (w, h) = (size(&n.width, "width")?, size(&n.height, "height")?);
        let (s, radius) = (still(&n.scale, t, "scale")?, still(&n.radius, t, "radius")?);
        let v = |i: usize| still(&self.velocity[i], t, "body.velocity");
        let (velocity, spin) = (Vector::new(v(0)?, v(1)?), still(&self.spin, t, "body.spin")?);
        ensure!(w > 0. && h > 0. && s > 0., "a body needs a positive width, height and scale");
        if !self.fixed {
            for (v, name) in [(&n.x, "x"), (&n.y, "y"), (&n.rotation, "rotation")] {
                still(v, t, name)?;
            }
        }
        let a = Point::new(n.anchor_x * w, n.anchor_y * h);
        let local = |p: Point| Vector::new((p.x - a.x) * s, (p.y - a.y) * s);
        let (hx, hy, middle) = (w * s / 2., h * s / 2., local(Point::new(w / 2., h / 2.)));
        let r = (radius * s).min(hx.min(hy));
        // Rapier weighs a round box by its core alone, so its true outline sets the mass.
        let mut weight = None;
        let shapes = match n.kind {
            Kind::Path => {
                ensure!(self.fixed, "a path body must be fixed");
                ensure!(
                    n.morph.is_none() && n.reveal.is_none() && n.deform.is_none(),
                    "a path body cannot morph, reveal or deform"
                );
                let mut shapes = Vec::new();
                for contour in ContourMeasureIter::new(&n.local_path()?, false, 1.) {
                    let steps = (contour.length() / 3.).ceil().max(1.) as u32;
                    // Keep corners and curve samples. Straight runs keep only their ends.
                    let mut points: Vec<Vector> = Vec::new();
                    for j in 0..=steps {
                        let (p, _) = contour
                            .pos_tan(contour.length() * j as f32 / steps as f32)
                            .context("invalid path")?;
                        let p = local(p);
                        if let [.., q, r] = points[..]
                            && (r - q).perp_dot(p - r).abs()
                                <= 1e-3 * (r - q).length() * (p - r).length()
                        {
                            points.pop();
                        }
                        points.push(p);
                    }
                    // One-sided outlines in both directions avoid the sideways push of a two-sided polyline.
                    shapes.push(ColliderBuilder::oriented_polyline(points.clone(), None));
                    points.reverse();
                    shapes.push(ColliderBuilder::oriented_polyline(points, None));
                }
                shapes
            }
            _ if self.ball || n.kind == Kind::Ellipse => {
                ensure!(w == h, "an ellipse or ball body needs equal width and height");
                vec![ColliderBuilder::ball(hx)]
            }
            // Full rounding leaves no flat side: a circle or a capsule.
            Kind::Rectangle if r >= hx && r >= hy => vec![ColliderBuilder::ball(r)],
            Kind::Rectangle if r >= hx => vec![ColliderBuilder::capsule_y(hy - r, r)],
            Kind::Rectangle if r >= hy => vec![ColliderBuilder::capsule_x(hx - r, r)],
            Kind::Rectangle if r > 0. => {
                let core = rapier2d::parry::shape::Cuboid::new(Vector::new(hx - r, hy - r));
                let round =
                    rapier2d::parry::shape::RoundCuboid { inner_shape: core, border_radius: r };
                let outline = round.to_polyline(8);
                weight = Some(MassProperties::from_convex_polygon(self.density, &outline));
                vec![ColliderBuilder::round_cuboid(hx - r, hy - r, r)]
            }
            _ => vec![ColliderBuilder::cuboid(hx, hy)],
        };
        let shapes = shapes.into_iter().map(|c| {
            let c = if n.kind == Kind::Path { c } else { c.translation(middle) };
            let c = c.restitution(self.bounce).friction(self.friction).density(self.density);
            weight.map_or(c.clone(), |m| c.mass_properties(m))
        });
        let moves = |v: &Value| v.timed() || matches!(v, Value::Keyframes(_));
        let body = match self.fixed {
            true if [&n.x, &n.y, &n.rotation].into_iter().any(moves) => {
                RigidBodyBuilder::kinematic_position_based()
            }
            true => RigidBodyBuilder::fixed(),
            false => RigidBodyBuilder::dynamic(),
        };
        let body = body
            .pose(pose(n, t, (w, h)))
            .linvel(velocity)
            .angvel(spin.to_radians())
            .gravity_scale(self.gravity)
            .linear_damping(self.drag)
            .angular_damping(self.rolling);
        Ok(((w, h), shapes.collect(), body))
    }
}

struct Item {
    index: usize,
    handle: RigidBodyHandle,
    ticks: [u32; 2],
    size: (f32, f32),
}
pub(crate) struct World {
    pub(crate) tick: u32,
    world: PhysicsWorld,
    items: Vec<Item>,
}

impl World {
    pub(crate) fn new() -> Self {
        let mut world = PhysicsWorld::new();
        world.gravity = Vector::new(0., 900.);
        world.integration_parameters.dt = 1. / 120.;
        world.integration_parameters.length_unit = 100.;
        Self { tick: 0, world, items: Vec::new() }
    }
    /// Add a sibling at its start pose, read on its own clock. `parent` is the sibling clock.
    pub(crate) fn add(&mut self, index: usize, n: &Node, parent: Sample) -> Result<()> {
        let b = n.body.as_deref().context("missing body")?;
        let t = n.local_sample(parent.at(n.start)).context("body outside its parent")?;
        let (size, shapes, body) = b.start(n, t)?;
        let ticks = [n.start, n.start + t.duration].map(|s| parent.at(s).frame(120));
        let handle = self.world.insert_body(body.enabled(ticks[0] == 0));
        for c in shapes {
            self.world.insert_collider(c, Some(handle));
        }
        self.items.push(Item { index, handle, ticks, size });
        Ok(())
    }
    /// Step to `tick`. Bodies take part from their start until their end.
    pub(crate) fn advance<'a>(&mut self, tick: u32, t: Sample, n: impl Fn(usize) -> &'a Node) {
        while self.tick < tick {
            let next = t.at(f64::from(self.tick + 1) / 120.);
            for item in &self.items {
                let body = &mut self.world.bodies[item.handle];
                body.set_enabled((item.ticks[0]..item.ticks[1]).contains(&self.tick));
                if let Some(t) = n(item.index).local_sample(next)
                    && body.is_kinematic()
                {
                    body.set_next_kinematic_position(pose(n(item.index), t, item.size));
                }
            }
            self.world.step();
            self.tick += 1;
        }
    }
    /// The anchor point and clockwise degrees of a moving body by sibling index.
    pub(crate) fn pose(&self, index: usize) -> Result<Option<(f32, f32, f32)>> {
        let item = self.items.binary_search_by_key(&index, |i| i.index).ok(); // added in index order
        let Some(body) =
            item.map(|k| &self.world.bodies[self.items[k].handle]).filter(|b| b.is_dynamic())
        else {
            return Ok(None);
        };
        let (p, a) = (body.translation(), body.rotation().angle().to_degrees());
        ensure!(p.abs().max_element() <= MAX_COORDINATE, "body left the valid range");
        Ok(Some((p.x, p.y, a)))
    }
}
