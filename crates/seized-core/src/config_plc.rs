//! PLC software generation (T11.38, ADR-0193; spec ECC-015, ECF-044): a PLC discipline is a
//! text discipline (ADR-0180) whose components are function blocks; their parameters have a
//! variable kind, and the PLC methods (`Comment`, `Call`, `<Kind>VariableDeclaration`,
//! `<Kind>Variables`) write a function block's call and declarations, its instance data
//! including one static instance per function block below it in the discipline structure.

use crate::command::Change;
use crate::config_component::{self as cc, Datum};
use crate::config_discipline::Structure;
use crate::config_formula::Context;
use crate::config_model as cm;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The system types of a PLC discipline's components and root.
pub const FUNCTION_BLOCK: &str = "System.Plc.FunctionBlock";
pub const DISCIPLINE: &str = "System.Plc.PlcDiscipline";
/// The system library a PLC discipline's library imports.
pub const LIBRARY: &str = "Plc";
/// A function-block parameter's variable kind.
pub const KIND_KEY: &str = "config_parameter.plc_kind";
/// The replace-parameter tokens of a new PLC discipline (ECF-044).
pub const REPLACE_START: &str = "M8B_";
pub const REPLACE_END: &str = "_M8E";

/// A variable kind (ECF-044).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Input,
    Output,
    InOut,
    Temp,
    Local,
    Global,
    External,
    /// A search-and-replace parameter, declared nowhere.
    Replace,
}

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Input,
        Kind::Output,
        Kind::InOut,
        Kind::Temp,
        Kind::Local,
        Kind::Global,
        Kind::External,
        Kind::Replace,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Input => "Input",
            Kind::Output => "Output",
            Kind::InOut => "InOut",
            Kind::Temp => "Temp",
            Kind::Local => "Local",
            Kind::Global => "Global",
            Kind::External => "External",
            Kind::Replace => "Replace",
        }
    }

    /// The kind named `s`, in any case (the spec writes REPLACE).
    pub fn of(s: &str) -> Option<Kind> {
        Kind::ALL
            .into_iter()
            .find(|k| k.name().eq_ignore_ascii_case(s.trim()))
    }

    /// Its declaration section's keyword; none for Replace.
    fn section(self) -> Option<&'static str> {
        Some(match self {
            Kind::Input => "VAR_INPUT",
            Kind::Output => "VAR_OUTPUT",
            Kind::InOut => "VAR_IN_OUT",
            Kind::Temp => "VAR_TEMP",
            Kind::Local => "VAR",
            Kind::Global => "VAR_GLOBAL",
            Kind::External => "VAR_EXTERNAL",
            Kind::Replace => return None,
        })
    }
}

/// A PLC parameter sequence's type slot (ADR-0193): a kind, optionally followed by the
/// parameter type (`Input Boolean`); without a kind it is a Replace parameter of that type.
pub fn split_type(slot: Option<&str>) -> (Kind, Option<String>) {
    let Some(slot) = slot.map(str::trim).filter(|s| !s.is_empty()) else {
        return (Kind::Replace, None);
    };
    let (first, rest) = slot.split_once(char::is_whitespace).unwrap_or((slot, ""));
    match Kind::of(first) {
        Some(k) => (k, Some(rest.trim().to_string()).filter(|r| !r.is_empty())),
        None => (Kind::Replace, Some(slot.to_string())),
    }
}

/// Sets parameter `param`'s variable kind.
pub fn set_kind(param: ObjectId, k: Kind) -> Change {
    Change::set(param, KIND_KEY, Value::Text(k.name().into()))
}

/// Parameter `p`'s variable kind, if it has one.
pub fn kind_of(p: &Object) -> Option<Kind> {
    Kind::of(p.text(KIND_KEY))
}

/// The PLC data type of parameter type `ty` (ADR-0193).
pub fn data_type(ty: &str) -> String {
    match ty {
        "Boolean" => "BOOL".into(),
        "Integer" => "DINT".into(),
        "Double" => "LREAL".into(),
        "String" => "STRING".into(),
        other => other.rsplit('.').next().unwrap_or(other).to_string(),
    }
}

/// A value as a PLC literal: text is a symbol and quoted, booleans `TRUE`/`FALSE`.
fn literal(doc: &Document, d: &Datum) -> String {
    match d {
        Datum::Bool(true) => "TRUE".into(),
        Datum::Bool(false) => "FALSE".into(),
        Datum::Int(_) | Datum::Real(_) => crate::config_discipline::text_of(doc, d),
        other => format!("\"{}\"", crate::config_discipline::text_of(doc, other)),
    }
}

/// Component `c`'s class, when it is a function block.
fn function_block(doc: &Document, c: ObjectId) -> Option<&Object> {
    doc.get(c)
        .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
        .filter(|k| cc::is_a(doc, k, FUNCTION_BLOCK))
}

/// One declared variable.
struct Variable {
    name: String,
    ty: String,
    value: Option<String>,
    comment: String,
}

impl Variable {
    fn line(&self) -> String {
        let mut l = format!("  {} : {}", self.name, self.ty);
        if let Some(v) = &self.value {
            l.push_str(&format!(" := {v}"));
        }
        l.push(';');
        if !self.comment.is_empty() {
            l.push_str(&format!(" // {}", self.comment));
        }
        l
    }
}

/// The variables of kind `k` of function block `c`; for Local, its instances too.
fn variables(
    ctx: &mut Context<'_>,
    s: &Structure,
    c: ObjectId,
    class: &Object,
    k: Kind,
) -> Result<Vec<Variable>, String> {
    let doc = ctx.doc;
    let mut out = Vec::new();
    for p in cc::parameters(doc, class) {
        if kind_of(p) != Some(k) {
            continue;
        }
        let name = cm::name(p).to_string();
        let v = ctx
            .parameter(c, &name)
            .map_err(|e| format!("{name}: {e}"))?;
        out.push(Variable {
            ty: data_type(&cc::param_type(doc, p)),
            value: (v != Datum::Null).then(|| literal(doc, &v)),
            comment: p.text(cm::COMMENT_KEY).to_string(),
            name,
        });
    }
    if k == Kind::Local {
        for child in s.children(c) {
            if let Some(fb) = function_block(doc, *child) {
                out.push(Variable {
                    name: doc
                        .get(*child)
                        .map(cm::name)
                        .unwrap_or_default()
                        .to_string(),
                    ty: format!("\"{}\"", cm::name(fb)),
                    value: None,
                    comment: String::new(),
                });
            }
        }
    }
    Ok(out)
}

/// PLC method `m` of component `c` in discipline structure `s` (ADR-0193): `None` when `c` is
/// no function block or `m` no PLC method.
pub fn method(
    ctx: &mut Context<'_>,
    s: &Structure,
    c: ObjectId,
    m: &str,
    args: &[Datum],
) -> Result<Option<Datum>, String> {
    let doc = ctx.doc;
    let Some(class) = function_block(doc, c) else {
        return Ok(None);
    };
    if !args.is_empty() {
        return Ok(None);
    }
    let o = doc.get(c).ok_or("The component is gone")?;
    let text = |t: String| Ok(Some(Datum::Str(t)));
    // The spec names them capitalized; the formula style is lower camel case.
    let mut chars = m.chars();
    let m: String = chars
        .next()
        .map(|f| f.to_uppercase().chain(chars).collect())
        .unwrap_or_default();
    match m.as_str() {
        "Comment" => {
            let comment = crate::config_discipline::shown_comment(o, class.text(cm::COMMENT_KEY));
            text(if comment.is_empty() {
                String::new()
            } else {
                format!("//{comment}")
            })
        }
        "Call" => {
            let mut assigned = Vec::new();
            for p in cc::parameters(doc, class) {
                if !matches!(kind_of(p), Some(Kind::Input | Kind::InOut)) {
                    continue;
                }
                let name = cm::name(p);
                let v = ctx.parameter(c, name).map_err(|e| format!("{name}: {e}"))?;
                if v != Datum::Null {
                    assigned.push(format!("{name}:={}", literal(doc, &v)));
                }
            }
            text(format!(
                "CALL \"{}\",\"{}\"({})",
                cm::name(class),
                cm::name(o),
                assigned.join(", ")
            ))
        }
        _ => {
            let (k, declaration) = if let Some(k) = m.strip_suffix("VariableDeclaration") {
                (k, true)
            } else if let Some(k) = m.strip_suffix("Variables") {
                (k, false)
            } else {
                return Ok(None);
            };
            let Some(k) = Kind::of(k).filter(|k| *k != Kind::Replace) else {
                return Ok(None);
            };
            let lines: Vec<String> = variables(ctx, s, c, class, k)?
                .iter()
                .map(Variable::line)
                .collect();
            text(match (declaration, lines.is_empty()) {
                (_, true) => String::new(),
                (false, false) => lines.join("\n"),
                (true, false) => format!(
                    "{}\n{}\nEND_VAR",
                    k.section().expect("not Replace"),
                    lines.join("\n")
                ),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_type_slots() {
        assert_eq!(split_type(None), (Kind::Replace, None));
        assert_eq!(split_type(Some("Input")), (Kind::Input, None));
        assert_eq!(
            split_type(Some("inout  Boolean")),
            (Kind::InOut, Some("Boolean".into()))
        );
        assert_eq!(
            split_type(Some("Integer")),
            (Kind::Replace, Some("Integer".into()))
        );
        assert_eq!(Kind::of("REPLACE"), Some(Kind::Replace));
        assert_eq!(data_type("Boolean"), "BOOL");
        assert_eq!(data_type("L.Axis"), "Axis");
    }
}
