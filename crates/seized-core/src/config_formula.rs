//! The configurator formula language (T11.3, ADR-0174; spec ECC-005, ECC-006, ECF-003, ECF-004,
//! ECF-005, ECF-007): lexing (nested comments, apostrophe text with escapes, numbers with a
//! decimal point), parsing to a syntax tree by the spec's precedence, and evaluation on a
//! project component with `this`, `$Name`, `mc.` and method calls, recursion reported with
//! its chain and errors as values that never stop the calculation.

use crate::config_component::Datum;
use crate::object::{Document, ObjectId};
use std::collections::BTreeMap;

/// A token of a formula.
#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Int(i128),
    Real(f64),
    Str(String),
    Ident(String),
    Param(String),
    Op(&'static str),
}

/// The tokens of `src`; `starts` gets the character each begins at, and `at` ends on the
/// one a refused text begins at.
fn lex(src: &str, starts: &mut Vec<usize>, at: &mut usize) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = src.chars().collect();
    let mut k = 0;
    let mut out = Vec::new();
    while k < c.len() {
        *at = k;
        let ch = c[k];
        if ch.is_whitespace() {
            k += 1;
        } else if ch == '/' && c.get(k + 1) == Some(&'/') {
            while k < c.len() && c[k] != '\n' {
                k += 1;
            }
        } else if ch == '/' && c.get(k + 1) == Some(&'*') {
            // ECF-004: block comments nest.
            let mut depth = 0;
            loop {
                if k + 1 >= c.len() {
                    return Err("A comment is not closed".into());
                }
                if c[k] == '/' && c[k + 1] == '*' {
                    depth += 1;
                    k += 2;
                } else if c[k] == '*' && c[k + 1] == '/' {
                    depth -= 1;
                    k += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    k += 1;
                }
            }
        } else if ch == '\'' {
            // ECF-005: text with backslash escapes.
            let mut s = String::new();
            k += 1;
            loop {
                match c.get(k) {
                    None => return Err("A text is not closed".into()),
                    Some('\'') => {
                        k += 1;
                        break;
                    }
                    Some('\\') => {
                        let e = c.get(k + 1).ok_or("A text is not closed")?;
                        s.push(match e {
                            '\'' => '\'',
                            '\\' => '\\',
                            'n' => '\n',
                            't' => '\t',
                            'r' => '\r',
                            'f' => '\u{c}',
                            other => return Err(format!("Unknown escape \\{other}")),
                        });
                        k += 2;
                    }
                    Some(x) => {
                        s.push(*x);
                        k += 1;
                    }
                }
            }
            out.push(Tok::Str(s));
        } else if ch.is_ascii_digit() {
            let start = k;
            while k < c.len() && c[k].is_ascii_digit() {
                k += 1;
            }
            let mut real = false;
            // A decimal point only when a digit follows: `2.floor` calls a method.
            if c.get(k) == Some(&'.') && c.get(k + 1).is_some_and(char::is_ascii_digit) {
                real = true;
                k += 1;
                while k < c.len() && c[k].is_ascii_digit() {
                    k += 1;
                }
            }
            if matches!(c.get(k), Some('e' | 'E')) {
                let mut j = k + 1;
                if matches!(c.get(j), Some('+' | '-')) {
                    j += 1;
                }
                if c.get(j).is_some_and(char::is_ascii_digit) {
                    real = true;
                    k = j;
                    while k < c.len() && c[k].is_ascii_digit() {
                        k += 1;
                    }
                }
            }
            let text: String = c[start..k].iter().collect();
            out.push(if real {
                Tok::Real(text.parse().map_err(|_| format!("{text} is no number"))?)
            } else {
                Tok::Int(
                    text.parse()
                        .map_err(|_| format!("{text} is too large a number"))?,
                )
            });
        } else if ch == '$' || ch == '§' || ch.is_alphabetic() || ch == '_' {
            let dollar = ch == '$';
            // ECF-022: `§Name` is the child named Name.
            let child = ch == '§';
            if dollar || child {
                k += 1;
            }
            let start = k;
            while k < c.len() && (c[k].is_alphanumeric() || c[k] == '_') {
                k += 1;
            }
            let name: String = c[start..k].iter().collect();
            if name.is_empty() {
                return Err("$ needs a parameter name".into());
            }
            out.push(if dollar {
                Tok::Param(name)
            } else if child {
                Tok::Ident(format!("§{name}"))
            } else {
                Tok::Ident(name)
            });
        } else {
            let two: String = c[k..(k + 2).min(c.len())].iter().collect();
            let op = ["<=", ">=", "<>", ".."]
                .into_iter()
                .find(|o| *o == two)
                .or_else(|| {
                    [
                        "+", "-", "*", "/", "=", "<", ">", "(", ")", ",", ".", "?", ":", "{", "}",
                        "|",
                    ]
                    .into_iter()
                    .find(|o| o.starts_with(ch))
                })
                .ok_or_else(|| format!("Unexpected {ch}"))?;
            k += op.len();
            out.push(Tok::Op(op));
        }
        if out.len() > starts.len() {
            starts.push(*at);
        }
    }
    *at = c.len();
    Ok(out)
}

/// Why a formula does not read, and where: 1-based line and column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxError {
    pub line: u32,
    pub column: u32,
    pub message: String,
}

/// A formula's syntax tree.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Lit(Datum),
    This,
    Mc,
    /// `mroot`: the topmost component above `this` (ECT-017).
    MRoot,
    /// `$Name` on `this`.
    Param(String),
    /// A bare name: a parameter or zero-argument method of `this`.
    Name(String),
    /// A function call by name: `type('config.save')`.
    Func(String, Vec<Expr>),
    /// A collection literal: `Set{1, 2}` (ECM-013).
    Construct(String, Vec<Expr>),
    Member(Box<Expr>, String),
    Call(Box<Expr>, String, Vec<Expr>),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `x | body` or `item, acc | body`: a block given to a collection method (ECF-008).
    Block(Vec<String>, Box<Expr>),
    /// `let a = e let b = f in body` (ECF-016): later definitions see earlier ones.
    Let(Vec<(String, Expr)>, Box<Expr>),
    /// `switch e { case v: case a..b: r … else: d }` (ECF-015): labels sharing a result,
    /// then the default.
    Switch(Box<Expr>, Vec<(Vec<Expr>, Expr)>, Box<Expr>),
    /// `a..b`: a range in a list literal or a case label (ECF-015, ECF-029).
    Range(Box<Expr>, Box<Expr>),
}

/// A literal as it is written in a formula.
fn write_literal(f: &mut std::fmt::Formatter<'_>, d: &Datum) -> std::fmt::Result {
    match d {
        Datum::Null => f.write_str("null"),
        Datum::Bool(b) => write!(f, "{b}"),
        Datum::Int(i) => write!(f, "{i}"),
        Datum::Whole(i) => write!(f, "{i}"),
        Datum::Real(r) => f.write_str(&real_text(*r)),
        Datum::Str(s) => {
            f.write_str("'")?;
            for c in s.chars() {
                match c {
                    '\'' => f.write_str("\\'")?,
                    '\\' => f.write_str("\\\\")?,
                    '\n' => f.write_str("\\n")?,
                    '\t' => f.write_str("\\t")?,
                    '\r' => f.write_str("\\r")?,
                    '\u{c}' => f.write_str("\\f")?,
                    c => write!(f, "{c}")?,
                }
            }
            f.write_str("'")
        }
        // Parsing makes no other literal; evaluation results are shown by the caller.
        other => write!(f, "{}", type_name(other)),
    }
}

/// Formula text reproducing value `d` (ECS-011), components and classes included: a
/// component as `if existsRef('P.A') then ref('P.A') else null endif`, a class as the same
/// with `type`, so that the frozen value falls back to null once its source is gone.
pub fn frozen_formula(doc: &Document, d: &Datum) -> String {
    let all = |l: &[Datum]| {
        l.iter()
            .map(|x| frozen_formula(doc, x))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match d {
        Datum::Component(c) => {
            let name = crate::config_model::absolute_name(doc, *c).replace('\'', "\\'");
            if doc
                .get(*c)
                .is_some_and(|o| o.class == crate::config_component::CLASS_CLASS)
            {
                format!("if existsType('{name}') then type('{name}') else null endif")
            } else {
                format!("if existsRef('{name}') then ref('{name}') else null endif")
            }
        }
        Datum::List(l) => format!("List{{{}}}", all(l)),
        Datum::Set(l) => format!("Set{{{}}}", all(l)),
        Datum::Bag(l) => format!("Bag{{{}}}", all(l)),
        Datum::Pair(a, b) => format!(
            "Pair{{{}, {}}}",
            frozen_formula(doc, a),
            frozen_formula(doc, b)
        ),
        Datum::Map(k, m) => format!(
            "{}{{{}}}",
            k.name(),
            m.iter()
                .map(|(a, b)| format!(
                    "Pair{{{}, {}}}",
                    frozen_formula(doc, a),
                    frozen_formula(doc, b)
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        // Without the sign that starts a formula: this may stand inside a list.
        other => literal_formula(other)
            .and_then(|f| f.strip_prefix('=').map(String::from))
            .unwrap_or_else(|| "null".into()),
    }
}

/// Formula text that evaluates to value `d`: scalars as literals, collections, pairs and
/// maps as their constructors (`List{…}`, `Map{Pair{k, v}, …}`); none for a component, which
/// has no literal.
pub fn literal_formula(d: &Datum) -> Option<String> {
    fn expr(d: &Datum) -> Option<Expr> {
        let all = |l: &[Datum]| l.iter().map(expr).collect::<Option<Vec<_>>>();
        Some(match d {
            Datum::Component(_) => return None,
            Datum::List(l) => Expr::Construct("List".into(), all(l)?),
            Datum::Set(l) => Expr::Construct("Set".into(), all(l)?),
            Datum::Bag(l) => Expr::Construct("Bag".into(), all(l)?),
            Datum::Pair(a, b) => Expr::Construct("Pair".into(), vec![expr(a)?, expr(b)?]),
            Datum::Map(k, m) => Expr::Construct(
                k.name().into(),
                m.iter()
                    .map(|(a, b)| Some(Expr::Construct("Pair".into(), vec![expr(a)?, expr(b)?])))
                    .collect::<Option<Vec<_>>>()?,
            ),
            scalar => Expr::Lit(scalar.clone()),
        })
    }
    expr(d).map(|e| format!("={e}"))
}

fn write_list(f: &mut std::fmt::Formatter<'_>, items: &[Expr]) -> std::fmt::Result {
    for (k, x) in items.iter().enumerate() {
        if k > 0 {
            f.write_str(", ")?;
        }
        write!(f, "{x}")?;
    }
    Ok(())
}

/// An operand written inside another expression: compound ones in parentheses, so the text
/// parses back to the same tree.
struct Operand<'a>(&'a Expr);

impl std::fmt::Display for Operand<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Expr::Binary(..)
            | Expr::Cond(..)
            | Expr::Unary(..)
            | Expr::Let(..)
            | Expr::Switch(..)
            | Expr::Range(..) => write!(f, "({})", self.0),
            e => write!(f, "{e}"),
        }
    }
}

/// The formula text of an expression (ECM-021: the formula inspector's Expression column).
/// It parses back to the same tree; comments and the original spacing are not kept.
impl std::fmt::Display for Expr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Expr::Lit(d) => write_literal(f, d),
            Expr::This => f.write_str("this"),
            Expr::Mc => f.write_str("mc"),
            Expr::MRoot => f.write_str("mroot"),
            Expr::Param(p) => write!(f, "${p}"),
            Expr::Name(n) => f.write_str(n),
            Expr::Func(n, args) => {
                write!(f, "{n}(")?;
                write_list(f, args)?;
                f.write_str(")")
            }
            Expr::Construct(k, items) => {
                write!(f, "{k}{{")?;
                write_list(f, items)?;
                f.write_str("}")
            }
            Expr::Member(t, p) => write!(f, "{}.${p}", Operand(t)),
            Expr::Call(t, m, args) => {
                write!(f, "{}.{m}", Operand(t))?;
                if args.is_empty() {
                    return Ok(());
                }
                f.write_str("(")?;
                write_list(f, args)?;
                f.write_str(")")
            }
            Expr::Unary("-", x) => write!(f, "-{}", Operand(x)),
            Expr::Unary(op, x) => write!(f, "{op} {}", Operand(x)),
            Expr::Binary(op, l, r) => write!(f, "{} {op} {}", Operand(l), Operand(r)),
            Expr::Cond(c, a, b) => write!(f, "{} ? {} : {}", Operand(c), Operand(a), Operand(b)),
            Expr::Block(names, body) => write!(f, "{} | {body}", names.join(", ")),
            Expr::Let(defs, body) => {
                for (n, e) in defs {
                    write!(f, "let {n} = {e} ")?;
                }
                write!(f, "in {body}")
            }
            Expr::Switch(s, cases, d) => {
                write!(f, "switch {} {{", Operand(s))?;
                for (labels, r) in cases {
                    for l in labels {
                        write!(f, "case {l}: ")?;
                    }
                    write!(f, "{r} ")?;
                }
                write!(f, "else: {d}}}")
            }
            Expr::Range(a, b) => write!(f, "{}..{}", Operand(a), Operand(b)),
        }
    }
}

/// `e`, a formula of the component installed as `name`, written so that it gives the same on
/// the component around it (ECM-016): `this` becomes `§name`, `mc` the component itself, and
/// bare parameters (`is_parameter` tells them) and methods are asked of `§name`. Block, `let` and `trigger` names stay.
pub fn seen_from_outside(e: &Expr, name: &str, is_parameter: &dyn Fn(&str) -> bool) -> Expr {
    /// The component, and what its parameters are.
    type Inner<'a> = (Expr, &'a dyn Fn(&str) -> bool);
    fn go(e: &Expr, inner: &Inner, bound: &mut Vec<String>) -> Expr {
        fn all(l: &[Expr], inner: &Inner, bound: &mut Vec<String>) -> Vec<Expr> {
            l.iter().map(|x| go(x, inner, bound)).collect()
        }
        let of = |m: &str, args| Expr::Call(Box::new(inner.0.clone()), m.into(), args);
        match e {
            Expr::This => inner.0.clone(),
            Expr::Mc => Expr::This,
            Expr::Lit(_) | Expr::MRoot => e.clone(),
            Expr::Param(p) => Expr::Member(Box::new(inner.0.clone()), p.clone()),
            // `parameter` names the parameter being evaluated, `trigger` its caller's.
            Expr::Name(n) if bound.contains(n) || n == "trigger" || n == "parameter" => e.clone(),
            Expr::Name(n) if inner.1(n) => Expr::Member(Box::new(inner.0.clone()), n.clone()),
            Expr::Name(n) => of(n, Vec::new()),
            Expr::Func(f, a) if f == "parameter" => of(f, all(a, inner, bound)),
            Expr::Func(f, a) => Expr::Func(f.clone(), all(a, inner, bound)),
            Expr::Construct(k, a) => Expr::Construct(k.clone(), all(a, inner, bound)),
            Expr::Member(t, p) => Expr::Member(Box::new(go(t, inner, bound)), p.clone()),
            Expr::Call(t, m, a) => Expr::Call(
                Box::new(go(t, inner, bound)),
                m.clone(),
                all(a, inner, bound),
            ),
            Expr::Unary(op, x) => Expr::Unary(op, Box::new(go(x, inner, bound))),
            Expr::Binary(op, l, r) => Expr::Binary(
                op,
                Box::new(go(l, inner, bound)),
                Box::new(go(r, inner, bound)),
            ),
            Expr::Cond(c, a, b) => Expr::Cond(
                Box::new(go(c, inner, bound)),
                Box::new(go(a, inner, bound)),
                Box::new(go(b, inner, bound)),
            ),
            Expr::Block(names, body) => {
                let n = bound.len();
                bound.extend(names.iter().cloned());
                let body = go(body, inner, bound);
                bound.truncate(n);
                Expr::Block(names.clone(), Box::new(body))
            }
            Expr::Let(defs, body) => {
                let n = bound.len();
                let defs = defs
                    .iter()
                    .map(|(d, x)| {
                        let x = go(x, inner, bound);
                        bound.push(d.clone());
                        (d.clone(), x)
                    })
                    .collect();
                let body = go(body, inner, bound);
                bound.truncate(n);
                Expr::Let(defs, Box::new(body))
            }
            Expr::Switch(s, cases, d) => Expr::Switch(
                Box::new(go(s, inner, bound)),
                cases
                    .iter()
                    .map(|(l, r)| (all(l, inner, bound), go(r, inner, bound)))
                    .collect(),
                Box::new(go(d, inner, bound)),
            ),
            Expr::Range(a, b) => {
                Expr::Range(Box::new(go(a, inner, bound)), Box::new(go(b, inner, bound)))
            }
        }
    }
    let inner = (Expr::Name(format!("§{name}")), is_parameter);
    go(e, &inner, &mut Vec::new())
}

/// How deep formulas may nest (ADR-0182): set from the startup file's stack size, 400
/// levels by default.
static MAX_NESTING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(400);

/// Nesting levels per MB of stack (ADR-0182, measured in a release build: 400, 800 and 3 200
/// levels fit 1, 2 and 8 MB).
pub const LEVELS_PER_MB: usize = 400;

/// How deep formulas may nest.
pub fn max_nesting() -> usize {
    MAX_NESTING.load(std::sync::atomic::Ordering::Relaxed)
}

/// Sets how deep formulas may nest (ADR-0182, ECA-057): from the stack size option.
pub fn set_max_nesting(levels: usize) {
    MAX_NESTING.store(levels.max(1), std::sync::atomic::Ordering::Relaxed);
}

/// The nesting a stack of `bytes` holds (ECA-057).
pub fn nesting_for_stack(bytes: usize) -> usize {
    (bytes / (1 << 20)).max(1) * LEVELS_PER_MB
}

/// The error of a formula nesting deeper than allowed.
fn too_deep() -> String {
    format!(
        "The formula nests deeper than {} levels: raise the stack size (-Xss) in the startup file",
        max_nesting()
    )
}

struct Parser {
    toks: Vec<Tok>,
    k: usize,
    /// While parsing a switch's subject a name followed by `{` is no collection literal.
    no_brace: bool,
    /// How deep the parse is (ADR-0182).
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.k)
    }

    fn is_op(&self, op: &str) -> bool {
        matches!(self.peek(), Some(Tok::Op(o)) if *o == op)
    }

    fn is_word(&self, w: &str) -> bool {
        matches!(self.peek(), Some(Tok::Ident(i)) if i == w)
    }

    fn expect(&mut self, op: &str) -> Result<(), String> {
        if self.is_op(op) {
            self.k += 1;
            Ok(())
        } else {
            Err(format!("{op} expected at token {}", self.k + 1))
        }
    }

    fn expect_word(&mut self, w: &str) -> Result<(), String> {
        if self.is_word(w) {
            self.k += 1;
            Ok(())
        } else {
            Err(format!("{w} expected at token {}", self.k + 1))
        }
    }

    /// Runs `f` one nesting level deeper (ADR-0182): refused beyond the limit; the stack
    /// grows on the heap when it runs short, so the limit and not the thread decides.
    fn deeper<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> {
        if self.depth >= max_nesting() {
            return Err(too_deep());
        }
        self.depth += 1;
        let r = crate::nesting::on_enough_stack(|| f(self));
        self.depth -= 1;
        r
    }

    fn expr(&mut self) -> Result<Expr, String> {
        self.deeper(Self::expr_inner)
    }

    fn expr_inner(&mut self) -> Result<Expr, String> {
        let c = self.logic()?;
        if self.is_op("?") {
            self.k += 1;
            let a = self.expr()?;
            self.expect(":")?;
            let b = self.expr()?;
            return Ok(Expr::Cond(Box::new(c), Box::new(a), Box::new(b)));
        }
        Ok(c)
    }

    fn logic(&mut self) -> Result<Expr, String> {
        let mut l = self.comparison()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Ident(w)) if w == "and" => "and",
                Some(Tok::Ident(w)) if w == "or" => "or",
                Some(Tok::Ident(w)) if w == "implies" => "implies",
                _ => return Ok(l),
            };
            self.k += 1;
            let r = self.comparison()?;
            l = Expr::Binary(op, Box::new(l), Box::new(r));
        }
    }

    fn comparison(&mut self) -> Result<Expr, String> {
        let l = self.additive()?;
        for op in ["=", "<>", "<=", ">=", "<", ">"] {
            if self.is_op(op) {
                self.k += 1;
                let r = self.additive()?;
                return Ok(Expr::Binary(op, Box::new(l), Box::new(r)));
            }
        }
        Ok(l)
    }

    fn additive(&mut self) -> Result<Expr, String> {
        let mut l = self.multiplicative()?;
        while let Some(op) = ["+", "-"].into_iter().find(|o| self.is_op(o)) {
            self.k += 1;
            let r = self.multiplicative()?;
            l = Expr::Binary(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn multiplicative(&mut self) -> Result<Expr, String> {
        let mut l = self.unary()?;
        while let Some(op) = ["*", "/"].into_iter().find(|o| self.is_op(o)) {
            self.k += 1;
            let r = self.unary()?;
            l = Expr::Binary(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        self.deeper(Self::unary_inner)
    }

    fn unary_inner(&mut self) -> Result<Expr, String> {
        if self.is_op("-") {
            self.k += 1;
            return Ok(Expr::Unary("-", Box::new(self.unary()?)));
        }
        if self.is_word("not") {
            self.k += 1;
            return Ok(Expr::Unary("not", Box::new(self.unary()?)));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Expr, String> {
        let mut e = self.primary()?;
        while self.is_op(".") {
            self.k += 1;
            match self.peek().cloned() {
                Some(Tok::Param(p)) => {
                    self.k += 1;
                    e = Expr::Member(Box::new(e), p);
                }
                Some(Tok::Ident(m)) => {
                    self.k += 1;
                    let args = if self.is_op("(") {
                        self.args()?
                    } else {
                        Vec::new()
                    };
                    e = Expr::Call(Box::new(e), m, args);
                }
                _ => {
                    return Err(format!(
                        "A method or $parameter expected at token {}",
                        self.k + 1
                    ));
                }
            }
        }
        Ok(e)
    }

    /// The names of a block starting here (`x |` or `a, b |`), if one does.
    fn block_names(&self) -> Option<Vec<String>> {
        let mut names = Vec::new();
        let mut k = self.k;
        loop {
            match self.toks.get(k) {
                Some(Tok::Ident(n)) => names.push(n.clone()),
                _ => return None,
            }
            match self.toks.get(k + 1) {
                Some(Tok::Op("|")) => return Some(names),
                Some(Tok::Op(",")) => k += 2,
                _ => return None,
            }
        }
    }

    fn args(&mut self) -> Result<Vec<Expr>, String> {
        self.expect("(")?;
        let mut v = Vec::new();
        if self.is_op(")") {
            self.k += 1;
            return Ok(v);
        }
        loop {
            if let Some(names) = self.block_names() {
                self.k += names.len() * 2;
                let body = self.expr()?;
                v.push(Expr::Block(names, Box::new(body)));
            } else {
                v.push(self.expr()?);
            }
            if self.is_op(",") {
                self.k += 1;
            } else {
                self.expect(")")?;
                return Ok(v);
            }
        }
    }

    fn primary(&mut self) -> Result<Expr, String> {
        let t = self.peek().cloned().ok_or("The formula ends too early")?;
        self.k += 1;
        Ok(match t {
            Tok::Int(i) => Expr::Lit(Datum::whole(i)),
            Tok::Real(r) => Expr::Lit(Datum::Real(r)),
            Tok::Str(s) => Expr::Lit(Datum::Str(s)),
            Tok::Param(p) => Expr::Param(p),
            Tok::Op("(") => {
                let e = self.expr()?;
                self.expect(")")?;
                e
            }
            Tok::Ident(w) => match w.as_str() {
                "true" => Expr::Lit(Datum::Bool(true)),
                "false" => Expr::Lit(Datum::Bool(false)),
                "null" => Expr::Lit(Datum::Null),
                "this" => Expr::This,
                "mc" => Expr::Mc,
                "mroot" => Expr::MRoot,
                "if" => {
                    let c = self.expr()?;
                    self.expect_word("then")?;
                    let a = self.expr()?;
                    self.expect_word("else")?;
                    let b = self.expr()?;
                    // ECF-015: `endif` closes it; formulas written without it still read.
                    if self.is_word("endif") {
                        self.k += 1;
                    }
                    Expr::Cond(Box::new(c), Box::new(a), Box::new(b))
                }
                "let" => {
                    let mut defs = Vec::new();
                    loop {
                        let name = match self.peek().cloned() {
                            Some(Tok::Ident(n)) => n,
                            _ => {
                                return Err(format!(
                                    "A variable name expected at token {}",
                                    self.k + 1
                                ));
                            }
                        };
                        self.k += 1;
                        self.expect("=")?;
                        defs.push((name, self.expr()?));
                        if self.is_word("let") {
                            self.k += 1;
                        } else {
                            break;
                        }
                    }
                    self.expect_word("in")?;
                    Expr::Let(defs, Box::new(self.expr()?))
                }
                "switch" => {
                    self.no_brace = true;
                    let subject = self.expr();
                    self.no_brace = false;
                    let subject = subject?;
                    self.expect("{")?;
                    let mut cases = Vec::new();
                    let mut labels: Vec<Expr> = Vec::new();
                    loop {
                        if self.is_word("case") {
                            self.k += 1;
                            let a = self.additive()?;
                            let label = if self.is_op("..") {
                                self.k += 1;
                                Expr::Range(Box::new(a), Box::new(self.additive()?))
                            } else {
                                a
                            };
                            if cases
                                .iter()
                                .any(|(ls, _): &(Vec<Expr>, Expr)| ls.contains(&label))
                                || labels.contains(&label)
                            {
                                return Err(format!("case {label} is given twice"));
                            }
                            labels.push(label);
                            self.expect(":")?;
                            if self.is_word("case") || self.is_word("else") {
                                continue;
                            }
                            let r = self.expr()?;
                            cases.push((std::mem::take(&mut labels), r));
                        } else if self.is_word("else") {
                            if !labels.is_empty() {
                                return Err("A case needs a result before else".into());
                            }
                            self.k += 1;
                            self.expect(":")?;
                            let d = self.expr()?;
                            self.expect("}")?;
                            break Expr::Switch(Box::new(subject), cases, Box::new(d));
                        } else {
                            return Err("A switch needs an else: default".into());
                        }
                    }
                }
                _ if self.is_op("(") => {
                    let args = self.args()?;
                    Expr::Func(w, args)
                }
                // ECM-013: `List{1, 2}`, `Set{…}`, `Map{Pair{'k', 'v'}}`.
                _ if self.is_op("{") && !self.no_brace => {
                    self.k += 1;
                    let mut items = Vec::new();
                    if self.is_op("}") {
                        self.k += 1;
                    } else {
                        loop {
                            let item = self.expr()?;
                            // ECF-029: `List{0..10}`.
                            if self.is_op("..") {
                                self.k += 1;
                                let to = self.expr()?;
                                items.push(Expr::Range(Box::new(item), Box::new(to)));
                            } else {
                                items.push(item);
                            }
                            if self.is_op(",") {
                                self.k += 1;
                            } else {
                                self.expect("}")?;
                                break;
                            }
                        }
                    }
                    Expr::Construct(w, items)
                }
                _ => Expr::Name(w),
            },
            Tok::Op(o) => {
                self.k -= 1;
                return Err(format!("Unexpected {o} at token {}", self.k + 1));
            }
        })
    }
}

/// Parses formula `text` (with or without its leading `=`).
pub fn parse(text: &str) -> Result<Expr, String> {
    parse_at(text).map_err(|e| e.message)
}

/// [`parse`], with where the text stops making sense (MCP-007).
pub fn parse_at(text: &str) -> Result<Expr, SyntaxError> {
    let body = text.trim_start();
    let body = body.strip_prefix('=').unwrap_or(body);
    let before = &text[..text.len() - body.len()];
    let (mut starts, mut at) = (Vec::new(), 0);
    parse_body(body.trim_end(), &mut starts, &mut at).map_err(|message| {
        let read: String = before.chars().chain(body.chars().take(at)).collect();
        let line = read.rsplit('\n').next().unwrap_or("");
        SyntaxError {
            line: read.matches('\n').count() as u32 + 1,
            column: line.chars().count() as u32 + 1,
            message,
        }
    })
}

fn parse_body(body: &str, starts: &mut Vec<usize>, at: &mut usize) -> Result<Expr, String> {
    let mut p = Parser {
        toks: lex(body, starts, at)?,
        k: 0,
        no_brace: false,
        depth: 0,
    };
    let e = p.expr().and_then(|e| {
        if p.k < p.toks.len() {
            return Err(format!("Unexpected text at token {}", p.k + 1));
        }
        Ok(e)
    });
    // The parser stands on the token it refused, or behind the last one.
    if let (Err(_), Some(start)) = (&e, starts.get(p.k)) {
        *at = *start;
    }
    e
}

/// Parses a comma-separated list of formulas (an `arguments` attribute, ECU-025); empty
/// text is no arguments.
pub fn parse_list(text: &str) -> Result<Vec<Expr>, String> {
    let body = text.trim().strip_prefix('=').unwrap_or(text.trim()).trim();
    // ECS-048 writes argument lists as `List{a, b}`.
    let body = body
        .strip_prefix("List{")
        .and_then(|b| b.strip_suffix('}'))
        .unwrap_or(body);
    let toks = lex(body, &mut Vec::new(), &mut 0)?;
    if toks.is_empty() {
        return Ok(Vec::new());
    }
    let mut p = Parser {
        toks,
        k: 0,
        no_brace: false,
        depth: 0,
    };
    let mut out = vec![p.expr()?];
    while p.is_op(",") {
        p.k += 1;
        out.push(p.expr()?);
    }
    if p.k < p.toks.len() {
        return Err(format!("Unexpected text at token {}", p.k + 1));
    }
    Ok(out)
}

/// The dotted name of `trigger.<a>[.<b>…]` written as calls without arguments.
fn trigger_var(e: &Expr) -> Option<String> {
    match e {
        Expr::Name(n) if n == "trigger" => Some(n.clone()),
        Expr::Call(t, m, args) if args.is_empty() => Some(format!("{}.{m}", trigger_var(t)?)),
        _ => None,
    }
}

/// Whether `name` is a web call's parameter, `trigger.params.<name>` (null when not given).
fn is_trigger_param(name: &str) -> bool {
    name.strip_prefix("trigger.params.")
        .is_some_and(|p| !p.is_empty() && !p.contains('.'))
}

/// Whether `e` is `parameter('…')`, on `this` or on another component.
fn parameter_ref(e: &Expr) -> bool {
    matches!(e, Expr::Func(f, _) if f == "parameter")
        || matches!(e, Expr::Call(_, m, _) if m == "parameter")
}

/// The parameter a writable receiver names (ECU-039): `parameter('Name')`, with or without
/// `.value`, on `this` or on the component before it, evaluated with the variables `vars`
/// (ECU-027: a loop's or a data table's row); the component and the name.
pub fn receiver(
    doc: &Document,
    this: ObjectId,
    vars: &BTreeMap<String, Datum>,
    text: &str,
) -> Result<(ObjectId, String), String> {
    let e = parse(text)?;
    let e = match e {
        Expr::Call(t, v, args) if v == "value" && args.is_empty() && parameter_ref(&t) => *t,
        other => other,
    };
    let mut cx = Context::new(doc).with_vars(vars.clone());
    let (component, args) = match &e {
        Expr::Func(f, args) if f == "parameter" => (this, args),
        Expr::Call(target, m, args) if m == "parameter" => match cx.eval(target, this)? {
            Datum::Component(c) => (c, args),
            other => {
                return Err(format!(
                    "parameter() of a {}, not of a component",
                    type_name(&other)
                ));
            }
        },
        _ => {
            return Err("A value is written through parameter('Name'); $Name only reads".into());
        }
    };
    let name = cx.parameter_name(args, this)?;
    if !crate::config_component::has_parameter(doc, component, &name) {
        return Err(format!("There is no parameter {name}"));
    }
    Ok((component, name))
}

/// The functions and methods whose text argument is an object's absolute name.
const NAMING: &[&str] = &[
    "absRef",
    "existsRef",
    "existsType",
    "isKindOf",
    "isTypeOf",
    "mos",
    "ref",
    "rmos",
    "type",
];

/// An absolute name written in a formula's text (ECM-020): the function it is given to and
/// where the name stands, between its quotes, in bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenName {
    pub function: &'static str,
    pub at: std::ops::Range<usize>,
}

/// The absolute names formula `text` gives to functions such as `type` and `ref`. Found in
/// the text, not the tree, so that rewriting one keeps the comments and the spacing.
pub fn written_names(text: &str) -> Vec<WrittenName> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    // The identifier just read, and the function whose argument list was just opened.
    let mut word = 0..0;
    let mut function: Option<&'static str> = None;
    let mut k = 0;
    while k < b.len() {
        match b[k] {
            b'/' if b.get(k + 1) == Some(&b'/') => {
                while k < b.len() && b[k] != b'\n' {
                    k += 1;
                }
                continue;
            }
            b'/' if b.get(k + 1) == Some(&b'*') => {
                let mut depth = 0;
                while k < b.len() {
                    if b[k..].starts_with(b"/*") {
                        depth += 1;
                        k += 2;
                    } else if b[k..].starts_with(b"*/") {
                        depth -= 1;
                        k += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        k += 1;
                    }
                }
                continue;
            }
            b'\'' => {
                let start = k + 1;
                k = start;
                while k < b.len() && b[k] != b'\'' {
                    k += if b[k] == b'\\' { 2 } else { 1 };
                }
                if let Some(function) = function.take()
                    && k < b.len()
                {
                    out.push(WrittenName {
                        function,
                        at: start..k,
                    });
                }
                word = 0..0;
            }
            c if c.is_ascii_alphanumeric() || c == b'_' || !c.is_ascii() => {
                let start = k;
                while k < b.len()
                    && (b[k].is_ascii_alphanumeric() || b[k] == b'_' || !b[k].is_ascii())
                {
                    k += 1;
                }
                word = start..k;
                function = None;
                continue;
            }
            b'(' => {
                let name = &text[std::mem::take(&mut word)];
                function = NAMING.iter().find(|n| **n == name).copied();
            }
            c if c.is_ascii_whitespace() => {}
            _ => {
                word = 0..0;
                function = None;
            }
        }
        k += 1;
    }
    out
}

/// Formula `text` with each name [`written_names`] finds replaced by what `new` gives for
/// its function and itself; none when nothing changes.
pub fn rewrite_names(
    text: &str,
    mut new: impl FnMut(&'static str, &str) -> Option<String>,
) -> Option<String> {
    let mut out = String::new();
    let mut end = 0;
    for w in written_names(text) {
        if let Some(n) = new(w.function, &text[w.at.clone()]) {
            out.push_str(&text[end..w.at.start]);
            out.push_str(&n);
            end = w.at.end;
        }
    }
    (end > 0).then(|| {
        out.push_str(&text[end..]);
        out
    })
}

/// Whether `text` is a formula: it starts with `=`.
pub fn is_formula(text: &str) -> bool {
    text.trim_start().starts_with('=')
}

/// What a formula reaches outside the model (ADR-0176; ECF-025, ECF-026, ECF-037): the
/// application when a formula runs in the workbench, which runs configurator commands and
/// answers for the output folders, the user, startup properties and the parts database.
/// Without one, formulas get [`Process`]'s answers and may run no command.
pub trait Host {
    fn execute(&mut self, command: &str, args: Vec<Datum>) -> Result<Datum, String>;

    /// The folder generated files of project `project` go to (ECF-025).
    fn output_dir(&self, project: &str) -> std::path::PathBuf {
        std::env::temp_dir()
            .join("seized-configurator")
            .join(project)
    }

    /// A startup or web-call property (ECF-026 `property`).
    fn property(&self, _key: &str) -> Option<String> {
        None
    }

    /// The user working and their roles (ECF-026, ECM-034).
    fn user(&self) -> String {
        crate::parts::login_name()
    }

    fn roles(&self) -> Vec<String> {
        Vec::new()
    }

    /// The folder a model's relative files are found in (ECM-026: data files, images).
    fn base_dir(&self) -> std::path::PathBuf {
        std::env::current_dir().unwrap_or_default()
    }

    /// An environment variable or startup override (ECA-062).
    fn env(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    /// A data source's answer (ECF-028, ADR-0183): the process reads CSV files itself; the
    /// application also answers SQLite and database sources.
    fn query(
        &self,
        source: &crate::config_source::Source,
        request: &crate::config_source::Request,
    ) -> Result<crate::config_source::Table, String> {
        csv_query(&self.base_dir(), source, request)
    }

    /// A part's property (ECF-037 `partQuery`).
    fn part_query(&self, number: &str, _variant: &str, _property: &str) -> Result<Datum, String> {
        Err(format!("No parts database is open to find {number}"))
    }
}

/// A CSV source's answer (ADR-0183): its file, relative to `base` or absolute.
pub fn csv_query(
    base: &std::path::Path,
    source: &crate::config_source::Source,
    request: &crate::config_source::Request,
) -> Result<crate::config_source::Table, String> {
    use crate::config_source::{Kind, Request, Table};
    if source.kind != Kind::Csv {
        return Err(format!(
            "{}: this source is read by the application",
            source.name
        ));
    }
    let path = base.join(&source.file);
    let text = std::fs::read(&path)
        .map_err(|e| e.to_string())
        .and_then(|b| crate::config_source::decode(&b, &source.encoding))
        .map_err(|e| format!("{}: {e}", path.display()));
    match request {
        Request::Available => Ok(Table {
            columns: vec!["available".into()],
            rows: vec![vec![Some(text.is_ok().to_string())]],
        }),
        Request::Content(_) => {
            crate::config_source::parse_csv(&text?, source.separator, source.comment)
        }
        Request::Perform(_) => Err(format!("{}: a CSV source takes no SQL", source.name)),
    }
}

/// The host of a formula run outside the workbench: no commands, the process's environment.
pub struct Process;

impl Host for Process {
    fn execute(&mut self, command: &str, _args: Vec<Datum>) -> Result<Datum, String> {
        Err(format!(
            "{command} cannot run here: formulas shown in the library change nothing"
        ))
    }
}

/// What an evaluation needs: the model, the chain of (component, parameter) pairs being
/// evaluated (ECF-007), and what runs commands, if anything may.
pub struct Context<'d> {
    pub doc: &'d Document,
    chain: Vec<(ObjectId, String)>,
    commands: Option<&'d mut dyn Host>,
    /// Variables a job gives its formulas (ADR-0178): `trigger.fileName`,
    /// `trigger.params.<name>`, … by their dotted name.
    vars: BTreeMap<String, Datum>,
    /// The evaluation recorded node by node for the formula inspector (ECM-021), when asked.
    trace: Option<Trace>,
    /// Formula results kept while the formula cache runs (ECU-083).
    cache: Option<&'d Cache>,
    /// The discipline structure being generated, which `dos`, `dc` and `droot` follow
    /// (ADR-0180, ADR-0192).
    structure: Option<&'d crate::config_discipline::Structure>,
    /// How deep the evaluation is (ADR-0182).
    depth: usize,
}

/// The formulas that took longer than allowed (ECA-028).
#[derive(Default)]
struct Profile {
    /// Longer than this is recorded; none, nothing is measured.
    over: Option<std::time::Duration>,
    slow: Vec<(String, std::time::Duration)>,
}

/// The most entries kept until they are taken: a slow formula is slow again at every reading.
const PROFILE_MAX: usize = 1000;

thread_local! {
    static PROFILE: std::cell::RefCell<Profile> = std::cell::RefCell::default();
}

/// Records on this thread the formulas, and what else [`profile`] is told of, that take longer
/// than `over` (ECA-028: profiling); with none, records nothing.
pub fn set_profiling(over: Option<std::time::Duration>) {
    PROFILE.with_borrow_mut(|p| p.over = over);
}

/// What took longer than allowed since the last call, with its time, in the order it ended.
pub fn take_profile() -> Vec<(String, std::time::Duration)> {
    PROFILE.with_borrow_mut(|p| std::mem::take(&mut p.slow))
}

/// Records operation `name` that took `time`, if that is longer than allowed.
pub fn profile(time: std::time::Duration, name: impl FnOnce() -> String) {
    PROFILE.with_borrow_mut(|p| {
        if p.over.is_some_and(|o| time > o) && p.slow.len() < PROFILE_MAX {
            p.slow.push((name(), time));
        }
    });
}

/// The formula cache (ECU-083, ECM-029): while it runs, a parameter's formula is evaluated
/// once per component and its result kept; values set meanwhile are not seen by formulas
/// already evaluated until the cache is stopped (emptied). Stored values are always read.
#[derive(Debug, Default)]
pub struct Cache(std::cell::RefCell<std::collections::HashMap<(ObjectId, String), Datum>>);

thread_local! {
    /// The cache of the check running on this thread.
    static SHARED: std::cell::RefCell<Option<std::rc::Rc<Cache>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f`, which changes nothing in the model, with one formula cache for every value it
/// reads (ECM-022: a check of many components reads the same parameters again and again).
pub fn with_shared_cache<T>(f: impl FnOnce() -> T) -> T {
    /// Takes the cache away again, also when `f` panics.
    struct Off(Option<std::rc::Rc<Cache>>);
    impl Drop for Off {
        fn drop(&mut self) {
            SHARED.set(self.0.take());
        }
    }
    let _off = Off(SHARED.replace(Some(std::rc::Rc::default())));
    f()
}

/// The cache of the [`with_shared_cache`] running, if one is.
pub(crate) fn shared_cache() -> Option<std::rc::Rc<Cache>> {
    SHARED.with_borrow(Clone::clone)
}

impl Cache {
    /// How many results are kept.
    pub fn len(&self) -> usize {
        self.0.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.borrow().is_empty()
    }

    /// Drops every result kept.
    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }
}

/// One evaluated expression in a [`Trace`] (ECM-021).
#[derive(Debug, Clone, PartialEq)]
pub struct TraceNode {
    /// The expression as formula text.
    pub expr: String,
    pub result: Result<Datum, String>,
    /// Execution time: the node with everything it evaluated.
    pub total: std::time::Duration,
    /// Calculation time: the node's own work, its children's time left out.
    pub own: std::time::Duration,
    pub children: Vec<usize>,
    pub branch: Branch,
}

/// What a node of a [`Trace`] has to do with the result (ECA-028).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Branch {
    /// The result comes from it.
    #[default]
    Taken,
    /// A conditional's other branch, evaluated only to be shown.
    Other,
    /// A conditional's other branch, not evaluated.
    Skipped,
}

/// How many nodes the branches that do not matter for the result may add to a trace: a method
/// calling itself has no end in the branch its condition keeps it out of.
const OTHER_NODES: usize = 2000;

/// An evaluation recorded as a tree (ECM-021): node 0 is the formula, and a parameter it
/// reads has that parameter's formula as its child, so the tree reaches into every formula
/// the result depends on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Trace {
    pub nodes: Vec<TraceNode>,
    /// Nodes still being evaluated, innermost last.
    open: Vec<usize>,
    /// Whether a conditional's other branches are evaluated too.
    others: bool,
    /// The nodes such branches may still add, while one is being evaluated.
    left: Option<usize>,
    /// The time spent on such branches; it is no part of any node's.
    aside: std::time::Duration,
}

impl Trace {
    /// The nodes on the error path (ECM-021 "expand error path"): from the root down to where
    /// the error arose. Evaluation stops at the first error, so they form one branch; empty
    /// when the formula succeeded.
    pub fn error_path(&self) -> Vec<usize> {
        let mut out = Vec::new();
        let mut cur = (!self.nodes.is_empty() && self.nodes[0].result.is_err()).then_some(0);
        while let Some(k) = cur {
            out.push(k);
            cur = self.nodes[k].children.iter().copied().find(|c| {
                let n = &self.nodes[*c];
                n.branch == Branch::Taken && n.result.is_err()
            });
        }
        out
    }

    /// Whether a node `depth` levels below the root may be expanded with the inspector's
    /// maximum depth `max_depth` (ECM-021, ECA-028); 0 is unlimited.
    pub fn expandable(depth: usize, max_depth: usize) -> bool {
        max_depth == 0 || depth < max_depth
    }

    /// The nodes that are expanded when everything is opened down to `max_depth` levels below
    /// the root (ECM-021: the maximum expandable depth; 0 unlimited).
    pub fn expand_all(&self, max_depth: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut todo: Vec<(usize, usize)> = if self.nodes.is_empty() {
            Vec::new()
        } else {
            vec![(0, 0)]
        };
        while let Some((k, depth)) = todo.pop() {
            if !Self::expandable(depth, max_depth) || self.nodes[k].children.is_empty() {
                continue;
            }
            out.push(k);
            todo.extend(self.nodes[k].children.iter().map(|c| (*c, depth + 1)));
        }
        out.sort_unstable();
        out
    }
}

impl<'d> Context<'d> {
    pub fn new(doc: &'d Document) -> Self {
        Context {
            doc,
            chain: Vec::new(),
            commands: None,
            vars: BTreeMap::new(),
            trace: None,
            cache: None,
            structure: None,
            depth: 0,
        }
    }

    /// This evaluation, navigating text discipline structure `s` (ADR-0180).
    pub fn in_structure(mut self, s: &'d crate::config_discipline::Structure) -> Self {
        self.structure = Some(s);
        self
    }

    /// This evaluation, reading and keeping formula results in `cache` when one runs
    /// (ECU-083).
    pub fn cached(mut self, cache: Option<&'d Cache>) -> Self {
        self.cache = cache;
        self
    }

    /// This evaluation, recorded for the formula inspector (ECM-021); [`Context::take_trace`]
    /// hands the record over.
    pub fn traced(mut self) -> Self {
        self.trace = Some(Trace::default());
        self
    }

    /// This recorded evaluation with the branches a conditional does not take evaluated as
    /// well (ECA-028).
    pub fn with_other_branches(mut self, on: bool) -> Self {
        if let Some(t) = self.trace.as_mut() {
            t.others = on;
        }
        self
    }

    /// Records `e`, a branch the result does not come from.
    fn other_branch(&mut self, e: &Expr, this: ObjectId) {
        let Some(trace) = self.trace.as_mut() else {
            return;
        };
        let k = trace.nodes.len();
        // Within such a branch, no further ones: they would multiply.
        if trace.others && trace.left.is_none() {
            trace.left = Some(OTHER_NODES);
            let start = std::time::Instant::now();
            // What it gives, an error too, is in the trace.
            let _ = self.eval(e, this);
            let trace = self.trace.as_mut().expect("still tracing");
            trace.left = None;
            trace.aside += start.elapsed();
            for n in &mut trace.nodes[k..] {
                if n.branch == Branch::Taken {
                    n.branch = Branch::Other;
                }
            }
        } else {
            if let Some(&parent) = trace.open.last() {
                trace.nodes[parent].children.push(k);
            }
            trace.nodes.push(TraceNode {
                expr: e.to_string(),
                result: Ok(Datum::Null),
                total: std::time::Duration::ZERO,
                own: std::time::Duration::ZERO,
                children: Vec::new(),
                branch: Branch::Skipped,
            });
        }
    }

    /// The recorded evaluation (empty unless [`Context::traced`]).
    pub fn take_trace(&mut self) -> Trace {
        self.trace.take().unwrap_or_default()
    }

    /// This evaluation with variables `vars` (dotted names under `trigger`).
    pub fn with_vars(mut self, vars: BTreeMap<String, Datum>) -> Self {
        self.vars = vars;
        self
    }

    /// An evaluation whose `type('<command>').execute(…)` calls run through `commands`.
    pub fn with_commands(doc: &'d Document, commands: &'d mut dyn Host) -> Self {
        Context {
            doc,
            chain: Vec::new(),
            commands: Some(commands),
            vars: BTreeMap::new(),
            trace: None,
            cache: None,
            structure: None,
            depth: 0,
        }
    }

    fn label(&self, id: ObjectId, p: &str) -> String {
        let n = self
            .doc
            .get(id)
            .map(|o| crate::config_model::name(o).to_string())
            .unwrap_or_default();
        format!("{n}.{p}")
    }

    /// Component `id`'s parameter `name` (ADR-0174): recursion reported with its chain.
    pub fn parameter(&mut self, id: ObjectId, name: &str) -> Result<Datum, String> {
        if let Some(k) = self.chain.iter().position(|(c, p)| *c == id && p == name) {
            let mut path: Vec<String> = self.chain[k..]
                .iter()
                .map(|(c, p)| self.label(*c, p))
                .collect();
            path.push(self.label(id, name));
            return Err(format!("Recursion: {}", path.join(" -> ")));
        }
        if let Some(v) = crate::config_component::stored_value(self.doc, id, name) {
            return v;
        }
        // A traced evaluation reaches into every formula, so it reads no cached result.
        let cache = self.cache.filter(|_| self.trace.is_none());
        let key = (id, name.to_string());
        if let Some(d) = cache.and_then(|c| c.0.borrow().get(&key).cloned()) {
            return Ok(d);
        }
        self.chain.push((id, name.to_string()));
        let timer = PROFILE.with_borrow(|p| p.over.map(|_| std::time::Instant::now()));
        let r = crate::config_component::formula_of(self.doc, id, name).and_then(|(ty, text)| {
            // ADR-0190: the project's formula, else the installed component's value, else
            // the class's (ECM-016, ECT-017).
            let text = crate::config_param_def::project_formula(self.doc, id, name)
                .or_else(|| crate::config_component::override_of(self.doc, id, name))
                .map_or(text, str::to_string);
            let d = if is_formula(&text) {
                self.eval(&parse(&text)?, id)?
            } else {
                crate::config_component::parse_literal(self.doc, &ty, &text)?
            };
            if crate::config_component::accepts(self.doc, &ty, &d) {
                Ok(d)
            } else if let (Datum::Int(i), "Real") = (&d, ty.as_str()) {
                Ok(Datum::Real(f64::from(*i)))
            } else {
                Err(format!("{name} takes a {ty}"))
            }
        });
        self.chain.pop();
        if let Some(t) = timer {
            profile(t.elapsed(), || {
                format!(
                    "{}.{name}",
                    crate::config_model::absolute_name(self.doc, id)
                )
            });
        }
        if let (Some(c), Ok(d)) = (cache, &r) {
            c.0.borrow_mut().insert(key, d.clone());
        }
        r
    }

    /// The value of `e` with `this` the component `this`, recorded when the evaluation is
    /// traced.
    pub fn eval(&mut self, e: &Expr, this: ObjectId) -> Result<Datum, String> {
        if self.depth >= max_nesting() {
            return Err(too_deep());
        }
        self.depth += 1;
        let r = crate::nesting::on_enough_stack(|| self.eval_traced(e, this));
        self.depth -= 1;
        r
    }

    fn eval_traced(&mut self, e: &Expr, this: ObjectId) -> Result<Datum, String> {
        let Some(trace) = self.trace.as_mut() else {
            return self.eval_node(e, this);
        };
        if let Some(left) = trace.left.as_mut() {
            *left = left
                .checked_sub(1)
                .ok_or("Not evaluated further: this branch gives no result")?;
        }
        let k = trace.nodes.len();
        if let Some(&parent) = trace.open.last() {
            trace.nodes[parent].children.push(k);
        }
        trace.nodes.push(TraceNode {
            expr: e.to_string(),
            result: Ok(Datum::Null),
            total: std::time::Duration::ZERO,
            own: std::time::Duration::ZERO,
            children: Vec::new(),
            branch: Branch::Taken,
        });
        trace.open.push(k);
        let aside = trace.aside;
        let start = std::time::Instant::now();
        let r = self.eval_node(e, this);
        let elapsed = start.elapsed();
        let trace = self.trace.as_mut().expect("still tracing");
        let total = elapsed.saturating_sub(trace.aside - aside);
        trace.open.pop();
        let inner: std::time::Duration = trace.nodes[k]
            .children
            .iter()
            .map(|c| &trace.nodes[*c])
            .filter(|n| n.branch == Branch::Taken)
            .map(|n| n.total)
            .sum();
        let n = &mut trace.nodes[k];
        n.result = r.clone();
        n.total = total;
        n.own = total.saturating_sub(inner);
        r
    }

    fn eval_node(&mut self, e: &Expr, this: ObjectId) -> Result<Datum, String> {
        Ok(match e {
            Expr::Lit(d) => d.clone(),
            Expr::This => Datum::Component(this),
            Expr::Mc => crate::config_component::parent_component(self.doc, this)
                .map_or(Datum::Null, Datum::Component),
            Expr::MRoot => {
                let mut top = this;
                while let Some(p) = crate::config_component::parent_component(self.doc, top) {
                    top = p;
                }
                Datum::Component(top)
            }
            Expr::Param(p) => self.parameter(this, p)?,
            // ADR-0188: `value` in a validity formula, and other bound names.
            Expr::Name(n) if self.vars.contains_key(n) => self.vars[n].clone(),
            Expr::Name(n) => {
                if crate::config_component::has_parameter(self.doc, this, n) {
                    self.parameter(this, n)?
                } else {
                    self.call(Datum::Component(this), n, &[])?
                }
            }
            // ADR-0178: `trigger.<name>` and `trigger.params.<name>`; a parameter the call did
            // not give is null.
            Expr::Call(..)
                if !self.vars.is_empty()
                    && trigger_var(e)
                        .is_some_and(|n| self.vars.contains_key(&n) || is_trigger_param(&n)) =>
            {
                let name = trigger_var(e).expect("checked");
                self.vars.get(&name).cloned().unwrap_or(Datum::Null)
            }
            Expr::Call(t, m, _)
                if !self.vars.is_empty()
                    && matches!(t.as_ref(), Expr::Name(n) if n == "trigger")
                    && m != "params" =>
            {
                return Err(format!("There is no variable trigger.{m}"));
            }
            // ECU-039: `parameter('Name').value` reads what `parameter('Name')` does; ECF-024:
            // the other methods of the parameter object.
            Expr::Call(target, v, args)
                if v == "value" && args.is_empty() && parameter_ref(target) =>
            {
                self.eval(target, this)?
            }
            Expr::Call(target, m, args)
                if args.is_empty()
                    && parameter_ref(target)
                    && (PARAMETER_METHODS.contains(&m.as_str()) || m == "isNull") =>
            {
                let (c, name) = match target.as_ref() {
                    Expr::Func(_, a) => (this, self.parameter_name(a, this)?),
                    Expr::Call(t, _, a) => match self.eval(t, this)? {
                        Datum::Component(c) => (c, self.parameter_name(a, this)?),
                        Datum::Null => return Ok(Datum::Null),
                        other => return Err(format!("parameter() of a {}", type_name(&other))),
                    },
                    _ => unreachable!("parameter_ref"),
                };
                // ECM-042: `parameter('X').isNull()` asks whether the parameter exists; its
                // value does not matter.
                if m == "isNull" {
                    return Ok(Datum::Bool(!crate::config_component::has_parameter(
                        self.doc, c, &name,
                    )));
                }
                if !crate::config_component::has_parameter(self.doc, c, &name) {
                    return Ok(Datum::Null);
                }
                self.parameter_method(c, &name, m)?
            }
            // ECF-024: `parameter.name` is the parameter being evaluated.
            Expr::Call(target, m, args)
                if m == "name"
                    && args.is_empty()
                    && matches!(target.as_ref(), Expr::Name(n) if n == "parameter") =>
            {
                self.chain
                    .last()
                    .map_or(Datum::Null, |(_, p)| Datum::Str(p.clone()))
            }
            Expr::Func(f, args) if f == "parameter" => {
                let name = self.parameter_name(args, this)?;
                self.parameter_or_null(this, &name)?
            }
            Expr::Member(target, p) => match self.eval(target, this)? {
                Datum::Component(c) => self.parameter(c, p)?,
                Datum::Null => Datum::Null,
                other => return Err(format!("${p} of a {}", type_name(&other))),
            },
            // ECF-040: functions without a receiver; ECF-009: error('text') raises an error.
            Expr::Func(f, args) => {
                let a = args
                    .iter()
                    .map(|x| self.eval(x, this))
                    .collect::<Result<Vec<_>, _>>()?;
                match (f.as_str(), a.as_slice()) {
                    ("PI", []) => Datum::Real(std::f64::consts::PI),
                    ("E", []) => Datum::Real(std::f64::consts::E),
                    ("date", []) => Datum::Str(date("dd.MM.yyyy hh:mm:s:S", chrono::Local::now())),
                    ("date", [Datum::Str(f)]) => Datum::Str(date(f, chrono::Local::now())),
                    ("error", [d]) => {
                        return Err(scalar_text(d).unwrap_or_else(|| type_name(d).to_string()));
                    }
                    ("asDouble", [d]) => self.call(d.clone(), "asDouble", &[])?,
                    ("notNULL", [d]) => Datum::Bool(*d != Datum::Null),
                    // ECS-011: whether a library object of that absolute name exists.
                    ("existsType", [Datum::Str(n)]) => {
                        Datum::Bool(library_object(self.doc, n).is_some())
                    }
                    // ECF-019, ECF-020: a library component by name.
                    ("type", [Datum::Str(n)]) if library_object(self.doc, n).is_some() => {
                        Datum::Component(library_object(self.doc, n).expect("checked"))
                    }
                    // ECF-021: components by absolute name.
                    ("ref" | "absRef" | "existsRef", [Datum::Str(n)])
                    | ("ref" | "absRef" | "existsRef", [Datum::Str(n), Datum::Bool(_)]) => {
                        let also = matches!(a.get(1), Some(Datum::Bool(true)));
                        let found = by_absolute_name(self.doc, n, also);
                        match (f.as_str(), found) {
                            ("existsRef", x) => Datum::Bool(x.is_some()),
                            (_, Some(id)) => Datum::Component(id),
                            (_, None) => return Err(format!("There is no component {n}")),
                        }
                    }
                    ("atan2", [y, x]) if is_num(y) && is_num(x) => {
                        Datum::Real(num(y).atan2(num(x)))
                    }
                    _ if self.host_function(f, &a)?.is_some() => {
                        self.host_function(f, &a)?.expect("checked")
                    }
                    // ECF-020: without a receiver a method is called on `this`.
                    _ => match self.call(Datum::Component(this), f, &a) {
                        Err(e) if e.starts_with("A Component has no method") => {
                            return Err(format!(
                                "There is no function {f} with {} argument(s)",
                                a.len()
                            ));
                        }
                        r => r?,
                    },
                }
            }
            Expr::Construct(kind, items) => {
                let mut v = Vec::new();
                for x in items {
                    match x {
                        Expr::Range(a, b) => match (self.eval(a, this)?, self.eval(b, this)?) {
                            (Datum::Int(a), Datum::Int(b)) => v.extend((a..=b).map(Datum::Int)),
                            _ => return Err("A range in a literal runs between Integers".into()),
                        },
                        x => v.push(self.eval(x, this)?),
                    }
                }
                crate::config_component::construct(kind, v)?
            }
            Expr::Let(defs, body) => {
                let names: Vec<&str> = defs.iter().map(|(n, _)| n.as_str()).collect();
                let saved: Vec<Option<Datum>> =
                    names.iter().map(|n| self.vars.get(*n).cloned()).collect();
                let mut r = Ok(Datum::Null);
                for (n, e) in defs {
                    match self.eval(e, this) {
                        Ok(v) => {
                            self.vars.insert(n.clone(), v);
                        }
                        Err(err) => {
                            r = Err(err);
                            break;
                        }
                    }
                }
                if r.is_ok() {
                    r = self.eval(body, this);
                }
                for (n, s) in names.iter().zip(saved) {
                    match s {
                        Some(v) => self.vars.insert(n.to_string(), v),
                        None => self.vars.remove(*n),
                    };
                }
                r?
            }
            Expr::Switch(s, cases, d) => {
                let s = self.eval(s, this)?;
                let mut hit = None;
                'cases: for (labels, r) in cases {
                    for l in labels {
                        let matched = match l {
                            Expr::Range(a, b) => {
                                let (a, b) = (self.eval(a, this)?, self.eval(b, this)?);
                                is_num(&s)
                                    && is_num(&a)
                                    && is_num(&b)
                                    && num(&a) <= num(&s)
                                    && num(&s) <= num(&b)
                            }
                            l => {
                                let v = self.eval(l, this)?;
                                // ECF-015: a null subject or label never matches.
                                arith_or_compare("=", s.clone(), v)? == Datum::Bool(true)
                            }
                        };
                        if matched {
                            hit = Some(r);
                            break 'cases;
                        }
                    }
                }
                let taken: &Expr = hit.unwrap_or(d);
                let v = self.eval(taken, this);
                if self.trace.is_some() {
                    for e in cases.iter().map(|(_, r)| r).chain([d.as_ref()]) {
                        if !std::ptr::eq(e, taken) {
                            self.other_branch(e, this);
                        }
                    }
                }
                v?
            }
            Expr::Range(..) => {
                return Err("A range stands in a list literal or a case label".into());
            }
            Expr::Block(..) => {
                return Err("A block is given to a collection method".into());
            }
            // ECF-015, ECF-036: alternatives evaluated only when needed; ifError and
            // ifEmptyNullOrError catch the receiver's error.
            Expr::Call(target, m, args)
                if args.len() == 1
                    && matches!(
                        m.as_str(),
                        "ifNull" | "ifEmpty" | "ifError" | "ifEmptyNullOrError"
                    ) =>
            {
                let r = self.eval(target, this);
                let alternative = match (m.as_str(), &r) {
                    ("ifError" | "ifEmptyNullOrError", Err(_)) => true,
                    (_, Err(_)) => false,
                    ("ifNull", Ok(v)) => *v == Datum::Null,
                    ("ifEmpty", Ok(v)) => is_empty(v),
                    ("ifEmptyNullOrError", Ok(v)) => *v == Datum::Null || is_empty(v),
                    _ => false,
                };
                if alternative {
                    self.eval(&args[0], this)?
                } else {
                    self.other_branch(&args[0], this);
                    r?
                }
            }
            Expr::Call(target, m, args) if args.iter().any(|a| matches!(a, Expr::Block(..))) => {
                let t = self.eval(target, this)?;
                self.call_block(t, m, args, this)?
            }
            // ADR-0176: `type('<command>').execute(args)` runs a command.
            Expr::Call(target, m, args)
                if m == "execute" && matches!(target.as_ref(), Expr::Func(f, _) if f == "type") =>
            {
                let Expr::Func(_, ta) = target.as_ref() else {
                    unreachable!("matched above")
                };
                let command = match ta.as_slice() {
                    [x] => match self.eval(x, this)? {
                        Datum::Str(s) => s,
                        other => {
                            return Err(format!(
                                "type() takes a String, not a {}",
                                type_name(&other)
                            ));
                        }
                    },
                    _ => return Err("type() takes one argument".into()),
                };
                let a = args
                    .iter()
                    .map(|x| self.eval(x, this))
                    .collect::<Result<Vec<_>, _>>()?;
                match self.commands.as_mut() {
                    Some(c) => c.execute(&command, a)?,
                    None => Process.execute(&command, a)?,
                }
            }
            Expr::Call(target, m, args) => {
                let t = self.eval(target, this)?;
                let a = args
                    .iter()
                    .map(|x| self.eval(x, this))
                    .collect::<Result<Vec<_>, _>>()?;
                self.call(t, m, &a)?
            }
            Expr::Unary("-", x) => match self.eval(x, this)? {
                Datum::Int(i) => Datum::Int(i.checked_neg().ok_or("Integer overflow")?),
                Datum::Whole(i) => Datum::whole(i.checked_neg().ok_or("Integer overflow")?),
                Datum::Real(r) => Datum::Real(-r),
                Datum::Null => Datum::Null,
                other => return Err(format!("- of a {}", type_name(&other))),
            },
            Expr::Unary(_, x) => match self.eval(x, this)? {
                Datum::Bool(b) => Datum::Bool(!b),
                Datum::Null => Datum::Null,
                other => return Err(format!("not of a {}", type_name(&other))),
            },
            Expr::Binary(op, l, r) => self.binary(op, l, r, this)?,
            Expr::Cond(c, a, b) => match self.eval(c, this)? {
                Datum::Bool(true) => {
                    let v = self.eval(a, this);
                    self.other_branch(b, this);
                    v?
                }
                Datum::Bool(false) | Datum::Null => {
                    self.other_branch(a, this);
                    self.eval(b, this)?
                }
                other => {
                    return Err(format!(
                        "A condition is a Boolean, not a {}",
                        type_name(&other)
                    ));
                }
            },
        })
    }

    fn binary(&mut self, op: &str, l: &Expr, r: &Expr, this: ObjectId) -> Result<Datum, String> {
        // ECF-009: Kleene's three-valued logic. An operand that fixes the result by itself
        // wins on either side, even over an error on the other: false for and, true for or,
        // false on the left or true on the right for implies.
        if matches!(op, "and" | "or" | "implies") {
            let decides_left = |v: Option<bool>| match op {
                "and" => v == Some(false),
                "or" => v == Some(true),
                _ => v == Some(false),
            };
            let decides_right = |v: Option<bool>| match op {
                "and" => v == Some(false),
                _ => v == Some(true),
            };
            let decided = |op: &str| Datum::Bool(op != "and");
            let a = self.eval(l, this).and_then(boolean);
            if let Ok(a) = a
                && decides_left(a)
            {
                return Ok(decided(op));
            }
            let b = self.eval(r, this).and_then(boolean);
            if let Ok(b) = b
                && decides_right(b)
            {
                return Ok(decided(op));
            }
            let (a, b) = (a?, b?);
            let v = match (op, a, b) {
                ("and", Some(true), x) | ("or", Some(false), x) | ("implies", Some(true), x) => x,
                _ => None,
            };
            return Ok(v.map_or(Datum::Null, Datum::Bool));
        }
        let (a, b) = (self.eval(l, this)?, self.eval(r, this)?);
        arith_or_compare(op, a, b)
    }

    /// The name `parameter(…)` is given: one String.
    fn parameter_name(&mut self, args: &[Expr], this: ObjectId) -> Result<String, String> {
        match args {
            [x] => match self.eval(x, this)? {
                Datum::Str(s) => Ok(s),
                other => Err(format!(
                    "parameter() takes a String, not a {}",
                    type_name(&other)
                )),
            },
            _ => Err("parameter() takes one argument".into()),
        }
    }

    /// ECU-039: `parameter('Name')` is null where the component has no such parameter.
    fn parameter_or_null(&mut self, c: ObjectId, name: &str) -> Result<Datum, String> {
        if crate::config_component::has_parameter(self.doc, c, name) {
            self.parameter(c, name)
        } else {
            Ok(Datum::Null)
        }
    }

    fn host(&self) -> &dyn Host {
        match &self.commands {
            Some(h) => &**h,
            None => &Process,
        }
    }

    /// The utility, system, ECAD and PLC functions (ECF-025, ECF-026, ECF-037, ECF-038); none
    /// when `f` is none of them.
    fn host_function(&self, f: &str, a: &[Datum]) -> Result<Option<Datum>, String> {
        use crate::config_model as cm;
        let strs = |v: Vec<String>| Datum::List(v.into_iter().map(Datum::Str).collect());
        let assemblies = |k| -> Vec<String> {
            cm::assemblies(self.doc, k)
                .into_iter()
                .map(|x| cm::name(x).to_string())
                .collect()
        };
        let text = |d: &Datum| -> Result<String, String> {
            match d {
                Datum::Str(s) => Ok(s.clone()),
                Datum::Component(c) => Ok(self
                    .doc
                    .get(*c)
                    .map(|o| cm::name(o).to_string())
                    .unwrap_or_default()),
                other => Err(format!("{f} takes a name, not a {}", type_name(other))),
            }
        };
        let with_sep = |p: std::path::PathBuf| {
            let mut s = p.display().to_string();
            if !s.ends_with(std::path::MAIN_SEPARATOR) {
                s.push(std::path::MAIN_SEPARATOR);
            }
            Datum::Str(s)
        };
        Ok(Some(match (f, a) {
            ("getAllLibraryNames", []) => strs(assemblies(cm::AssemblyKind::Library)),
            ("getAllProjectNames", []) => strs(assemblies(cm::AssemblyKind::Project)),
            ("getImportedLibraryNames", [p]) => {
                let p = text(p)?;
                let a = cm::assemblies(self.doc, cm::AssemblyKind::Project)
                    .into_iter()
                    .find(|x| cm::name(x) == p)
                    .ok_or_else(|| format!("There is no project {p}"))?;
                strs(cm::imports(a))
            }
            ("getAllMechatronicTopLevelComponents", [libs]) => {
                let libs: Vec<String> = match libs {
                    Datum::List(l) | Datum::Set(l) | Datum::Bag(l) => {
                        l.iter().map(&text).collect::<Result<_, _>>()?
                    }
                    other => vec![text(other)?],
                };
                let mut v: Vec<String> = self
                    .doc
                    .of_class(crate::config_component::CLASS_CLASS)
                    .filter(|c| crate::config_component::instantiable(c))
                    .filter(|c| {
                        crate::config_component::level_of(self.doc, c)
                            .and_then(|l| l.get(crate::config_component::TOP_KEY))
                            .and_then(crate::value::Value::as_bool)
                            == Some(true)
                    })
                    .filter(|c| {
                        cm::assembly_of(self.doc, c.id)
                            .is_some_and(|x| libs.iter().any(|l| l == cm::name(x)))
                    })
                    .map(|c| cm::absolute_name(self.doc, c.id))
                    .collect();
                v.sort();
                strs(v)
            }
            ("getOutputDirectoryForProject", [p, Datum::Bool(create)]) => {
                let dir = self.host().output_dir(&text(p)?);
                if *create {
                    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                }
                with_sep(dir)
            }
            ("buildId", []) => Datum::Str(format!("{:016x}", {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (env!("CARGO_PKG_VERSION"), file!()).hash(&mut h);
                h.finish()
            })),
            ("version", []) => Datum::Str(env!("CARGO_PKG_VERSION").into()),
            ("installLocation", []) => with_sep(
                std::env::current_exe()
                    .ok()
                    .and_then(|e| e.parent().map(std::path::Path::to_path_buf))
                    .unwrap_or_default(),
            ),
            ("workspaceLocation", []) => with_sep(std::env::current_dir().unwrap_or_default()),
            ("tempLocation", []) => with_sep(std::env::temp_dir()),
            ("globalResourcePath", []) => with_sep(
                std::env::current_dir()
                    .unwrap_or_default()
                    .join("resources"),
            ),
            ("osUser", []) => Datum::Str(crate::parts::login_name()),
            ("isUser", [n]) => Datum::Bool(self.host().user() == text(n)?),
            ("hasRole", [r]) => {
                let r = text(r)?;
                Datum::Bool(
                    self.host()
                        .roles()
                        .iter()
                        .any(|x| x.eq_ignore_ascii_case(&r)),
                )
            }
            ("sessionID", []) => Datum::Str(format!("{}", std::process::id())),
            // A model may come from anywhere: it does not get to read the secrets (ADR-0183).
            ("systemProperty", [n]) if crate::config_source::is_secret(&text(n)?) => Datum::Null,
            ("systemProperty", [n]) => std::env::var(text(n)?).map_or(Datum::Null, Datum::Str),
            ("property", [k]) => self
                .host()
                .property(&text(k)?)
                .map_or(Datum::Null, Datum::Str),
            ("partQuery", [n, v, p]) => self.host().part_query(&text(n)?, &text(v)?, &text(p)?)?,
            (
                "addressAdd",
                [
                    Datum::Str(addr),
                    Datum::Int(inc),
                    Datum::Int(start),
                    Datum::Int(size),
                ],
            ) => Datum::Str(address_add(addr, *inc, *start, *size)?),
            _ => return Ok(None),
        }))
    }

    /// The methods of data sources, images and image registers (ECF-028, ECF-039); none when
    /// `c` is none of them or `m` none of their methods.
    fn source_method(&self, c: ObjectId, m: &str, args: &[Datum]) -> Result<Option<Datum>, String> {
        use crate::config_source as cs;
        let Some(o) = self.doc.get(c) else {
            return Ok(None);
        };
        match o.class.as_str() {
            cs::SOURCE_CLASS => {
                let host = self.host();
                let source = cs::source(self.doc, c, &|n| host.env(n))?;
                let request = match (m, args) {
                    ("content", []) => cs::Request::Content(None),
                    ("content", [Datum::Str(t)]) => cs::Request::Content(Some(t.clone())),
                    ("perform" | "propertyNames", [Datum::Str(sql)]) => {
                        cs::Request::Perform(sql.clone())
                    }
                    ("isAvailable", []) => cs::Request::Available,
                    _ => return Ok(None),
                };
                if request == cs::Request::Available {
                    return Ok(Some(Datum::Bool(host.query(&source, &request).is_ok_and(
                        |t| {
                            t.rows
                                .first()
                                .and_then(|r| r.first().cloned().flatten())
                                .as_deref()
                                == Some("true")
                        },
                    ))));
                }
                let table = host.query(&source, &request)?;
                Ok(Some(if m == "propertyNames" {
                    Datum::List(table.columns.into_iter().map(Datum::Str).collect())
                } else {
                    cs::rows(&table, source.convert)
                }))
            }
            cs::IMAGE_CLASS => Ok((m == "image" && args.is_empty())
                .then(|| cs::image_value(&crate::config_model::absolute_name(self.doc, c)))),
            cs::REGISTER_CLASS if m == "image" => {
                let (context, key) = match args {
                    [Datum::Component(k)] => (*k, *k),
                    [Datum::Component(ctx), Datum::Component(k)] => (*ctx, *k),
                    _ => return Err("image takes a key object, or a context and a key".into()),
                };
                let ko = self.doc.get(key).ok_or("No such key object")?;
                let (class, project) = match ko.class.as_str() {
                    crate::config_component::CLASS_CLASS => (ko, false),
                    _ => (
                        crate::config_component::class_named(
                            self.doc,
                            ko.text(crate::config_component::OF_KEY),
                        )
                        .ok_or("The key's class is gone")?,
                        true,
                    ),
                };
                Ok(Some(
                    cs::register_image(self.doc, c, context, class)
                        .map_or(Datum::Null, |(lib, proj)| {
                            cs::image_value(if project { &proj } else { &lib })
                        }),
                ))
            }
            _ => Ok(None),
        }
    }

    /// Method `m` of the parameter object of component `c`'s parameter `name` (ECF-024).
    fn parameter_method(&mut self, c: ObjectId, name: &str, m: &str) -> Result<Datum, String> {
        use crate::config_component as cc;
        let o = self.doc.get(c).ok_or("No such component")?;
        let class =
            cc::class_named(self.doc, o.text(cc::OF_KEY)).ok_or("The component's class is gone")?;
        let p = cc::parameters(self.doc, class)
            .into_iter()
            .find(|p| crate::config_model::name(p) == name)
            .ok_or_else(|| format!("There is no parameter {name}"))?;
        let ty = cc::param_type(self.doc, p);
        let default_text = cc::override_of(self.doc, c, name)
            .map_or_else(|| p.text(cc::FORMULA_KEY).to_string(), str::to_string);
        Ok(match m {
            "comment" => Datum::Str(
                crate::config_param_def::definition_of(self.doc, p)
                    .map_or(p.text(crate::config_model::COMMENT_KEY), |d| {
                        d.text(crate::config_model::COMMENT_KEY)
                    })
                    .to_string(),
            ),
            "default" => {
                if default_text.trim().is_empty() {
                    Datum::Null
                } else if is_formula(&default_text) {
                    self.chain.push((c, name.to_string()));
                    let r = parse(&default_text).and_then(|e| self.eval(&e, c));
                    self.chain.pop();
                    r?
                } else {
                    cc::parse_literal(self.doc, &ty, &default_text)?
                }
            }
            "defaultValue" => Datum::Str(default_text),
            "calculatedValue" => self.parameter(c, name)?,
            "getValue" | "prettyValue" => Datum::Str(
                match crate::config_param_def::project_formula(self.doc, c, name) {
                    Some(f) => f.to_string(),
                    None => render(self.doc, &self.parameter(c, name)?),
                },
            ),
            "hasValue" => Datum::Bool(crate::config_param_def::has_project_value(
                self.doc, c, name,
            )),
            "selectionValues" => {
                let v = crate::config_param_def::selection(self.doc, p);
                if v.is_empty() {
                    Datum::Null
                } else {
                    Datum::List(v)
                }
            }
            _ => Datum::Str(name.to_string()),
        })
    }

    /// `body` evaluated with `names` bound to `values`, the variables restored afterwards.
    fn bind_eval(
        &mut self,
        names: &[String],
        values: Vec<Datum>,
        body: &Expr,
        this: ObjectId,
    ) -> Result<Datum, String> {
        self.with_bound(names, values, |ctx| ctx.eval(body, this))
    }

    /// `f` run with variables `names` bound to `values` (a block's, a text template's loop
    /// variable, ADR-0180); what they were before is restored after.
    pub fn with_bound<T>(
        &mut self,
        names: &[String],
        values: Vec<Datum>,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let saved: Vec<Option<Datum>> = names.iter().map(|n| self.vars.get(n).cloned()).collect();
        for (n, v) in names.iter().zip(values) {
            self.vars.insert(n.clone(), v);
        }
        let r = f(self);
        for (n, s) in names.iter().zip(saved) {
            match s {
                Some(v) => self.vars.insert(n.clone(), v),
                None => self.vars.remove(n),
            };
        }
        r
    }

    /// The collection methods taking a block (ECF-030, ECF-031, ECF-035).
    fn call_block(
        &mut self,
        target: Datum,
        m: &str,
        args: &[Expr],
        this: ObjectId,
    ) -> Result<Datum, String> {
        if target == Datum::Null {
            return Ok(Datum::Null);
        }
        let items = elements(&target)
            .ok_or_else(|| format!("A {} takes no block in {m}", type_name(&target)))?;
        if m == "intoInject" {
            let [Expr::Block(names, body), start] = args else {
                return Err("intoInject(item, acc | expression, start)".into());
            };
            if names.len() != 2 {
                return Err("intoInject's block names the item and the accumulator".into());
            }
            let mut acc = self.eval(start, this)?;
            for it in items {
                acc = self.bind_eval(names, vec![it, acc], body, this)?;
            }
            return Ok(acc);
        }
        let [Expr::Block(names, body)] = args else {
            return Err(format!("{m} takes one block"));
        };
        if names.len() != 1 {
            return Err(format!("{m}'s block names one variable"));
        }
        let mut results = Vec::with_capacity(items.len());
        for it in &items {
            results.push(self.bind_eval(names, vec![it.clone()], body, this)?);
        }
        let truth = |d: &Datum| *d == Datum::Bool(true);
        Ok(match m {
            "select" | "reject" => {
                let keep = m == "select";
                let picked: Vec<Datum> = items
                    .into_iter()
                    .zip(&results)
                    .filter(|(_, r)| truth(r) == keep)
                    .map(|(it, _)| it)
                    .collect();
                same_kind(&target, picked)?
            }
            "collect" => match &target {
                Datum::Map(crate::config_component::MapKind::OrderedMap, _) => Datum::List(results),
                Datum::Map(..) => Datum::Bag(results),
                _ => same_kind(&target, results)?,
            },
            "any" => items
                .into_iter()
                .zip(&results)
                .find(|(_, r)| truth(r))
                .map_or(Datum::Null, |(it, _)| it),
            "exists" => Datum::Bool(results.iter().any(truth)),
            "forAll" => Datum::Bool(results.iter().all(truth)),
            "one" => Datum::Bool(results.iter().filter(|r| truth(r)).count() == 1),
            "isUnique" => {
                let mut seen: Vec<&Datum> = Vec::new();
                Datum::Bool(results.iter().all(|r| {
                    let new = !seen.contains(&r);
                    seen.push(r);
                    new
                }))
            }
            "sortedBy" => {
                let mut keyed: Vec<(Datum, Datum)> = results.into_iter().zip(items).collect();
                let mut err = None;
                keyed.sort_by(|a, b| {
                    order(&a.0, &b.0).unwrap_or_else(|e| {
                        err.get_or_insert(e);
                        std::cmp::Ordering::Equal
                    })
                });
                if let Some(e) = err {
                    return Err(e);
                }
                same_kind(&target, keyed.into_iter().map(|(_, it)| it).collect())?
            }
            other => {
                return Err(format!(
                    "A {} has no method {other} with a block",
                    type_name(&target)
                ));
            }
        })
    }

    fn call(&mut self, target: Datum, m: &str, args: &[Datum]) -> Result<Datum, String> {
        let int = |d: &Datum| match d {
            Datum::Int(i) => Some(*i),
            _ => None,
        };
        let len = |d: Option<&Datum>| -> Result<usize, String> {
            match d {
                None => Ok(0),
                Some(Datum::Int(n)) if *n >= 0 => Ok(*n as usize),
                Some(other) => Err(format!(
                    "A length is a positive Integer, not {}",
                    render(self.doc, other)
                )),
            }
        };
        // ECF-039: transformations of an image value.
        if crate::config_source::is_image(&target)
            && let Some(d) = crate::config_source::transform(&target, m, args)?
        {
            return Ok(d);
        }
        if let Some(d) = collection_method(&target, m, args)? {
            return Ok(d);
        }
        if let Datum::Component(c) = &target
            && let Some(d) = self.source_method(*c, m, args)?
        {
            return Ok(d);
        }
        // ECM-037: links in generated documents, to any component. Outside a generation there
        // is no document to lead to, only the place in it.
        if let (Datum::Component(c), []) = (&target, args) {
            use crate::config_text_discipline as td;
            match m {
                "link" if self.structure.is_some() => return Ok(Datum::Str(td::link_mark(*c))),
                "link" => return Ok(Datum::Str(format!("#{}", td::anchor(self.doc, *c)))),
                "anchor" => return Ok(Datum::Str(td::anchor(self.doc, *c))),
                _ => {}
            }
        }
        // ADR-0180: in a text discipline being generated, its structure is the discipline's.
        if let (Datum::Component(c), Some(s)) = (&target, self.structure)
            && s.contains(*c)
        {
            // ADR-0193: a function block's PLC methods.
            if let Some(d) = crate::config_plc::method(self, s, *c, m, args)? {
                return Ok(d);
            }
            let comps =
                |v: Vec<ObjectId>| Datum::List(v.into_iter().map(Datum::Component).collect());
            match (m, args) {
                ("dos", []) => return Ok(comps(s.children(*c).to_vec())),
                ("dos", [Datum::Str(ty)]) => {
                    return Ok(comps(
                        s.children(*c)
                            .iter()
                            .copied()
                            .filter(|k| instance_is(self.doc, *k, ty))
                            .collect(),
                    ));
                }
                ("rdos", []) => {
                    let mut v = Vec::new();
                    let mut stack: Vec<ObjectId> = s.children(*c).iter().rev().copied().collect();
                    while let Some(k) = stack.pop() {
                        v.push(k);
                        stack.extend(s.children(k).iter().rev());
                    }
                    return Ok(comps(v));
                }
                ("dc", []) => return Ok(s.parent(*c).map_or(Datum::Null, Datum::Component)),
                ("droot", []) => {
                    let mut top = *c;
                    while let Some(p) = s.parent(top) {
                        top = p;
                    }
                    return Ok(Datum::Component(top));
                }
                _ => {}
            }
        }
        if let Datum::Component(c) = &target
            && let Some(d) = component_method(self.doc, *c, m, args)?
        {
            return Ok(d);
        }
        Ok(match (&target, m, args) {
            // ECF-015: null tests.
            (Datum::Null, "isNull", []) => Datum::Bool(true),
            (_, "isNull", []) => Datum::Bool(false),
            (Datum::Null, _, _) => Datum::Null,
            // ECF-017: conversions.
            (_, "asString", []) => Datum::Str(
                scalar_text(&target)
                    .ok_or_else(|| format!("A {} has no asString", type_name(&target)))?,
            ),
            (Datum::Int(i), "asString", [Datum::Int(r)]) => Datum::Str(radix_text(*i, *r, 0)?),
            (Datum::Int(i), "asString", [Datum::Int(r), n]) => {
                Datum::Str(radix_text(*i, *r, len(Some(n))?)?)
            }
            (Datum::Int(i), "asBinaryString", a) if a.len() <= 1 => {
                Datum::Str(radix_text(*i, 2, len(a.first())?)?)
            }
            (Datum::Int(i), "asOctalString", a) if a.len() <= 1 => {
                Datum::Str(radix_text(*i, 8, len(a.first())?)?)
            }
            (Datum::Int(i), "asHexString", a) if a.len() <= 1 => {
                Datum::Str(radix_text(*i, 16, len(a.first())?)?)
            }
            (Datum::Int(i), "asDouble", []) => Datum::Real(f64::from(*i)),
            (Datum::Int(i), "asInteger", []) => Datum::Int(*i),
            (Datum::Whole(i), "asDouble", []) => Datum::Real(*i as f64),
            (Datum::Whole(_), "asInteger", []) => {
                return Err("The number is too large for an Integer".into());
            }
            (Datum::Real(r), "asDouble", []) => Datum::Real(*r),
            (Datum::Real(r), "asInteger", []) => Datum::Int(to_int(r.trunc())?),
            (Datum::Bool(b), "asBoolean", []) => Datum::Bool(*b),
            (Datum::Str(s), "asBoolean", []) => match s.trim() {
                "true" => Datum::Bool(true),
                "false" => Datum::Bool(false),
                other => return Err(format!("{other} is no Boolean")),
            },
            (Datum::Str(s), "asDouble", []) => {
                Datum::Real(s.trim().parse().map_err(|_| format!("{s} is no Double"))?)
            }
            (Datum::Str(s), "asInteger", a) if a.len() <= 1 => {
                let radix = a
                    .first()
                    .map_or(Some(10), int)
                    .ok_or("A radix is an Integer")?;
                if !(2..=36).contains(&radix) {
                    return Err(format!("{radix} is no radix (2 to 36)"));
                }
                // As Java's parseInt: `ffffffff` is 4294967295, too large, and not -1.
                let v = i64::from_str_radix(s.trim(), radix as u32)
                    .map_err(|_| format!("{s} is no Integer in base {radix}"))?;
                Datum::Int(
                    i32::try_from(v).map_err(|_| format!("{s} is too large for an Integer"))?,
                )
            }
            // ECF-011 Integer methods.
            (Datum::Int(i), "isMaxValue", []) => Datum::Bool(*i == i32::MAX),
            (Datum::Int(i), "isMinValue", []) => Datum::Bool(*i == i32::MIN),
            (Datum::Int(i), "max", [Datum::Int(x)]) => Datum::Int(*i.max(x)),
            (Datum::Int(i), "min", [Datum::Int(x)]) => Datum::Int(*i.min(x)),
            (Datum::Int(_), "mod", [Datum::Int(0)]) => return Err("Division by zero".into()),
            (Datum::Int(i), "mod", [Datum::Int(x)]) => Datum::Int(i.wrapping_rem(*x)),
            (Datum::Int(i), "floor" | "ceil" | "round", []) => Datum::Int(*i),
            // ECF-012 Double methods.
            (Datum::Real(r), "floor", []) => Datum::Int(to_int(r.floor())?),
            (Datum::Real(r), "ceil", []) => Datum::Real(r.ceil()),
            (Datum::Real(r), "round", []) => Datum::Int(to_int((r + 0.5).floor())?),
            (Datum::Real(r), "round", [Datum::Int(p)]) => Datum::Real(round_places(*r, *p)),
            (Datum::Real(r), "max", [x]) if is_num(x) => Datum::Real(r.max(num(x))),
            (Datum::Real(r), "min", [x]) if is_num(x) => Datum::Real(r.min(num(x))),
            (Datum::Real(r), "isInfinite", []) => Datum::Bool(r.is_infinite()),
            (Datum::Real(r), "isNaN", []) => Datum::Bool(r.is_nan()),
            // ECF-014 numeric methods on Integer and Double.
            (Datum::Int(i), "abs", []) => Datum::Int(i.checked_abs().ok_or("Integer overflow")?),
            (Datum::Real(r), "abs", []) => Datum::Real(r.abs()),
            (x, f, [])
                if is_num(x)
                    && matches!(
                        f,
                        "sqrt"
                            | "ln"
                            | "lg"
                            | "sin"
                            | "cos"
                            | "tan"
                            | "asin"
                            | "acos"
                            | "atan"
                            | "degrees"
                            | "radians"
                    ) =>
            {
                let v = num(x);
                Datum::Real(match f {
                    "sqrt" => v.sqrt(),
                    "ln" => v.ln(),
                    "lg" => v.log10(),
                    "sin" => v.sin(),
                    "cos" => v.cos(),
                    "tan" => v.tan(),
                    "asin" => v.asin(),
                    "acos" => v.acos(),
                    "atan" => v.atan(),
                    "degrees" => v.to_degrees(),
                    _ => v.to_radians(),
                })
            }
            (x, "pow", [e]) if is_num(x) && is_num(e) => Datum::Real(num(x).powf(num(e))),
            (x, "log", [b]) if is_num(x) && is_num(b) => Datum::Real(num(x).ln() / num(b).ln()),
            (x, "atan2", [y, z]) if is_num(x) && is_num(y) && is_num(z) => {
                Datum::Real(num(y).atan2(num(z)))
            }
            // ECF-013 String methods; positions are zero-based characters.
            (Datum::Str(s), "size", []) => Datum::Int(s.chars().count() as i32),
            (Datum::Str(s), "left", [Datum::Int(n)]) => {
                Datum::Str(s.chars().take((*n).max(0) as usize).collect())
            }
            (Datum::Str(s), "right", [Datum::Int(n)]) => {
                let c: Vec<char> = s.chars().collect();
                let n = ((*n).max(0) as usize).min(c.len());
                Datum::Str(c[c.len() - n..].iter().collect())
            }
            (Datum::Str(s), "substring", [Datum::Int(a), Datum::Int(b)]) => {
                // ECF-013: the end position is inclusive, as the spec's example shows.
                let c: Vec<char> = s.chars().collect();
                let (a, b) = (*a, *b);
                if a < 0 || a >= b || b as usize >= c.len() {
                    return Err(format!("substring({a}, {b}) is outside {s}"));
                }
                let end = b as usize + 1;
                Datum::Str(c[a as usize..end].iter().collect())
            }
            (Datum::Str(s), "indexOf" | "lastIndexOf", [Datum::Str(x)]) => {
                let at = if m == "indexOf" {
                    s.find(x.as_str())
                } else {
                    s.rfind(x.as_str())
                };
                Datum::Int(at.map_or(-1, |b| s[..b].chars().count() as i32))
            }
            (Datum::Str(s), "startsWith", [Datum::Str(x)]) => {
                Datum::Bool(s.starts_with(x.as_str()))
            }
            (Datum::Str(s), "endsWith", [Datum::Str(x)]) => Datum::Bool(s.ends_with(x.as_str())),
            (Datum::Str(s), "contains", [Datum::Str(x)]) => Datum::Bool(s.contains(x.as_str())),
            (Datum::Str(s), "toUpper", []) => Datum::Str(s.to_uppercase()),
            (Datum::Str(s), "toLower", []) => Datum::Str(s.to_lowercase()),
            (Datum::Str(s), "trim", []) => Datum::Str(s.trim().to_string()),
            (Datum::Str(s), "matches", [Datum::Str(re)]) => Datum::Bool(
                regex(&format!("^(?:{re})$"))?
                    .is_match(s)
                    .map_err(|e| e.to_string())?,
            ),
            (Datum::Str(s), "replaceAll", [Datum::Str(re), Datum::Str(w)]) => Datum::Str(
                regex(re)?
                    .try_replacen(s, 0, java_replacement(w).as_str())
                    .map_err(|e| e.to_string())?
                    .into_owned(),
            ),
            (Datum::Str(s), "replaceFirst", [Datum::Str(re), Datum::Str(w)]) => Datum::Str(
                regex(re)?
                    .try_replacen(s, 1, java_replacement(w).as_str())
                    .map_err(|e| e.to_string())?
                    .into_owned(),
            ),
            (Datum::Str(s), "replaceLast", [Datum::Str(re), Datum::Str(w)]) => {
                let r = regex(re)?;
                match r
                    .captures_iter(s.as_str())
                    .last()
                    .transpose()
                    .map_err(|e| e.to_string())?
                {
                    None => Datum::Str(s.clone()),
                    Some(caps) => {
                        let whole = caps.get(0).expect("a match");
                        let mut rep = String::new();
                        caps.expand(&java_replacement(w), &mut rep);
                        Datum::Str(format!("{}{rep}{}", &s[..whole.start()], &s[whole.end()..]))
                    }
                }
            }
            (Datum::Str(s), "split", [Datum::Str(re)]) => Datum::List(split(s, re, None)?),
            (Datum::Str(s), "split", [Datum::Str(re), Datum::Int(n)]) => {
                Datum::List(split(s, re, Some(*n))?)
            }
            // ECF-038: PLC addresses in byte.bit notation.
            (Datum::Str(s), "byteAddressAdd", [Datum::Int(n)]) => {
                Datum::Str(address_add(s, *n, 0, 8)?)
            }
            (Datum::Str(s), "wordAddressAdd", [Datum::Int(n)]) => {
                Datum::Str(address_add(s, *n, 0, 16)?)
            }
            (Datum::Str(s), "getByte", []) => Datum::Int(address(s)?.0),
            (Datum::Str(s), "nextEvenByte", []) => {
                let b = address(s)?.0;
                Datum::Int(if b % 2 == 0 { b + 2 } else { b + 1 })
            }
            (Datum::Str(s), "hash", []) => Datum::Str(hash(s, "MD5")?),
            (Datum::Str(s), "hash", [Datum::Str(a)]) => Datum::Str(hash(s, a)?),
            // Pairs and components.
            (Datum::Pair(a, _), "key", []) => (**a).clone(),
            (Datum::Pair(_, b), "value", []) => (**b).clone(),
            (Datum::Component(c), "parameter", [Datum::Str(n)]) => self.parameter_or_null(*c, n)?,
            (Datum::Component(c), "name", []) => Datum::Str(
                self.doc
                    .get(*c)
                    .map(|o| crate::config_model::name(o).to_string())
                    .unwrap_or_default(),
            ),
            _ => {
                return Err(format!(
                    "A {} has no method {m} with {} argument(s)",
                    type_name(&target),
                    args.len()
                ));
            }
        })
    }
}

/// A library object by absolute name (ECF-019, ECF-028, ECF-039): a class, a data source, an
/// image or an image register.
pub fn library_object(doc: &Document, name: &str) -> Option<ObjectId> {
    use crate::config_source as cs;
    [
        crate::config_component::CLASS_CLASS,
        cs::SOURCE_CLASS,
        cs::IMAGE_CLASS,
        cs::REGISTER_CLASS,
    ]
    .into_iter()
    .flat_map(|c| doc.of_class(c))
    .find(|o| crate::config_model::absolute_name(doc, o.id) == name)
    .map(|o| o.id)
}

/// A PLC address `byte.bit` (ECF-038).
fn address(s: &str) -> Result<(i32, i32), String> {
    let (b, bit) = s
        .trim()
        .split_once('.')
        .ok_or_else(|| format!("{s} is no byte.bit address"))?;
    let n = |x: &str| {
        x.trim()
            .parse::<i32>()
            .map_err(|_| format!("{s} is no byte.bit address"))
    };
    Ok((n(b)?, n(bit)?))
}

/// `addressAdd` (ECF-038): `increment` positions on from `addr`, each byte holding `bit_size`
/// usable bits from `start_bit`, overflow carrying into the next byte.
fn address_add(
    addr: &str,
    increment: i32,
    start_bit: i32,
    bit_size: i32,
) -> Result<String, String> {
    if bit_size <= 0 || start_bit < 0 {
        return Err("The bit size is positive and the start bit not negative".into());
    }
    let (byte, bit) = address(addr)?;
    if bit < start_bit || bit >= start_bit + bit_size {
        return Err(format!(
            "{addr}: the bit lies outside {start_bit}..{}",
            start_bit + bit_size - 1
        ));
    }
    let at =
        i64::from(byte) * i64::from(bit_size) + i64::from(bit - start_bit) + i64::from(increment);
    if at < 0 {
        return Err("The address would be negative".into());
    }
    let (b, r) = (at / i64::from(bit_size), at % i64::from(bit_size));
    Ok(format!("{b}.{}", r + i64::from(start_bit)))
}

/// The parameter-object methods (ECF-024) besides `value`.
const PARAMETER_METHODS: &[&str] = &[
    "comment",
    "default",
    "defaultValue",
    "calculatedValue",
    "getValue",
    "prettyValue",
    "hasValue",
    "selectionValues",
    "name",
];

/// Whether component `id` and every component above it are enabled.
fn reachable(doc: &Document, id: ObjectId) -> bool {
    let mut cur = Some(id);
    while let Some(c) = cur {
        if doc
            .get(c)
            .is_some_and(|o| o.class == crate::config_component::INSTANCE_CLASS)
            && !crate::config_component::is_enabled(doc, c).0
        {
            return false;
        }
        cur = crate::config_component::parent_component(doc, c);
    }
    true
}

/// The project component named `name` (absolute), when it can be reached (ECF-021).
pub fn by_absolute_name(doc: &Document, name: &str, also_disabled: bool) -> Option<ObjectId> {
    doc.of_class(crate::config_component::INSTANCE_CLASS)
        .find(|o| crate::config_model::absolute_name(doc, o.id) == name)
        .map(|o| o.id)
        .filter(|id| also_disabled || reachable(doc, *id))
}

/// Whether class `c` is type `name`, given simple or absolute (ECF-019, ECF-020).
fn class_is(doc: &Document, c: &crate::object::Object, name: &str) -> bool {
    use crate::config_component as cc;
    if name.contains('.') {
        return cc::is_a(doc, c, name);
    }
    doc.of_class(cc::CLASS_CLASS)
        .filter(|k| crate::config_model::name(k) == name)
        .any(|k| cc::is_a(doc, c, &crate::config_model::absolute_name(doc, k.id)))
}

fn instance_is(doc: &Document, id: ObjectId, name: &str) -> bool {
    doc.get(id)
        .and_then(|o| {
            crate::config_component::class_named(doc, o.text(crate::config_component::OF_KEY))
        })
        .is_some_and(|c| class_is(doc, c, name))
}

/// The child components of `id` (ECF-022), by name; enabled ones unless `also_disabled`.
fn children(doc: &Document, id: ObjectId, also_disabled: bool) -> Vec<ObjectId> {
    let mut v: Vec<&crate::object::Object> = doc
        .children(id)
        .filter(|o| o.class == crate::config_component::INSTANCE_CLASS)
        .filter(|o| also_disabled || crate::config_component::is_enabled(doc, o.id).0)
        .collect();
    v.sort_by(|a, b| crate::config_model::name(a).cmp(crate::config_model::name(b)));
    v.into_iter().map(|o| o.id).collect()
}

fn is_discipline(doc: &Document, id: ObjectId) -> bool {
    crate::config_discipline::kind_of(doc, id).is_some()
}

/// The methods of project and library components (ECF-018 to ECF-023, ECF-027); none when
/// `m` is none of them.
fn component_method(
    doc: &Document,
    c: ObjectId,
    m: &str,
    args: &[Datum],
) -> Result<Option<Datum>, String> {
    use crate::config_component as cc;
    use crate::config_model as cm;
    let Some(o) = doc.get(c) else { return Ok(None) };
    let comps = |ids: Vec<ObjectId>| Datum::List(ids.into_iter().map(Datum::Component).collect());
    let is_class = o.class == cc::CLASS_CLASS;
    let instance = o.class == cc::INSTANCE_CLASS;
    // The arguments of the navigation methods: a type name, a flag, a depth.
    let (mut ty, mut also, mut depth): (Option<&str>, bool, Option<usize>) = (None, false, None);
    for a in args {
        match a {
            Datum::Str(s) => ty = Some(s),
            Datum::Bool(b) => also = *b,
            Datum::Int(d) => depth = Some(usize::try_from(*d).map_err(|_| "A depth is positive")?),
            _ => {}
        }
    }
    let typed = |ids: Vec<ObjectId>| -> Vec<ObjectId> {
        ids.into_iter()
            .filter(|i| ty.is_none_or(|t| instance_is(doc, *i, t)))
            .collect()
    };
    let descendants = |max: Option<usize>| {
        let mut out = Vec::new();
        let mut todo: Vec<(ObjectId, usize)> = children(doc, c, also)
            .into_iter()
            .rev()
            .map(|k| (k, 1))
            .collect();
        while let Some((k, d)) = todo.pop() {
            out.push(k);
            if max.is_none_or(|m| d < m) {
                todo.extend(children(doc, k, also).into_iter().rev().map(|x| (x, d + 1)));
            }
        }
        out
    };
    let d = match (m, args.len()) {
        ("absoluteName", 0) => Datum::Str(cm::absolute_name(doc, c)),
        ("comment", 0) => Datum::Str(o.text(cm::COMMENT_KEY).to_string()),
        ("superType", 0) if is_class => {
            cc::superclass(doc, o).map_or(Datum::Null, |s| Datum::Component(s.id))
        }
        ("isAssignableTo", 1) if is_class => match args {
            [Datum::Str(n)] => Datum::Bool(class_is(doc, o, n)),
            _ => return Err("isAssignableTo takes a type name".into()),
        },
        ("type", 0) if instance => {
            cc::class_named(doc, o.text(cc::OF_KEY)).map_or(Datum::Null, |k| Datum::Component(k.id))
        }
        ("isInstanceOf", 1) if instance => match args {
            [Datum::Str(n)] => Datum::Bool(instance_is(doc, c, n)),
            _ => return Err("isInstanceOf takes a type name".into()),
        },
        ("hasParameter", 1) => match args {
            [Datum::Str(n)] => Datum::Bool(cc::has_parameter(doc, c, n)),
            _ => return Err("hasParameter takes a name".into()),
        },
        ("project", 0) => {
            // The project, or the unit the component lives in.
            let mut cur = o.parent;
            let mut found = Datum::Null;
            while let Some(p) = cur.and_then(|p| doc.get(p)) {
                if p.class == cm::UNIT_CLASS || p.class == cm::ASSEMBLY_CLASS {
                    found = Datum::Component(p.id);
                    break;
                }
                cur = p.parent;
            }
            found
        }
        ("relRef" | "existsRelRef", 1 | 2) if instance => {
            let Datum::Str(rel) = &args[0] else {
                return Err(format!("{m} takes a relative name"));
            };
            let abs = format!("{}.{rel}", cm::absolute_name(doc, c));
            match (m, by_absolute_name(doc, &abs, also)) {
                ("existsRelRef", x) => Datum::Bool(x.is_some()),
                (_, Some(id)) => Datum::Component(id),
                (_, None) => return Err(format!("Reference not found: {rel}")),
            }
        }
        // ECF-022: `x.mc` and `x.mroot`, as `mc` and `mroot` are for `this`.
        ("mc", 0) => cc::parent_component(doc, c).map_or(Datum::Null, Datum::Component),
        ("mroot", 0) => {
            let mut top = c;
            while let Some(p) = cc::parent_component(doc, top) {
                top = p;
            }
            Datum::Component(top)
        }
        ("rmc", 0 | 1) => {
            let mut v = Vec::new();
            let mut cur = cc::parent_component(doc, c);
            while let Some(p) = cur {
                v.push(p);
                cur = cc::parent_component(doc, p);
            }
            comps(typed(v))
        }
        ("mos", _) if instance => {
            let ids = match depth {
                None | Some(1) => children(doc, c, also),
                Some(d) => {
                    let mut level = vec![c];
                    for _ in 0..d {
                        level = level
                            .into_iter()
                            .flat_map(|x| children(doc, x, also))
                            .collect();
                    }
                    level
                }
            };
            comps(typed(ids))
        }
        ("rmos", _) if instance => comps(typed(descendants(depth))),
        ("mo", 1) => match args {
            [Datum::Str(n)] => doc
                .children(c)
                .find(|x| x.class == cc::INSTANCE_CLASS && cm::name(x) == n)
                .map_or(Datum::Null, |x| Datum::Component(x.id)),
            _ => return Err("mo takes a name".into()),
        },
        (n, 0) if n.starts_with('§') => doc
            .children(c)
            .find(|x| x.class == cc::INSTANCE_CLASS && cm::name(x) == &n['§'.len_utf8()..])
            .map_or(Datum::Null, |x| Datum::Component(x.id)),
        // ECF-027, with the placeholder by name.
        ("placeholders", 0) if instance => Datum::List(
            cc::class_named(doc, o.text(cc::OF_KEY))
                .map(|k| {
                    cc::placeholders(doc, k)
                        .iter()
                        .map(|p| Datum::Str(cm::name(p).to_string()))
                        .collect()
                })
                .unwrap_or_default(),
        ),
        ("mosWithPlaceholders", 0 | 1) if instance => {
            let mut v: Vec<Datum> = typed(children(doc, c, false))
                .into_iter()
                .map(Datum::Component)
                .collect();
            if let Some(k) = cc::class_named(doc, o.text(cc::OF_KEY)) {
                for p in cc::placeholders(doc, k) {
                    let accepts = ty.is_none_or(|t| {
                        cc::class_named(doc, p.text(cc::TYPE_KEY))
                            .is_some_and(|pt| class_is(doc, pt, t))
                    });
                    if accepts {
                        v.push(Datum::Str(cm::name(p).to_string()));
                    }
                }
            }
            Datum::List(v)
        }
        ("freePlaces" | "isExtension" | "isExtensionPlaced", 1) if instance => {
            let Datum::Str(n) = &args[0] else {
                return Err(format!("{m} takes the placeholder's name"));
            };
            let k =
                cc::class_named(doc, o.text(cc::OF_KEY)).ok_or("The component's class is gone")?;
            let p = cc::placeholders(doc, k)
                .into_iter()
                .find(|p| cm::name(p) == n)
                .ok_or_else(|| format!("There is no placeholder {n}"))?;
            let held = cc::held(doc, c, n).len();
            match m {
                "freePlaces" => Datum::Int(match cc::bounds(p.text(cc::MULTIPLICITY_KEY)) {
                    Some((_, Some(max))) => {
                        i32::try_from(max.saturating_sub(held)).unwrap_or(i32::MAX)
                    }
                    _ => i32::MAX,
                }),
                "isExtension" => Datum::Bool(
                    p.get(cc::EXTENSION_KEY)
                        .and_then(crate::value::Value::as_bool)
                        == Some(true),
                ),
                _ => Datum::Bool(held > 0),
            }
        }
        ("isPlaceholder", 0) => Datum::Bool(false),
        ("isPlaceholderPlaced", 0) if instance => {
            Datum::Bool(!o.text(cc::PLACEHOLDER_KEY).is_empty())
        }
        ("placeholderName", 0) if instance => match o.text(cc::PLACEHOLDER_KEY) {
            "" => Datum::Null,
            n => Datum::Str(n.to_string()),
        },
        // ECF-023: the discipline structure is the discipline components nested in the
        // mechatronic structure; origin is the mechatronic component holding one.
        ("origin", 0) if instance => {
            if !is_discipline(doc, c) {
                Datum::Null
            } else {
                let mut cur = cc::parent_component(doc, c);
                while let Some(p) = cur.filter(|p| is_discipline(doc, *p)) {
                    cur = cc::parent_component(doc, p);
                }
                cur.map_or(Datum::Null, Datum::Component)
            }
        }
        ("derived", 0) if instance => comps(
            children(doc, c, false)
                .into_iter()
                .filter(|k| is_discipline(doc, *k))
                .collect(),
        ),
        ("dc" | "rdc" | "droot" | "dos" | "rdos", _) if instance => {
            if !is_discipline(doc, c) {
                return Err(
                    "There is no discipline structure here (guard with origin.isNull())".into(),
                );
            }
            let ancestors = || {
                let mut v = Vec::new();
                let mut cur = cc::parent_component(doc, c);
                while let Some(p) = cur.filter(|p| is_discipline(doc, *p)) {
                    v.push(p);
                    cur = cc::parent_component(doc, p);
                }
                v
            };
            match m {
                "dc" => ancestors()
                    .first()
                    .map_or(Datum::Null, |p| Datum::Component(*p)),
                "rdc" => comps(typed(ancestors())),
                "droot" => Datum::Component(ancestors().last().copied().unwrap_or(c)),
                "dos" => comps(typed(
                    children(doc, c, false)
                        .into_iter()
                        .filter(|k| is_discipline(doc, *k))
                        .collect(),
                )),
                _ => comps(typed(
                    descendants(None)
                        .into_iter()
                        .filter(|k| is_discipline(doc, *k))
                        .collect(),
                )),
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(d))
}

/// The elements of a collection, or a map's entries as pairs (ECF-035: a block over a map
/// sees `.key` and `.value`).
fn elements(d: &Datum) -> Option<Vec<Datum>> {
    match d {
        Datum::List(l) | Datum::Set(l) | Datum::Bag(l) => Some(l.clone()),
        Datum::Map(_, m) => Some(
            m.iter()
                .map(|(k, v)| Datum::Pair(Box::new(k.clone()), Box::new(v.clone())))
                .collect(),
        ),
        _ => None,
    }
}

/// `items` as a collection of `like`'s kind (a map's flavour for pairs).
fn same_kind(like: &Datum, items: Vec<Datum>) -> Result<Datum, String> {
    use crate::config_component::construct;
    Ok(match like {
        Datum::Set(_) => construct("Set", items)?,
        Datum::Bag(_) => Datum::Bag(items),
        Datum::Map(k, _) => construct(k.name(), items)?,
        _ => Datum::List(items),
    })
}

fn is_empty(d: &Datum) -> bool {
    matches!(d, Datum::List(l) | Datum::Set(l) | Datum::Bag(l) if l.is_empty())
        || matches!(d, Datum::Map(_, m) if m.is_empty())
}

/// The order of two values (ECF-030: numbers and texts compare; pairs and others do not).
fn order(a: &Datum, b: &Datum) -> Result<std::cmp::Ordering, String> {
    match (a, b) {
        (Datum::Str(x), Datum::Str(y)) => Ok(x.cmp(y)),
        _ if is_num(a) && is_num(b) => num(a)
            .partial_cmp(&num(b))
            .ok_or_else(|| "NaN has no order".to_string()),
        _ => Err(format!(
            "A {} and a {} have no order",
            type_name(a),
            type_name(b)
        )),
    }
}

/// The collection, list, set and map methods without blocks (ECF-030, ECF-032 to ECF-035);
/// none when `m` is none of them for `target`.
fn collection_method(target: &Datum, m: &str, args: &[Datum]) -> Result<Option<Datum>, String> {
    use crate::config_component::{MapKind, construct};
    let coll = |d: &Datum| match d {
        Datum::List(l) | Datum::Set(l) | Datum::Bag(l) => Some(l.clone()),
        _ => None,
    };
    if let Some(l) = coll(target) {
        let arg_coll = |k: usize| {
            args.get(k)
                .and_then(coll)
                .ok_or_else(|| format!("{m} takes a collection"))
        };
        let index = |i: i32| usize::try_from(i).ok().filter(|i| *i < l.len());
        let list = matches!(target, Datum::List(_));
        let d = match (m, args) {
            ("size", []) => Datum::Int(l.len() as i32),
            ("isEmpty", []) => Datum::Bool(l.is_empty()),
            ("notEmpty", []) => Datum::Bool(!l.is_empty()),
            ("includes", [o]) => Datum::Bool(l.contains(o)),
            ("excludes", [o]) => Datum::Bool(!l.contains(o)),
            ("includesAll", [_]) => Datum::Bool(arg_coll(0)?.iter().all(|x| l.contains(x))),
            ("excludesAll", [_]) => Datum::Bool(!arg_coll(0)?.iter().any(|x| l.contains(x))),
            ("including" | "append", [o]) if m == "including" || list => {
                let mut v = l.clone();
                v.push(o.clone());
                same_kind(target, v)?
            }
            ("includingAll" | "union" | "appendAll", [_]) if m != "appendAll" || list => {
                let mut v = l.clone();
                v.extend(arg_coll(0)?);
                same_kind(target, v)?
            }
            ("excluding", [o]) => {
                same_kind(target, l.iter().filter(|x| *x != o).cloned().collect())?
            }
            ("excludingAll", [_]) => {
                let c = arg_coll(0)?;
                same_kind(
                    target,
                    l.iter().filter(|x| !c.contains(x)).cloned().collect(),
                )?
            }
            ("count", [o]) => Datum::Int(l.iter().filter(|x| *x == o).count() as i32),
            ("flatten", []) => {
                fn flat(l: &[Datum], out: &mut Vec<Datum>) {
                    for x in l {
                        match x {
                            Datum::List(i) | Datum::Set(i) | Datum::Bag(i) => flat(i, out),
                            x => out.push(x.clone()),
                        }
                    }
                }
                let mut v = Vec::new();
                flat(&l, &mut v);
                same_kind(target, v)?
            }
            // ECS-032: natural order of texts.
            ("sortedNatural", []) => {
                let mut v = l.clone();
                let mut bad = None;
                v.sort_by(|a, b| match (a, b) {
                    (Datum::Str(x), Datum::Str(y)) => natural_cmp(x, y),
                    _ => {
                        bad.get_or_insert_with(|| "sortedNatural sorts texts".to_string());
                        std::cmp::Ordering::Equal
                    }
                });
                if let Some(e) = bad {
                    return Err(e);
                }
                same_kind(target, v)?
            }
            ("asList", []) => Datum::List(l.clone()),
            ("asSet", []) => construct("Set", l.clone())?,
            ("asBag", []) => Datum::Bag(l.clone()),
            ("sum", []) => {
                let mut it = l.iter().cloned();
                let first = it.next().unwrap_or(Datum::Int(0));
                it.try_fold(first, |a, b| arith_or_compare("+", a, b))?
            }
            ("max" | "min", []) => {
                let mut best: Option<Datum> = None;
                for x in &l {
                    best = Some(match best {
                        None => x.clone(),
                        Some(b) => {
                            let o = order(x, &b)?;
                            let better = if m == "max" { o.is_gt() } else { o.is_lt() };
                            if better { x.clone() } else { b }
                        }
                    });
                }
                best.unwrap_or(Datum::Null)
            }
            ("intersection", [_]) if !list => {
                let c = arg_coll(0)?;
                same_kind(
                    target,
                    l.iter().filter(|x| c.contains(x)).cloned().collect(),
                )?
            }
            // ECF-032: lists.
            ("at", [Datum::Int(i)]) if list => index(*i).map_or(Datum::Null, |i| l[i].clone()),
            ("first", []) if list => l.first().cloned().unwrap_or(Datum::Null),
            ("last", []) if list => l.last().cloned().unwrap_or(Datum::Null),
            ("indexOf", [o]) if list => {
                Datum::Int(l.iter().position(|x| x == o).map_or(-1, |p| p as i32))
            }
            ("indexMap", []) if list => construct(
                "Map",
                l.iter()
                    .enumerate()
                    .map(|(k, x)| Datum::Pair(Box::new(x.clone()), Box::new(Datum::Int(k as i32))))
                    .collect(),
            )?,
            ("prepend", [o]) if list => {
                let mut v = vec![o.clone()];
                v.extend(l.iter().cloned());
                Datum::List(v)
            }
            ("prependAll", [_]) if list => {
                let mut v = arg_coll(0)?;
                v.extend(l.iter().cloned());
                Datum::List(v)
            }
            ("pre" | "post", [o]) if list => {
                let at = l.iter().position(|x| x == o);
                let near = match (m, at) {
                    ("pre", Some(p)) if p > 0 => l.get(p - 1),
                    ("post", Some(p)) => l.get(p + 1),
                    _ => None,
                };
                near.cloned().unwrap_or(Datum::Null)
            }
            ("reverse", []) if list => Datum::List(l.iter().rev().cloned().collect()),
            ("subList", [Datum::Int(a), Datum::Int(b)]) if list => {
                // ECF-032: the end index is inclusive.
                match (index(*a), index(*b)) {
                    (Some(a), Some(b)) if a <= b => Datum::List(l[a..=b].to_vec()),
                    _ => return Err(format!("subList({a}, {b}) is outside the list")),
                }
            }
            // ADR-0183: a column name on a list of rows collects it from each (OCL navigation);
            // so do `value(k)`, `get(k)` and `property(k)` (ECF-053's lookups).
            (name, [] | [_])
                if !l.is_empty()
                    && l.iter().all(|x| matches!(x, Datum::Map(..)))
                    && !name.is_empty()
                    && (args.is_empty() || matches!(name, "value" | "get" | "property")) =>
            {
                let key = match args {
                    [k] => k.clone(),
                    _ => Datum::Str(name.to_string()),
                };
                same_kind(
                    target,
                    l.iter()
                        .map(|x| match x {
                            Datum::Map(_, m) => m
                                .iter()
                                .find(|(k, _)| *k == key)
                                .map_or(Datum::Null, |(_, v)| v.clone()),
                            _ => Datum::Null,
                        })
                        .collect(),
                )?
            }
            _ => return Ok(None),
        };
        return Ok(Some(d));
    }
    if let Datum::Map(kind, entries) = target {
        let rebuild = |v: Vec<(Datum, Datum)>| {
            construct(
                kind.name(),
                v.into_iter()
                    .map(|(k, v)| Datum::Pair(Box::new(k), Box::new(v)))
                    .collect(),
            )
        };
        let ordered = *kind == MapKind::OrderedMap;
        let d = match (m, args) {
            ("size", []) => Datum::Int(entries.len() as i32),
            ("isEmpty", []) => Datum::Bool(entries.is_empty()),
            ("notEmpty", []) => Datum::Bool(!entries.is_empty()),
            ("add", [Datum::Pair(k, v)]) => {
                let mut e = entries.clone();
                e.push(((**k).clone(), (**v).clone()));
                rebuild(e)?
            }
            ("add", [k, v]) => {
                let mut e = entries.clone();
                e.push((k.clone(), v.clone()));
                rebuild(e)?
            }
            ("addAll", [Datum::Map(_, other)]) => {
                let mut e = entries.clone();
                e.extend(other.iter().cloned());
                rebuild(e)?
            }
            ("excluding", [k]) => {
                rebuild(entries.iter().filter(|(x, _)| x != k).cloned().collect())?
            }
            ("containsKey", [k]) => Datum::Bool(entries.iter().any(|(x, _)| x == k)),
            ("propertyNames", []) => Datum::List(entries.iter().map(|(k, _)| k.clone()).collect()),
            ("value" | "get" | "property", [k]) => entries
                .iter()
                .find(|(x, _)| x == k)
                .map_or(Datum::Null, |(_, v)| v.clone()),
            ("keys", []) => {
                let k: Vec<Datum> = entries.iter().map(|(k, _)| k.clone()).collect();
                if ordered {
                    Datum::List(k)
                } else {
                    construct("Set", k)?
                }
            }
            ("values", []) => {
                let v: Vec<Datum> = entries.iter().map(|(_, v)| v.clone()).collect();
                if ordered {
                    Datum::List(v)
                } else {
                    Datum::Bag(v)
                }
            }
            ("key", [v]) if *kind == MapKind::BidiMap => entries
                .iter()
                .find(|(_, x)| x == v)
                .map_or(Datum::Null, |(k, _)| k.clone()),
            ("inverse", []) if *kind == MapKind::BidiMap => rebuild(
                entries
                    .iter()
                    .map(|(k, v)| (v.clone(), k.clone()))
                    .collect(),
            )?,
            // ECF-034: `m.Key` is `m.value('Key')` unless Key names a method.
            (key, []) => entries
                .iter()
                .find(|(x, _)| *x == Datum::Str(key.to_string()))
                .map_or(Datum::Null, |(_, v)| v.clone()),
            _ => return Ok(None),
        };
        return Ok(Some(d));
    }
    Ok(None)
}

fn is_num(d: &Datum) -> bool {
    d.number().is_some()
}

fn to_int(r: f64) -> Result<i32, String> {
    if r.is_finite() && r >= f64::from(i32::MIN) && r <= f64::from(i32::MAX) {
        Ok(r as i32)
    } else {
        Err("The result is too large for an Integer".into())
    }
}

fn boolean(d: Datum) -> Result<Option<bool>, String> {
    match d {
        Datum::Bool(b) => Ok(Some(b)),
        Datum::Null => Ok(None),
        other => Err(format!("A Boolean expected, not a {}", type_name(&other))),
    }
}

pub fn type_name(d: &Datum) -> &'static str {
    match d {
        Datum::Null => "null",
        Datum::Bool(_) => "Boolean",
        Datum::Int(_) => "Integer",
        Datum::Whole(_) => "whole number",
        Datum::Real(_) => "Real",
        Datum::Str(_) => "String",
        Datum::List(_) => "List",
        Datum::Component(_) => "Component",
        Datum::Set(_) => "Set",
        Datum::Bag(_) => "Bag",
        Datum::Pair(..) => "Pair",
        Datum::Map(k, _) => k.name(),
    }
}

fn arith_or_compare(op: &str, a: Datum, b: Datum) -> Result<Datum, String> {
    use std::cmp::Ordering;
    // ECF-010: anything with null, comparisons included, is null.
    if matches!((&a, &b), (Datum::Null, _) | (_, Datum::Null)) {
        return Ok(Datum::Null);
    }
    // ECF-017: + with a String turns the other side into text (Integer -> Double -> String).
    if op == "+"
        && matches!((&a, &b), (Datum::Str(_), _) | (_, Datum::Str(_)))
        && let (Some(x), Some(y)) = (scalar_text(&a), scalar_text(&b))
    {
        return Ok(Datum::Str(format!("{x}{y}")));
    }
    let ord: Option<Ordering> = match (&a, &b) {
        (Datum::Int(_) | Datum::Whole(_), Datum::Int(_) | Datum::Whole(_)) => {
            Some(a.as_whole().cmp(&b.as_whole()))
        }
        _ if is_num(&a) && is_num(&b) => num(&a).partial_cmp(&num(&b)),
        (Datum::Str(x), Datum::Str(y)) => Some(x.cmp(y)),
        _ => None,
    };
    let eq = match (&a, &b) {
        (Datum::Whole(x), Datum::Whole(y)) => x == y,
        _ if is_num(&a) && is_num(&b) => num(&a) == num(&b),
        _ => a == b,
    };
    let bad = || format!("{} {op} {}", type_name(&a), type_name(&b));
    Ok(match op {
        "=" => Datum::Bool(eq),
        "<>" => Datum::Bool(!eq),
        "<" | ">" | "<=" | ">=" => {
            // ECF-003: Booleans and components have no order.
            let o = ord.ok_or_else(bad)?;
            Datum::Bool(match op {
                "<" => o == Ordering::Less,
                ">" => o == Ordering::Greater,
                "<=" => o != Ordering::Greater,
                _ => o != Ordering::Less,
            })
        }
        _ => match (&a, &b) {
            (Datum::Str(x), Datum::Str(y)) if op == "+" => Datum::Str(format!("{x}{y}")),
            (Datum::Int(x), Datum::Int(y)) => Datum::Int(
                match op {
                    "+" => x.checked_add(*y),
                    "-" => x.checked_sub(*y),
                    "*" => x.checked_mul(*y),
                    _ if *y == 0 => return Err("Division by zero".into()),
                    _ => x.checked_div(*y),
                }
                .ok_or("Integer overflow")?,
            ),
            // Beyond an Integer whole numbers stay exact, and as wide as they need to be.
            (Datum::Int(_) | Datum::Whole(_), Datum::Int(_) | Datum::Whole(_)) => {
                let (x, y) = (a.as_whole().expect("whole"), b.as_whole().expect("whole"));
                Datum::whole(
                    match op {
                        "+" => x.checked_add(y),
                        "-" => x.checked_sub(y),
                        "*" => x.checked_mul(y),
                        _ if y == 0 => return Err("Division by zero".into()),
                        _ => x.checked_div(y),
                    }
                    .ok_or("Integer overflow")?,
                )
            }
            _ if is_num(&a) && is_num(&b) => {
                let (x, y) = (num(&a), num(&b));
                // ECF-012: Double division follows IEEE (1.0/0.0 is infinite).
                Datum::Real(match op {
                    "+" => x + y,
                    "-" => x - y,
                    "*" => x * y,
                    _ => x / y,
                })
            }
            _ => return Err(bad()),
        },
    })
}

/// A Double as the formulas show it (ECF-006, ECF-017): the shortest digits that read back
/// as the same number, at least one after the point; from 10⁷ up and below 10⁻³ with an
/// exponent (`1.25E7`), as Java writes it, so that texts built from numbers match the
/// reference's.
pub fn real_text(r: f64) -> String {
    if r.is_nan() {
        "NaN".into()
    } else if r.is_infinite() {
        if r > 0.0 { "Infinity" } else { "-Infinity" }.into()
    } else if r == 0.0 || (1e-3..1e7).contains(&r.abs()) {
        format!("{r:?}")
    } else {
        let text = format!("{r:e}");
        let (digits, exponent) = text.split_once('e').expect("an exponent");
        let point = if digits.contains('.') { "" } else { ".0" };
        format!("{digits}{point}E{exponent}")
    }
}

/// A scalar as text for concatenation and `asString` (ECF-017); none for other values.
fn scalar_text(d: &Datum) -> Option<String> {
    Some(match d {
        Datum::Str(s) => s.clone(),
        Datum::Int(i) => i.to_string(),
        Datum::Whole(i) => i.to_string(),
        Datum::Real(r) => real_text(*r),
        Datum::Bool(b) => b.to_string(),
        _ => return None,
    })
}

/// A formula result as shown (ECF-006): scalars plainly, collections `[a, b]`, components
/// `«name»`, map pairs `key»value` joined by `||`, null as `null`.
pub fn render(doc: &Document, d: &Datum) -> String {
    let list = |l: &[Datum]| {
        format!(
            "[{}]",
            l.iter()
                .map(|x| render(doc, x))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    match d {
        Datum::Null => "null".into(),
        Datum::Component(c) => format!(
            "«{}»",
            doc.get(*c)
                .map(|o| crate::config_model::name(o).to_string())
                .unwrap_or_default()
        ),
        Datum::List(l) | Datum::Set(l) | Datum::Bag(l) => list(l),
        Datum::Pair(a, b) => format!("{}»{}", render(doc, a), render(doc, b)),
        Datum::Map(_, m) => format!(
            "[{}]",
            m.iter()
                .map(|(k, v)| format!("{}»{}", render(doc, k), render(doc, v)))
                .collect::<Vec<_>>()
                .join("||")
        ),
        other => scalar_text(other).unwrap_or_default(),
    }
}

/// Integer `v` in base `radix`, lowercase, left-padded with `0` to `len` (ECF-011).
fn radix_text(v: i32, radix: i32, len: usize) -> Result<String, String> {
    if !(2..=36).contains(&radix) {
        return Err(format!("{radix} is no radix (2 to 36)"));
    }
    let (neg, mut n) = (v < 0, i64::from(v).unsigned_abs());
    let mut digits = Vec::new();
    loop {
        let d = (n % radix as u64) as u32;
        digits.push(std::char::from_digit(d, radix as u32).expect("a digit"));
        n /= radix as u64;
        if n == 0 {
            break;
        }
    }
    let body: String = digits.into_iter().rev().collect();
    let pad = len.saturating_sub(body.len() + usize::from(neg));
    Ok(format!(
        "{}{}{body}",
        if neg { "-" } else { "" },
        "0".repeat(pad)
    ))
}

/// Half-up rounding to `places` decimals (ECF-012).
fn round_places(r: f64, places: i32) -> f64 {
    let f = 10f64.powi(places);
    (r * f + 0.5).floor() / f
}

/// A Java-style replacement (`$1` a group, `\$` a dollar, `\\` a backslash) for the
/// `regex` crate (ECF-013).
fn java_replacement(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('$') => out.push_str("$$"),
                Some(x) => out.push(x),
                None => {}
            },
            '$' => {
                let mut n = String::new();
                while let Some(d) = chars.peek().filter(|d| d.is_ascii_digit()) {
                    n.push(*d);
                    chars.next();
                }
                if n.is_empty() {
                    out.push_str("$$");
                } else {
                    out.push_str(&format!("${{{n}}}"));
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// A pattern in the Java-compatible dialect (ECF-042): `fancy-regex` adds what Java has and
/// the `regex` crate does not, look-around and back references among it.
fn regex(re: &str) -> Result<fancy_regex::Regex, String> {
    fancy_regex::Regex::new(re).map_err(|e| e.to_string())
}

/// Natural order (ECS-032): runs of digits compare by their value, so `text10` sorts after
/// `text2`; the rest compares by character.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let run = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        s.push(c);
                        it.next();
                    }
                    s
                };
                let (m, n) = (run(&mut x), run(&mut y));
                let (mt, nt) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
                let o = mt
                    .len()
                    .cmp(&nt.len())
                    .then_with(|| mt.cmp(nt))
                    .then_with(|| m.len().cmp(&n.len()));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

/// Java's `split`: the parts between matches, trailing empty parts dropped; with a limit,
/// at most that many parts, the last holding the rest.
fn split(s: &str, re: &str, limit: Option<i32>) -> Result<Vec<Datum>, String> {
    let r = regex(re)?;
    let mut parts: Vec<String> = match limit {
        Some(n) if n > 0 => r
            .splitn(s, n as usize)
            .map(|p| p.map(String::from).map_err(|e| e.to_string()))
            .collect::<Result<_, _>>()?,
        _ => r
            .split(s)
            .map(|p| p.map(String::from).map_err(|e| e.to_string()))
            .collect::<Result<_, _>>()?,
    };
    if limit.is_none_or(|n| n == 0) {
        while parts.last().is_some_and(String::is_empty) {
            parts.pop();
        }
    }
    // Java drops an empty first part when the text starts with a zero-width match only.
    Ok(parts.into_iter().map(Datum::Str).collect())
}

fn hash(s: &str, algorithm: &str) -> Result<String, String> {
    use sha2::Digest;
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    Ok(
        match algorithm.to_ascii_uppercase().replace('-', "").as_str() {
            "MD2" => hex(&md2::Md2::digest(s.as_bytes())),
            "MD5" => hex(&md5::compute(s.as_bytes()).0),
            // Java calls SHA-1 `SHA` too.
            "SHA" | "SHA1" => hex(&sha1::Sha1::digest(s.as_bytes())),
            "SHA256" => hex(&sha2::Sha256::digest(s.as_bytes())),
            "SHA384" => hex(&sha2::Sha384::digest(s.as_bytes())),
            "SHA512" => hex(&sha2::Sha512::digest(s.as_bytes())),
            other => {
                return Err(format!(
                    "{other} is no supported hash algorithm (MD2, MD5, SHA-1, SHA-256, SHA-384, SHA-512)"
                ));
            }
        },
    )
}

/// `date(format)` (ECF-040): the current local time in a Java date pattern.
pub fn date(format: &str, now: chrono::DateTime<chrono::Local>) -> String {
    use chrono::{Datelike, Timelike};
    let c: Vec<char> = format.chars().collect();
    let mut out = String::new();
    let mut k = 0;
    while k < c.len() {
        let ch = c[k];
        if ch == '\'' {
            // Quoted literal text; '' is an apostrophe.
            k += 1;
            if c.get(k) == Some(&'\'') {
                out.push('\'');
                k += 1;
                continue;
            }
            while k < c.len() && c[k] != '\'' {
                out.push(c[k]);
                k += 1;
            }
            k += 1;
            continue;
        }
        if !ch.is_ascii_alphabetic() {
            out.push(ch);
            k += 1;
            continue;
        }
        let mut n = 1;
        while c.get(k + n) == Some(&ch) {
            n += 1;
        }
        k += n;
        let num = |v: u32| format!("{v:0n$}");
        out.push_str(&match ch {
            'y' if n == 2 => format!("{:02}", now.year().rem_euclid(100)),
            'y' => format!("{:0n$}", now.year()),
            'M' if n >= 4 => now.format("%B").to_string(),
            'M' if n == 3 => now.format("%b").to_string(),
            'M' => num(now.month()),
            'd' => num(now.day()),
            'D' => num(now.ordinal()),
            'H' => num(now.hour()),
            'h' => num(match now.hour() % 12 {
                0 => 12,
                h => h,
            }),
            'm' => num(now.minute()),
            's' => num(now.second()),
            'S' => num(now.timestamp_subsec_millis()),
            'a' => now.format("%p").to_string(),
            'E' if n >= 4 => now.format("%A").to_string(),
            'E' => now.format("%a").to_string(),
            'w' => num(now.iso_week().week()),
            'W' => num(now.day().div_ceil(7)),
            'z' => now.format("%Z").to_string(),
            'Z' => now.format("%z").to_string(),
            other => other.to_string().repeat(n),
        });
    }
    out
}

fn num(d: &Datum) -> f64 {
    d.number().unwrap_or(f64::NAN)
}

/// Evaluates formula `text` on component `this` (a test and console convenience).
pub fn evaluate(doc: &Document, this: ObjectId, text: &str) -> Result<Datum, String> {
    let shared = shared_cache();
    Context::new(doc)
        .cached(shared.as_deref())
        .eval(&parse(text)?, this)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deep_nesting_is_refused_until_the_stack_size_allows_it() {
        // ECA-057 AC: a deeply nested formula evaluates after raising the stack size; before,
        // it is refused, never a crash, even on a thread with a small stack.
        let deep = |n: usize| format!("={}1{}", "(1 + ".repeat(n), ")".repeat(n));
        let run = |text: String| {
            std::thread::Builder::new()
                .stack_size(1 << 20)
                .spawn(move || calc(&text))
                .unwrap()
                .join()
                .unwrap()
        };
        assert_eq!(nesting_for_stack(2 << 20), 800);
        let e = run(deep(2000)).unwrap_err();
        assert!(e.contains("-Xss"), "{e}");
        assert!(
            run(format!("={}1", "- ".repeat(2000))).is_err(),
            "unary too"
        );
        set_max_nesting(nesting_for_stack(16 << 20));
        let r = run(deep(2000));
        set_max_nesting(LEVELS_PER_MB);
        assert_eq!(r, Ok(Datum::Int(2001)));
    }

    fn calc(text: &str) -> Result<Datum, String> {
        let doc = Document::new();
        evaluate(&doc, ObjectId::new(), text)
    }

    /// `text`'s result as the workbench shows it (ECF-006).
    fn shown(text: &str) -> String {
        let doc = Document::new();
        match calc(text) {
            Ok(d) => render(&doc, &d),
            Err(e) => format!("error: {e}"),
        }
    }

    #[test]
    fn the_basic_types_behave_as_the_acceptance_lines_say() {
        // T11.20 AC (ECF-006, ECF-009 to ECF-014, ECF-017, ECF-040).
        for (f, want) in [
            ("=true and null", "null"),
            ("=false and null", "false"),
            ("=true or null", "true"),
            ("=false implies null", "true"),
            ("=-7/2", "-3"),
            ("=2 = null", "null"),
            ("=12.asHexString(5)", "0000c"),
            ("='7fffffff'.asInteger(16).isMaxValue", "true"),
            ("=1.414213562373095.round(3)", "1.414"),
            ("='bacad'.split('a')", "[b, c, d]"),
            ("='abad'.replaceLast('a','xyz')", "abxyzd"),
            ("=PI().degrees", "180.0"),
            ("='a'+1.0", "a1.0"),
            ("=List{1,2}", "[1, 2]"),
        ] {
            assert_eq!(shown(f), want, "{f}");
        }
    }

    #[test]
    fn logic_with_errors_follows_the_deciding_operand() {
        // ECF-009: the observed cases with error('x').
        for (f, want) in [
            ("=error('x') and false", "false"),
            ("=error('x') and true", "error: x"),
            ("=error('x') and null", "error: x"),
            ("=true or error('x')", "true"),
            ("=error('x') or false", "error: x"),
            ("=false implies error('x')", "true"),
            ("=error('x') implies true", "true"),
            ("=true implies error('x')", "error: x"),
            ("=null implies error('x')", "error: x"),
            ("=not null", "null"),
        ] {
            assert_eq!(shown(f), want, "{f}");
        }
    }

    #[test]
    fn numbers_strings_and_conversions() {
        // ECF-010 to ECF-014, ECF-017 and the other acceptance lines of the spec.
        for (f, want) in [
            ("=8/3", "2"),
            ("=asDouble(8)/3", "2.6666666666666665"),
            ("=12.asBinaryString", "1100"),
            ("=12.asBinaryString(5)", "01100"),
            ("=12.asOctalString(5)", "00014"),
            ("=12.asString(16)", "c"),
            ("=(-2.3).floor", "-3"),
            ("=2.5.round", "3"),
            ("=2.1.ceil", "3.0"),
            ("=5.mod(3)", "2"),
            ("=3.max(7)", "7"),
            ("=PI().round(2)", "3.14"),
            ("=(1.0/0.0).isInfinite", "true"),
            ("=4.0.log(2)", "2.0"),
            ("=9.sqrt", "3.0"),
            ("=1.2+1", "2.2"),
            ("='a'+1", "a1"),
            ("='4.5'.asDouble", "4.5"),
            ("='5'.asInteger", "5"),
            ("='false'.asBoolean", "false"),
            ("=true.asString", "true"),
            ("='abcd'.indexOf('cd')", "2"),
            ("='abcde'.substring(2,4)", "cde"),
            ("='abcde'.left(2) + 'abcde'.right(2)", "abde"),
            ("=' x '.trim.toUpper", "X"),
            ("='123'.replaceAll('(\\\\d)','a$1b')", "a1ba2ba3b"),
            ("='a.b'.replaceFirst('\\\\.','\\\\$')", "a$b"),
            ("='8'.matches('\\\\d')", "true"),
            ("='18'.matches('\\\\d')", "false"),
            ("='a,b,,'.split(',')", "[a, b]"),
            ("='a,b,c'.split(',', 2)", "[a, b,c]"),
            ("='abc'.hash", "900150983cd24fb0d6963f7d28e17f72"),
            ("=E()", "2.718281828459045"),
            ("=Map{Pair{'Sensor1', '0245'}}", "[Sensor1»0245]"),
        ] {
            assert_eq!(shown(f), want, "{f}");
        }
        assert!(shown("='abc'.hash('SHA-256')").starts_with("ba7816bf"));
        // ECF-013: the older algorithms, their published test values.
        assert_eq!(
            shown("='abc'.hash('MD2')"),
            "da853b0d3f88d99b30283a69e6ded6bb"
        );
        assert_eq!(
            shown("='abc'.hash('SHA-1')"),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert!(shown("='abc'.hash('CRC')").contains("no supported hash"));
        assert!(
            calc("=1/0").is_err(),
            "Integer division by zero stays an error"
        );
    }

    #[test]
    fn expressions_and_collections_behave_as_the_acceptance_lines_say() {
        // T11.21 AC (ECF-008, ECF-015, ECF-016, ECF-029 to ECF-036).
        for (f, want) in [
            ("=List{'abc','c','bf'}.sortedBy(x|x.size)", "[c, bf, abc]"),
            ("=switch 3 {case 0: case 2..4: 'x' else: 'y'}", "x"),
            ("=switch null {case 3: 'a' else: 'b'}", "b"),
            ("=let a = 4 in a+a.sqrt", "6.0"),
            ("=List{1,2,3,3}.size", "4"),
            ("=Set{1,2,3,3}.size", "3"),
            ("=List{1,1,2}.reject(x|x=1)", "[2]"),
            ("=List{'abc','bc','c'}.collect(x|x.size)", "[3, 2, 1]"),
            ("=List{10,11,12}.intoInject(i,s|i+s,0)", "33"),
            (
                "=List{4,9,2,17,8}.intoInject(i,m|if i > m then i else m endif,List{4,9,2,17,8}.first)",
                "17",
            ),
            ("=List{1,2,3,4}.pre(3)", "2"),
            ("=Map{Pair{'Hallo','hello'}}.Hallo", "hello"),
            (
                "=OrderedMap{Pair{'A',1},Pair{'B',2},Pair{'C',3}}.excluding('B')",
                "[A»1||C»3]",
            ),
            ("=List{}.ifEmptyNullOrError(List{'default'})", "[default]"),
            ("=Set{1,2,3,4}.intersection(Set{2,3})", "[2, 3]"),
            ("=List{0..3}", "[0, 1, 2, 3]"),
            ("=List{1,3,4,3,5,10}.subList(2,4)", "[4, 3, 5]"),
            ("=List{'a','b'}.indexMap", "[a»0||b»1]"),
            ("=if null then 'a' else 'b' endif", "b"),
            ("=null.isNull", "true"),
            ("=notNULL(1)", "true"),
            ("=null.ifNull(5)", "5"),
            ("=(1/0).ifError('caught')", "caught"),
            ("=List{null,1}.first.ifError('x')", "null"),
            ("=List{1,2,3}.exists(x|x>2)", "true"),
            ("=List{1,2,3}.forAll(x|x>2)", "false"),
            ("=List{1,2,3}.one(x|x>2)", "true"),
            ("=List{1,2,2}.isUnique(x|x)", "false"),
            ("=List{1,List{2,3}}.flatten", "[1, 2, 3]"),
            ("=List{1,2}.union(List{3})", "[1, 2, 3]"),
            ("=List{3,1,2}.max", "3"),
            ("=List{1,2,3}.sum", "6"),
            ("=BidiMap{Pair{'a',1}}.key(1)", "a"),
            ("=Map{Pair{'a',1}}.select(p|p.value > 0).size", "1"),
            ("=switch 7 {case 1: 'a' else: error('none')}", "error: none"),
        ] {
            assert_eq!(shown(f), want, "{f}");
        }
        assert!(
            parse("=switch 1 {case 1: 'a' case 1: 'b' else: 'c'}").is_err(),
            "unique labels"
        );
        assert!(
            parse("=switch 1 {case 1: 'a'}").is_err(),
            "else is mandatory"
        );
        // The variables are visible only in the body.
        assert!(calc("=(let a = 1 in a) + a").is_err());
    }

    /// Library L: Station (top level) installs a Group G1, which installs a Pressure sensor
    /// S1 (a Sensor) and a schematic Page P1; Station has Total = L1 + L1 and an extension
    /// point Extras. Project Plant with Station A; returns the model and A.
    fn station() -> (Document, ObjectId) {
        use crate::command::apply_raw;
        use crate::config_component as cc;
        use crate::config_model as cm;
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) = cm::add_assembly(
            &doc,
            cm::AssemblyKind::Library,
            "L",
            &["Base".into(), "Schematic".into()],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let class = |doc: &mut Document, n: &str, sup: &str| {
            let (id, c) = cc::add_class(doc, lib, n, sup, &[]).unwrap();
            apply_raw(doc, vec![c]);
            id
        };
        let st = class(&mut doc, "Station", cc::MECHATRONIC);
        let gr = class(&mut doc, "Group", cc::MECHATRONIC);
        class(&mut doc, "Sensor", cc::MECHATRONIC);
        class(&mut doc, "Pressure", "L.Sensor");
        class(&mut doc, "Page", crate::config_discipline::PAGE);
        class(&mut doc, "Frag", crate::config_discipline::FRAGMENT);
        let cs = cc::set_levels(st, &["Group".into()], true);
        apply_raw(&mut doc, cs);
        let cs = cc::set_levels(gr, &["Sensor".into()], false);
        apply_raw(&mut doc, cs);
        let page = cc::class_named(&doc, "L.Page").unwrap().id;
        for (c, n, ty, f) in [
            (st, "L1", "Integer", "400"),
            (st, "Total", "Integer", "=$L1 + $L1"),
            (st, "Inspect", "Boolean", "false"),
        ] {
            let (_, ch) = cc::add_parameter(&doc, c, n, ty, "a comment", f).unwrap();
            apply_raw(&mut doc, vec![ch]);
        }
        for (c, n, of) in [
            (st, "G1", "L.Group"),
            (gr, "S1", "L.Pressure"),
            (gr, "P1", "L.Page"),
            (page, "F1", "L.Frag"),
        ] {
            let (_, ch) = cc::add_installed(&doc, c, n, of).unwrap();
            apply_raw(&mut doc, vec![ch]);
        }
        let (_, ch) = cc::add_placeholder(&doc, st, "Extras", "L.Sensor", "0..2").unwrap();
        apply_raw(&mut doc, vec![ch]);
        let (p, cs) =
            cm::add_assembly(&doc, cm::AssemblyKind::Project, "Plant", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let (a, cs) = cc::instantiate(&doc, root, "L.Station", "A", None).unwrap();
        apply_raw(&mut doc, cs);
        (doc, a)
    }

    #[test]
    fn lookups_on_a_collection_of_maps_collect_from_each() {
        // ECF-053: `$ParameterMap.select(x|x.key=$Make).values.value('Drive').asList.first`.
        let sizes = "Map{Pair{'C1', Map{Pair{'Drive','a'}}}, Pair{'C2', Map{Pair{'Drive','b'}}}}";
        assert_eq!(
            shown(&format!(
                "={sizes}.select(x|x.key='C2').values.value('Drive').asList.first"
            )),
            "b"
        );
        assert_eq!(
            shown("=List{Map{Pair{'k',1}}, Map{Pair{'j',2}}}.get('k')"),
            "[1, null]"
        );
        assert!(shown("=List{1, 2}.value('k')").starts_with("error"));
    }

    #[test]
    fn the_cache_keeps_formula_results_until_it_is_cleared() {
        // ECU-083, ECM-029: with the cache running a changed input is not seen by a formula
        // already evaluated; once the cache is emptied it is.
        use crate::command::apply_raw;
        use crate::config_component as cc;
        let (mut doc, a) = station();
        let cache = Cache::default();
        let total = |doc: &Document, cache: Option<&Cache>| {
            Context::new(doc).cached(cache).parameter(a, "Total")
        };
        assert_eq!(total(&doc, Some(&cache)), Ok(Datum::Int(800)));
        assert!(!cache.is_empty());
        let c = cc::set_value(&doc, a, "L1", &Datum::Int(5)).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(
            total(&doc, Some(&cache)),
            Ok(Datum::Int(800)),
            "the kept result"
        );
        assert_eq!(total(&doc, None), Ok(Datum::Int(10)), "without the cache");
        cache.clear();
        assert_eq!(total(&doc, Some(&cache)), Ok(Datum::Int(10)));
        // A traced evaluation reads no kept result: the inspector shows the whole tree.
        let c = cc::set_value(&doc, a, "L1", &Datum::Int(7)).unwrap();
        apply_raw(&mut doc, vec![c]);
        let mut ctx = Context::new(&doc).cached(Some(&cache)).traced();
        assert_eq!(ctx.eval(&parse("=$Total").unwrap(), a), Ok(Datum::Int(14)));
    }

    #[test]
    fn component_methods_and_navigation() {
        // T11.22 AC (ECF-018 to ECF-024, ECF-027, ECT-018).
        let (mut doc, a) = station();
        let on = |doc: &Document, this: ObjectId, f: &str| match evaluate(doc, this, f) {
            Ok(d) => render(doc, &d),
            Err(e) => format!("error: {e}"),
        };
        let s1 = by_absolute_name(&doc, "Plant.A.G1.S1", false).unwrap();
        for (f, want) in [
            ("=name()", "A"),
            ("=absoluteName()", "Plant.A"),
            ("=type('L.Pressure').superType.name", "Sensor"),
            ("=type('L.Pressure').isAssignableTo('Sensor')", "true"),
            ("=hasParameter('Inspect')", "true"),
            ("=isInstanceOf('L.Station')", "true"),
            ("=this = this", "true"),
            ("=mos.size", "1"),
            ("=mos(2).collect(x|x.name)", "[P1, S1]"),
            ("=rmos('Sensor').size", "1"),
            ("=rmos.size", "4"),
            ("=§G1.name", "G1"),
            ("=mo('G1').mos('L.Pressure').first.name", "S1"),
            ("=parameter('Total').default", "800"),
            ("=parameter('Total').defaultValue", "=$L1 + $L1"),
            ("=parameter('Total').hasValue", "false"),
            ("=parameter('L1').comment", "a comment"),
            ("=§G1.placeholderName", "null"),
            ("=§G1.isPlaceholderPlaced", "false"),
            ("=freePlaces('Extras')", "2"),
            ("=isExtension('Extras')", "false"),
            ("=existsRef('Plant.A.G1')", "true"),
            ("=ref('Plant.A.G1').name", "G1"),
            ("=existsRelRef('G1.S1')", "true"),
            ("=origin.isNull()", "true"),
            (
                "=if not(origin.isNull()) then dc.name else 'no discipline here' endif",
                "no discipline here",
            ),
        ] {
            assert_eq!(on(&doc, a, f), want, "{f}");
        }
        // ECT-018: substring on the absolute name shortens a nested sensor's path.
        assert_eq!(
            on(
                &doc,
                s1,
                "=absoluteName().substring(mroot.absoluteName().size + 1, absoluteName().size - 1)"
            ),
            "G1.S1"
        );
        assert_eq!(on(&doc, s1, "=rmc.collect(x|x.name)"), "[G1, A]");
        // The sibling recipes of docs/configurator-formula-recipes.md.
        let g1 = by_absolute_name(&doc, "Plant.A.G1", false).unwrap();
        assert_eq!(on(&doc, g1, "=mc.mos.indexOf(this) + 1"), "1");
        assert_eq!(
            on(
                &doc,
                g1,
                "=let siblings = mc.mos in if siblings.indexOf(this) > 0 then siblings.pre(this).name else name() endif"
            ),
            "G1"
        );
        // ECF-023: a fragment below a page: dc is the page, origin the group.
        let f1 = by_absolute_name(&doc, "Plant.A.G1.P1.F1", false).unwrap();
        assert_eq!(on(&doc, f1, "=dc.name"), "P1");
        assert_eq!(on(&doc, f1, "=origin.name"), "G1");
        assert_eq!(on(&doc, f1, "=droot.name"), "P1");
        assert!(on(&doc, a, "=dc").starts_with("error: There is no discipline structure"));
        // ECF-021: a disabled parent hides what is below it unless asked.
        let g1 = by_absolute_name(&doc, "Plant.A.G1", false).unwrap();
        let c = crate::config_component::set_disabler(&doc, g1, "=true").unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        assert_eq!(on(&doc, a, "=existsRef('Plant.A.G1.S1')"), "false");
        assert_eq!(on(&doc, a, "=existsRef('Plant.A.G1.S1', true)"), "true");
        assert_eq!(on(&doc, a, "=mos.size"), "0");
        assert_eq!(on(&doc, a, "=mos(true).size"), "1");
    }

    struct TestHost;

    impl Host for TestHost {
        fn execute(&mut self, c: &str, _: Vec<Datum>) -> Result<Datum, String> {
            Err(format!("{c}: no commands here"))
        }
        fn property(&self, key: &str) -> Option<String> {
            (key == "orderno").then(|| "996633".to_string())
        }
        fn part_query(&self, number: &str, _: &str, _: &str) -> Result<Datum, String> {
            if number == "K1" {
                Ok(Datum::Real(2.2))
            } else {
                Err(format!("There is no part {number}"))
            }
        }
    }

    #[test]
    fn utility_system_parts_and_plc_functions() {
        // T11.23 AC (ECF-025, ECF-026, ECF-037, ECF-038).
        let (doc, a) = station();
        let mut host = TestHost;
        let mut on =
            |f: &str| match Context::with_commands(&doc, &mut host).eval(&parse(f).unwrap(), a) {
                Ok(d) => render(&doc, &d),
                Err(e) => format!("error: {e}"),
            };
        assert_eq!(on("=property('orderno')"), "996633");
        assert_eq!(on("=property('type')"), "null");
        assert_eq!(on("=partQuery('K1', '', 'weight')"), "2.2");
        assert!(on("=partQuery('nope', '', 'weight')").starts_with("error:"));
        assert_eq!(on("=getAllLibraryNames()"), "[L]");
        assert_eq!(on("=getAllProjectNames()"), "[Plant]");
        // The system libraries L needs come along (ECM-004).
        assert_eq!(
            on("=getImportedLibraryNames('Plant')"),
            "[L, Base, Schematic]"
        );
        assert_eq!(
            on("=getAllMechatronicTopLevelComponents(List{'L'})"),
            "[L.Station]"
        );
        let dir = on("=getOutputDirectoryForProject('P1', true)");
        assert!(std::path::Path::new(&dir).is_dir(), "{dir}");
        assert_eq!(on("=version()"), env!("CARGO_PKG_VERSION"));
        assert_eq!(on("='I'+addressAdd('0.4',2,4,4)"), "I0.6");
        for (args, want) in [
            ("'0.0',3,0,8", "0.3"),
            ("'0.0',11,0,8", "1.3"),
            ("'0.0',11,0,16", "0.11"),
            ("'0.0',20,0,16", "1.4"),
            ("'0.0',5,0,4", "1.1"),
            ("'0.5',5,4,4", "1.6"),
        ] {
            assert_eq!(on(&format!("=addressAdd({args})")), want, "{args}");
        }
        assert_eq!(on("='0.0'.byteAddressAdd(3)"), "0.3");
        assert_eq!(on("='0.0'.nextEvenByte"), "2");
        assert_eq!(on("='7.3'.getByte"), "7");
        // Without a host, formulas reach the process: no property, no parts database.
        assert_eq!(
            render(&doc, &evaluate(&doc, a, "=property('orderno')").unwrap()),
            "null"
        );
        assert!(evaluate(&doc, a, "=partQuery('K1', '', 'x')").is_err());
    }

    #[test]
    fn pages_are_numbered_per_chapter_through_maps() {
        // ECF-041 AC: pages A..F with chapters 1,2,1,3,2,1 are numbered 1,1,2,1,2,3.
        use crate::command::apply_raw;
        use crate::config_component as cc;
        use crate::config_model as cm;
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, cm::AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let (book, c) = cc::add_class(&doc, lib, "Book", cc::MECHATRONIC, &[]).unwrap();
        apply_raw(&mut doc, vec![c]);
        let (page, c) = cc::add_class(&doc, lib, "Page", cc::MECHATRONIC, &[]).unwrap();
        apply_raw(&mut doc, vec![c]);
        let cs = cc::set_levels(book, &["Page".into()], true);
        apply_raw(&mut doc, cs);
        for (cl, n, ty, f) in [
            (
                book,
                "ChapterPagesMap",
                "Map",
                "=rmos('Page').intoInject(p, m | m.add(p.$Chapter, m.value(p.$Chapter).ifNull(List{}).append(p)), Map{})",
            ),
            (page, "Chapter", "Integer", "1"),
            (
                page,
                "Number",
                "Integer",
                "=mroot.$ChapterPagesMap.value($Chapter).indexOf(this) + 1",
            ),
        ] {
            let (_, ch) = cc::add_parameter(&doc, cl, n, ty, "", f).unwrap();
            apply_raw(&mut doc, vec![ch]);
        }
        let (p, cs) =
            cm::add_assembly(&doc, cm::AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let (b, cs) = cc::instantiate(&doc, root, "L.Book", "B", None).unwrap();
        apply_raw(&mut doc, cs);
        let mut pages = Vec::new();
        for (n, chapter) in [("A", 1), ("B", 2), ("C", 1), ("D", 3), ("E", 2), ("F", 1)] {
            let (id, cs) = cc::instantiate(&doc, b, "L.Page", n, None).unwrap();
            apply_raw(&mut doc, cs);
            let c = cc::set_value(&doc, id, "Chapter", &Datum::Int(chapter)).unwrap();
            apply_raw(&mut doc, vec![c]);
            pages.push(id);
        }
        let numbers: Vec<Datum> = pages
            .iter()
            .map(|id| cc::value(&doc, *id, "Number").unwrap())
            .collect();
        let want: Vec<Datum> = [1, 1, 2, 1, 2, 3].into_iter().map(Datum::Int).collect();
        assert_eq!(numbers, want);
    }

    #[test]
    fn java_regular_expressions_and_natural_order() {
        // T11.24 AC (ECF-042, ECS-032).
        for (f, want) in [
            ("='8'.matches('\\\\d')", "true"),
            ("='aaa'.matches('a{2}')", "false"),
            ("='abcaaefgaac'.matches('\\\\w*')", "true"),
            ("='abcaaefgaac'.matches('abc.*')", "true"),
            ("='b'.matches('[a-z&&[^bp]]')", "false"),
            ("='c'.matches('[a-d[x-z]]')", "true"),
            // What Java has and the regex crate lacks: look-ahead and back references.
            (
                "='price100'.replaceAll('[a-z]+(?=\\\\d)', 'cost')",
                "cost100",
            ),
            ("='abab'.matches('(ab)\\\\1')", "true"),
            (
                "=List{'text5','text30','text10','text1','text2'}.sortedNatural",
                "[text1, text2, text5, text10, text30]",
            ),
        ] {
            assert_eq!(shown(f), want, "{f}");
        }
        let mut array = ["text5", "text30", "text10", "text1", "text2"];
        array.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(array, ["text1", "text2", "text5", "text10", "text30"]);
        assert_eq!(natural_cmp("a01", "a1"), std::cmp::Ordering::Greater);
    }

    #[test]
    fn doubles_are_written_as_java_writes_them() {
        for (r, want) in [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (100.0, "100.0"),
            (0.001, "0.001"),
            (0.0001, "1.0E-4"),
            (9_999_999.5, "9999999.5"),
            (1e7, "1.0E7"),
            (-12_500_000.0, "-1.25E7"),
            (1e20, "1.0E20"),
            (1.0 / 3.0, "0.3333333333333333"),
            (f64::NEG_INFINITY, "-Infinity"),
            (f64::NAN, "NaN"),
        ] {
            assert_eq!(real_text(r), want);
        }
        // The text reads back, in formulas too.
        assert_eq!(shown("=(1.0E20).asString.asDouble = 1e20"), "true");
        let e = parse("=1e20 + 2e-9").unwrap();
        assert_eq!(e.to_string(), "1.0E20 + 2.0E-9");
        assert_eq!(parse(&e.to_string()).unwrap(), e);
    }

    #[test]
    fn dates_follow_the_java_pattern() {
        // ECF-040 AC: date('dd.MM.yyyy - HH:mm').
        use chrono::TimeZone;
        let t = chrono::Local
            .with_ymd_and_hms(2026, 3, 7, 14, 5, 9)
            .unwrap();
        assert_eq!(date("dd.MM.yyyy - HH:mm", t), "07.03.2026 - 14:05");
        assert_eq!(date("'CW' w, yy, h a", t), "CW 10, 26, 2 PM");
        assert_eq!(date("EEEE d MMMM", t), "Saturday 7 March");
        assert!(shown("=date('yyyy')").len() == 4);
    }

    #[test]
    fn printed_formulas_parse_back_to_the_same_tree() {
        // ECM-021: the inspector shows each node as formula text.
        for f in [
            "=1 + 2 * 3",
            "=(1 - 2) - 3",
            "=1 - (2 - 3)",
            "=-(1 + 2)",
            "=not ($A and $B) or $C",
            "=$X > 2 ? 'a\\'b' : 'c\\nd'",
            "=mc.$Power.round + this.name.size",
            "=parameter('P').value",
            "=Set{1, 2.5, true, null}.size",
            "=type('config.save').execute(List{mroot})",
            "=if $A then 1 else 2",
            "=List{1,2}.select(x|x > 1)",
            "=List{1}.intoInject(i, s|i + s, 0)",
            "=let a = 1 let b = a in b",
            "=switch $A {case 1: case 2..3: 'x' else: 'y'}",
            "=List{0..3}",
        ] {
            let e = parse(f).unwrap();
            let printed = e.to_string();
            assert_eq!(parse(&printed).unwrap(), e, "{f} printed as {printed}");
        }
        assert_eq!(parse("=1+2*3").unwrap().to_string(), "1 + (2 * 3)");
    }

    #[test]
    fn precedence_comments_and_text_escapes() {
        // ECF-003 AC, ECF-004 AC, ECF-005 AC.
        assert_eq!(calc("=2+3*4").unwrap(), Datum::Int(14));
        assert_eq!(calc("=(2+3)*4").unwrap(), Datum::Int(20));
        assert_eq!(calc("=(-2.3).floor()").unwrap(), Datum::Int(-3));
        assert_eq!(calc("=-2.3.floor()").unwrap(), Datum::Int(-2));
        assert_eq!(
            calc("=1 /* a /* b */ c */ + 2 // x").unwrap(),
            Datum::Int(3)
        );
        assert_eq!(calc(r"='a\'b'").unwrap(), Datum::Str("a'b".into()));
        assert_eq!(calc(r"='a\nb'").unwrap(), Datum::Str("a\nb".into()));
        assert_eq!(calc(r"='a\\b'").unwrap(), Datum::Str(r"a\b".into()));
        assert_eq!(calc("='abcd'.size").unwrap(), Datum::Int(4));
        assert_eq!(calc("=3.4534e2 = 34.534E1").unwrap(), Datum::Bool(true));
        assert_eq!(calc("=7/2").unwrap(), Datum::Int(3));
        assert_eq!(calc("=7/2.0").unwrap(), Datum::Real(3.5));
        assert_eq!(calc("=1 < 2 ? 'y' : 'n'").unwrap(), Datum::Str("y".into()));
        assert_eq!(calc("=if 1 > 2 then 1 else 2").unwrap(), Datum::Int(2));
        // Three-valued logic.
        assert_eq!(calc("=null and false").unwrap(), Datum::Bool(false));
        assert_eq!(calc("=null or false").unwrap(), Datum::Null);
        assert_eq!(calc("=false implies null").unwrap(), Datum::Bool(true));
        assert_eq!(calc("=not true").unwrap(), Datum::Bool(false));
        // Errors, not panics.
        assert!(calc("=1/0").is_err());
        assert!(calc("=2147483647 + 1").is_err());
        assert!(calc("=true < false").is_err());
        assert!(calc("='a' * 2").is_err());
        assert!(calc("=1 /* open").is_err());
        assert!(calc("=(1").is_err());
        assert!(calc("=1 2").is_err());
    }

    #[test]
    fn a_frozen_collection_of_values_reads_back() {
        // ECS-011: texts, numbers and truth values inside lists and maps.
        let doc = Document::new();
        let d = Datum::Map(
            crate::config_component::MapKind::OrderedMap,
            vec![
                (Datum::Str("it's".into()), Datum::Int(5)),
                (
                    Datum::Str("b".into()),
                    Datum::List(vec![Datum::Bool(true), Datum::Null, Datum::Real(0.5)]),
                ),
            ],
        );
        let f = format!("={}", frozen_formula(&doc, &d));
        assert_eq!(evaluate(&doc, ObjectId::new(), &f), Ok(d), "{f}");
    }

    #[test]
    fn every_form_of_the_component_and_list_methods_answers() {
        // ECF-020, ECF-022, ECF-032: the forms the other tests leave out.
        let (doc, a) = station();
        let s1 = by_absolute_name(&doc, "Plant.A.G1.S1", false).unwrap();
        for (this, f, want) in [
            (a, "=this.$L1", "400"),
            (a, "=parameter('Nothing')", "null"),
            (a, "=hasParameter('Nothing')", "false"),
            (a, "=isInstanceOf('Station')", "true"),
            (a, "=isInstanceOf('L.Group')", "false"),
            (a, "=type().name", "Station"),
            (a, "=project().name", "Plant"),
            (s1, "=isInstanceOf('L.Sensor')", "true"),
            (s1, "=mroot.name", "A"),
            (s1, "=mc.name", "G1"),
            (s1, "=rmc('L.Station').collect(x|x.name)", "[A]"),
            (a, "=mos(true).size", "1"),
            (a, "=mos('Group').size", "1"),
            (a, "=mos('Group', true).size", "1"),
            (a, "=mos(1).collect(x|x.name)", "[G1]"),
            (a, "=mos('Sensor', 2).collect(x|x.name)", "[S1]"),
            (a, "=rmos(true).size", "4"),
            (a, "=rmos('L.Sensor', true).size", "1"),
            (a, "=rmos(1).collect(x|x.name)", "[G1]"),
            (a, "=rmos('Sensor', 1).size", "0"),
            (a, "=mosWithPlaceholders().size", "2"),
            (a, "=mosWithPlaceholders('Sensor')", "[Extras]"),
            (a, "=List{1,2,3}.at(0)", "1"),
            (a, "=List{}.first", "null"),
            (a, "=List{}.last", "null"),
            (a, "=List{1,2,3}.last", "3"),
            (a, "=List{1,2}.indexOf(7)", "-1"),
            (a, "=List{1,2}.append(3)", "[1, 2, 3]"),
            (a, "=List{1,2}.appendAll(List{3,4})", "[1, 2, 3, 4]"),
            (a, "=List{1,2}.prepend(3)", "[3, 1, 2]"),
            (a, "=List{1,2}.prependAll(List{3,4})", "[3, 4, 1, 2]"),
            (a, "=List{1,2,3,4}.pre(3)", "2"),
            (a, "=List{1,2}.pre(1)", "null"),
            (a, "=List{1,2}.post(1)", "2"),
            (a, "=List{1,2}.post(2)", "null"),
            (a, "=List{1,2}.post(9)", "null"),
            (a, "=List{1,2,3}.reverse()", "[3, 2, 1]"),
        ] {
            let got = match evaluate(&doc, this, f) {
                Ok(d) => render(&doc, &d),
                Err(e) => format!("error: {e}"),
            };
            assert_eq!(got, want, "{f}");
        }
    }
}
