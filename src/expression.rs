//! A bounded, arithmetic-only expression language. Parse once, sample without allocation.
use crate::director::{Library, walk};
use crate::paths::Measured;
use crate::scene::Sample;
use anyhow::{Context, Result, bail, ensure};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};
use skia_safe::{Point, Rect};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String")]
pub struct Expression(String, Box<[Term]>, bool, Box<[Target]>);

pub(crate) type Bounds<'a> = std::collections::HashMap<String, (Rect, Point, Option<&'a Measured>)>;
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
    Path(Box<str>, Box<(Term, Reader)>),
    Variable(fn(&Sample) -> f64),
    Call(Builtin, Box<[Term]>),
    /// The parser's message, reported at validation with the node's location.
    Invalid(String),
}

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

type Reader = fn(&Measured, f32) -> Result<f64>;
fn reader(name: &str) -> Option<Reader> {
    Some(match name {
        "pointX" => |p, u| Ok(p.position(u)?.0.x.into()),
        "pointY" => |p, u| Ok(p.position(u)?.0.y.into()),
        "normalX" => |p, u| Ok((-p.position(u)?.1.y).into()),
        "normalY" => |p, u| Ok(p.position(u)?.1.x.into()),
        "tangentAngle" => |p, u| Ok(p.at(u, true)?.1.into()),
        "pathLength" => |p, _| Ok(p.length),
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
    if y {
        ay + ty * along - tx * across
    } else {
        ax + tx * along + ty * across
    }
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
            if a <= b {
                lerp(a, b, random(s))
            } else {
                f64::NAN
            }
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
                .map_or(f64::NAN, |&(r, p, _)| get(r, p).into()),
            Self::Path(id, call) => {
                let u = call.0.eval(t, bounds, slots);
                let Some((_, _, Some(path))) = bounds.and_then(|b| b.get(id.as_ref())) else {
                    return f64::NAN;
                };
                if !u.is_finite() {
                    return f64::NAN;
                }
                call.1(path, u.clamp(0., 1.) as f32).unwrap_or(f64::NAN)
            }
            Self::Variable(f) => f(t),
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
            Self::Invalid(_) => f64::NAN,
        };
        if value.is_finite() { value } else { f64::NAN }
    }
}

impl Expression {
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
        self.2 && self.targets().is_empty()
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
            Self(String::new(), invalid, false, Box::new([]))
        });
        parsed.0 = source;
        Ok(parsed)
    }
    pub(crate) fn program(body: &str, curve: bool, hsl: bool) -> Result<Self> {
        check_size(body.len() + 1)?;
        let mut p = Parser::new(body, curve, 0);
        let mut terms = vec![p.statement()?];
        while p.eat(';') {
            ensure!(terms.len() <= 96, "too many bindings");
            p.slots = terms.len();
            terms.push(p.statement()?);
        }
        if hsl {
            for _ in 0..2 {
                ensure!(p.eat(','), "expected hsl(h,s,l)");
                terms.push(p.statement()?);
            }
            ensure!(
                p.targets.is_empty(),
                "spatial references unavailable in colors"
            );
        }
        ensure!(p.input.trim().is_empty(), "unexpected input {:?}", p.input);
        Ok(Self(String::new(), terms.into(), p.timed, p.targets.into()))
    }
}

fn check_size(bytes: usize) -> Result<()> {
    ensure!(
        bytes <= 1024,
        "expression too long ({bytes} bytes, limit 1024)"
    );
    Ok(())
}

#[derive(Default)]
struct Parser<'a> {
    input: &'a str,
    count: usize,
    timed: bool,
    curve: bool,
    targets: Vec<Target>,
    slots: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str, curve: bool, slots: usize) -> Self {
        Self {
            input,
            curve,
            slots,
            ..Self::default()
        }
    }

    // References cost one term. Charge each shared definition separately.
    fn statement(&mut self) -> Result<Term> {
        let source = self.input;
        self.count = 0;
        let term = self.expr(0)?;
        if self.count > 96 {
            let shown: String = source[..source.len() - self.input.len()]
                .chars()
                .take(50)
                .collect();
            bail!(
                "expression exceeds 96 terms ({} terms in {shown:?})",
                self.count
            );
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
            self.timed |= matches!(name, "time" | "progress");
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
                "width" => |t| t.canvas.0 as f64,
                "height" => |t| t.canvas.1 as f64,
                "index" => |t| t.instance[0] as f64,
                "count" => |t| t.instance[1] as f64,
                "PI" => |_| std::f64::consts::PI,
                "TAU" => |_| std::f64::consts::TAU,
                _ => bail!("unknown variable {name:?}"),
            }));
        }
        if let Some(read) = reader(name) {
            self.input = self.input.trim_start();
            let id = self.token(ident);
            ensure!(valid(id), "{name} requires a sibling ID");
            self.targets.push((id.into(), true));
            let u = if name == "pathLength" {
                Term::Number(0.)
            } else {
                ensure!(self.eat(','), "{name} requires a distance fraction");
                self.expr(0)?
            };
            ensure!(self.eat(')'), "expected ) after {name} arguments");
            return Ok(Term::Path(id.into(), Box::new((u, read))));
        }
        let mut args = vec![self.expr(0)?];
        while self.eat(',') {
            args.push(self.expr(0)?);
        }
        ensure!(self.eat(')'), "missing )");
        let n = args.len();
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
fn callee(prefix: &str) -> &str {
    prefix.trim_end().rsplit(|c| !ident(c)).next().unwrap()
}
fn valid(s: &str) -> bool {
    !s.is_empty() && !s.starts_with(|c: char| c.is_ascii_digit()) && s.chars().all(ident)
}
fn available(name: &str) -> bool {
    // Keep the original reserved names. Libraries expand before newer built-ins.
    const RESERVED: &[&str] = &[
        "hsl", "sin", "cos", "tan", "abs", "sqrt", "floor", "ceil", "round", "noise", "min", "max",
        "pow", "atan2", "noise2",
    ];
    valid(name) && !RESERVED.contains(&name)
}
impl Function {
    pub(crate) fn validate(&self, name: &str, lib: &Library) -> Result<()> {
        ensure!(available(name), "invalid or reserved function {name}");
        ensure!(
            self.args.len() <= 96 && self.body.len() <= 1024,
            "oversized function {name}"
        );
        for (i, arg) in self.args.iter().enumerate() {
            ensure!(
                valid(arg) && !self.args[..i].contains(arg),
                "invalid parameter {arg} for {name}"
            );
        }
        let probe = format!("={name}({})", vec!["1"; self.args.len()].join(","));
        lib.check_math(&probe, &Scope::new())
    }
}
type Scope<'a> = BTreeMap<&'a str, String>;

// Core retains a topologically ordered program. In "=time+1;@0*@0" the
// argument occupies slot zero, so serialization never duplicates its tree.
#[derive(Default)]
struct Bindings {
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
        check_size(s.len())?;
        let mut out = String::new();
        let mut start = 0;
        // Keep sibling IDs and fields literal, even when shadowed by a parameter.
        for word in s.split_inclusive(|c| !ident(c)) {
            let token = word.trim_end_matches(|c| !ident(c));
            let prefix = s[..start].trim_end();
            let rest = s[start + token.len()..].trim_start();
            if let Some(body) = scope.get(token)
                && !prefix.ends_with('.')
                && !prefix.strip_suffix('(').is_some_and(|s| {
                    let name = callee(s);
                    reader(name).is_some() && !lib.functions.contains_key(name)
                })
                && !rest.starts_with(['.', '('])
            {
                out.push_str(&self.bind(lib, token, body, scope)?);
                out.push_str(&word[token.len()..]);
            } else {
                out.push_str(word);
            }
            start += word.len();
        }
        // Reduce innermost calls. Only references cross the function boundary.
        while let Some((pos, name, f)) = out.rmatch_indices('(').find_map(|(pos, _)| {
            let name = callee(&out[..pos]);
            Some((pos, name, lib.functions.get(name)?))
        }) {
            let mut p = Parser::new(&out[pos + 1..], true, self.code.len());
            let mut args = Scope::new();
            for param in &f.args {
                ensure!(args.is_empty() || p.eat(','), "missing argument for {name}");
                let rest = p.input;
                p.statement()
                    .with_context(|| format!("{name} argument {param}"))?;
                args.insert(param, self.slot(&rest[..rest.len() - p.input.len()])?);
            }
            ensure!(p.eat(')'), "invalid arguments for {name}");
            let start = out[..pos].trim_end().len() - name.len();
            let end = out.len() - p.input.len();
            ensure!(
                !p.input.starts_with(|c: char| c.is_ascii_digit()),
                "missing operator after {name}"
            );
            let body = f.body.strip_prefix('=').unwrap_or(&f.body);
            ensure!(!body.contains(['@', ';']), "invalid function body");
            let slot = self.bind(lib, &out[start..end], body, &args)?;
            out.replace_range(start..end, &slot);
        }
        Ok(out)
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
            out.push_str(&format!("@{id}{tail}"));
        }
        Ok(out)
    }
}
impl Library {
    fn check_math(&self, s: &str, scope: &Scope) -> Result<()> {
        Expression::parse(self.program(s, scope)?, true)?.validate_syntax()
    }
    fn program(&self, s: &str, scope: &Scope) -> Result<String> {
        // Already compiled Core programs are visited again after node expansion.
        if s.contains(['@', ';']) {
            ensure!(
                scope.is_empty() && s.contains(';'),
                "reserved binding syntax"
            );
            check_size(s.len())?;
            return Ok(s.to_owned());
        }
        let mut bindings = Bindings::default();
        let mut out = bindings.lower(self, s, scope)?;
        if !bindings.code.is_empty() {
            let mut live = Vec::new();
            out = bindings.emit(&out, &mut [None; 96], &mut live)?;
            // Check the aggregate before joining or cloning repeated nodes.
            check_size(out.len() + live.iter().map(|b| b.len() + 1).sum::<usize>())?;
            let start = if out.starts_with("=hsl(") { 5 } else { 1 };
            out.insert_str(start, &(live.join(";") + ";"));
        }
        Ok(out)
    }
    fn bind_fields(&self, v: &mut Value, key: &str, scope: &Scope) -> Result<()> {
        walk(v, key, &|k, v| {
            if let Value::String(s) = v
                && s.starts_with('=')
                && !matches!(
                    k,
                    "id" | "text" | "src" | "font" | "target" | "guide" | "path" | "follow"
                )
            {
                *s = self.program(s, scope).with_context(|| k.to_owned())?;
            }
            Ok(())
        })
    }
    pub(crate) fn inline(&self, v: &mut Value) -> Result<()> {
        if self.functions.is_empty() {
            return Ok(());
        }
        self.bind_fields(v, "", &Scope::new())
    }
    // Resolve each declaration before cloning repeats. Children and masks own
    // separate scopes. The final property parser enforces context (e.g. curve u).
    pub(crate) fn locals(&self, node: &mut Map<String, Value>) -> Result<()> {
        let Some(vars) = node.remove("vars") else {
            return Ok(());
        };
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
        for (name, body) in &raw {
            self.check_math(&format!("={body}"), &raw)
                .with_context(|| format!("vars.{name}"))?;
        }
        for (key, value) in node {
            if !matches!(key.as_str(), "children" | "mask") {
                self.bind_fields(value, key, &raw)?;
            }
        }
        Ok(())
    }
}
