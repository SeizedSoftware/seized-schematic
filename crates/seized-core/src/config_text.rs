//! The text generator (T11.27, ADR-0180; spec ECF-043): templates whose `(*{ … }*)`
//! elements are formulas, `IF`/`ELSE`/`END_IF` and `LOOP`/`END_LOOP`, and whose `(*[ … ]*)`
//! elements are comments. A template is compiled once and run per component; the elements
//! are replaced by their results and the text around them is kept as written.

use crate::config_component::Datum;
use crate::config_formula::{self as cf, Context, Expr};
use crate::object::{Document, ObjectId};

const OPEN: &str = "(*{";
const CLOSE: &str = "}*)";
const COMMENT_OPEN: &str = "(*[";
const COMMENT_CLOSE: &str = "]*)";

/// One piece of a compiled template.
#[derive(Debug, Clone, PartialEq)]
enum Node {
    Text(String),
    Formula(Expr),
    If {
        condition: Expr,
        then: Vec<Node>,
        otherwise: Vec<Node>,
    },
    Loop {
        /// With an index variable the element is bound to it and `this` stays; without, the
        /// element is `this`.
        var: Option<String>,
        list: Expr,
        body: Vec<Node>,
    },
}

/// A compiled template (ADR-0180).
#[derive(Debug, Clone, PartialEq)]
pub struct Template(Vec<Node>);

/// One element of the template text, with the line it starts on.
enum Token<'a> {
    Text(&'a str),
    Element(&'a str, usize),
}

/// Splits `src` into text and elements; comments are dropped.
fn tokens(src: &str) -> Result<Vec<Token<'_>>, String> {
    let line = |at: usize| src[..at].matches('\n').count() + 1;
    let mut out = Vec::new();
    let mut rest = 0;
    loop {
        let next = [OPEN, COMMENT_OPEN]
            .iter()
            .filter_map(|m| src[rest..].find(m).map(|k| (rest + k, *m)))
            .min_by_key(|(k, _)| *k);
        let Some((at, mark)) = next else {
            if rest < src.len() {
                out.push(Token::Text(&src[rest..]));
            }
            return Ok(out);
        };
        if at > rest {
            out.push(Token::Text(&src[rest..at]));
        }
        let close = if mark == OPEN { CLOSE } else { COMMENT_CLOSE };
        let body = at + mark.len();
        let end = src[body..]
            .find(close)
            .map(|k| body + k)
            .ok_or_else(|| format!("Line {}: {mark} is not closed with {close}", line(at)))?;
        if mark == OPEN {
            out.push(Token::Element(&src[body..end], line(at)));
        }
        rest = end + close.len();
    }
}

/// What closes the block being read.
#[derive(PartialEq)]
enum Closer {
    Eof,
    Else,
    If,
    Loop,
}

/// Compiles template `src` (ECF-043).
pub fn compile(src: &str) -> Result<Template, String> {
    let toks = tokens(src)?;
    let mut k = 0;
    let (nodes, end) = block(&toks, &mut k)?;
    match end {
        (Closer::Eof, _) => Ok(Template(nodes)),
        (_, line) => Err(format!("Line {line}: ELSE or END without its IF or LOOP")),
    }
}

fn formula(text: &str, line: usize) -> Result<Expr, String> {
    cf::parse(text).map_err(|e| format!("Line {line}: {e}"))
}

/// The nodes up to the next ELSE or END (or the end), and what ended them with its line.
fn block(toks: &[Token<'_>], k: &mut usize) -> Result<(Vec<Node>, (Closer, usize)), String> {
    let mut nodes = Vec::new();
    while let Some(t) = toks.get(*k) {
        *k += 1;
        let (text, line) = match t {
            Token::Text(s) => {
                nodes.push(Node::Text((*s).to_string()));
                continue;
            }
            Token::Element(s, line) => (*s, *line),
        };
        let word = text.trim();
        // Keywords are upper case (ECF-043); ENDIF is accepted beside END_IF.
        match word {
            "ELSE" => return Ok((nodes, (Closer::Else, line))),
            "END_IF" | "ENDIF" => return Ok((nodes, (Closer::If, line))),
            "END_LOOP" => return Ok((nodes, (Closer::Loop, line))),
            _ => {}
        }
        if let Some(c) = word
            .strip_prefix("IF")
            .filter(|c| c.starts_with([' ', '(']))
        {
            let condition = formula(c, line)?;
            let (then, end) = block(toks, k)?;
            let otherwise = match end.0 {
                Closer::If => Vec::new(),
                Closer::Else => {
                    let (o, end) = block(toks, k)?;
                    if end.0 != Closer::If {
                        return Err(format!(
                            "Line {line}: the IF's ELSE is not closed with END_IF"
                        ));
                    }
                    o
                }
                _ => return Err(format!("Line {line}: IF is not closed with END_IF")),
            };
            nodes.push(Node::If {
                condition,
                then,
                otherwise,
            });
        } else if let Some(spec) = word.strip_prefix("LOOP:") {
            // `x|list`: an index variable, unless the bar is a block's (`select(x|…)`).
            let (var, list) = match spec.split_once('|') {
                Some((v, l))
                    if !v.trim().is_empty()
                        && v.trim().chars().all(|c| c.is_alphanumeric() || c == '_') =>
                {
                    (Some(v.trim().to_string()), l)
                }
                _ => (None, spec),
            };
            let list = formula(list, line)?;
            let (body, end) = block(toks, k)?;
            if end.0 != Closer::Loop {
                return Err(format!("Line {line}: LOOP is not closed with END_LOOP"));
            }
            nodes.push(Node::Loop { var, list, body });
        } else {
            nodes.push(Node::Formula(formula(word, line)?));
        }
    }
    Ok((nodes, (Closer::Eof, 0)))
}

/// What `content` gives: a component's own generated text.
pub type Content<'c, 'd> = dyn FnMut(&mut Context<'d>, ObjectId) -> Result<String, String> + 'c;

impl Template {
    /// The text generated for component `this`, formulas evaluated in `ctx`.
    pub fn render(&self, ctx: &mut Context<'_>, this: ObjectId) -> Result<String, String> {
        self.render_with(ctx, this, &mut |_, _| {
            Err(
                "content is a discipline component's text, known while a text discipline \
                 generates"
                    .into(),
            )
        })
    }

    /// [`Template::render`] where `content` (of `this`, or `x.content`) is a component's text
    /// as `content` gives it: a text discipline expanding its fragments (ADR-0180).
    pub fn render_with<'d>(
        &self,
        ctx: &mut Context<'d>,
        this: ObjectId,
        content: &mut Content<'_, 'd>,
    ) -> Result<String, String> {
        let mut out = String::new();
        run(&self.0, ctx, this, &mut out, content)?;
        Ok(out)
    }
}

/// The text generated from template `src` for component `this` of `doc` (formulas without
/// commands).
pub fn generate(doc: &Document, this: ObjectId, src: &str) -> Result<String, String> {
    compile(src)?.render(&mut Context::new(doc), this)
}

/// A formula's result as generated text: nothing for null, a component's name.
fn text_of(doc: &Document, d: &Datum) -> String {
    match d {
        Datum::Null => String::new(),
        Datum::Component(c) => doc
            .get(*c)
            .map(|o| crate::config_model::name(o).to_string())
            .unwrap_or_default(),
        other => cf::render(doc, other),
    }
}

fn run<'d>(
    nodes: &[Node],
    ctx: &mut Context<'d>,
    this: ObjectId,
    out: &mut String,
    content: &mut Content<'_, 'd>,
) -> Result<(), String> {
    for n in nodes {
        match n {
            Node::Text(s) => out.push_str(s),
            // `content` and `x.content`: a component's generated text.
            Node::Formula(Expr::Name(n) | Expr::Func(n, _)) if n == "content" => {
                out.push_str(&content(ctx, this)?);
            }
            Node::Formula(Expr::Call(r, m, a)) if m == "content" && a.is_empty() => {
                match ctx.eval(r, this)? {
                    Datum::Component(c) => out.push_str(&content(ctx, c)?),
                    other => {
                        return Err(format!("content of a {}", cf::type_name(&other)));
                    }
                }
            }
            Node::Formula(e) => {
                let d = ctx.eval(e, this)?;
                out.push_str(&text_of(ctx.doc, &d));
            }
            Node::If {
                condition,
                then,
                otherwise,
            } => match ctx.eval(condition, this)? {
                Datum::Bool(true) => run(then, ctx, this, out, content)?,
                Datum::Bool(false) | Datum::Null => run(otherwise, ctx, this, out, content)?,
                other => {
                    return Err(format!(
                        "An IF condition is a Boolean, not a {}",
                        cf::type_name(&other)
                    ));
                }
            },
            Node::Loop { var, list, body } => {
                let items = match ctx.eval(list, this)? {
                    Datum::List(v) | Datum::Set(v) | Datum::Bag(v) => v,
                    Datum::Null => Vec::new(),
                    other => {
                        return Err(format!(
                            "A LOOP runs over a collection, not a {}",
                            cf::type_name(&other)
                        ));
                    }
                };
                for item in items {
                    match (var, item) {
                        (Some(v), item) => {
                            let mut text = String::new();
                            ctx.with_bound(std::slice::from_ref(v), vec![item], |ctx| {
                                run(body, ctx, this, &mut text, content)
                            })?;
                            out.push_str(&text);
                        }
                        (None, Datum::Component(c)) => run(body, ctx, c, out, content)?,
                        (None, other) => {
                            return Err(format!(
                                "A LOOP over {}s names its element: (*{{LOOP:x|…}}*)",
                                cf::type_name(&other)
                            ));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::config_component as cc;
    use crate::config_model::{self as cm, AssemblyKind};

    /// Station S with parts a, b and c (parameter N = 1, 2, 3; Group "Cyclic" on b).
    fn model() -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let (st, c) = cc::add_class(&doc, lib, "Station", cc::MECHATRONIC, &[]).unwrap();
        apply_raw(&mut doc, vec![c]);
        let (part, c) = cc::add_class(&doc, lib, "Part", cc::MECHATRONIC, &[]).unwrap();
        apply_raw(&mut doc, vec![c]);
        apply_raw(&mut doc, cc::set_levels(st, &["Part".into()], true));
        apply_raw(&mut doc, cc::set_levels(part, &[], false));
        for (n, ty, f) in [("N", "Integer", "0"), ("Group", "String", "Event")] {
            let (_, c) = cc::add_parameter(&doc, part, n, ty, "", f).unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let (s, cs) =
            crate::config_project::create_instance(&doc, "L.Station", root, "S", None, false)
                .unwrap();
        apply_raw(&mut doc, cs);
        for (k, n) in ["a", "b", "c"].iter().enumerate() {
            let (id, cs) =
                crate::config_project::create_instance(&doc, "L.Part", s, n, None, false).unwrap();
            apply_raw(&mut doc, cs);
            let v = i32::try_from(k).unwrap() + 1;
            let c = cc::set_value(&doc, id, "N", &Datum::Int(v)).unwrap();
            apply_raw(&mut doc, vec![c]);
            if *n == "b" {
                let c = cc::set_value(&doc, id, "Group", &Datum::Str("Cyclic".into())).unwrap();
                apply_raw(&mut doc, vec![c]);
            }
        }
        (doc, s)
    }

    #[test]
    fn a_loop_over_the_children_repeats_its_body() {
        // ECF-043 AC: `(*{LOOP:dos}*)(*{name}*);(*{END_LOOP}*)` over a, b, c gives `a;b;c;`.
        // The station's children are mechatronic; `mos` is their list here.
        let (doc, s) = model();
        let g = |t: &str| generate(&doc, s, t);
        assert_eq!(
            g("(*{LOOP:mos}*)(*{name}*);(*{END_LOOP}*)"),
            Ok("a;b;c;".into())
        );
        assert_eq!(g("(*{1+1}*) and (*{name}*)"), Ok("2 and S".into()));
    }

    #[test]
    fn nested_if_loop_and_comments_give_the_golden_output() {
        // ECF-043 AC: an IF nested in a LOOP, an index variable, comments; the layout
        // around the elements is kept.
        let (doc, s) = model();
        let template = "\
(*[ The station's parts, the cyclic ones marked ]*)PROGRAM (*{name}*)
(*{LOOP:mos}*)  (*{name}*) := (*{$N * 10}*);(*{IF $Group = 'Cyclic'}*) (* cyclic *)(*{ELSE}*) (* (*{$Group}*) *)(*{END_IF}*)
(*{END_LOOP}*)(*{LOOP:i|List{0..2}}*)(*{IF i > 0}*), (*{ENDIF}*)(*{i + 1}*)=(*{mos.at(i).name}*)(*{END_LOOP}*)
END_PROGRAM
";
        let golden = "\
PROGRAM S
  a := 10; (* Event *)
  b := 20; (* cyclic *)
  c := 30; (* Event *)
1=a, 2=b, 3=c
END_PROGRAM
";
        assert_eq!(generate(&doc, s, template), Ok(golden.to_string()));
    }

    #[test]
    fn malformed_templates_name_the_line() {
        let (doc, s) = model();
        for (t, e) in [
            ("x\n(*{LOOP:mos}*)", "Line 2: LOOP is not closed"),
            ("(*{IF true}*)a", "Line 1: IF is not closed"),
            ("a\n\n(*{END_LOOP}*)", "Line 3: ELSE or END"),
            ("(*{1 +", "Line 1: (*{ is not closed"),
            ("(*[ open", "Line 1: (*[ is not closed"),
        ] {
            let r = compile(t).err().unwrap_or_default();
            assert!(r.starts_with(e), "{t:?}: {r}");
        }
        assert!(generate(&doc, s, "(*{IF 1}*)x(*{END_IF}*)").is_err());
        assert!(generate(&doc, s, "(*{LOOP:List{1}}*)x(*{END_LOOP}*)").is_err());
        // A block's bar inside the list formula is not an index variable.
        assert_eq!(
            generate(
                &doc,
                s,
                "(*{LOOP:mos.select(x|x.$N > 1)}*)(*{name}*)(*{END_LOOP}*)"
            ),
            Ok("bc".into())
        );
    }
}
