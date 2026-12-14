//! A bounded, arithmetic-only expression language. Parse once, sample without allocation.
use crate::director::{Library, walk};
use crate::scene::Sample;
use anyhow::{Context, Result, bail, ensure};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String")]
pub struct Expression(String, Term, bool);

pub(crate) type Bounds = std::collections::HashMap<String, (skia_safe::Rect, skia_safe::Point)>;

impl Serialize for Expression {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

#[derive(Debug, Clone)]
enum Term {
    Number(f64),
    Spatial(Box<(Term, Vec<String>)>),
    Field(Box<str>, fn(skia_safe::Rect, skia_safe::Point) -> f32),
    Variable(fn(&Sample) -> f64),
    Unary(fn(f64) -> f64, Box<Term>),
    Binary(fn(f64, f64) -> f64, Box<(Term, Term)>),
    /// The parser's message, reported at validation with the node's location.
    Invalid(String),
}

fn smooth(x: f64, sample: impl Fn(f64) -> f64) -> f64 {
    let f = x - x.floor();
    let u = f * f * (3. - 2. * f);
    (1. - u) * sample(x.floor()) + u * sample(x.floor() + 1.)
}

fn noise(x: f64) -> f64 {
    noise_row(x, 0.)
}
fn noise_row(x: f64, row: f64) -> f64 {
    smooth(x, |n| {
        ((n * 127.1 + row * 311.7 + 31.7).sin() * 43758.5453).rem_euclid(1.) * 2. - 1.
    })
}
fn noise2(x: f64, y: f64) -> f64 {
    smooth(y, |row| noise_row(x, row))
}

impl Term {
    fn eval(&self, t: &Sample, bounds: Option<&Bounds>) -> f64 {
        let value = match self {
            Self::Number(n) => *n,
            Self::Spatial(expr) => expr.0.eval(t, bounds),
            Self::Field(id, get) => bounds
                .and_then(|b| b.get(id.as_ref()))
                .map_or(f64::NAN, |&(r, p)| get(r, p).into()),
            Self::Variable(f) => f(t),
            Self::Unary(f, a) => f(a.eval(t, bounds)),
            Self::Binary(f, args) => {
                let (a, b) = (args.0.eval(t, bounds), args.1.eval(t, bounds));
                if !a.is_finite() || !b.is_finite() {
                    return f64::NAN;
                }
                f(a, b)
            }
            Self::Invalid(_) => f64::NAN,
        };
        if value.is_finite() { value } else { f64::NAN }
    }
}

impl Expression {
    pub(crate) fn sample(&self, t: Sample) -> f64 {
        self.1.eval(&t, None)
    }

    pub(crate) fn targets(&self) -> &[String] {
        match &self.1 {
            Term::Spatial(expr) => &expr.1,
            _ => &[],
        }
    }
    pub(crate) fn spatial(&self, t: Sample, bounds: &Bounds) -> f32 {
        self.1.eval(&t, Some(bounds)) as f32
    }

    /// Whether the value can change between frames of one node.
    pub(crate) fn timed(&self) -> bool {
        self.2 && self.targets().is_empty()
    }

    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            self.targets().is_empty(),
            "spatial references require node x, y, width or height"
        );
        if let Term::Invalid(message) = &self.1 {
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
        let body = source
            .strip_prefix('=')
            .context("expressions start with =")?;
        let mut p = Parser(body, 0, false, curve, vec![]);
        // An untagged enum would replace this error with "did not match any variant".
        let parsed = (|| {
            ensure!(source.len() <= 1024, "expression too long");
            let term = p.expr(0)?;
            ensure!(p.0.trim().is_empty(), "unexpected input {:?}", p.0);
            Ok(term)
        })();
        let term = parsed.unwrap_or_else(|e: anyhow::Error| Term::Invalid(e.to_string()));
        let term = if p.4.is_empty() || matches!(term, Term::Invalid(_)) {
            term
        } else {
            Term::Spatial(Box::new((term, p.4)))
        };
        let timed = p.2;
        Ok(Self(source, term, timed))
    }
}

/// Remaining input, the term count and whether time or progress was read, and whether curve variables are available.
struct Parser<'a>(&'a str, usize, bool, bool, Vec<String>);

impl<'a> Parser<'a> {
    fn eat(&mut self, ch: char) -> bool {
        self.0 = self.0.trim_start();
        if let Some(rest) = self.0.strip_prefix(ch) {
            self.0 = rest;
            true
        } else {
            false
        }
    }

    fn token(&mut self, predicate: impl Fn(char) -> bool) -> &'a str {
        let original = self.0;
        self.0 = original.trim_start_matches(predicate);
        &original[..original.len() - self.0.len()]
    }

    fn atom(&mut self) -> Result<Term> {
        self.1 += 1;
        ensure!(self.1 <= 96, "expression exceeds 96 terms");
        if self.eat('-') {
            return Ok(Term::Unary(|x| -x, Box::new(self.atom()?)));
        }
        if self.eat('(') {
            let v = self.expr(0)?;
            ensure!(self.eat(')'), "missing )");
            return Ok(v);
        }
        let start = self.0;
        if !self.token(|c| c.is_ascii_digit() || c == '.').is_empty() {
            if let Some(exp) = self.0.strip_prefix(['e', 'E']) {
                let digits = exp.strip_prefix(['+', '-']).unwrap_or(exp);
                if digits.starts_with(|c: char| c.is_ascii_digit()) {
                    self.0 = digits.trim_start_matches(|c: char| c.is_ascii_digit());
                }
            }
            let n = start[..start.len() - self.0.len()].parse::<f64>()?;
            ensure!(n.is_finite(), "nonfinite number");
            return Ok(Term::Number(n));
        }
        let name = self.token(ident);
        if !name.is_empty() && self.eat('.') {
            let field = self.token(ident);
            self.4.push(name.to_owned());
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
            self.2 |= matches!(name, "time" | "progress");
            return Ok(Term::Variable(match name {
                "u" if self.3 => |t| t.u,
                "side" if self.3 => |t| t.side,
                "length" if self.3 => |t| t.guide.length,
                "gx" if self.3 => |t| t.guide.origin.x.into(),
                "gy" if self.3 => |t| t.guide.origin.y.into(),
                "tx" | "ny" if self.3 => |t| t.guide.tangent.x.into(),
                "ty" if self.3 => |t| t.guide.tangent.y.into(),
                "nx" if self.3 => |t| -f64::from(t.guide.tangent.y),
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
        let a = self.expr(0)?;
        let value = if self.eat(',') {
            let b = self.expr(0)?;
            Term::Binary(
                match name {
                    "min" => f64::min,
                    "max" => f64::max,
                    "pow" => f64::powf,
                    "atan2" => f64::atan2,
                    "noise2" => noise2,
                    _ => bail!("unknown binary function {name:?}"),
                },
                Box::new((a, b)),
            )
        } else {
            Term::Unary(
                match name {
                    "sin" => f64::sin,
                    "cos" => f64::cos,
                    "tan" => f64::tan,
                    "abs" => f64::abs,
                    "sqrt" => f64::sqrt,
                    "floor" => f64::floor,
                    "ceil" => f64::ceil,
                    "round" => f64::round,
                    "noise" => noise,
                    _ => bail!("unknown unary function {name:?}"),
                },
                Box::new(a),
            )
        };
        ensure!(self.eat(')'), "missing )");
        Ok(value)
    }

    fn expr(&mut self, min: u8) -> Result<Term> {
        let mut left = self.atom()?;
        loop {
            self.0 = self.0.trim_start();
            let (priority, op): (u8, fn(f64, f64) -> f64) = match self.0.as_bytes().first() {
                Some(b'+') => (1, |a, b| a + b),
                Some(b'-') => (1, |a, b| a - b),
                Some(b'*') => (2, |a, b| a * b),
                Some(b'/') => (2, |a, b| a / b),
                Some(b'%') => (2, |a, b| a % b),
                _ => break,
            };
            if priority < min {
                break;
            }
            self.0 = &self.0[1..];
            left = Term::Binary(op, Box::new((left, self.expr(priority + 1)?)));
        }
        Ok(left)
    }
}

pub(crate) fn hsl(body: &str) -> Result<[Expression; 3]> {
    ensure!(body.len() <= 1024, "HSL expression too long");
    let mut parser = Parser(body, 0, false, false, vec![]);
    let hue = parser.expr(0)?;
    ensure!(parser.eat(','), "expected hsl(h,s,l)");
    let sat = parser.expr(0)?;
    ensure!(parser.eat(','), "expected hsl(h,s,l)");
    let light = parser.expr(0)?;
    ensure!(parser.0.trim().is_empty(), "unexpected HSL input");
    ensure!(
        parser.4.is_empty(),
        "spatial references are unavailable in colors"
    );
    let timed = parser.2;
    Ok([hue, sat, light].map(|term| Expression(String::new(), term, timed)))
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
impl Function {
    pub(crate) fn validate(&self, name: &str, lib: &Library) -> Result<()> {
        let valid = |s: &str| {
            !s.is_empty() && !s.starts_with(|c: char| c.is_ascii_digit()) && s.chars().all(ident)
        };
        let builtin = |args: &str| {
            Parser(&format!("{name}{args}"), 0, false, false, vec![])
                .atom()
                .is_ok()
        };
        ensure!(
            valid(name) && name != "hsl" && !builtin("(0)") && !builtin("(0,0)"),
            "invalid or reserved function {name}"
        );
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
        let mut probe = format!("={name}({})", vec!["1"; self.args.len()].join(","));
        lib.expand_math(&mut probe)?;
        Expression::parse(probe, true)?.validate()
    }
}
impl Library {
    pub(crate) fn inline(&self, value: &mut Value) -> Result<()> {
        if self.functions.is_empty() {
            return Ok(());
        }
        walk(value, "", &|key, v| {
            if let Value::String(s) = v
                && s.starts_with('=')
                && !matches!(
                    key,
                    "id" | "text" | "src" | "font" | "target" | "guide" | "path"
                )
            {
                self.expand_math(s)?;
            }
            Ok(())
        })
    }
    fn expand_math(&self, s: &mut String) -> Result<()> {
        // Expand innermost calls first. The arithmetic parser consumes each argument.
        for _ in 0..96 {
            ensure!(s.len() <= 1024, "expanded expression too long");
            let Some((pos, name, f)) = s.rmatch_indices('(').find_map(|(pos, _)| {
                let name = s[..pos].trim_end().rsplit(|c| !ident(c)).next()?;
                Some((pos, name, self.functions.get(name)?))
            }) else {
                return Ok(());
            };
            let mut p = Parser(&s[pos + 1..], 0, false, true, vec![]);
            let mut args = Vec::new();
            for i in 0..f.args.len() {
                ensure!(i == 0 || p.eat(','), "missing argument for {name}");
                let rest = p.0;
                p.expr(0)
                    .with_context(|| format!("argument {} for {name}", i + 1))?;
                args.push(&rest[..rest.len() - p.0.len()]);
            }
            ensure!(p.eat(')'), "invalid arguments for {name}");
            let mut out = String::from("(");
            let body = f.body.strip_prefix('=').unwrap_or(&f.body);
            for word in body.split_inclusive(|c| !ident(c)) {
                let token = word.trim_end_matches(|c| !ident(c));
                if let Some(i) = f.args.iter().position(|a| a == token) {
                    out.push_str(&format!("({}){}", args[i], &word[token.len()..]));
                } else {
                    out.push_str(word);
                }
                ensure!(out.len() <= 1024, "expanded expression too long");
            }
            out.push(')');
            let start = s[..pos].trim_end().len() - name.len();
            s.replace_range(start..s.len() - p.0.len(), &out);
        }
        bail!("recursive or excessive function calls")
    }
}
