//! The project generator's formula language (T12.2, ADR-0211; spec BLD-020): what rules are
//! written in. A formula starts with `=`; it combines numbers, texts in single quotes,
//! booleans and variable names with `+ - * /`, the comparisons `== != < <= > >=`, the logic
//! `not and or xor` (also `! && ||`), `if C then A else B endif` and `C ? A : B`, with line
//! (`//`) and block (`/* */`) comments after the `=`.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A value: what variables hold and formulas give.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Value {
    Int(i64),
    Float(f64),
    Text(String),
    Bool(bool),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(i) => write!(f, "{i}"),
            Value::Float(x) => write!(f, "{x}"),
            Value::Text(t) => write!(f, "{t}"),
            Value::Bool(b) => write!(f, "{b}"),
        }
    }
}

impl Value {
    fn num(&self) -> Option<f64> {
        match self {
            Value::Int(i) => Some(*i as f64),
            Value::Float(x) => Some(*x),
            _ => None,
        }
    }

    /// The value as a condition.
    pub fn truth(&self) -> Result<bool, String> {
        match self {
            Value::Bool(b) => Ok(*b),
            other => Err(format!("{other} is not true or false")),
        }
    }
}

/// The built-in variable of an element's position in its parent's list, from 0 (BLD-012).
pub const ELEMENT_INDEX: &str = "ElementIndex";
/// The built-in variables of an instance (BLD-017).
pub const INSTANCE_INDEX: &str = "InstanceIndex";
pub const INSTANCE_COUNT: &str = "InstanceCount";
pub const INSTANCE_FIRST: &str = "InstanceFirst";
pub const INSTANCE_LAST: &str = "InstanceLast";
pub const INSTANCE_EVEN: &str = "InstanceEven";
pub const INSTANCE_ODD: &str = "InstanceOdd";

/// The built-in variable names, which configuration variables cannot take.
pub const BUILT_IN: [&str; 7] = [
    ELEMENT_INDEX,
    INSTANCE_INDEX,
    INSTANCE_COUNT,
    INSTANCE_FIRST,
    INSTANCE_LAST,
    INSTANCE_EVEN,
    INSTANCE_ODD,
];

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(String),
    Str(String),
    Ident(String),
    Op(&'static str),
}

const OPS: [&str; 18] = [
    "==", "!=", "<=", ">=", "&&", "||", "<", ">", "!", "+", "-", "*", "/", "(", ")", "?", ":", ",",
];

fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let mut out = Vec::new();
    let b: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && b.get(i + 1) == Some(&'/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && b.get(i + 1) == Some(&'*') {
            i += 2;
            loop {
                if i + 1 >= b.len() {
                    return Err("A comment /* is not closed".into());
                }
                if b[i] == '*' && b[i + 1] == '/' {
                    i += 2;
                    break;
                }
                i += 1;
            }
        } else if c == '\'' {
            let mut s = String::new();
            i += 1;
            loop {
                match b.get(i) {
                    None => return Err("A text in quotes is not closed".into()),
                    Some('\'') => {
                        i += 1;
                        break;
                    }
                    Some(ch) => {
                        s.push(*ch);
                        i += 1;
                    }
                }
            }
            out.push(Tok::Str(s));
        } else if c.is_ascii_digit() || (c == '.' && b.get(i + 1).is_some_and(char::is_ascii_digit))
        {
            let start = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == '.') {
                i += 1;
            }
            out.push(Tok::Num(b[start..i].iter().collect()));
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_') {
                i += 1;
            }
            out.push(Tok::Ident(b[start..i].iter().collect()));
        } else {
            let rest: String = b[i..b.len().min(i + 2)].iter().collect();
            let op = OPS
                .iter()
                .find(|o| rest.starts_with(**o))
                .ok_or_else(|| format!("'{c}' is not understood"))?;
            out.push(Tok::Op(op));
            i += op.len();
        }
    }
    Ok(out)
}

/// A parsed formula.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Lit(Value),
    Var(String),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
}

struct Parser {
    toks: Vec<Tok>,
    at: usize,
    depth: usize,
}

impl Parser {
    /// `next`, one level deeper.
    fn deeper(&mut self, next: fn(&mut Parser) -> Result<Expr, String>) -> Result<Expr, String> {
        self.depth += 1;
        crate::nesting::check_depth(self.depth)?;
        let e = crate::nesting::on_enough_stack(|| next(self))?;
        self.depth -= 1;
        Ok(e)
    }

    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }

    fn is_op(&self, op: &str) -> bool {
        matches!(self.peek(), Some(Tok::Op(o)) if *o == op)
    }

    fn is_word(&self, w: &str) -> bool {
        matches!(self.peek(), Some(Tok::Ident(i)) if i.eq_ignore_ascii_case(w))
    }

    fn expect_word(&mut self, w: &str) -> Result<(), String> {
        if self.is_word(w) {
            self.at += 1;
            Ok(())
        } else {
            Err(format!("'{w}' is missing"))
        }
    }

    fn ternary(&mut self) -> Result<Expr, String> {
        let c = self.or()?;
        if self.is_op("?") {
            self.at += 1;
            let a = self.deeper(Parser::ternary)?;
            if !self.is_op(":") {
                return Err("':' is missing after '?'".into());
            }
            self.at += 1;
            let b = self.deeper(Parser::ternary)?;
            return Ok(Expr::If(Box::new(c), Box::new(a), Box::new(b)));
        }
        Ok(c)
    }

    fn binary(
        &mut self,
        ops: &[(&str, &'static str)],
        next: fn(&mut Parser) -> Result<Expr, String>,
    ) -> Result<Expr, String> {
        let mut left = next(self)?;
        'outer: loop {
            for (spelling, op) in ops {
                let matched = if spelling.chars().all(char::is_alphabetic) {
                    self.is_word(spelling)
                } else {
                    self.is_op(spelling)
                };
                if matched {
                    self.at += 1;
                    let right = next(self)?;
                    left = Expr::Binary(op, Box::new(left), Box::new(right));
                    continue 'outer;
                }
            }
            return Ok(left);
        }
    }

    fn or(&mut self) -> Result<Expr, String> {
        self.binary(&[("or", "or"), ("||", "or")], Parser::xor)
    }

    fn xor(&mut self) -> Result<Expr, String> {
        self.binary(&[("xor", "xor")], Parser::and)
    }

    fn and(&mut self) -> Result<Expr, String> {
        self.binary(&[("and", "and"), ("&&", "and")], Parser::cmp)
    }

    fn cmp(&mut self) -> Result<Expr, String> {
        self.binary(
            &[
                ("==", "=="),
                ("!=", "!="),
                ("<=", "<="),
                (">=", ">="),
                ("<", "<"),
                (">", ">"),
            ],
            Parser::sum,
        )
    }

    fn sum(&mut self) -> Result<Expr, String> {
        self.binary(&[("+", "+"), ("-", "-")], Parser::product)
    }

    fn product(&mut self) -> Result<Expr, String> {
        self.binary(&[("*", "*"), ("/", "/")], Parser::unary)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.is_op("!") || self.is_word("not") {
            self.at += 1;
            return Ok(Expr::Unary("not", Box::new(self.deeper(Parser::unary)?)));
        }
        if self.is_op("-") {
            self.at += 1;
            return Ok(Expr::Unary("-", Box::new(self.deeper(Parser::unary)?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, String> {
        let t = self.peek().cloned().ok_or("The formula ends too early")?;
        self.at += 1;
        match t {
            Tok::Num(n) => {
                if n.contains('.') {
                    n.parse()
                        .map(|x| Expr::Lit(Value::Float(x)))
                        .map_err(|_| format!("{n} is no number"))
                } else {
                    n.parse()
                        .map(|x| Expr::Lit(Value::Int(x)))
                        .map_err(|_| format!("{n} is no number"))
                }
            }
            Tok::Str(s) => Ok(Expr::Lit(Value::Text(s))),
            Tok::Op("(") => {
                let e = self.deeper(Parser::ternary)?;
                if !self.is_op(")") {
                    return Err("')' is missing".into());
                }
                self.at += 1;
                Ok(e)
            }
            Tok::Ident(w) if w.eq_ignore_ascii_case("true") => Ok(Expr::Lit(Value::Bool(true))),
            Tok::Ident(w) if w.eq_ignore_ascii_case("false") => Ok(Expr::Lit(Value::Bool(false))),
            Tok::Ident(w) if w.eq_ignore_ascii_case("if") => {
                let c = self.deeper(Parser::ternary)?;
                self.expect_word("then")?;
                let a = self.deeper(Parser::ternary)?;
                self.expect_word("else")?;
                let b = self.deeper(Parser::ternary)?;
                self.expect_word("endif")?;
                Ok(Expr::If(Box::new(c), Box::new(a), Box::new(b)))
            }
            Tok::Ident(w)
                if ["then", "else", "endif", "and", "or", "xor", "not"]
                    .iter()
                    .any(|k| w.eq_ignore_ascii_case(k)) =>
            {
                Err(format!("'{w}' is out of place"))
            }
            Tok::Ident(w) => Ok(Expr::Var(w)),
            Tok::Op(o) => Err(format!("'{o}' is out of place")),
        }
    }
}

/// Whether `text` is a formula: it starts with `=` (BLD-020).
pub fn is_formula(text: &str) -> bool {
    text.trim_start().starts_with('=')
}

/// Parses formula `text`, which starts with `=`.
pub fn parse(text: &str) -> Result<Expr, String> {
    let body = text
        .trim_start()
        .strip_prefix('=')
        .ok_or("A formula starts with =")?;
    let mut p = Parser {
        toks: lex(body)?,
        at: 0,
        depth: 0,
    };
    crate::nesting::check_length(p.toks.len())?;
    let e = p.ternary()?;
    if let Some(t) = p.peek() {
        return Err(format!("{t:?} is left over at the end"));
    }
    Ok(e)
}

/// The variables rule text `text` reads: a formula, or a variable's name alone.
pub fn references_of(text: &str) -> Vec<String> {
    let formula = if is_formula(text) {
        text.to_string()
    } else {
        format!("={text}")
    };
    parse(&formula).map(|e| references(&e)).unwrap_or_default()
}

/// Formula `text` as a single line shows it (BLD-020): without comments and line breaks.
pub fn single_line(text: &str) -> String {
    let b: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut quoted = false;
    let mut i = 0;
    while i < b.len() {
        let rest = &b[i..];
        if !quoted && rest.starts_with(&['/', '/']) {
            i += rest.iter().take_while(|c| **c != '\n').count();
            continue;
        }
        if !quoted && rest.starts_with(&['/', '*']) {
            let end = (i + 2..b.len()).find(|k| b[*k..].starts_with(&['*', '/']));
            i = end.map_or(b.len(), |k| k + 2);
            if !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        if b[i] == '\'' {
            quoted = !quoted;
        }
        let blank = b[i].is_whitespace() && !quoted;
        if !blank {
            out.push(b[i]);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
        i += 1;
    }
    out.trim().to_string()
}

/// Formula `text` with variable `old` called `new`: texts in quotes and comments stay as they
/// are, and so does a formula that cannot be read to its end.
pub fn rename(text: &str, old: &str, new: &str) -> String {
    let b: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    // The end of what starts at `i` and closes with `end`; the end of the text when it does
    // not close.
    let until = |from: usize, end: &[char]| {
        (from..b.len())
            .find(|k| b[*k..].starts_with(end))
            .map_or(b.len(), |k| k + end.len())
    };
    while i < b.len() {
        let rest = &b[i..];
        let next = if b[i] == '\'' {
            until(i + 1, &['\''])
        } else if rest.starts_with(&['/', '/']) {
            until(i, &['\n'])
        } else if rest.starts_with(&['/', '*']) {
            until(i + 2, &['*', '/'])
        } else if b[i].is_alphanumeric() || b[i] == '_' {
            let len = rest
                .iter()
                .take_while(|c| c.is_alphanumeric() || **c == '_')
                .count();
            let word: String = rest[..len].iter().collect();
            i += len;
            out.push_str(if word == old { new } else { &word });
            continue;
        } else {
            i + 1
        };
        out.extend(&b[i..next]);
        i = next;
    }
    out
}

/// The variable names `e` reads, each once, in order.
pub fn references(e: &Expr) -> Vec<String> {
    fn walk(e: &Expr, out: &mut Vec<String>) {
        match e {
            Expr::Lit(_) => {}
            Expr::Var(v) => {
                if !out.contains(v) {
                    out.push(v.clone());
                }
            }
            Expr::Unary(_, a) => walk(a, out),
            Expr::Binary(_, a, b) => {
                walk(a, out);
                walk(b, out);
            }
            Expr::If(c, a, b) => {
                walk(c, out);
                walk(a, out);
                walk(b, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(e, &mut out);
    out
}

/// The longest text a formula gives, in bytes.
const LONGEST_TEXT: usize = 1 << 20;

fn arith(op: &str, a: &Value, b: &Value) -> Result<Value, String> {
    if op == "+"
        && let (Value::Text(x), y) | (y, Value::Text(x)) = (a, b)
    {
        // Text joins with anything: the text on its side, the other's text on the other.
        let joined = match a {
            Value::Text(_) => format!("{x}{y}"),
            _ => format!("{y}{x}"),
        };
        // Texts that double from variable to variable would fill the memory.
        if joined.len() > LONGEST_TEXT {
            return Err("The text is too long".into());
        }
        return Ok(Value::Text(joined));
    }
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => Ok(Value::Int(
            match op {
                "+" => x.checked_add(*y),
                "-" => x.checked_sub(*y),
                "*" => x.checked_mul(*y),
                _ => {
                    if *y == 0 {
                        return Err("Division by zero".into());
                    }
                    if x % y != 0 {
                        return Ok(Value::Float(*x as f64 / *y as f64));
                    }
                    x.checked_div(*y)
                }
            }
            .ok_or("The number is too large")?,
        )),
        _ => {
            let (x, y) = (
                a.num().ok_or_else(|| format!("{a} is no number"))?,
                b.num().ok_or_else(|| format!("{b} is no number"))?,
            );
            if op == "/" && y == 0.0 {
                return Err("Division by zero".into());
            }
            Ok(Value::Float(match op {
                "+" => x + y,
                "-" => x - y,
                "*" => x * y,
                _ => x / y,
            }))
        }
    }
}

fn compare(op: &str, a: &Value, b: &Value) -> Result<Value, String> {
    let ord = match (a.num(), b.num()) {
        (Some(x), Some(y)) => x.partial_cmp(&y),
        _ => match (a, b) {
            (Value::Text(x), Value::Text(y)) => Some(x.cmp(y)),
            (Value::Bool(x), Value::Bool(y)) => Some(x.cmp(y)),
            _ => {
                return match op {
                    "==" => Ok(Value::Bool(false)),
                    "!=" => Ok(Value::Bool(true)),
                    _ => Err(format!("{a} and {b} cannot be compared")),
                };
            }
        },
    }
    .ok_or("The numbers cannot be compared")?;
    use std::cmp::Ordering::*;
    Ok(Value::Bool(match op {
        "==" => ord == Equal,
        "!=" => ord != Equal,
        "<" => ord == Less,
        "<=" => ord != Greater,
        ">" => ord == Greater,
        _ => ord != Less,
    }))
}

/// Evaluates `e`, reading variables through `var`.
pub fn eval(e: &Expr, var: &dyn Fn(&str) -> Option<Value>) -> Result<Value, String> {
    crate::nesting::on_enough_stack(|| eval_level(e, var))
}

fn eval_level(e: &Expr, var: &dyn Fn(&str) -> Option<Value>) -> Result<Value, String> {
    match e {
        Expr::Lit(v) => Ok(v.clone()),
        Expr::Var(n) => var(n).ok_or_else(|| format!("{n} has no value")),
        Expr::Unary("not", a) => Ok(Value::Bool(!eval(a, var)?.truth()?)),
        Expr::Unary(_, a) => match eval(a, var)? {
            Value::Int(i) => Ok(Value::Int(-i)),
            Value::Float(x) => Ok(Value::Float(-x)),
            other => Err(format!("{other} is no number")),
        },
        Expr::Binary(op @ ("and" | "or" | "xor"), a, b) => {
            let x = eval(a, var)?.truth()?;
            // `and` and `or` stop early, as conditions over unset variables expect.
            match *op {
                "and" if !x => Ok(Value::Bool(false)),
                "or" if x => Ok(Value::Bool(true)),
                "xor" => Ok(Value::Bool(x != eval(b, var)?.truth()?)),
                _ => Ok(Value::Bool(eval(b, var)?.truth()?)),
            }
        }
        Expr::Binary(op @ ("+" | "-" | "*" | "/"), a, b) => {
            arith(op, &eval(a, var)?, &eval(b, var)?)
        }
        Expr::Binary(op, a, b) => compare(op, &eval(a, var)?, &eval(b, var)?),
        Expr::If(c, a, b) => {
            if eval(c, var)?.truth()? {
                eval(a, var)
            } else {
                eval(b, var)
            }
        }
    }
}

/// Parses and evaluates formula `text`.
pub fn evaluate(text: &str, var: &dyn Fn(&str) -> Option<Value>) -> Result<Value, String> {
    eval(&parse(text)?, var)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with<'a>(vars: &'a [(&'a str, Value)]) -> impl Fn(&str) -> Option<Value> + 'a {
        move |n| vars.iter().find(|(k, _)| *k == n).map(|(_, v)| v.clone())
    }

    #[test]
    fn both_conditional_spellings_agree() {
        // BLD-020 AC.
        for v1 in [0, 1] {
            let vars = [
                ("V1", Value::Int(v1)),
                ("V2", Value::Text("a".into())),
                ("V3", Value::Text("b".into())),
            ];
            let a = evaluate("=if V1==0 then V2 else V3 endif", &with(&vars)).unwrap();
            let b = evaluate("=V1==0?V2:V3", &with(&vars)).unwrap();
            assert_eq!(a, b);
            assert_eq!(a, Value::Text(if v1 == 0 { "a" } else { "b" }.into()));
        }
    }

    #[test]
    fn arithmetic_text_logic_and_comments() {
        let vars = [
            ("SlotPosition", Value::Int(4)),
            ("sMacroStatus", Value::Text("Generate".into())),
            ("b24V", Value::Bool(true)),
        ];
        let v = with(&vars);
        assert_eq!(
            evaluate("=60 + (SlotPosition * 15)", &v),
            Ok(Value::Int(120))
        );
        assert_eq!(evaluate("=7 / 2", &v), Ok(Value::Float(3.5)));
        assert_eq!(evaluate("=1.5 * 2", &v), Ok(Value::Float(3.0)));
        assert_eq!(
            evaluate("='-Q' + SlotPosition", &v),
            Ok(Value::Text("-Q4".into()))
        );
        assert_eq!(
            evaluate("=sMacroStatus=='Generate'", &v),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            evaluate("=not b24V or true xor true", &v),
            Ok(Value::Bool(false))
        );
        assert_eq!(
            evaluate("=!b24V || b24V && SlotPosition > 3", &v),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            evaluate("= // the slot\n SlotPosition /* times */ * 2", &v),
            Ok(Value::Int(8))
        );
        assert_eq!(evaluate("=-SlotPosition", &v), Ok(Value::Int(-4)));
        // Errors name what is wrong.
        assert!(evaluate("=1 / 0", &v).unwrap_err().contains("zero"));
        assert!(evaluate("=Nope + 1", &v).unwrap_err().contains("Nope"));
        assert!(
            evaluate("=if b24V then 1 endif", &v)
                .unwrap_err()
                .contains("else")
        );
        assert!(evaluate("1 + 1", &v).is_err(), "a formula starts with =");
        assert!(evaluate("='open", &v).is_err());
        assert_eq!(
            references(&parse("=if A then B + A else C endif").unwrap()),
            ["A", "B", "C"]
        );
    }

    #[test]
    fn a_formula_nested_too_deep_or_too_long_is_refused() {
        let nested = |open: &str, close: &str, n: usize| {
            parse(&format!("={}1{}", open.repeat(n), close.repeat(n)))
        };
        for (open, close) in [("(", ")"), ("-", ""), ("not ", ""), ("1 ? 1 : ", "")] {
            assert!(nested(open, close, 100).is_ok(), "{open}");
            let e = nested(open, close, 400).unwrap_err();
            assert!(e.contains("Nested"), "{open}: {e}");
        }
        assert!(evaluate(&format!("={}1", "1 + ".repeat(999)), &|_| None).is_ok());
        let e = parse(&format!("={}1", "1 + ".repeat(100_000))).unwrap_err();
        assert!(e.contains("Longer"), "{e}");
    }

    #[test]
    fn a_renamed_variable_is_renamed_where_it_is_read() {
        assert_eq!(
            rename(
                "=if a == 'a' then a1 else a endif // a\n + a /* a */",
                "a",
                "Motor"
            ),
            "=if Motor == 'a' then a1 else Motor endif // a\n + Motor /* a */"
        );
        assert_eq!(rename("='open", "open", "x"), "='open");
        assert_eq!(
            single_line("=a // the motor\n  + 'x  // y' /* and\nmore */ + b"),
            "=a + 'x  // y' + b"
        );
    }
}
