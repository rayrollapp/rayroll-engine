//! A bounded, arithmetic-only expression language. Parse once, sample without allocation.
use crate::director::Library;
use crate::paths::Measured;
use crate::scene::Sample;
use anyhow::{Context, Result, bail, ensure};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};
use skia_safe::{Point, Rect};
use std::collections::BTreeMap;
use std::sync::LazyLock;

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String")]
pub struct Expression(String, Box<[Term]>, bool, Box<[Target]>, bool);

pub(crate) type Bounds<'a> =
    std::collections::HashMap<String, (Rect, Point, Option<&'a Measured>, Joints)>;
/// A rig's bone matrices from rig units to the parent coordinates, with each pivot.
pub(crate) type Joints = BTreeMap<String, (skia_safe::Matrix, Point)>;
/// Sibling ID and whether the expression needs its measured path.
pub(crate) type Target = (String, bool);

impl Serialize for Expression {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

#[derive(Debug, Clone)]
enum Term {
    Number(f64),
    Slot(usize),
    Field(Box<str>, fn(Rect, Point) -> f32),
    Path(Box<str>, Box<(Term, Reader, Option<Term>)>),
    /// boneX or boneY of a sibling's bone, at its pivot or a rig-space point.
    Bone(Box<BoneRead>, bool),
    Variable(fn(&Sample) -> f64),
    /// A simulate state by slot. Director lowers authored names to s0..s7.
    State(usize),
    Call(Builtin, Box<[Term]>),
    /// nth(i, v0, v1, ...) evaluates only the chosen value.
    Nth(Box<[Term]>),
    /// The parser's message, reported at validation with the node's location.
    Invalid(String),
}

/// Sibling ID, bone name and an optional rig-space point.
type BoneRead = (Box<str>, Box<str>, Option<[Term; 2]>);

fn splitmix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9e3779b97f4a7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}
// Keep 24 bits so rounding to f32 never returns 1.
fn random(seed: f64) -> f64 {
    (splitmix((seed + 0.).to_bits()) >> 40) as f64 / 16777216.
}
fn smooth(x: f64, sample: impl Fn(u64, f64) -> f64) -> f64 {
    let n = x.floor() + 0.;
    let f = x - n;
    let fade = f * f * f * (f * (6. * f - 15.) + 10.);
    let (a, b) = (sample(n.to_bits(), f), sample((n + 1.).to_bits(), f - 1.));
    lerp(a, b, fade)
}
fn signed(x: f64, h: u64) -> f64 {
    if h & 1 == 0 { x } else { -x }
}
fn noise(x: f64) -> f64 {
    smooth(x, |i, dx| signed(2. * dx, splitmix(i)))
}
fn noise2(x: f64, y: f64) -> f64 {
    smooth(y, |j, dy| {
        smooth(x, |i, dx| {
            let h = splitmix(i ^ splitmix(j));
            signed(dx, h) + signed(dy, h >> 1)
        })
    })
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    // An empty map input range is invalid even when both outputs are equal.
    let value = a * (1. - t) + b * t;
    match t {
        _ if !t.is_finite() => f64::NAN,
        0. => a,
        1. => b,
        _ if a == b => a,
        0.0..=1.0 => value.clamp(a.min(b), a.max(b)),
        _ => value,
    }
}

type Reader = fn(&Measured, f64, f64) -> Result<f64>;
fn reader(name: &str) -> Option<Reader> {
    Some(match name {
        "pointX" => |p, u, _| Ok(p.position(u)?.0.x.into()),
        "pointY" => |p, u, _| Ok(p.position(u)?.0.y.into()),
        "normalX" => |p, u, _| Ok((-p.position(u)?.1.y).into()),
        "normalY" => |p, u, _| Ok(p.position(u)?.1.x.into()),
        "tangentAngle" => |p, u, _| Ok(p.at(u, true)?.1.into()),
        "pathLength" => |p, _, _| Ok(p.length),
        "nearestU" => |p, x, y| Ok(p.nearest(Point::new(x as f32, y as f32))?.0),
        "distanceToPath" => |p, x, y| Ok(p.nearest(Point::new(x as f32, y as f32))?.1),
        _ => return None,
    })
}

// Intersect two circles. Clamp unreachable targets to the nearest reach limit.
// Positive bend puts the joint on the +x side of a downward limb.
fn ik2([ax, ay, bx, by, a, b, bend]: [f64; 7], y: bool) -> f64 {
    if a <= 0. || b <= 0. || bend == 0. {
        return f64::NAN;
    }
    let (dx, dy) = (bx - ax, by - ay);
    let d = dx.hypot(dy);
    let (tx, ty) = if d == 0. { (1., 0.) } else { (dx / d, dy / d) };
    let along = if d >= a + b {
        a
    } else if d <= (a - b).abs() {
        if a == b { 0. } else { a.copysign(a - b) }
    } else {
        (d + (a - b) / d * (a + b)) * 0.5
    };
    let across = ((a - along) * (a + along)).max(0.).sqrt().copysign(bend);
    if y { ay + ty * along - tx * across } else { ax + tx * along + ty * across }
}

type Builtin = fn([f64; 7]) -> f64;
fn builtin(name: &str, arity: usize) -> Option<Builtin> {
    Some(match (name, arity) {
        ("sin", 1) => |v| v[0].sin(),
        ("cos", 1) => |v| v[0].cos(),
        ("tan", 1) => |v| v[0].tan(),
        ("asin", 1) => |v| v[0].asin(),
        ("acos", 1) => |v| v[0].acos(),
        ("exp", 1) => |v| v[0].exp(),
        ("log", 1) => |v| v[0].ln(),
        ("abs", 1) => |v| v[0].abs(),
        ("sqrt", 1) => |v| v[0].sqrt(),
        ("floor", 1) => |v| v[0].floor(),
        ("ceil", 1) => |v| v[0].ceil(),
        ("round", 1) => |v| v[0].round(),
        ("noise", 1) => |v| noise(v[0]),
        ("random", 1) => |v| random(v[0]),
        ("min", 2) => |v| v[0].min(v[1]),
        ("max", 2) => |v| v[0].max(v[1]),
        ("pow", 2) => |v| v[0].powf(v[1]),
        ("atan2", 2) => |v| v[0].atan2(v[1]),
        ("noise2", 2) => |v| noise2(v[0], v[1]),
        ("length", 2) => |v| v[0].hypot(v[1]),
        ("ik2X", 7) => |v| ik2(v, false),
        ("ik2Y", 7) => |v| ik2(v, true),
        ("distance", 4) => |[x, y, a, b, ..]| (a - x).hypot(b - y),
        ("angle", 4) => |[x, y, a, b, ..]| (b - y).atan2(a - x).to_degrees(),
        ("dot", 4) => |[x, y, a, b, ..]| x * a + y * b,
        ("cross", 4) => |[x, y, a, b, ..]| x * b - y * a,
        ("lerp", 3) => |[a, b, t, ..]| lerp(a, b, t),
        ("random", 3) => |[s, a, b, ..]| {
            if a <= b { lerp(a, b, random(s)) } else { f64::NAN }
        },
        ("clamp", 3) => |[x, a, b, ..]| if a <= b { x.clamp(a, b) } else { f64::NAN },
        ("smoothstep", 3) => |[a, b, x, ..]| {
            if a >= b {
                return f64::NAN;
            }
            let t = ((x - a) / (b - a)).clamp(0., 1.);
            t * t * (3. - 2. * t)
        },
        ("map", 5) => |[x, a, b, c, d, ..]| lerp(c, d, (x - a) / (b - a)),
        _ => return None,
    })
}

impl Term {
    fn eval(&self, t: &Sample, bounds: Option<&Bounds>, slots: &[f64]) -> f64 {
        let value = match self {
            Self::Number(n) => *n,
            Self::Slot(i) => slots[*i],
            Self::Field(id, get) => bounds
                .and_then(|b| b.get(id.as_ref()))
                .map_or(f64::NAN, |(r, p, ..)| get(*r, *p).into()),
            Self::Path(id, call) => {
                let x = call.0.eval(t, bounds, slots);
                let y = call.2.as_ref().map_or(0., |v| v.eval(t, bounds, slots));
                let Some((_, _, Some(path), _)) = bounds.and_then(|b| b.get(id.as_ref())) else {
                    return f64::NAN;
                };
                if !x.is_finite() || !y.is_finite() {
                    return f64::NAN;
                }
                let x = if call.2.is_some() { x } else { x.clamp(0., 1.) };
                call.1(path, x, y).unwrap_or(f64::NAN)
            }
            Self::Bone(read, y) => {
                let (id, bone, at) = &**read;
                let joint = bounds.and_then(|b| b.get(id.as_ref())?.3.get(bone.as_ref()));
                let Some((m, pivot)) = joint else { return f64::NAN };
                let at = at.as_ref().map(|[x, y]| [x, y].map(|v| v.eval(t, bounds, slots) as f32));
                let p = m.map_point(at.map_or(*pivot, |[x, y]| Point::new(x, y)));
                f64::from(if *y { p.y } else { p.x })
            }
            Self::Variable(f) => f(t),
            Self::State(i) => t.state[*i],
            Self::Call(f, args) => {
                let mut values = [0.; 7];
                for (i, arg) in args.iter().enumerate() {
                    values[i] = arg.eval(t, bounds, slots);
                    if !values[i].is_finite() {
                        return f64::NAN;
                    }
                }
                f(values)
            }
            Self::Nth(args) => {
                let i = args[0].eval(t, bounds, slots).floor();
                if i >= 0. && i < (args.len() - 1) as f64 {
                    args[1 + i as usize].eval(t, bounds, slots)
                } else {
                    f64::NAN
                }
            }
            Self::Invalid(_) => f64::NAN,
        };
        if value.is_finite() { value } else { f64::NAN }
    }

    /// Replace every part that has a value at `t`. Per-point inputs are NaN there.
    fn hold(&mut self, t: &Sample, bounds: Option<&Bounds>, slots: &[f64]) {
        let value = self.eval(t, bounds, slots);
        let hold = |term: &mut Term| term.hold(t, bounds, slots);
        match self {
            _ if value.is_finite() => *self = Self::Number(value),
            Self::Call(_, args) | Self::Nth(args) => args.iter_mut().for_each(hold),
            Self::Path(_, call) => [&mut call.0].into_iter().chain(&mut call.2).for_each(hold),
            Self::Bone(read, _) => read.2.iter_mut().flatten().for_each(hold),
            _ => {}
        }
    }
}

impl Expression {
    /// Compute the parts that all points of a curve edge share. Needs `t.u` to be NaN.
    pub(crate) fn hold(&mut self, t: &Sample, bounds: Option<&Bounds>) {
        let mut slots = Vec::with_capacity(self.1.len());
        for term in &mut self.1 {
            term.hold(t, bounds, &slots);
            slots.push(term.eval(t, bounds, &slots));
        }
    }

    pub(crate) fn sample(&self, t: Sample) -> f64 {
        self.evaluate(t, None)
    }

    pub(crate) fn targets(&self) -> &[Target] {
        &self.3
    }
    pub(crate) fn evaluate(&self, t: Sample, bounds: Option<&Bounds>) -> f64 {
        if self.1.len() == 1 {
            return self.1[0].eval(&t, bounds, &[]);
        }
        self.run::<1>(t, bounds)[0]
    }
    pub(crate) fn run<const N: usize>(&self, t: Sample, bounds: Option<&Bounds>) -> [f64; N] {
        let mut slots = [0.; 96];
        if self.1.len() < N {
            return [f64::NAN; N];
        }
        let (bindings, outputs) = self.1.split_at(self.1.len() - N);
        for (i, term) in bindings.iter().enumerate() {
            slots[i] = term.eval(&t, bounds, &slots[..i]);
            if !slots[i].is_finite() {
                return [f64::NAN; N];
            }
        }
        std::array::from_fn(|i| outputs[i].eval(&t, bounds, &slots[..bindings.len()]))
    }

    /// Whether the value can change between frames of one node.
    pub(crate) fn timed(&self) -> bool {
        self.2
    }

    /// Explain a value that needs a floor contact outside its scope.
    pub(crate) fn scoped(&self, t: &Sample) -> Result<()> {
        let shown = if self.0.is_empty() { String::new() } else { format!(" in {:?}", self.0) };
        ensure!(
            !self.4 || t.bounce.is_some(),
            "bounceTime{shown} requires ballistic.floor on this node or an ancestor"
        );
        Ok(())
    }

    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            self.targets().is_empty(),
            "spatial references require node x, y, width, height, rotation or curve geometry"
        );
        self.validate_syntax()
    }
    pub(crate) fn validate_syntax(&self) -> Result<()> {
        if let Term::Invalid(message) = &self.1[0] {
            let shown: String = self.0.chars().take(80).collect();
            bail!("invalid expression {shown:?}: {message}");
        }
        Ok(())
    }
}

impl TryFrom<String> for Expression {
    type Error = anyhow::Error;
    fn try_from(source: String) -> Result<Self> {
        Self::parse(source, false)
    }
}
impl Expression {
    pub(crate) fn coordinate<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::parse(String::deserialize(d)?, true).map_err(serde::de::Error::custom)
    }
    fn parse(source: String, curve: bool) -> Result<Self> {
        ensure!(source.starts_with('='), "expressions start with =");
        // Keep syntax errors until validation can report the node and field.
        let mut parsed = Self::program(&source[1..], curve, false).unwrap_or_else(|e| {
            let invalid = Box::new([Term::Invalid(e.to_string())]);
            Self(String::new(), invalid, false, Box::new([]), false)
        });
        parsed.0 = source;
        Ok(parsed)
    }
    pub(crate) fn program(body: &str, curve: bool, hsl: bool) -> Result<Self> {
        ensure!(body.len() < 16384, "compiled expression exceeds 16384 bytes");
        let mut p = Parser::new(body, curve, 0);
        let mut terms = vec![p.statement()?];
        while p.eat(';') {
            ensure!(terms.len() <= 96, "too many bindings");
            p.slots = terms.len();
            terms.push(p.statement()?);
        }
        if p.slots == 0 {
            check_size(body.len() + 1)?;
        }
        if hsl {
            for _ in 0..2 {
                ensure!(p.eat(','), "expected hsl(h,s,l)");
                terms.push(p.statement()?);
            }
            ensure!(p.targets.is_empty(), "spatial references unavailable in colors");
        }
        ensure!(p.input.trim().is_empty(), "unexpected input {:?}", p.input);
        Ok(Self(String::new(), terms.into(), p.timed, p.targets.into(), p.bounce))
    }
}

fn check_size(bytes: usize) -> Result<()> {
    ensure!(bytes <= 1024, "expression too long ({bytes} bytes, limit 1024)");
    Ok(())
}

// Ranges are measured back from the end of the parser input. Child uses precede callers.
type Use<'a> = (&'a str, usize, usize, Option<Vec<(usize, usize)>>);
#[derive(Default)]
struct Parser<'a> {
    input: &'a str,
    count: usize,
    timed: bool,
    bounce: bool,
    curve: bool,
    targets: Vec<Target>,
    slots: usize,
    depth: usize,
    author: Option<(&'a Library, &'a Scope<'a>)>,
    uses: Vec<Use<'a>>,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str, curve: bool, slots: usize) -> Self {
        Self { input, curve, slots, ..Self::default() }
    }

    // References cost one term. Charge each shared definition separately.
    fn statement(&mut self) -> Result<Term> {
        let source = self.input;
        self.count = 0;
        let term = self.expr(0)?;
        if self.count > 96 {
            let shown: String =
                source[..source.len() - self.input.len()].chars().take(50).collect();
            bail!("expression exceeds 96 terms ({} terms in {shown:?})", self.count);
        }
        Ok(term)
    }

    fn eat(&mut self, ch: char) -> bool {
        self.input = self.input.trim_start();
        let Some(rest) = self.input.strip_prefix(ch) else {
            return false;
        };
        self.input = rest;
        true
    }

    fn token(&mut self, predicate: impl Fn(char) -> bool) -> &'a str {
        let original = self.input;
        self.input = original.trim_start_matches(predicate);
        &original[..original.len() - self.input.len()]
    }

    fn atom(&mut self) -> Result<Term> {
        self.count += 1;
        self.depth += 1;
        ensure!(self.depth <= 96, "expression nesting exceeds 96 levels");
        let result = self.primary();
        self.depth -= 1;
        result
    }

    fn primary(&mut self) -> Result<Term> {
        if self.eat('@') {
            let i = self.token(|c| c.is_ascii_digit()).parse::<usize>()?;
            ensure!(i < self.slots, "invalid slot reference");
            return Ok(Term::Slot(i));
        }
        if self.eat('-') {
            return Ok(Term::Call(|v| -v[0], Box::new([self.atom()?])));
        }
        if self.eat('(') {
            let v = self.expr(0)?;
            ensure!(self.eat(')'), "missing )");
            return Ok(v);
        }
        let start = self.input;
        if !self.token(|c| c.is_ascii_digit() || c == '.').is_empty() {
            if let Some(exp) = self.input.strip_prefix(['e', 'E']) {
                let digits = exp.strip_prefix(['+', '-']).unwrap_or(exp);
                if digits.starts_with(|c: char| c.is_ascii_digit()) {
                    self.input = digits.trim_start_matches(|c: char| c.is_ascii_digit());
                }
            }
            let n = start[..start.len() - self.input.len()].parse::<f64>()?;
            ensure!(n.is_finite(), "nonfinite number");
            return Ok(Term::Number(n));
        }
        let name = self.token(ident);
        if !name.is_empty() && self.eat('.') {
            let field = self.token(ident);
            self.targets.push((name.to_owned(), false));
            return Ok(Term::Field(
                name.into(),
                match field {
                    "left" => |r, _| r.left,
                    "right" => |r, _| r.right,
                    "top" => |r, _| r.top,
                    "bottom" => |r, _| r.bottom,
                    "centerX" => |r, _| r.center_x(),
                    "centerY" => |r, _| r.center_y(),
                    "width" => |r, _| r.width(),
                    "height" => |r, _| r.height(),
                    "anchorX" => |_, p| p.x,
                    "anchorY" => |_, p| p.y,
                    _ => bail!("unknown spatial field {field:?}"),
                },
            ));
        }
        if !self.eat('(') {
            if self.author.is_some_and(|(_, scope)| scope.contains_key(name)) {
                self.uses.push((name, start.len(), start.len() - name.len(), None));
                return Ok(Term::Number(0.));
            }
            let state =
                name.strip_prefix('s').and_then(|i| i.parse().ok()).filter(|i: &usize| *i < 8);
            self.timed |= matches!(name, "time" | "progress" | "bounceTime") || state.is_some();
            if let Some(i) = state {
                return Ok(Term::State(i));
            }
            self.bounce |= name == "bounceTime";
            return Ok(Term::Variable(match name {
                "u" if self.curve => |t| t.u,
                "sourceX" if self.curve => |t| t.source.x.into(),
                "sourceY" if self.curve => |t| t.source.y.into(),
                "side" if self.curve => |t| t.side,
                "length" if self.curve => |t| t.guide.length,
                "gx" if self.curve => |t| t.guide.origin.x.into(),
                "gy" if self.curve => |t| t.guide.origin.y.into(),
                "tx" | "ny" if self.curve => |t| t.guide.tangent.x.into(),
                "ty" if self.curve => |t| t.guide.tangent.y.into(),
                "nx" if self.curve => |t| -f64::from(t.guide.tangent.y),
                "time" => |t| t.seconds,
                "duration" => |t| t.duration,
                "progress" => |t| t.seconds / t.duration,
                "bounceTime" => |t| t.bounce.map_or(f64::NAN, |c| c.since(t.seconds)),
                "width" => |t| t.canvas.0 as f64,
                "height" => |t| t.canvas.1 as f64,
                "viewportWidth" => |t| t.viewport.0.into(),
                "viewportHeight" => |t| t.viewport.1.into(),
                "index" => |t| t.instance[0] as f64,
                "count" => |t| t.instance[1] as f64,
                "dt" => |_| 1. / 120.,
                "PI" => |_| std::f64::consts::PI,
                "TAU" => |_| std::f64::consts::TAU,
                _ => bail!("unknown variable {name:?}"),
            }));
        }
        if matches!(name, "boneX" | "boneY") {
            self.input = self.input.trim_start();
            let id = self.token(ident);
            ensure!(valid(id) && self.eat(','), "{name} requires a sibling ID and a bone name");
            self.input = self.input.trim_start();
            let bone = self.token(ident);
            ensure!(!bone.is_empty(), "{name} requires a bone name made of letters, digits or _");
            let at = if self.eat(',') {
                let x = self.expr(0)?;
                ensure!(self.eat(','), "{name} requires both x and y of a rig point");
                Some([x, self.expr(0)?])
            } else {
                None
            };
            ensure!(self.eat(')'), "expected ) after {name} arguments");
            self.targets.push((id.into(), false));
            return Ok(Term::Bone(Box::new((id.into(), bone.into(), at)), name == "boneY"));
        }
        if let Some(read) = reader(name) {
            self.input = self.input.trim_start();
            let id = self.token(ident);
            ensure!(valid(id), "{name} requires a sibling ID");
            self.targets.push((id.into(), true));
            let u = if name == "pathLength" {
                Term::Number(0.)
            } else {
                ensure!(self.eat(','), "{name} requires coordinates or a distance fraction");
                self.expr(0)?
            };
            let y = if matches!(name, "nearestU" | "distanceToPath") {
                ensure!(self.eat(','), "{name} requires x and y");
                Some(self.expr(0)?)
            } else {
                None
            };
            ensure!(self.eat(')'), "expected ) after {name} arguments");
            return Ok(Term::Path(id.into(), Box::new((u, read, y))));
        }
        if self.author.is_some_and(|(lib, _)| lib.functions.contains_key(name)) {
            let mut args = vec![];
            if !self.eat(')') {
                loop {
                    let from = self.input.len();
                    let count = self.count;
                    self.statement()?;
                    self.count = count;
                    args.push((from, self.input.len()));
                    if !self.eat(',') {
                        break;
                    }
                }
                ensure!(self.eat(')'), "invalid arguments for {name}");
            }
            self.uses.push((name, start.len(), self.input.len(), Some(args)));
            return Ok(Term::Number(0.));
        }
        let mut args = vec![self.expr(0)?];
        while self.eat(',') {
            args.push(self.expr(0)?);
        }
        ensure!(self.eat(')'), "missing )");
        let n = args.len();
        if name == "nth" && n > 1 {
            return Ok(Term::Nth(args.into_boxed_slice()));
        }
        let call = builtin(name, n).with_context(|| {
            format!("unknown function or wrong argument count: {name}({n} arguments)")
        })?;
        Ok(Term::Call(call, args.into_boxed_slice()))
    }

    fn expr(&mut self, min: u8) -> Result<Term> {
        let mut left = self.atom()?;
        loop {
            self.input = self.input.trim_start();
            let (priority, op): (u8, Builtin) = match self.input.as_bytes().first() {
                Some(b'+') => (1, |v| v[0] + v[1]),
                Some(b'-') => (1, |v| v[0] - v[1]),
                Some(b'*') => (2, |v| v[0] * v[1]),
                Some(b'/') => (2, |v| v[0] / v[1]),
                Some(b'%') => (2, |v| v[0].rem_euclid(v[1])),
                _ => break,
            };
            if priority < min {
                break;
            }
            self.input = &self.input[1..];
            left = Term::Call(op, Box::new([left, self.expr(priority + 1)?]));
        }
        Ok(left)
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Function {
    args: Vec<String>,
    body: String,
}
fn ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
fn valid(s: &str) -> bool {
    !s.is_empty() && !s.starts_with(|c: char| c.is_ascii_digit()) && s.chars().all(ident)
}
fn available(name: &str) -> bool {
    valid(name)
        && !matches!(name, "hsl" | "nth" | "boneX" | "boneY")
        && reader(name).is_none()
        && !(0..=7).any(|n| builtin(name, n).is_some())
}
impl Function {
    pub(crate) fn validate(&self, name: &str, lib: &Library) -> Result<()> {
        ensure!(available(name), "invalid or reserved function {name}");
        ensure!(self.args.len() <= 96 && self.body.len() <= 1024, "oversized function {name}");
        for (i, arg) in self.args.iter().enumerate() {
            ensure!(
                valid(arg) && !self.args[..i].contains(arg),
                "invalid parameter {arg} for {name}"
            );
        }
        let probe = format!("={name}({})", vec!["1"; self.args.len()].join(","));
        lib.program(&probe, &Scope::new(), Some(true)).map(|_| ())
    }
}
type Scope<'a> = BTreeMap<&'a str, String>;

// Core retains a topologically ordered program. In "=time+1;@0*@0" the
// argument occupies slot zero, so serialization never duplicates its tree.
#[derive(Default)]
struct Bindings {
    curve: bool,
    capture: Scope<'static>,
    code: Vec<String>,
    memo: BTreeMap<String, Option<String>>,
}
impl Bindings {
    fn slot(&mut self, body: &str) -> Result<String> {
        let body = body.trim();
        if let Some(Ok(_)) = body.strip_prefix('@').map(str::parse::<usize>) {
            return Ok(body.to_owned());
        }
        if let Some(i) = self.code.iter().position(|v| v == body) {
            return Ok(format!("@{i}"));
        }
        ensure!(self.code.len() < 96, "too many bindings");
        self.code.push(body.to_owned());
        Ok(format!("@{}", self.code.len() - 1))
    }
    fn bind(&mut self, lib: &Library, key: &str, body: &str, scope: &Scope) -> Result<String> {
        if let Some(Ok(_)) = body.strip_prefix('@').map(str::parse::<usize>) {
            return Ok(body.into());
        }
        if let Some(slot) = self.memo.get(key) {
            return slot
                .clone()
                .with_context(|| format!("cyclic local variable or recursive call {key}"));
        }
        ensure!(self.memo.len() < 96, "cyclic or excessive bindings");
        self.memo.insert(key.into(), None);
        let result = self.lower(lib, body, scope)?;
        let slot = self.slot(&result)?;
        self.memo.insert(key.into(), Some(slot.clone()));
        Ok(slot)
    }
    fn lower(&mut self, lib: &Library, s: &str, scope: &Scope) -> Result<String> {
        let mut p = Parser::new(s, self.curve, 0);
        p.author = Some((lib, scope));
        p.statement()?;
        while p.eat(',') {
            p.statement()?;
        }
        ensure!(p.input.is_empty(), "unexpected input {:?}", p.input);
        let mut edits: Vec<(usize, usize, String)> = vec![];
        let rewrite = |from: usize, to: usize, edits: &mut Vec<(usize, usize, String)>| {
            let mut text = s[s.len() - from..s.len() - to].to_owned();
            while edits.last().is_some_and(|e| e.0 <= from && e.1 >= to) {
                let (a, b, v) = edits.pop().unwrap();
                text.replace_range(from - a..from - b, &v);
            }
            text
        };
        for (name, start, end, args) in p.uses {
            let value = if let Some(args) = args {
                let f = &lib.functions[name];
                ensure!(
                    args.len() == f.args.len(),
                    "invalid arguments for {name}, expected {}",
                    f.args.len()
                );
                let mut params = self.capture.clone();
                for (param, (a, b)) in f.args.iter().zip(args).rev() {
                    params.insert(param, self.slot(&rewrite(a, b, &mut edits))?);
                }
                ensure!(!f.body.contains(['@', ';']), "invalid function body");
                let body = f.body.strip_prefix('=').unwrap_or(&f.body);
                self.bind(lib, &format!("{name}{params:?}"), body, &params)
                    .with_context(|| format!("function {name}: {body:?}"))?
            } else {
                let body = &scope[name];
                self.bind(lib, name, body, scope)
                    .with_context(|| format!("vars.{name}: ={body}"))?
            };
            edits.push((start, end, value));
        }
        Ok(rewrite(s.len(), 0, &mut edits))
    }

    // Rebuild only the slots reachable from the result. An unused argument
    // must not register a sibling dependency, read time or fail at runtime.
    fn emit(&self, s: &str, ids: &mut [Option<usize>], live: &mut Vec<String>) -> Result<String> {
        let mut parts = s.split('@');
        let mut out = parts.next().unwrap().to_owned();
        for part in parts {
            let tail = part.trim_start_matches(|c: char| c.is_ascii_digit());
            let i = part[..part.len() - tail.len()].parse::<usize>()?;
            let id = if let Some(id) = ids[i] {
                id
            } else {
                let body = self.emit(&self.code[i], ids, live)?;
                let id = live.len();
                ids[i] = Some(id);
                live.push(body);
                id
            };
            if !self.capture.is_empty() {
                out.push_str(&format!("({}){tail}", live[id]));
                check_size(out.len() + 1)?;
            } else {
                out.push_str(&format!("@{id}{tail}"));
            }
        }
        Ok(out)
    }
}
fn authored(s: &str) -> Result<()> {
    ensure!(
        !s.contains(['@', ';']),
        "reserved Core binding syntax. Use vars in authored formulas. For older compiled Core files, add \"compiled\":true at the root"
    );
    Ok(())
}

// Plain inputs bypass expansion, but still follow the same authoring rules.
pub(crate) fn check_source(document: &mut Value) -> Result<()> {
    fields(document, &SCHEMA, &|s, _| {
        if s.starts_with('=') {
            authored(s).with_context(|| format!("invalid expression {s:?}"))?;
        }
        Ok(())
    })?;
    // Text placeholders hold formulas too.
    let Some(nodes) = document.get_mut("nodes") else { return Ok(()) };
    texts(nodes, &|s| {
        let bodies = s.split("{=").skip(1).map(|tail| tail.split('}').next().unwrap());
        bodies.into_iter().try_for_each(authored).with_context(|| format!("invalid text {s:?}"))
    })
}

static SCHEMA: LazyLock<Value> =
    LazyLock::new(|| crate::director::scene_schema().expect("scene schema"));
impl Library {
    // Props capture the caller’s repeat, leaving dynamic tracks on the receiving node’s clock.
    fn program(&self, s: &str, scope: &Scope, curve: Option<bool>) -> Result<String> {
        check_size(s.len())?;
        authored(s)?;
        let mut bindings = Bindings {
            curve: curve.unwrap_or(true),
            capture: if curve.is_none() {
                ["index", "count"].map(|k| (k, scope[k].clone())).into()
            } else {
                Scope::new()
            },
            ..Default::default()
        };
        let hsl = s.strip_prefix("=hsl(").and_then(|v| v.strip_suffix(')'));
        let body = hsl.unwrap_or(&s[1..]);
        let source = bindings.lower(self, body, scope)?;
        let mut live = Vec::new();
        let mut result = bindings.emit(&source, &mut [None; 96], &mut live)?;
        if let Some(curve) = curve {
            live.push(result);
            result = live.join(";");
            Expression::program(&result, curve, hsl.is_some())?;
        }
        Ok(if hsl.is_some() { format!("=hsl({result})") } else { format!("={result}") })
    }
    pub(crate) fn scene_field(&self, name: &'static str, v: &mut Value) -> Result<()> {
        fields(v, &SCHEMA["properties"][name], &|s, _| self.compile_field(s, &Scope::new(), false))
            .context(name)
    }
    fn compile_field(&self, s: &mut String, scope: &Scope, curve: bool) -> Result<()> {
        if !s.starts_with('=') {
            return Ok(());
        }
        let context = || format!("invalid expression {s:?}");
        if self.functions.is_empty() && scope.is_empty() {
            return authored(s).with_context(context);
        }
        *s = self.program(s, scope, Some(curve)).with_context(context)?;
        Ok(())
    }
    // Compile {=expr} and {=expr:N} like an expression field.
    fn placeholders(&self, text: &mut String, scope: &Scope) -> Result<()> {
        let mut out = String::new();
        let mut rest = text.as_str();
        while let Some((literal, tail)) = rest.split_once("{=") {
            let Some((body, after)) = tail.split_once('}') else { break };
            let (formula, digits) =
                body.rsplit_once(':').map_or((body, None), |(f, n)| (f, Some(n)));
            let mut source = format!("={formula}");
            self.compile_field(&mut source, scope, false)?;
            let digits = digits.map_or(String::new(), |n| format!(":{n}"));
            out += &format!("{literal}{{{source}{digits}}}");
            rest = after;
        }
        *text = out + rest;
        Ok(())
    }
    pub(crate) fn locals(
        &self,
        node: &mut Map<String, Value>,
        component: Option<(&mut Value, &Map<String, Value>, [u32; 2])>,
    ) -> Result<()> {
        let vars = node.remove("vars").unwrap_or_else(|| serde_json::json!({}));
        let vars = vars.as_object().context("vars must be an object")?;
        ensure!(vars.len() <= 96, "too many local variables");
        let mut raw = BTreeMap::new();
        for (name, v) in vars {
            let name = name.as_str();
            let unbound =
                matches!(name, "sourceX" | "sourceY") || Parser::new(name, true, 0).atom().is_err();
            ensure!(valid(name) && unbound, "reserved or invalid var {name}");
            let body = match v {
                Value::Number(n) => n.to_string(),
                Value::String(s) if s.starts_with('=') && !s.contains(['@', ';']) => {
                    s[1..].to_owned()
                }
                _ => bail!("vars.{name} requires a number or =expression"),
            };
            raw.insert(name, body);
        }
        let state = node.get("simulate").and_then(|s| s["state"].as_object());
        let mut state: Vec<_> = state.into_iter().flat_map(|s| s.keys().cloned()).collect();
        state.sort();
        for (i, name) in state.iter().enumerate() {
            ensure!(
                valid(name) && Parser::new(name, true, 0).atom().is_err(),
                "reserved state {name}"
            );
            ensure!(raw.insert(name, format!("s{i}")).is_none(), "state {name} is also a var");
        }
        for (name, body) in &raw {
            self.program(&format!("={body}"), &raw, Some(true))
                .with_context(|| format!("vars.{name}: ={body}"))?;
        }
        for (key, value) in node {
            if let (Value::String(text), "text") = (&mut *value, key.as_str()) {
                self.placeholders(text, &raw).context("text")?;
            } else if !matches!(key.as_str(), "children" | "mask") {
                let field = &SCHEMA["$defs"]["Node"]["properties"][key];
                fields(value, field, &|s, curve| self.compile_field(s, &raw, curve))
                    .with_context(|| key.clone())?;
            }
        }
        if let Some((children, props, [i, n])) = component {
            raw.extend([("index", i.to_string()), ("count", n.to_string())]);
            let capture = |s: &mut String| -> Result<()> {
                for (key, v) in props {
                    let slot = format!("${{{key}}}");
                    if let Some(source) = v.as_str().filter(|v| v.starts_with('='))
                        && s.contains(&slot)
                    {
                        let value = self
                            .program(source, &raw, None)
                            .with_context(|| format!("props.{key}: {source}"))?;
                        *s = if *s == slot {
                            value
                        } else {
                            s.replace(&slot, &format!("({})", &value[1..]))
                        };
                    }
                }
                Ok(())
            };
            fields(children, &SCHEMA["properties"]["nodes"], &|s, _| capture(s))?;
            texts(children, &|s| if s.contains("{=") { capture(s) } else { Ok(()) })?;
        }
        Ok(())
    }
}

// Text placeholders are not schema expression fields. Visit them for prop capture.
fn texts(v: &mut Value, f: &dyn Fn(&mut String) -> Result<()>) -> Result<()> {
    match v {
        Value::Array(a) => a.iter_mut().try_for_each(|v| texts(v, f)),
        Value::Object(o) => o.iter_mut().try_for_each(|(k, v)| match v {
            Value::String(s) if k == "text" => f(s),
            _ if matches!(k.as_str(), "children" | "mask") => texts(v, f),
            _ => Ok(()),
        }),
        _ => Ok(()),
    }
}

// Only visit expression and color fields declared by the scene schema.
fn fields(
    v: &mut Value,
    schema: &Value,
    f: &dyn Fn(&mut String, bool) -> Result<()>,
) -> Result<()> {
    if let Some(r) = schema["$ref"].as_str() {
        return fields(v, &SCHEMA["$defs"][r.rsplit('/').next().unwrap()], f);
    }
    if schema.get("properties").is_none()
        && let Some(options) = schema["anyOf"].as_array()
    {
        for option in options {
            fields(v, option, f)?;
        }
    }
    match v {
        Value::String(s)
            if schema["pattern"] == "^="
                || schema["pattern"] == crate::animation::COLOR_PATTERN =>
        {
            f(s, schema["x-coordinate"] == true)?
        }
        Value::Object(o) => {
            let extra = schema.get("additionalProperties");
            for (k, item) in o {
                let Some(field) = schema["properties"].get(k).or(extra) else { continue };
                if let (Value::Array(items), Some(element)) = (&mut *item, field.get("items")) {
                    for (i, value) in items.iter_mut().enumerate() {
                        fields(value, element, f).with_context(|| format!("{k}[{i}]"))?;
                    }
                } else {
                    fields(item, field, f).with_context(|| k.clone())?;
                }
            }
        }
        Value::Array(a) if schema.get("items").is_some() => {
            for (i, item) in a.iter_mut().enumerate() {
                fields(item, &schema["items"], f).with_context(|| format!("[{i}]"))?;
            }
        }
        _ => (),
    }
    Ok(())
}
