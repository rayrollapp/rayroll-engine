//! A bounded, arithmetic-only expression language. Parse once, sample without allocation.
use crate::scene::Sample;
use anyhow::{Context, Result, bail, ensure};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, Serializer};

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String")]
pub struct Expression(String, Term, bool);

impl Serialize for Expression {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

#[derive(Debug, Clone)]
enum Term {
    Number(f64),
    Variable(fn(Sample) -> f64),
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
    fn eval(&self, t: Sample) -> f64 {
        let value = match self {
            Self::Number(n) => *n,
            Self::Variable(f) => f(t),
            Self::Unary(f, a) => f(a.eval(t)),
            Self::Binary(f, args) => {
                let (a, b) = (args.0.eval(t), args.1.eval(t));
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
        self.1.eval(t)
    }

    /// Whether the value can change between frames of one node.
    pub(crate) fn timed(&self) -> bool {
        self.2
    }

    pub(crate) fn validate(&self) -> Result<()> {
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
        let body = source
            .strip_prefix('=')
            .context("expressions start with =")?;
        let mut p = Parser(body, 0, false);
        // An untagged enum would replace this error with "did not match any variant".
        let parsed = (|| {
            ensure!(source.len() <= 1024, "expression too long");
            let term = p.expr(0)?;
            ensure!(p.0.trim().is_empty(), "unexpected input {:?}", p.0);
            Ok(term)
        })();
        let term = parsed.unwrap_or_else(|e: anyhow::Error| Term::Invalid(e.to_string()));
        let timed = p.2;
        Ok(Self(source, term, timed))
    }
}

/// Remaining input, the term count and whether time or progress was read.
struct Parser<'a>(&'a str, usize, bool);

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
        let name = self.token(|c| c.is_ascii_alphanumeric() || c == '_');
        if !self.eat('(') {
            self.2 |= matches!(name, "time" | "progress");
            return Ok(Term::Variable(match name {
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
    let mut parser = Parser(body, 0, false);
    let hue = parser.expr(0)?;
    ensure!(parser.eat(','), "expected hsl(h,s,l)");
    let sat = parser.expr(0)?;
    ensure!(parser.eat(','), "expected hsl(h,s,l)");
    let light = parser.expr(0)?;
    ensure!(parser.0.trim().is_empty(), "unexpected HSL input");
    let timed = parser.2;
    Ok([
        Expression(String::new(), hue, timed),
        Expression(String::new(), sat, timed),
        Expression(String::new(), light, timed),
    ])
}
