//! Configurator methods and commands (T11.50, ADR-0181; spec ECS-002, ECS-003, ECT-001,
//! ECT-007): methods as model objects under classes and commands, commands named like classes
//! in units, and the split of a script body at its top-level functions so that the rest can
//! run as a function with `this` bound.

use crate::command::Change;
use crate::config_component as cc;
use crate::config_model as cm;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const COMMAND_CLASS: &str = "config_command";
pub const METHOD_CLASS: &str = "config_method";
/// `script` or `native`.
pub const LANGUAGE_KEY: &str = "config_method.language";
pub const STATIC_KEY: &str = "config_method.static";
/// One `name: Type` per line.
pub const ARGUMENTS_KEY: &str = "config_method.arguments";
/// A script method's Rhai source.
pub const BODY_KEY: &str = "config_method.body";
/// A native method's action id.
pub const NATIVE_KEY: &str = "config_method.native";

/// The method a command runs (ADR-0181), when it has more than one.
pub const EXECUTE: &str = "execute";
/// The class method run after an instance of the class is created (ADR-0181).
pub const AFTER_INSTANTIATION: &str = "afterInstantiation";

/// A method's language (ECT-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Script,
    Native,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::Script, Language::Native];

    pub fn key(self) -> &'static str {
        match self {
            Language::Script => "script",
            Language::Native => "native",
        }
    }

    pub fn of(key: &str) -> Option<Language> {
        Self::ALL.into_iter().find(|l| l.key() == key)
    }
}

/// New command `name` in unit (or library) `unit` (ECT-007).
pub fn add_command(
    doc: &Document,
    unit: ObjectId,
    name: &str,
) -> Result<(ObjectId, Change), String> {
    cm::check_name(name)?;
    if doc.get(unit).is_none() {
        return Err("No such unit".into());
    }
    if doc
        .children(unit)
        .any(|o| cm::name(o) == name && !cm::name(o).is_empty())
    {
        return Err(format!("There is something named {name} already"));
    }
    let mut o = Object::new(COMMAND_CLASS);
    o.parent = Some(unit);
    o.props
        .insert_raw(cm::NAME_KEY, 0, Value::Text(name.into()));
    let id = o.id;
    Ok((id, Change::Insert(o)))
}

/// New method `name` of `language` on class or command `owner` (ECT-007).
pub fn add_method(
    doc: &Document,
    owner: ObjectId,
    name: &str,
    language: Language,
) -> Result<(ObjectId, Change), String> {
    cm::check_name(name)?;
    let o = doc.get(owner).ok_or("No such class or command")?;
    if o.class != cc::CLASS_CLASS && o.class != COMMAND_CLASS {
        return Err("Methods belong to classes and commands".into());
    }
    if methods(doc, owner).iter().any(|m| cm::name(m) == name) {
        return Err(format!("{} has a method {name} already", cm::name(o)));
    }
    let mut m = Object::new(METHOD_CLASS);
    m.parent = Some(owner);
    m.props
        .insert_raw(cm::NAME_KEY, 0, Value::Text(name.into()));
    m.props
        .insert_raw(LANGUAGE_KEY, 0, Value::Text(language.key().into()));
    let id = m.id;
    Ok((id, Change::Insert(m)))
}

/// What a method editor saves.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MethodDraft {
    pub name: String,
    pub language: String,
    pub is_static: bool,
    pub arguments: String,
    pub body: String,
    pub native: String,
}

impl MethodDraft {
    /// The draft of method `m`.
    pub fn of(m: &Object) -> MethodDraft {
        MethodDraft {
            name: cm::name(m).to_string(),
            language: m.text(LANGUAGE_KEY).to_string(),
            is_static: m.get(STATIC_KEY).and_then(Value::as_bool) == Some(true),
            arguments: m.text(ARGUMENTS_KEY).to_string(),
            body: m.text(BODY_KEY).to_string(),
            native: m.text(NATIVE_KEY).to_string(),
        }
    }
}

/// The changes making method `id` what `d` says.
pub fn set_method(doc: &Document, id: ObjectId, d: &MethodDraft) -> Result<Vec<Change>, String> {
    let m = doc
        .get(id)
        .filter(|o| o.class == METHOD_CLASS)
        .ok_or("No such method")?;
    cm::check_name(&d.name)?;
    if Language::of(&d.language).is_none() {
        return Err(format!(
            "{} is no method language (script, native)",
            d.language
        ));
    }
    if let Some(owner) = m.parent
        && methods(doc, owner)
            .iter()
            .any(|o| o.id != id && cm::name(o) == d.name)
    {
        return Err(format!("There is a method {} already", d.name));
    }
    arguments_of(&d.arguments)?;
    let text = |k: &str, v: &str| Change::set(id, k, Value::Text(v.to_string()));
    Ok(vec![
        text(cm::NAME_KEY, &d.name),
        text(LANGUAGE_KEY, &d.language),
        Change::set(id, STATIC_KEY, Value::Bool(d.is_static)),
        text(ARGUMENTS_KEY, &d.arguments),
        text(BODY_KEY, &d.body),
        text(NATIVE_KEY, &d.native),
    ])
}

/// The declared arguments (`name: Type` per line; the type may be left out), in order.
pub fn arguments_of(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (name, ty) = match line.split_once(':') {
            Some((n, t)) => (n.trim(), t.trim()),
            None => (line, ""),
        };
        if name.is_empty()
            || !name.chars().all(|c| c.is_alphanumeric() || c == '_')
            || name.starts_with(|c: char| c.is_ascii_digit())
        {
            return Err(format!("{name} is no argument name"));
        }
        if RESERVED.contains(&name) || out.iter().any(|(n, _)| n == name) {
            return Err(format!("{name} cannot be an argument's name"));
        }
        out.push((name.to_string(), ty.to_string()));
    }
    Ok(out)
}

/// The methods of class or command `owner`, by name.
pub fn methods(doc: &Document, owner: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .children(owner)
        .filter(|o| o.class == METHOD_CLASS)
        .collect();
    v.sort_by(|a, b| cm::name(a).cmp(cm::name(b)));
    v
}

/// Class `class`'s method `name`, its own or a superclass's (the nearest wins).
pub fn class_method<'d>(doc: &'d Document, class: &'d Object, name: &str) -> Option<&'d Object> {
    cc::ancestors(doc, class)
        .into_iter()
        .find_map(|c| methods(doc, c.id).into_iter().find(|m| cm::name(m) == name))
}

/// The command with absolute name `name`.
pub fn command_named<'d>(doc: &'d Document, name: &str) -> Option<&'d Object> {
    doc.of_class(COMMAND_CLASS)
        .find(|c| cm::absolute_name(doc, c.id) == name.trim())
}

/// The method command `command` runs (ADR-0181): `execute`, else its only method.
pub fn command_method(doc: &Document, command: ObjectId) -> Result<&Object, String> {
    let all = methods(doc, command);
    if let Some(m) = all.iter().find(|m| cm::name(m) == EXECUTE) {
        return Ok(m);
    }
    match all.as_slice() {
        [one] => Ok(one),
        [] => Err("The command has no method".into()),
        _ => Err(format!(
            "The command has several methods and none named {EXECUTE}"
        )),
    }
}

/// The parameters of the generated function before the declared arguments (ADR-0181).
pub const IMPLICIT: [&str; 6] = ["self", "obj", "objects", "PROJECT", "LIBRARY", "collector"];

/// Names an argument cannot take.
const RESERVED: [&str; 8] = [
    "self",
    "obj",
    "objects",
    "PROJECT",
    "LIBRARY",
    "collector",
    "this",
    "fn",
];

/// The name of the generated function a body's statements run in.
pub const ENTRY: &str = "__method";

/// A script body made into a program (ADR-0181): the statements in a function named
/// [`ENTRY`] taking `params`, the body's own functions after it, and the way back from a line
/// of the program to the body's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub source: String,
    /// (first program line, first body line, number of lines) of each function moved.
    moved: Vec<(usize, usize, usize)>,
    body_lines: usize,
}

impl Program {
    /// The body's line for line `line` (1-based) of the program.
    pub fn body_line(&self, line: usize) -> usize {
        for (at, from, n) in &self.moved {
            if line >= *at && line < at + n {
                return from + (line - at);
            }
        }
        // The entry's header shares the body's first line, so the statements keep theirs.
        line.clamp(1, self.body_lines.max(1))
    }
}

/// Splits `body` at its top-level `fn` definitions (`private fn` too) and builds the
/// program running the rest as function [`ENTRY`] with `params`. Strings, characters and
/// comments are skipped while looking for them.
pub fn program(body: &str, params: &[String]) -> Result<Program, String> {
    let chars: Vec<char> = body.chars().collect();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut depth = 0usize;
    let mut i = 0;
    // Where the function being read started, and the depth its braces began at.
    let mut open: Option<(usize, bool)> = None;
    let word_at = |i: usize, w: &str| -> bool {
        let wc: Vec<char> = w.chars().collect();
        chars.len() >= i + wc.len()
            && chars[i..i + wc.len()] == wc[..]
            && (i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_'))
            && chars
                .get(i + wc.len())
                .is_none_or(|c| !(c.is_alphanumeric() || *c == '_'))
    };
    while i < chars.len() {
        let c = chars[i];
        match c {
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            '/' if chars.get(i + 1) == Some(&'*') => {
                let mut nest = 1;
                i += 2;
                while i < chars.len() && nest > 0 {
                    if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                        nest += 1;
                        i += 1;
                    } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                        nest -= 1;
                        i += 1;
                    }
                    i += 1;
                }
                continue;
            }
            '"' | '\'' => {
                i += 1;
                while i < chars.len() && chars[i] != c {
                    if chars[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            '`' => {
                // Interpolations `${…}` may hold braces and strings of their own.
                i += 1;
                while i < chars.len() && chars[i] != '`' {
                    if chars[i] == '\\' {
                        i += 1;
                    } else if chars[i] == '$' && chars.get(i + 1) == Some(&'{') {
                        let mut nest = 1;
                        i += 2;
                        while i < chars.len() && nest > 0 {
                            match chars[i] {
                                '{' => nest += 1,
                                '}' => nest -= 1,
                                _ => {}
                            }
                            if nest > 0 {
                                i += 1;
                            }
                        }
                    }
                    i += 1;
                }
            }
            '{' => depth += 1,
            '}' => {
                depth = depth.checked_sub(1).ok_or("A } closes nothing")?;
                if depth == 0
                    && let Some((start, true)) = open
                {
                    spans.push((start, i + 1));
                    open = None;
                }
            }
            _ if depth == 0 && open.is_none() && (word_at(i, "fn") || word_at(i, "private")) => {
                open = Some((i, false));
            }
            _ => {}
        }
        // The function's body starts at its first brace.
        if let Some((start, false)) = open
            && c == '{'
            && depth == 1
        {
            open = Some((start, true));
        }
        i += 1;
    }
    if depth > 0 {
        return Err("A { is not closed".into());
    }
    let line_of = |at: usize| chars[..at].iter().filter(|c| **c == '\n').count() + 1;
    // The statements, the functions' text blanked to their line breaks.
    let mut statements: String = String::new();
    let mut last = 0;
    for (s, e) in &spans {
        statements.extend(&chars[last..*s]);
        statements.extend(chars[*s..*e].iter().filter(|c| **c == '\n'));
        last = *e;
    }
    statements.extend(&chars[last..]);
    let body_lines = statements.lines().count().max(1);
    let mut source = format!("fn {ENTRY}({}) {{", params.join(", "));
    source.push_str(&statements);
    source.push_str("\n}\n");
    let mut moved = Vec::new();
    for (s, e) in &spans {
        let at = source.lines().count() + 1;
        let text: String = chars[*s..*e].iter().collect();
        moved.push((at, line_of(*s), text.lines().count()));
        source.push_str(&text);
        source.push('\n');
    }
    Ok(Program {
        source,
        moved,
        body_lines,
    })
}

/// A native method a plug-in registers (ECT-005, ADR-0181 amendment T11.53): the class or
/// command offering it by absolute name, the method's name, its argument types in order and
/// whether it is static.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub owner: String,
    pub method: String,
    pub arguments: Vec<String>,
    pub is_static: bool,
}

/// The method `r` registers (ECT-005): it must exist on that class or command, be native, and
/// declare the same argument types in the same order and the same static flag. The error
/// names what differs.
pub fn check_registration(doc: &Document, r: &Registration) -> Result<ObjectId, String> {
    let at = format!("{}.{}", r.owner, r.method);
    let owner = cc::class_named(doc, &r.owner)
        .or_else(|| command_named(doc, &r.owner))
        .ok_or_else(|| format!("{at}: the model has no class or command {}", r.owner))?;
    let m = methods(doc, owner.id)
        .into_iter()
        .find(|m| cm::name(m) == r.method)
        .ok_or_else(|| format!("{at}: {} has no method {}", r.owner, r.method))?;
    if Language::of(m.text(LANGUAGE_KEY)) != Some(Language::Native) {
        return Err(format!(
            "{at}: the model's method is not native (language {})",
            m.text(LANGUAGE_KEY)
        ));
    }
    let declared: Vec<String> = arguments_of(m.text(ARGUMENTS_KEY))?
        .into_iter()
        .map(|(_, t)| t)
        .collect();
    let registered: Vec<String> = r.arguments.iter().map(|t| t.trim().to_string()).collect();
    if declared != registered {
        return Err(format!(
            "{at}: the model declares the arguments ({}), the plug-in registers ({})",
            declared.join(", "),
            registered.join(", ")
        ));
    }
    let is_static = m.get(STATIC_KEY).and_then(Value::as_bool) == Some(true);
    if is_static != r.is_static {
        let kind = |s: bool| if s { "static" } else { "an instance method" };
        return Err(format!(
            "{at}: the model's method is {}, the plug-in registers it as {}",
            kind(is_static),
            kind(r.is_static)
        ));
    }
    Ok(m.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_registration_must_match_the_models_signature() {
        // ECT-005 AC: a mismatched argument list is refused with a clear error; the
        // corrected registration is accepted.
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, cm::AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        crate::command::apply_raw(&mut doc, cs);
        let (cmd, c) = add_command(&doc, lib, "Increment").unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        let (m, c) = add_method(&doc, cmd, EXECUTE, Language::Native).unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        let mut d = MethodDraft::of(doc.get(m).unwrap());
        d.arguments = "target: Eo\nby: Integer".into();
        let cs = set_method(&doc, m, &d).unwrap();
        crate::command::apply_raw(&mut doc, cs);
        let mut r = Registration {
            owner: "L.Increment".into(),
            method: EXECUTE.into(),
            arguments: vec!["Eo".into(), "String".into()],
            is_static: false,
        };
        let e = check_registration(&doc, &r).unwrap_err();
        assert_eq!(
            e,
            "L.Increment.execute: the model declares the arguments (Eo, Integer), the plug-in registers (Eo, String)"
        );
        r.arguments[1] = "Integer".into();
        assert_eq!(check_registration(&doc, &r), Ok(m));
        r.is_static = true;
        assert!(check_registration(&doc, &r).unwrap_err().contains("static"));
        r.is_static = false;
        r.method = "other".into();
        assert!(
            check_registration(&doc, &r)
                .unwrap_err()
                .contains("no method other")
        );
        r.method = EXECUTE.into();
        d.language = Language::Script.key().into();
        let cs = set_method(&doc, m, &d).unwrap();
        crate::command::apply_raw(&mut doc, cs);
        assert!(
            check_registration(&doc, &r)
                .unwrap_err()
                .contains("not native")
        );
    }

    #[test]
    fn a_body_splits_at_its_functions() {
        let body = "let w = \"fn { not one\";\n\
                    fn inc(v) {\n  v + 1\n}\n\
                    print(`a ${ { 1 } } b`); // fn x() {}\n\
                    private fn two() { if true { 2 } else { 3 } }\n\
                    inc(1)";
        let p = program(body, &["self".to_string(), "a".to_string()]).unwrap();
        assert!(p.source.starts_with("fn __method(self, a) {let w"));
        // The functions follow the entry function, whole.
        assert!(
            p.source
                .contains("\n}\nfn inc(v) {\n  v + 1\n}\nprivate fn two()")
        );
        // Lines map back: the entry's first line is the body's first; `inc`'s last line is
        // body line 4.
        let inc = p.source.lines().position(|l| l == "fn inc(v) {").unwrap() + 1;
        assert_eq!(p.body_line(inc), 2);
        assert_eq!(p.body_line(inc + 2), 4);
        assert_eq!(p.body_line(1), 1);
        assert_eq!(p.body_line(7), 7, "the statements keep their lines");
        assert!(program("{", &[]).is_err());
        assert!(program("}", &[]).is_err());
    }

    #[test]
    fn methods_and_commands_are_model_objects() {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, cm::AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        crate::command::apply_raw(&mut doc, cs);
        let (cmd, c) = add_command(&doc, lib, "Increment").unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        assert_eq!(command_named(&doc, "L.Increment").map(|c| c.id), Some(cmd));
        assert!(command_method(&doc, cmd).is_err(), "no method yet");
        let (m, c) = add_method(&doc, cmd, "bump", Language::Script).unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        assert_eq!(
            command_method(&doc, cmd).map(|o| o.id),
            Ok(m),
            "the only one"
        );
        let (e, c) = add_method(&doc, cmd, EXECUTE, Language::Native).unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        assert_eq!(
            command_method(&doc, cmd).map(|o| o.id),
            Ok(e),
            "execute wins"
        );
        assert!(add_method(&doc, cmd, "bump", Language::Script).is_err());
        let mut d = MethodDraft::of(doc.get(m).unwrap());
        d.arguments = "by: Integer\nunit".into();
        d.body = "return by;".into();
        let cs = set_method(&doc, m, &d).unwrap();
        crate::command::apply_raw(&mut doc, cs);
        assert_eq!(
            arguments_of(doc.get(m).unwrap().text(ARGUMENTS_KEY)).unwrap(),
            [
                ("by".to_string(), "Integer".to_string()),
                ("unit".to_string(), String::new())
            ]
        );
        d.arguments = "self".into();
        assert!(set_method(&doc, m, &d).is_err(), "self is taken");
        d.arguments = "a\na".into();
        assert!(set_method(&doc, m, &d).is_err(), "twice");
    }
}
