//! Text disciplines (T11.28, ADR-0180; spec ECM-035 to ECM-038, ECM-018, ECC-014, ECT-019 to
//! ECT-021): a discipline defined by library objects; its components' resources are templates
//! (ADR-0180) with parameter sequences (`#{Type:Name=Default//Comment}`) that create the
//! components' parameters and are replaced by their values; the components of a project are
//! arranged into a discipline structure (their place in the configuration, or a socket their
//! plug names) and written to the discipline's folder as folders, files and template files,
//! fragments expanded into the template that loops over them.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::command::{Change, apply_raw};
use crate::config_component::{self as cc, Datum};
use crate::config_discipline::Structure;
use crate::config_formula::Context;
use crate::config_model as cm;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The system types of the text library (ECM-035).
pub const MODULE: &str = "System.Text.TextModule";
pub const DISCIPLINE: &str = "System.Text.TextDiscipline";
/// The system library a text discipline's library imports.
pub const LIBRARY: &str = "Text";

/// A class's output type (ECM-035).
pub const OUTPUT_KEY: &str = "config_class.text_output";

/// A text discipline's configuration object (ECM-037).
pub const DISCIPLINE_CLASS: &str = "config_text_discipline";
/// The top-level discipline class every component of the discipline derives from.
pub const TOP_KEY: &str = "config_text_discipline.top";
/// The discipline root's class.
pub const ROOT_KEY: &str = "config_text_discipline.root";
/// The folder relative resources are found in (relative to the model file).
pub const FOLDER_KEY: &str = "config_text_discipline.folder";
/// The parser configuration's absolute name.
pub const PARSER_KEY: &str = "config_text_discipline.parser";
/// Whether a component's name matches a plug when no socket value does (ECM-037: "names
/// define sockets").
pub const NAMES_KEY: &str = "config_text_discipline.names_define_sockets";
/// The name shown in menus.
pub const LABEL_KEY: &str = "config_text_discipline.label";
/// Whether it is a PLC discipline (ADR-0193).
pub const PLC_KEY: &str = "config_text_discipline.plc";
/// The unit, by absolute name, where parameters named by resources are created (ECM-036).
pub const UNIT_KEY: &str = "config_text_discipline.unit";
/// All contents in one file instead of one per resource (ECM-037).
pub const SINGLE_FILE_KEY: &str = "config_text_discipline.single_file";
/// New resources are stored in the model (ECM-037).
pub const INTERNAL_KEY: &str = "config_text_discipline.internal";
/// The image and the name shown for the root of its structure (ECM-037).
pub const ICON_KEY: &str = "config_text_discipline.icon";
pub const ROOT_LABEL_KEY: &str = "config_text_discipline.root_label";

/// A parser configuration (ECM-036): the tokens of a parameter sequence.
pub const PARSER_CLASS: &str = "config_text_parser";
pub const START_KEY: &str = "config_text_parser.start";
pub const SEPARATOR_KEY: &str = "config_text_parser.separator";
pub const ASSIGN_KEY: &str = "config_text_parser.assign";
pub const COMMENT_KEY: &str = "config_text_parser.comment";
pub const END_KEY: &str = "config_text_parser.end";

/// The sort parameter deciding the order of siblings (as for the schematic, ECC-012).
pub const SORT_ORDER: &str = crate::config_discipline::SORT_ORDER;

/// What a text component writes (ECM-035).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// A folder named after the component, its children inside.
    Folder,
    /// Its resource copied unchanged.
    File,
    /// A file named after the component: its resource expanded.
    Template,
    /// Text expanded into the template that loops over it.
    Fragment,
}

impl Output {
    pub const ALL: [Output; 4] = [
        Output::Folder,
        Output::File,
        Output::Template,
        Output::Fragment,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Output::Folder => "folder",
            Output::File => "file",
            Output::Template => "template",
            Output::Fragment => "fragment",
        }
    }

    pub fn of(key: &str) -> Option<Output> {
        Output::ALL.into_iter().find(|o| o.key() == key)
    }
}

/// Class `id`'s output type.
pub fn set_output(id: ObjectId, o: Output) -> Change {
    Change::set(id, OUTPUT_KEY, Value::Text(o.key().into()))
}

/// The output of class `c`: its own, else the nearest superclass's; a fragment if none says.
pub fn output_of(doc: &Document, c: &Object) -> Output {
    cc::ancestors(doc, c)
        .into_iter()
        .find_map(|a| Output::of(a.text(OUTPUT_KEY)))
        .unwrap_or(Output::Fragment)
}

/// The tokens of a parameter sequence (ECM-036).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parser {
    pub start: String,
    pub separator: String,
    pub assign: String,
    pub comment: String,
    pub end: String,
}

impl Default for Parser {
    fn default() -> Self {
        Parser {
            start: "#{".into(),
            separator: ":".into(),
            assign: "=".into(),
            comment: "//".into(),
            end: "}".into(),
        }
    }
}

impl Parser {
    /// The parser configuration object `o`; an empty token keeps the default.
    pub fn of(o: &Object) -> Parser {
        let d = Parser::default();
        let t = |k: &str, d: String| {
            let v = o.text(k);
            if v.is_empty() { d } else { v.to_string() }
        };
        Parser {
            start: t(START_KEY, d.start),
            separator: t(SEPARATOR_KEY, d.separator),
            assign: t(ASSIGN_KEY, d.assign),
            comment: t(COMMENT_KEY, d.comment),
            end: t(END_KEY, d.end),
        }
    }
}

/// One parameter sequence in a resource (ECM-036).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sequence {
    /// Its byte range in the text, tokens included.
    pub start: usize,
    pub end: usize,
    pub ty: Option<String>,
    pub name: String,
    pub default: Option<String>,
    pub comment: Option<String>,
}

/// The parameter sequences in `text`; one whose name is not a valid name is left as text.
pub fn sequences(text: &str, p: &Parser) -> Vec<Sequence> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(k) = text[at..].find(&p.start) {
        let s = at + k;
        let body = s + p.start.len();
        let Some(e) = text[body..].find(&p.end).map(|e| body + e) else {
            break;
        };
        let inner = &text[body..e];
        let (head, comment) = match inner.split_once(p.comment.as_str()) {
            Some((h, c)) => (h, Some(c.trim().to_string())),
            None => (inner, None),
        };
        let (decl, default) = match head.split_once(p.assign.as_str()) {
            Some((d, v)) => (d, Some(v.trim().to_string())),
            None => (head, None),
        };
        let (ty, name) = match decl.split_once(p.separator.as_str()) {
            Some((t, n)) => (Some(t.trim().to_string()), n.trim()),
            None => (None, decl.trim()),
        };
        if cm::check_name(name).is_ok() {
            out.push(Sequence {
                start: s,
                end: e + p.end.len(),
                ty: ty.filter(|t| !t.is_empty()),
                name: name.to_string(),
                default,
                comment,
            });
            at = e + p.end.len();
        } else {
            at = body;
        }
    }
    out
}

/// A text discipline's settings (ECM-037).
#[derive(Debug, Clone, PartialEq)]
pub struct Discipline {
    pub id: ObjectId,
    pub name: String,
    pub top: String,
    pub folder: String,
    pub names_define_sockets: bool,
    pub parser: Parser,
    /// A PLC discipline (ADR-0193): its sequences declare variable kinds.
    pub plc: bool,
    pub unit: String,
    pub single_file: bool,
    pub internal: bool,
    /// What menus call it.
    pub label: String,
    pub icon: String,
    pub root_label: String,
}

/// Whether class `c` is a text discipline's component: a text module, or a PLC discipline's
/// function block (ADR-0193).
pub fn is_text_class(doc: &Document, c: &Object) -> bool {
    cc::is_a(doc, c, MODULE) || cc::is_a(doc, c, crate::config_plc::FUNCTION_BLOCK)
}

/// The text discipline named `name` (its configuration object's name).
pub fn discipline(doc: &Document, name: &str) -> Option<Discipline> {
    let o = doc
        .of_class(DISCIPLINE_CLASS)
        .find(|o| cm::name(o) == name.trim())?;
    let parser = crate::config_action::named(doc, o.text(PARSER_KEY))
        .map(Parser::of)
        .unwrap_or_default();
    let on = |k: &str| o.get(k).and_then(Value::as_bool) == Some(true);
    let or_name = |k: &str| match o.text(k) {
        "" => cm::name(o).to_string(),
        t => t.to_string(),
    };
    Some(Discipline {
        id: o.id,
        name: cm::name(o).to_string(),
        top: o.text(TOP_KEY).to_string(),
        folder: o.text(FOLDER_KEY).to_string(),
        names_define_sockets: o.get(NAMES_KEY).and_then(Value::as_bool) != Some(false),
        parser,
        plc: on(PLC_KEY),
        unit: o.text(UNIT_KEY).to_string(),
        single_file: on(SINGLE_FILE_KEY),
        internal: on(INTERNAL_KEY),
        label: or_name(LABEL_KEY),
        icon: o.text(ICON_KEY).to_string(),
        root_label: or_name(ROOT_LABEL_KEY),
    })
}

/// The text discipline class `c` belongs to.
pub fn discipline_of(doc: &Document, c: &Object) -> Option<Discipline> {
    disciplines(doc)
        .into_iter()
        .filter_map(|n| discipline(doc, &n))
        .find(|d| cc::is_a(doc, c, &d.top))
}

/// The text disciplines of the model, by name.
pub fn disciplines(doc: &Document) -> Vec<String> {
    let mut v: Vec<String> = doc
        .of_class(DISCIPLINE_CLASS)
        .map(|o| cm::name(o).to_string())
        .collect();
    v.sort();
    v
}

/// The commands a text discipline's actions call (ECU-087).
pub const GENERATE_STRUCTURE: &str = "textdiscipline.generate_structure";
pub const GENERATE_CODE: &str = "textdiscipline.generate_code";
pub const OPEN_INTERNAL: &str = "textdiscipline.open_internal";
pub const OPEN_OS: &str = "textdiscipline.open_os";

/// The commands of a discipline: what their names end with and what they run.
const COMMANDS: [(&str, &str); 4] = [
    ("GenerateStructure", GENERATE_STRUCTURE),
    ("GenerateCode", GENERATE_CODE),
    ("Open", OPEN_INTERNAL),
    ("OpenWithSystem", OPEN_OS),
];

/// A new text discipline `name` in library `lib` (ECM-037): its configuration, parser
/// configuration, root and top-level classes, its commands, and the actions generating the structure, the
/// code, and both with the result opened; each named after the discipline. A PLC discipline
/// (ADR-0193) has function blocks for components and the replace tokens `M8B_`/`_M8E`.
pub fn create(doc: &Document, lib: ObjectId, name: &str, plc: bool) -> Result<Vec<Change>, String> {
    let name = name.trim();
    cm::check_name(name)?;
    let l = doc
        .get(lib)
        .filter(|o| o.class == cm::ASSEMBLY_CLASS && cm::kind(o) == Some(cm::AssemblyKind::Library))
        .ok_or("A text discipline is defined in a library")?;
    let (system, module, discipline_type) = if plc {
        (
            crate::config_plc::LIBRARY,
            crate::config_plc::FUNCTION_BLOCK,
            crate::config_plc::DISCIPLINE,
        )
    } else {
        (LIBRARY, MODULE, DISCIPLINE)
    };
    if !cm::imports(l).iter().any(|i| i == system) {
        return Err(format!(
            "{} must import the system library {system} (ECM-035)",
            cm::name(l)
        ));
    }
    if discipline(doc, name).is_some() {
        return Err(format!("There is a text discipline {name} already"));
    }
    let lib_name = cm::name(l).to_string();
    let mut work = doc.clone();
    let mut out: Vec<Change> = Vec::new();
    let push = |work: &mut Document, cs: Vec<Change>, out: &mut Vec<Change>| {
        apply_raw(work, cs.clone());
        out.extend(cs);
    };
    let top = format!("{name}Component");
    let root = format!("{name}Root");
    let (top_id, c) = cc::add_class(&work, lib, &top, module, &[])?;
    push(&mut work, vec![c], &mut out);
    let mut cs = cc::set_levels(top_id, &[], true);
    cs.push(cc::set_abstract(top_id, true));
    cs.push(set_output(top_id, Output::Template));
    push(&mut work, cs, &mut out);
    let (_, c) = cc::add_class(&work, lib, &root, discipline_type, &[])?;
    push(&mut work, vec![c], &mut out);
    let parser_name = format!("{name}Parser");
    let mut parser = Object::new(PARSER_CLASS);
    parser.parent = Some(lib);
    let mut d = Parser::default();
    if plc {
        d.start =
            crate::config_model_vars::get(doc, crate::config_model_vars::PLC_REPLACE_START_KEY);
        d.end = crate::config_model_vars::get(doc, crate::config_model_vars::PLC_REPLACE_END_KEY);
    }
    for (k, v) in [
        (cm::NAME_KEY, parser_name.as_str()),
        (START_KEY, d.start.as_str()),
        (SEPARATOR_KEY, d.separator.as_str()),
        (ASSIGN_KEY, d.assign.as_str()),
        (COMMENT_KEY, d.comment.as_str()),
        (END_KEY, d.end.as_str()),
    ] {
        parser.props.insert_raw(k, 0, Value::Text(v.into()));
    }
    push(&mut work, vec![Change::Insert(parser)], &mut out);
    let mut conf = Object::new(DISCIPLINE_CLASS);
    conf.parent = Some(lib);
    for (k, v) in [
        (cm::NAME_KEY, Value::Text(name.into())),
        (TOP_KEY, Value::Text(format!("{lib_name}.{top}"))),
        (ROOT_KEY, Value::Text(format!("{lib_name}.{root}"))),
        (PARSER_KEY, Value::Text(format!("{lib_name}.{parser_name}"))),
        (FOLDER_KEY, Value::Text(String::new())),
        (NAMES_KEY, Value::Bool(true)),
        (LABEL_KEY, Value::Text(name.into())),
        (PLC_KEY, Value::Bool(plc)),
    ] {
        conf.props.insert_raw(k, 0, v);
    }
    push(&mut work, vec![Change::Insert(conf)], &mut out);
    // ECM-037: the discipline's own commands, which its actions call.
    let command_name = |suffix: &str| format!("{name}{suffix}Command");
    for (suffix, native) in COMMANDS {
        use crate::config_method as me;
        let (c, ch) = me::add_command(&work, lib, &command_name(suffix))?;
        push(&mut work, vec![ch], &mut out);
        let (m, ch) = me::add_method(&work, c, me::EXECUTE, me::Language::Native)?;
        push(&mut work, vec![ch], &mut out);
        let draft = me::MethodDraft {
            name: me::EXECUTE.into(),
            language: me::Language::Native.key().into(),
            arguments: "Project: String\nDiscipline: String".into(),
            native: native.into(),
            ..me::MethodDraft::default()
        };
        let cs = me::set_method(&work, m, &draft)?;
        push(&mut work, cs, &mut out);
    }
    // Three actions on the mechatronic components, editable suggestions.
    let project = "=project().name()".to_string();
    for (suffix, label, calls) in [
        (
            "GenerateStructure",
            "Generate structure",
            vec!["GenerateStructure"],
        ),
        ("GenerateCode", "Generate code", vec!["GenerateCode"]),
        (
            "GenerateAndOpen",
            "Generate structure and code, open",
            vec!["GenerateStructure", "GenerateCode", "Open"],
        ),
    ] {
        let (a, c) = crate::config_action::add_action(
            &work,
            lib,
            &format!("{name}{suffix}"),
            &format!("{name}: {label}"),
            cc::MECHATRONIC,
            "1..*",
        )?;
        push(&mut work, vec![c], &mut out);
        for command in calls {
            let c = crate::config_action::add_call(
                &work,
                a,
                &format!("{lib_name}.{}", command_name(command)),
                &[project.clone(), name.to_string()],
            )?;
            push(&mut work, vec![c], &mut out);
        }
    }
    Ok(out)
}

/// The value of parameter `ty`-typed parameter of component `id`, as text, if it has one.
fn typed_value(doc: &Document, id: ObjectId, ty: &str) -> Option<String> {
    let c = doc
        .get(id)
        .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))?;
    let p = cc::parameters(doc, c)
        .into_iter()
        .find(|p| cc::param_type(doc, p) == ty)?;
    cc::value(doc, id, cm::name(p))
        .ok()
        .map(|d| crate::config_discipline::text_of(doc, &d))
}

/// The depth of the nearest common ancestor of `a` and `b`: how close they are.
fn closeness(doc: &Document, a: ObjectId, b: ObjectId) -> usize {
    let chain = |x: ObjectId| {
        let mut v = Vec::new();
        let mut cur = doc.get(x).and_then(|o| o.parent);
        while let Some(c) = cur {
            v.push(c);
            cur = doc.get(c).and_then(|o| o.parent);
        }
        v
    };
    let (ca, cb) = (chain(a), chain(b));
    ca.iter()
        .find(|x| cb.contains(x))
        .map_or(0, |common| chain(*common).len() + 1)
}

/// The level of text class `c` in a discipline whose classes derive from `top`: the nearest
/// of itself and its superclasses deriving from `top` directly (ECM-035, ECT-019).
fn level<'d>(doc: &'d Document, c: &'d Object, top: &str) -> Option<&'d Object> {
    cc::ancestors(doc, c)
        .into_iter()
        .find(|a| a.text(cc::SUPER_KEY) == top)
}

/// Whether a component of class `parent` may hold one of class `child` by their levels.
fn holds(doc: &Document, parent: &Object, child: &Object, top: &str) -> bool {
    match (level(doc, parent, top), level(doc, child, top)) {
        (Some(p), Some(c)) => p
            .text(cc::PERMITTED_KEY)
            .lines()
            .any(|l| l.trim() == cm::name(c)),
        _ => false,
    }
}

/// The structure of discipline `d` among the enabled components below configuration root
/// `root` (ECT-020, ECT-021): a component goes below the component whose socket its plug
/// names (with names defining sockets, or one of that name), else below the nearest
/// component whose level may hold it; siblings by the sort parameter, then in the
/// configuration's order. No component goes below itself: of two that name each other, the
/// first in order gets its parent.
pub fn structure(doc: &Document, root: ObjectId, d: &Discipline) -> Structure {
    let mut s = Structure::default();
    let order = cc::structure(doc, root);
    let class = |id: ObjectId| {
        doc.get(id)
            .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
    };
    let members: Vec<(ObjectId, &Object)> = order
        .iter()
        .filter_map(|id| class(*id).map(|c| (*id, c)))
        .filter(|(_, c)| cc::is_a(doc, c, &d.top))
        .collect();
    for (m, mc) in &members {
        let candidates: Vec<ObjectId> = members
            .iter()
            .filter(|(o, oc)| holds(doc, oc, mc, &d.top) && !s.is_below(*o, *m))
            .map(|(o, _)| *o)
            .collect();
        let nearest = |c: Vec<ObjectId>| {
            // The closest wins; among equally close ones the first in order.
            let best = c.iter().map(|o| closeness(doc, *m, *o)).max()?;
            c.into_iter().find(|o| closeness(doc, *m, *o) == best)
        };
        let plug = typed_value(doc, *m, "Plug").filter(|v| !v.is_empty());
        let by_plug = plug.as_ref().and_then(|v| {
            let mut c: Vec<ObjectId> = candidates
                .iter()
                .copied()
                .filter(|o| typed_value(doc, *o, "Socket").as_ref() == Some(v))
                .collect();
            if c.is_empty() && d.names_define_sockets {
                c = candidates
                    .iter()
                    .copied()
                    .filter(|o| doc.get(*o).is_some_and(|x| cm::name(x) == v))
                    .collect();
            }
            nearest(c)
        });
        if let (Some(v), None) = (&plug, by_plug) {
            s.messages.push(format!(
                "{}: no component has the socket {v}",
                cm::absolute_name(doc, *m)
            ));
        }
        match by_plug.or_else(|| nearest(candidates)) {
            Some(p) => s.attach(*m, p),
            None => s.roots.push(*m),
        }
    }
    let rank = |id: &ObjectId| {
        let sort = match cc::value(doc, *id, SORT_ORDER) {
            Ok(Datum::Int(i)) => i64::from(i),
            _ => 0,
        };
        (
            sort,
            order.iter().position(|x| x == id).unwrap_or(usize::MAX),
        )
    };
    s.sort_by_key(rank);
    s
}

/// The components `structure` could not put where their plug asks (ECA-032: the structure
/// generator's debug output), with the reason: the level of the component with that socket
/// does not hold theirs, or it lies below them.
pub fn rejected(doc: &Document, s: &Structure, d: &Discipline) -> Vec<String> {
    let class = |id: ObjectId| {
        doc.get(id)
            .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
    };
    let all = s.all();
    let mut out = Vec::new();
    for m in &all {
        let Some(plug) = typed_value(doc, *m, "Plug").filter(|v| !v.is_empty()) else {
            continue;
        };
        for o in all.iter().filter(|o| *o != m && s.parent(*m) != Some(**o)) {
            let named = d.names_define_sockets && doc.get(*o).is_some_and(|x| cm::name(x) == plug);
            if !named && typed_value(doc, *o, "Socket").as_ref() != Some(&plug) {
                continue;
            }
            let reason = match (class(*o), class(*m)) {
                (Some(oc), Some(mc)) if !holds(doc, oc, mc, &d.top) => {
                    "its level may not hold this one"
                }
                _ if s.is_below(*o, *m) => "it would become its own ancestor",
                _ => "another one with this socket is nearer",
            };
            out.push(format!(
                "{} not below {}: {reason}",
                cm::absolute_name(doc, *m),
                cm::absolute_name(doc, *o)
            ));
        }
    }
    out
}

/// One file the generator writes, relative to the discipline's output folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: PathBuf,
    /// A file passed through may be no text (a picture beside a page).
    pub content: Vec<u8>,
}

impl File {
    pub fn text(&self) -> std::borrow::Cow<'_, str> {
        String::from_utf8_lossy(&self.content)
    }
}

/// What generating a discipline's code gives (ECM-035, ECM-038).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Generated {
    pub folders: Vec<PathBuf>,
    pub files: Vec<File>,
    /// Problems that do not stop the rest: a missing resource, a formula error.
    pub messages: Vec<String>,
}

/// Reads the resource of the class given, by the path it names.
pub type Read<'r> = dyn FnMut(ObjectId, &str) -> Result<Vec<u8>, String> + 'r;

/// The generator of one structure: templates compiled once per resource (ADR-0180).
struct Generator<'r> {
    read: &'r mut Read<'r>,
    parser: Parser,
    /// The parameter naming folders and files, empty for the component's name (ECM-035).
    name_parameter: String,
    compiled: HashMap<ObjectId, std::rc::Rc<crate::config_text::Template>>,
    /// The file each component's text went into.
    placed: HashMap<ObjectId, PathBuf>,
}

/// The class giving component `id` its resource, with the path it names.
fn resource(doc: &Document, id: ObjectId) -> Option<(ObjectId, String)> {
    let c = cc::class_named(doc, doc.get(id)?.text(cc::OF_KEY))?;
    cc::ancestors(doc, c).into_iter().find_map(|a| {
        let r = a.text(crate::config_discipline::RESOURCE_KEY).trim();
        (!r.is_empty()).then(|| (a.id, r.to_string()))
    })
}

/// `name` as one part of a path: what separates folders or is refused by a file system
/// becomes `_`.
fn file_name(name: &str) -> String {
    let t: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || r#"/\:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    if t.chars().all(|c| c == '.') {
        "_".repeat(t.len().max(1))
    } else {
        t
    }
}

impl Generator<'_> {
    /// The text of component `id`: its resource with the parameter sequences replaced by
    /// its values, then run as a template whose `content` is a child's text.
    fn expand(
        &mut self,
        ctx: &mut Context<'_>,
        id: ObjectId,
        file: &std::path::Path,
    ) -> Result<String, String> {
        let doc = ctx.doc;
        let label = cm::absolute_name(doc, id);
        let (class, path) =
            resource(doc, id).ok_or_else(|| format!("{label}: its class references no file"))?;
        self.placed.insert(id, file.to_path_buf());
        if !self.compiled.contains_key(&class) {
            let raw = (self.read)(class, &path).map_err(|e| format!("{label}: {e}"))?;
            let raw = String::from_utf8(raw).map_err(|_| format!("{path} is no text"))?;
            let t = crate::config_text::compile(&raw).map_err(|e| format!("{path}: {e}"))?;
            self.compiled.insert(class, std::rc::Rc::new(t));
        }
        let template = std::rc::Rc::clone(&self.compiled[&class]);
        let text =
            template.render_with(ctx, id, &mut |ctx, child| self.expand(ctx, child, file))?;
        // ECM-036: the sequences take the component's values.
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        for s in sequences(&text, &self.parser) {
            out.push_str(&text[at..s.start]);
            let v = ctx
                .parameter(id, &s.name)
                .map_err(|e| format!("{label}.{}: {e}", s.name))?;
            out.push_str(&crate::config_discipline::text_of(doc, &v));
            at = s.end;
        }
        out.push_str(&text[at..]);
        Ok(out)
    }

    /// The name of component `id` in the output, without an extension: the value of the name
    /// parameter when it has one that is not empty (ECM-035).
    fn named(&self, ctx: &mut Context<'_>, id: ObjectId) -> Result<Option<String>, String> {
        let doc = ctx.doc;
        let p = self.name_parameter.trim();
        let has = !p.is_empty()
            && doc
                .get(id)
                .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
                .is_some_and(|c| cc::parameters(doc, c).iter().any(|x| cm::name(x) == p));
        if !has {
            return Ok(None);
        }
        let v = ctx
            .parameter(id, p)
            .map_err(|e| format!("{}.{p}: {e}", cm::absolute_name(doc, id)))?;
        Ok(Some(crate::config_discipline::text_of(doc, &v)).filter(|t| !t.trim().is_empty()))
    }

    /// The output of component `id` and those below it, into folder `dir`.
    fn write(
        &mut self,
        ctx: &mut Context<'_>,
        s: &Structure,
        id: ObjectId,
        dir: &std::path::Path,
        out: &mut Generated,
    ) {
        let doc = ctx.doc;
        let Some(c) = doc
            .get(id)
            .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
        else {
            return;
        };
        let given = match self.named(ctx, id) {
            Ok(n) => n,
            Err(e) => {
                out.messages.push(e);
                None
            }
        };
        let name = || {
            file_name(
                given
                    .as_deref()
                    .unwrap_or_else(|| doc.get(id).map(cm::name).unwrap_or_default()),
            )
        };
        let (class, path) = resource(doc, id).unwrap_or((c.id, String::new()));
        // The model may come from another system: both separators part folders.
        let file = path.rsplit(['/', '\\']).next().unwrap_or_default();
        let extension = std::path::Path::new(file)
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        let (path, content) = match output_of(doc, c) {
            Output::Folder => {
                let sub = dir.join(name());
                out.folders.push(sub.clone());
                for k in s.children(id) {
                    self.write(ctx, s, *k, &sub, out);
                }
                return;
            }
            Output::File => {
                let to = if given.is_some() || file.is_empty() {
                    dir.join(format!("{}{extension}", name()))
                } else {
                    dir.join(file)
                };
                self.placed.insert(id, to.clone());
                let content = (self.read)(class, &path)
                    .map_err(|e| format!("{}: {e}", cm::absolute_name(doc, id)));
                (to, content)
            }
            Output::Template => {
                let to = dir.join(format!("{}{extension}", name()));
                let text = self.expand(ctx, id, &to).map(String::into_bytes);
                (to, text)
            }
            // A fragment's text goes into the template that loops over it.
            Output::Fragment => {
                if s.parent(id).is_none() {
                    out.messages.push(format!(
                        "{}: a fragment needs a template file above it",
                        cm::absolute_name(doc, id)
                    ));
                }
                return;
            }
        };
        match content {
            Ok(_) if out.files.iter().any(|f| f.path == path) => out.messages.push(format!(
                "{}: another component writes {} already",
                cm::absolute_name(doc, id),
                path.display()
            )),
            Ok(content) => out.files.push(File { path, content }),
            Err(e) => out.messages.push(e),
        }
    }
}

/// Marks around a component's id where a link to it goes (ECM-037): characters no document
/// uses, replaced once every file's place is known.
const LINK: (char, char) = ('\u{E0F0}', '\u{E0F1}');

/// The text `link()` gives in a template (ECM-037): replaced by the way from the file it
/// stands in to the place of component `c`.
pub fn link_mark(c: ObjectId) -> String {
    format!("{}{c}{}", LINK.0, LINK.1)
}

/// The anchor of component `c` in a document: its absolute name in letters every format
/// takes for one.
pub fn anchor(doc: &Document, c: ObjectId) -> String {
    cm::absolute_name(doc, c)
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect()
}

/// The way from file `from` to file `to`, both relative to the same folder, as a link writes
/// it; empty when they are one.
fn way(from: &std::path::Path, to: &std::path::Path) -> String {
    if from == to {
        return String::new();
    }
    let parts = |p: &std::path::Path| -> Vec<String> {
        p.iter().map(|x| x.to_string_lossy().into_owned()).collect()
    };
    let (f, t) = (parts(from), parts(to));
    let common = f
        .iter()
        .zip(&t)
        .take(f.len().saturating_sub(1))
        .take_while(|(a, b)| a == b)
        .count();
    let up = f.len().saturating_sub(1) - common;
    std::iter::repeat_n("..".to_string(), up)
        .chain(t[common..].iter().map(|p| {
            // What ends a path in a link, or is no part of one.
            p.replace('%', "%25")
                .replace(' ', "%20")
                .replace('#', "%23")
                .replace('?', "%3F")
        }))
        .collect::<Vec<_>>()
        .join("/")
}

/// The links of `out` resolved: to a component of the discipline, or to the first one
/// belonging to a mechatronic component.
fn resolve_links(
    doc: &Document,
    s: &Structure,
    placed: &HashMap<ObjectId, PathBuf>,
    single: bool,
    out: &mut Generated,
) {
    let target = |c: ObjectId| {
        let own = |c: ObjectId| placed.get(&c).map(|p| (c, p.clone()));
        own(c).or_else(|| {
            s.all()
                .into_iter()
                .filter(|m| cc::parent_component(doc, *m) == Some(c))
                .find_map(own)
        })
    };
    for f in &mut out.files {
        let Ok(text) = std::str::from_utf8(&f.content) else {
            continue;
        };
        if !text.contains(LINK.0) {
            continue;
        }
        let mut done = String::with_capacity(text.len());
        for (k, piece) in text.split(LINK.0).enumerate() {
            let Some((id, rest)) = (k > 0).then(|| piece.split_once(LINK.1)).flatten() else {
                done.push_str(piece);
                continue;
            };
            match ObjectId::parse(id).and_then(|c| {
                target(c).ok_or(c).map_or_else(
                    |c| {
                        out.messages.push(format!(
                            "{}: no document holds {}, which it links to",
                            f.path.display(),
                            cm::absolute_name(doc, c)
                        ));
                        None
                    },
                    Some,
                )
            }) {
                Some((c, to)) => {
                    if !single {
                        done.push_str(&way(&f.path, &to));
                    }
                    done.push('#');
                    done.push_str(&anchor(doc, c));
                }
                None => done.push('#'),
            }
            done.push_str(rest);
        }
        f.content = done.into_bytes();
    }
}

/// The files of structure `s` (ECM-035): each root written into the discipline's folder;
/// `read` gives a class's resource, `ctx` evaluates the formulas (with `s` as its discipline
/// structure), and folders and files are named by the parameter `name_parameter` where a
/// component has it. With one file for all, its name is the discipline's.
pub fn generate<'r>(
    ctx: &mut Context<'_>,
    s: &Structure,
    d: &Discipline,
    name_parameter: &str,
    read: &'r mut Read<'r>,
) -> Generated {
    let mut g = Generator {
        read,
        parser: d.parser.clone(),
        name_parameter: name_parameter.to_string(),
        compiled: HashMap::new(),
        placed: HashMap::new(),
    };
    let mut out = Generated {
        messages: s.messages.clone(),
        ..Generated::default()
    };
    for r in &s.roots {
        g.write(ctx, s, *r, std::path::Path::new(""), &mut out);
    }
    resolve_links(ctx.doc, s, &g.placed, d.single_file, &mut out);
    if d.single_file && !out.files.is_empty() {
        let extension = out.files[0]
            .path
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        let mut content = Vec::new();
        for f in &out.files {
            if content.last().is_some_and(|b| *b != b'\n') {
                content.push(b'\n');
            }
            content.extend(&f.content);
        }
        out.folders.clear();
        out.files = vec![File {
            path: format!("{}{extension}", file_name(&d.name)).into(),
            content,
        }];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_model::AssemblyKind;

    struct M {
        doc: Document,
        lib: ObjectId,
    }

    impl M {
        fn new() -> M {
            let mut doc = Document::new();
            doc.insert(cm::new_model());
            let (lib, cs) = cm::add_assembly(
                &doc,
                AssemblyKind::Library,
                "L",
                &[
                    "Base".into(),
                    LIBRARY.into(),
                    crate::config_plc::LIBRARY.into(),
                ],
            )
            .unwrap();
            apply_raw(&mut doc, cs);
            M { doc, lib }
        }

        fn apply(&mut self, cs: Vec<Change>) {
            apply_raw(&mut self.doc, cs);
        }

        /// Class `n` deriving `sup`, a level permitting `permitted`.
        fn class(&mut self, n: &str, sup: &str, permitted: &[&str], top: bool) -> ObjectId {
            let (id, c) = cc::add_class(&self.doc, self.lib, n, sup, &[]).unwrap();
            self.apply(vec![c]);
            let p: Vec<String> = permitted.iter().map(|x| (*x).to_string()).collect();
            self.apply(cc::set_levels(id, &p, top));
            id
        }

        fn text(&mut self, n: &str, out: Output, resource: &str, permitted: &[&str]) -> ObjectId {
            let id = self.class(n, "L.ReportComponent", permitted, false);
            self.apply(vec![
                set_output(id, out),
                crate::config_discipline::set_resource(id, resource),
            ]);
            id
        }

        fn param(&mut self, c: ObjectId, n: &str, ty: &str, f: &str) {
            let (_, ch) = cc::add_parameter(&self.doc, c, n, ty, "", f).unwrap();
            self.apply(vec![ch]);
        }

        fn install(&mut self, c: ObjectId, n: &str, of: &str, values: &[(&str, &str)]) {
            let (id, ch) = cc::add_installed(&self.doc, c, n, of).unwrap();
            self.apply(vec![ch]);
            for (p, v) in values.iter().filter(|(_, v)| !v.is_empty()) {
                let ch = cc::set_installed_value(&self.doc, id, p, v).unwrap();
                self.apply(vec![ch]);
            }
        }

        fn project(&mut self) -> ObjectId {
            let (p, cs) =
                cm::add_assembly(&self.doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
            self.apply(cs);
            cm::mechatronic_root_of(&self.doc, p).unwrap()
        }

        fn instance(&mut self, parent: ObjectId, of: &str, n: &str) -> ObjectId {
            let (id, cs) =
                crate::config_project::create_instance(&self.doc, of, parent, n, None, false)
                    .unwrap();
            self.apply(cs);
            id
        }
    }

    fn resources(files: &[(&str, &str)]) -> impl FnMut(ObjectId, &str) -> Result<Vec<u8>, String> {
        let map: HashMap<String, String> = files
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        move |_, r: &str| {
            map.get(r)
                .map(|t| t.clone().into_bytes())
                .ok_or_else(|| format!("{r}: no such file"))
        }
    }

    fn run(doc: &Document, root: ObjectId, name: &str, files: &[(&str, &str)]) -> Generated {
        let d = discipline(doc, name).unwrap();
        let s = structure(doc, root, &d);
        let mut ctx = Context::new(doc).in_structure(&s);
        generate(&mut ctx, &s, &d, "Label", &mut resources(files))
    }

    #[test]
    fn a_new_text_discipline_has_its_objects_named_after_it() {
        // ECM-037 AC: discipline "Report" creates all its objects with the name embedded.
        let mut m = M::new();
        let cs = create(&m.doc, m.lib, "Report", false).unwrap();
        m.apply(cs);
        let named = |n: &str| crate::config_action::named(&m.doc, n).map(|o| o.class.clone());
        assert_eq!(named("L.Report").as_deref(), Some(DISCIPLINE_CLASS));
        assert_eq!(named("L.ReportParser").as_deref(), Some(PARSER_CLASS));
        assert_eq!(named("L.ReportComponent").as_deref(), Some(cc::CLASS_CLASS));
        assert_eq!(named("L.ReportRoot").as_deref(), Some(cc::CLASS_CLASS));
        for a in ["GenerateStructure", "GenerateCode", "GenerateAndOpen"] {
            assert_eq!(
                named(&format!("L.Report{a}")).as_deref(),
                Some(crate::config_action::ACTION_CLASS)
            );
        }
        for (suffix, native) in COMMANDS {
            let c =
                crate::config_method::command_named(&m.doc, &format!("L.Report{suffix}Command"))
                    .unwrap();
            let e = crate::config_method::command_method(&m.doc, c.id).unwrap();
            assert_eq!(e.text(crate::config_method::NATIVE_KEY), native);
        }
        let top = cc::class_named(&m.doc, "L.ReportComponent").unwrap();
        assert!(
            !cc::instantiable(top),
            "the top-level component is abstract"
        );
        assert!(cc::is_a(&m.doc, top, MODULE));
        let d = discipline(&m.doc, "Report").unwrap();
        assert_eq!(
            (d.top.as_str(), &d.parser),
            ("L.ReportComponent", &Parser::default())
        );
        assert!(
            create(&m.doc, m.lib, "Report", false).is_err(),
            "a second one"
        );
        // ECM-035: the library imports the text system library.
        let (other, cs) =
            cm::add_assembly(&m.doc, AssemblyKind::Library, "O", &["Base".into()]).unwrap();
        m.apply(cs);
        assert!(
            create(&m.doc, other, "Doc", false)
                .unwrap_err()
                .contains(LIBRARY)
        );
    }

    #[test]
    fn parameter_sequences_create_missing_parameters() {
        // ECM-036 AC: `#{Integer:N=3}` creates Integer N with default 3.
        let mut m = M::new();
        let cs = create(&m.doc, m.lib, "Report", false).unwrap();
        m.apply(cs);
        let line = m.text("Line", Output::Fragment, "line.txt", &[]);
        m.param(line, "Existing", "Integer", "7");
        let text = "#{Integer:N=3} #{String:Location='St01Insert'//Installation site} #{Plain} \
                    #{Existing=1} #{Integer:N=4} #{not a name}";
        let s = sequences(text, &Parser::default());
        assert_eq!(s.len(), 5, "{s:?}");
        assert_eq!(&text[s[0].start..s[0].end], "#{Integer:N=3}");
        assert_eq!(s[1].comment.as_deref(), Some("Installation site"));
        let cs = crate::config_resource::parameters_from_text(
            &m.doc,
            line,
            text,
            &Parser::default(),
            false,
            &Default::default(),
        )
        .unwrap();
        let new = cs.iter().filter(|c| matches!(c, Change::Insert(_)));
        assert_eq!(new.count(), 3, "N once, Location, Plain; Existing kept");
        m.apply(cs);
        let c = cc::class_named(&m.doc, "L.Line").unwrap();
        let p = |n: &str| {
            let p = cc::parameters(&m.doc, c)
                .into_iter()
                .find(|p| cm::name(p) == n)
                .unwrap();
            (
                cc::param_type(&m.doc, p),
                p.text(cc::FORMULA_KEY).to_string(),
            )
        };
        assert_eq!(p("N"), ("Integer".to_string(), "3".to_string()));
        assert_eq!(
            p("Location"),
            ("String".to_string(), "St01Insert".to_string())
        );
        assert_eq!(p("Plain"), ("String".to_string(), String::new()));
        assert_eq!(p("Existing"), ("Integer".to_string(), "7".to_string()));
        // Another parser's tokens.
        let other = Parser {
            start: "$[".into(),
            end: "]".into(),
            ..Parser::default()
        };
        assert_eq!(sequences("a $[Integer:K=2] #{N}", &other)[0].name, "K");
    }

    /// The tutorial's text list (ECT-019 to ECT-021): a folder holding the body, chapters
    /// with sockets, lines with plugs in valves and sensors.
    fn tutorial(plugs: bool) -> (Document, ObjectId) {
        let mut m = M::new();
        let cs = create(&m.doc, m.lib, "Report", false).unwrap();
        m.apply(cs);
        let out = m.class("Bundle", "L.ReportComponent", &["Body"], true);
        m.apply(vec![set_output(out, Output::Folder)]);
        let body = m.text("Body", Output::Template, "body.txt", &["Chapter"]);
        m.param(body, "Title", "String", "Feeder");
        let chapter = m.text("Chapter", Output::Fragment, "chapter.txt", &["Line"]);
        m.param(chapter, "Heading", "String", "");
        m.param(chapter, "Socket", "Socket", "");
        let line = m.text("Line", Output::Fragment, "line.txt", &[]);
        m.param(line, "Plug", "Plug", "");
        m.param(line, "Descriptor", "String", "=mc.name");
        let feeder = m.class("Feeder", cc::MECHATRONIC, &["Valve", "Sensor"], true);
        let valve = m.class("Valve", cc::MECHATRONIC, &[], false);
        let sensor = m.class("Sensor", cc::MECHATRONIC, &[], false);
        m.install(feeder, "Out", "L.Bundle", &[]);
        m.install(feeder, "Doc", "L.Body", &[]);
        for (n, socket) in [("Actuators", "A"), ("Sensors", "S")] {
            let socket = if plugs { socket } else { "" };
            m.install(
                feeder,
                n,
                "L.Chapter",
                &[("Heading", n), ("Socket", socket)],
            );
        }
        let plug = |p: &str| if plugs { p.to_string() } else { String::new() };
        m.install(valve, "Line", "L.Line", &[("Plug", &plug("A"))]);
        m.install(sensor, "Line", "L.Line", &[("Plug", &plug("S"))]);
        let root = m.project();
        let f = m.instance(root, "L.Feeder", "F");
        for (of, n) in [("L.Valve", "V1"), ("L.Sensor", "B1"), ("L.Valve", "V2")] {
            m.instance(f, of, n);
        }
        (m.doc, root)
    }

    /// The worked examples' parts list (T11.63): a list of the components' names.
    const PARTS: &[(&str, &str)] = &[
        (
            "parts.txt",
            "Parts\n(*{LOOP:dos}*)(*{content}*)(*{END_LOOP}*)",
        ),
        ("part.txt", "- #{Descriptor}\n"),
    ];

    /// The worked examples' PLC sources (T11.63): a station block calling one block per
    /// function block instance.
    const STATION_SRC: &str = "FUNCTION_BLOCK \"Station\"\nBEGIN\n(*{LOOP:dos}*)(*{content}*)(*{END_LOOP}*)END_FUNCTION_BLOCK\n";

    /// A model with a parts list discipline (`Report`: bundle, list `Parts`, line `Part`) and a
    /// PLC discipline (`Prog`: `Station` template), for the worked examples (T11.63).
    fn worked_example() -> M {
        let mut m = M::new();
        let cs = create(&m.doc, m.lib, "Report", false).unwrap();
        m.apply(cs);
        let cs = create(&m.doc, m.lib, "Prog", true).unwrap();
        m.apply(cs);
        let out = m.class("Bundle", "L.ReportComponent", &["Parts"], true);
        m.apply(vec![set_output(out, Output::Folder)]);
        m.text("Parts", Output::Template, "parts.txt", &["Part"]);
        let part = m.text("Part", Output::Fragment, "part.txt", &[]);
        m.param(part, "Descriptor", "String", "=mc.name");
        let station = m.class("Station", "L.ProgComponent", &[], true);
        m.apply(vec![
            set_output(station, Output::Template),
            crate::config_discipline::set_resource(station, "station.scl"),
        ]);
        m
    }

    /// A PLC function block class `n` of the worked examples calling block `fb` by its
    /// instance's name.
    fn plc_block(m: &mut M, n: &str, fb: &str) -> (String, String) {
        let c = m.class(n, "L.ProgComponent", &[], false);
        let file = format!("{n}.scl");
        let src = format!("CALL \"{fb}\",\"M8B_Name_M8E\"();\n");
        let d = discipline(&m.doc, "Prog").unwrap();
        m.apply(vec![
            set_output(c, Output::Fragment),
            crate::config_discipline::set_resource(c, &file),
        ]);
        let cs = crate::config_resource::parameters_from_text(
            &m.doc,
            c,
            &src,
            &d.parser,
            true,
            &Default::default(),
        )
        .unwrap();
        m.apply(cs);
        (file, src)
    }

    fn texts(g: &Generated) -> String {
        g.files.iter().map(|f| f.text().into_owned()).collect()
    }

    #[test]
    fn scenario_a_gripper_returning_via_valve_lists_and_calls_its_valve() {
        // ECC-004 AC (T11.63): the gripper with "return via valve" true gives valve entries in
        // the parts list and the PLC output, none when false; the schematic is checked in
        // config_generate_ui's scenario.
        let mut m = worked_example();
        let (valve_file, valve_src) = plc_block(&mut m, "ValveBlock", "Valve");
        let (jaw_file, jaw_src) = plc_block(&mut m, "JawBlock", "Jaw");
        let station = crate::config_action::named(&m.doc, "L.Station").unwrap().id;
        m.apply(cc::set_levels(
            station,
            &["JawBlock".into(), "ValveBlock".into()],
            true,
        ));
        let gripper = m.class("Gripper", cc::MECHATRONIC, &["Jaw", "Valve"], true);
        let jaw = m.class("Jaw", cc::MECHATRONIC, &[], false);
        let valve = m.class("Valve", cc::MECHATRONIC, &[], false);
        m.param(gripper, "ReturnViaValve", "Boolean", "false");
        m.install(gripper, "Out", "L.Bundle", &[]);
        m.install(gripper, "List", "L.Parts", &[]);
        m.install(gripper, "Main", "L.Station", &[]);
        for (c, fb) in [(jaw, "JawBlock"), (valve, "ValveBlock")] {
            m.install(c, "Part", "L.Part", &[]);
            m.install(
                c,
                "Fb",
                &format!("L.{fb}"),
                &[("Name", &format!("{}Fb", cm::name(m.doc.get(c).unwrap())))],
            );
        }
        m.install(gripper, "Jaw", "L.Jaw", &[]);
        let (rv, c) = cc::add_installed(&m.doc, gripper, "ReturnValve", "L.Valve").unwrap();
        m.apply(vec![c]);
        let c = cc::set_disabler(&m.doc, rv, "=not mc.$ReturnViaValve").unwrap();
        m.apply(vec![c]);
        let root = m.project();
        let g1 = m.instance(root, "L.Gripper", "G1");
        let files: Vec<(&str, &str)> = PARTS
            .iter()
            .copied()
            .chain([
                ("station.scl", STATION_SRC),
                (valve_file.as_str(), valve_src.as_str()),
                (jaw_file.as_str(), jaw_src.as_str()),
            ])
            .collect();
        let outputs = |doc: &Document| {
            let parts = run(doc, root, "Report", &files);
            let plc = run(doc, root, "Prog", &files);
            assert!(
                parts.messages.is_empty() && plc.messages.is_empty(),
                "{:?} {:?}",
                parts.messages,
                plc.messages
            );
            (texts(&parts), texts(&plc))
        };
        let (parts, plc) = outputs(&m.doc);
        assert_eq!(parts, "Parts\n- Jaw\n");
        assert!(
            plc.contains("CALL \"Jaw\",\"JawFb\"") && !plc.contains("Valve"),
            "{plc}"
        );
        let c = cc::set_value(&m.doc, g1, "ReturnViaValve", &Datum::Bool(true)).unwrap();
        m.apply(vec![c]);
        let (parts, plc) = outputs(&m.doc);
        assert_eq!(parts, "Parts\n- Jaw\n- ReturnValve\n");
        assert!(plc.contains("CALL \"Valve\",\"ValveFb\"();"), "{plc}");
    }

    /// A new project `name` of the worked examples' model; its mechatronic root.
    fn fresh_project(m: &mut M, name: &str) -> ObjectId {
        let (p, cs) = cm::add_assembly(&m.doc, AssemblyKind::Project, name, &["L".into()]).unwrap();
        m.apply(cs);
        cm::mechatronic_root_of(&m.doc, p).unwrap()
    }

    #[test]
    fn scenario_two_components_differing_in_angle_merge_into_one() {
        // ECC-019 AC (T11.63): generalization. Two sensor components differing only in their
        // mounting angle become one with an angle parameter, and both configurations generate
        // the original outputs.
        let mut m = worked_example();
        let parts = crate::config_action::named(&m.doc, "L.Parts").unwrap().id;
        m.apply(cc::set_levels(
            parts,
            &["Part".into(), "Mount".into()],
            true,
        ));
        let mount = m.text("Mount", Output::Fragment, "mount.txt", &[]);
        m.param(mount, "Descriptor", "String", "=mc.name");
        m.param(mount, "Angle", "Integer", "0");
        let files: Vec<(&str, &str)> = PARTS
            .iter()
            .copied()
            .chain([("mount.txt", "- #{Descriptor} at #{Angle} degrees\n")])
            .collect();
        let station = m.class(
            "Station2",
            cc::MECHATRONIC,
            &["SensorLeft", "SensorRight", "Sensor"],
            true,
        );
        m.install(station, "Out", "L.Bundle", &[]);
        m.install(station, "List", "L.Parts", &[]);
        // Before: one class per angle.
        for (n, angle) in [("SensorLeft", "0"), ("SensorRight", "90")] {
            let c = m.class(n, cc::MECHATRONIC, &[], false);
            m.install(c, "Mount", "L.Mount", &[("Angle", angle)]);
        }
        let root = fresh_project(&mut m, "Before");
        let s = m.instance(root, "L.Station2", "St");
        m.instance(s, "L.SensorLeft", "B1");
        m.instance(s, "L.SensorRight", "B2");
        let before = texts(&run(&m.doc, root, "Report", &files));
        assert_eq!(before, "Parts\n- B1 at 0 degrees\n- B2 at 90 degrees\n");
        // After: one class, the angle a parameter its mount reads.
        let sensor = m.class("Sensor", cc::MECHATRONIC, &[], false);
        m.param(sensor, "Angle", "Integer", "0");
        m.install(sensor, "Mount", "L.Mount", &[("Angle", "=mc.$Angle")]);
        let root = fresh_project(&mut m, "After");
        let s = m.instance(root, "L.Station2", "St");
        m.instance(s, "L.Sensor", "B1");
        let b2 = m.instance(s, "L.Sensor", "B2");
        let c = cc::set_value(&m.doc, b2, "Angle", &Datum::Int(90)).unwrap();
        m.apply(vec![c]);
        assert_eq!(texts(&run(&m.doc, root, "Report", &files)), before);
    }

    #[test]
    fn scenario_a_power_supply_model_is_built_up_in_steps() {
        // ECC-020 AC (T11.63): the four build-up steps on a power-supply model, each without
        // migrating data, each varying the output as specified.
        let mut m = worked_example();
        let files = PARTS;
        let parts_of = |m: &M, root: ObjectId| texts(&run(&m.doc, root, "Report", files));
        // Start: nested mechatronic components with a few parameters.
        let supply = m.class("PowerSupply", cc::MECHATRONIC, &["Psu", "Fuse"], true);
        m.install(supply, "Out", "L.Bundle", &[]);
        m.install(supply, "List", "L.Parts", &[]);
        let psu = m.class("Psu", cc::MECHATRONIC, &[], false);
        let fuse = m.class("Fuse", cc::MECHATRONIC, &[], false);
        m.param(psu, "Voltage", "String", "24V");
        m.install(supply, "Psu1", "L.Psu", &[]);
        m.install(supply, "F1", "L.Fuse", &[]);
        let root = fresh_project(&mut m, "Start");
        m.instance(root, "L.PowerSupply", "PS");
        assert_eq!(
            parts_of(&m, root),
            "Parts\n",
            "no discipline components yet"
        );
        // Step 1, inherit: the shared parameter on a common component; the children derive.
        let common = m.class("Electrical", cc::MECHATRONIC, &[], false);
        m.param(common, "Rated", "String", "24V");
        for c in [psu, fuse] {
            let ch = cc::set_superclass(&m.doc, c, "L.Electrical").unwrap();
            m.apply(vec![ch]);
        }
        let root = fresh_project(&mut m, "Inherit");
        let ps = m.instance(root, "L.PowerSupply", "PS");
        let f1 = crate::config_action::named(&m.doc, "Inherit.PS.F1")
            .unwrap()
            .id;
        assert_eq!(
            cc::value(&m.doc, f1, "Rated").unwrap(),
            Datum::Str("24V".into())
        );
        assert!(
            cc::value(&m.doc, ps, "Rated").is_err(),
            "only the children derive it"
        );
        // Step 2, discipline components: the parts line installed once, in the common one.
        m.install(common, "Part", "L.Part", &[]);
        let root = fresh_project(&mut m, "Discipline");
        m.instance(root, "L.PowerSupply", "PS");
        assert_eq!(parts_of(&m, root), "Parts\n- F1\n- Psu1\n");
        // Step 3, switch on and off: a Boolean in the parent and a disabler on the child.
        m.param(supply, "WithFuse", "Boolean", "true");
        let f = crate::config_action::named(&m.doc, "L.PowerSupply.F1")
            .unwrap()
            .id;
        let c = cc::set_disabler(&m.doc, f, "=not mc.$WithFuse").unwrap();
        m.apply(vec![c]);
        let root = fresh_project(&mut m, "Switch");
        let ps = m.instance(root, "L.PowerSupply", "PS");
        assert_eq!(parts_of(&m, root), "Parts\n- F1\n- Psu1\n");
        let c = cc::set_value(&m.doc, ps, "WithFuse", &Datum::Bool(false)).unwrap();
        m.apply(vec![c]);
        assert_eq!(parts_of(&m, root), "Parts\n- Psu1\n");
        // Step 4, placeholders: the fixed supply unit becomes a placeholder of type Psu,
        // 0..1, filled on demand.
        let box_ = m.class("Cabinet", cc::MECHATRONIC, &["Psu"], true);
        m.install(box_, "Out", "L.Bundle", &[]);
        m.install(box_, "List", "L.Parts", &[]);
        let (_, c) = cc::add_placeholder(&m.doc, box_, "Supply", "L.Psu", "0..1").unwrap();
        m.apply(vec![c]);
        let root = fresh_project(&mut m, "Placeholder");
        let cab = m.instance(root, "L.Cabinet", "C");
        assert_eq!(parts_of(&m, root), "Parts\n", "empty until filled");
        let (_, cs) = cc::instantiate(&m.doc, cab, "L.Psu", "Psu1", Some("Supply")).unwrap();
        m.apply(cs);
        assert_eq!(parts_of(&m, root), "Parts\n- Psu1\n");
        assert!(
            cc::instantiate(&m.doc, cab, "L.Psu", "Psu2", Some("Supply")).is_err(),
            "0..1"
        );
    }

    const TUTORIAL: &[(&str, &str)] = &[
        (
            "body.txt",
            "(*[ the header ]*)Parts of #{Title}\n(*{LOOP:dos}*)(*{content}*)(*{END_LOOP}*)",
        ),
        (
            "chapter.txt",
            "== #{Heading} ==\n(*{LOOP:dos}*)(*{content}*)(*{END_LOOP}*)",
        ),
        (
            "line.txt",
            "(*{dc.dos.indexOf(this) + 1}*). #{Descriptor}\n",
        ),
    ];

    #[test]
    fn a_plc_discipline_writes_calls_instances_and_replace_parameters() {
        // ECC-015 AC: call and instance data for each enabled function block; ECF-044 AC:
        // `M8B_Name_M8E` becomes the configured `XAxis`; the sequences declare variable kinds.
        let mut m = M::new();
        let cs = create(&m.doc, m.lib, "Prog", true).unwrap();
        m.apply(cs);
        let d = discipline(&m.doc, "Prog").unwrap();
        assert!(d.plc);
        assert_eq!(d.parser.start, "M8B_");
        let station_src = "FUNCTION_BLOCK \"Station\"\n\
            (*[ M8B_Input Boolean:Auto=false_M8E ]*)\
            (*{InputVariableDeclaration}*)\n(*{LocalVariableDeclaration}*)\nBEGIN\n\
            (*{LOOP:dos}*)(*{Comment}*)\n(*{content}*)(*{END_LOOP}*)END_FUNCTION_BLOCK\n";
        let axis_src = "(*[ M8B_Input String:Release='KoRelease'//Release the axis_M8E ]*)\
            CALL \"Axis\",\"M8B_Name_M8E\"(Release:=\"KoRelease\");\n";
        let station = m.class("Station", "L.ProgComponent", &["Axis"], true);
        let axis = m.class("Axis", "L.ProgComponent", &[], false);
        for (c, out, r, src) in [
            (station, Output::Template, "station.scl", station_src),
            (axis, Output::Fragment, "axis.scl", axis_src),
        ] {
            m.apply(vec![
                set_output(c, out),
                crate::config_discipline::set_resource(c, r),
            ]);
            let cs = crate::config_resource::parameters_from_text(
                &m.doc,
                c,
                src,
                &d.parser,
                true,
                &Default::default(),
            )
            .unwrap();
            m.apply(cs);
        }
        m.apply(vec![Change::set(
            axis,
            cm::COMMENT_KEY,
            Value::Text("Moves an axis".into()),
        )]);
        let kind = |c: ObjectId, n: &str| {
            let class = m.doc.get(c).unwrap();
            cc::parameters(&m.doc, class)
                .into_iter()
                .find(|p| cm::name(p) == n)
                .and_then(crate::config_plc::kind_of)
        };
        use crate::config_plc::Kind;
        assert_eq!(kind(axis, "Release"), Some(Kind::Input));
        assert_eq!(kind(axis, "Name"), Some(Kind::Replace));
        assert_eq!(kind(station, "Auto"), Some(Kind::Input));
        let machine = m.class("Machine", cc::MECHATRONIC, &["XDrive", "YDrive"], true);
        m.install(machine, "Main", "L.Station", &[]);
        for (n, fb) in [("XDrive", "XAxis"), ("YDrive", "YAxis")] {
            let c = m.class(n, cc::MECHATRONIC, &[], false);
            m.install(c, fb, "L.Axis", &[("Name", fb)]);
        }
        let root = m.project();
        let mc = m.instance(root, "L.Machine", "M");
        m.instance(mc, "L.XDrive", "X");
        m.instance(mc, "L.YDrive", "Y");
        let g = run(
            &m.doc,
            root,
            "Prog",
            &[("station.scl", station_src), ("axis.scl", axis_src)],
        );
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        assert_eq!(g.files.len(), 1);
        assert_eq!(
            g.files[0].text(),
            "FUNCTION_BLOCK \"Station\"\n\
             VAR_INPUT\n  Auto : BOOL := FALSE;\nEND_VAR\n\
             VAR\n  XAxis : \"Axis\";\n  YAxis : \"Axis\";\nEND_VAR\n\
             BEGIN\n\
             //Moves an axis\nCALL \"Axis\",\"XAxis\"(Release:=\"KoRelease\");\n\
             //Moves an axis\nCALL \"Axis\",\"YAxis\"(Release:=\"KoRelease\");\n\
             END_FUNCTION_BLOCK\n"
        );
        // The Call method writes the same call; the Variables methods the lines alone.
        let x = crate::config_action::named(&m.doc, "P.M.X.XAxis")
            .unwrap()
            .id;
        let s = structure(&m.doc, root, &d);
        let mut ctx = Context::new(&m.doc).in_structure(&s);
        let call = crate::config_formula::parse("Call").unwrap();
        assert_eq!(
            ctx.eval(&call, x),
            Ok(Datum::Str(
                "CALL \"Axis\",\"XAxis\"(Release:=\"KoRelease\")".into()
            ))
        );
        let inputs = crate::config_formula::parse("InputVariables").unwrap();
        assert_eq!(
            ctx.eval(&inputs, x),
            Ok(Datum::Str(
                "  Release : STRING := \"KoRelease\"; // Release the axis".into()
            ))
        );
    }

    #[test]
    fn plugs_put_the_lines_into_their_chapters() {
        // ECT-021 AC, ECT-020 AC, ECM-035 AC: folder > template file > fragments gives one
        // folder with one file, the valves' lines in the first chapter and the sensor's in
        // the second, the values substituted.
        let (doc, root) = tutorial(true);
        let g = run(&doc, root, "Report", TUTORIAL);
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        assert_eq!(g.folders, [PathBuf::from("Out")]);
        assert_eq!(g.files.len(), 1);
        assert_eq!(g.files[0].path, PathBuf::from("Out/Doc.txt"));
        assert_eq!(
            g.files[0].text(),
            "Parts of Feeder\n== Actuators ==\n1. V1\n2. V2\n== Sensors ==\n1. B1\n"
        );
    }

    #[test]
    fn components_that_name_each_other_stay_in_the_structure() {
        // ECA-032: of two chapters that may hold each other and whose plugs ask for just
        // that, one becomes the parent; what was refused is explained.
        let mut m = M::new();
        let cs = create(&m.doc, m.lib, "Report", false).unwrap();
        m.apply(cs);
        let a = m.text("A", Output::Fragment, "a.txt", &["B"]);
        let b = m.text("B", Output::Fragment, "b.txt", &["A"]);
        for c in [a, b] {
            m.param(c, "Plug", "Plug", "");
            m.param(c, "Socket", "Socket", "");
        }
        let f = m.class("F", cc::MECHATRONIC, &[], true);
        m.install(f, "X", "L.A", &[("Plug", "1"), ("Socket", "2")]);
        m.install(f, "Y", "L.B", &[("Plug", "2"), ("Socket", "1")]);
        let root = m.project();
        m.instance(root, "L.F", "F");
        let d = discipline(&m.doc, "Report").unwrap();
        let s = structure(&m.doc, root, &d);
        assert_eq!(s.all().len(), 2, "neither is lost");
        assert_eq!(s.roots.len(), 1);
        let why = rejected(&m.doc, &s, &d);
        assert_eq!(why.len(), 1, "{why:?}");
        assert!(
            why[0].ends_with("it would become its own ancestor"),
            "{why:?}"
        );
        let shown = crate::config_discipline::plugs_and_sockets(&m.doc, root);
        assert_eq!(shown.len(), 4, "{shown:?}");
    }

    #[test]
    fn without_plugs_every_line_goes_into_the_first_chapter() {
        // ECT-020: the nearest chapter wins; equally near, the first.
        let (doc, root) = tutorial(false);
        let g = run(&doc, root, "Report", TUTORIAL);
        assert_eq!(
            g.files[0].text(),
            "Parts of Feeder\n== Actuators ==\n1. B1\n2. V1\n3. V2\n== Sensors ==\n"
        );
        // A plug no socket takes is a message, and the line still goes somewhere.
        let (mut doc, root) = tutorial(true);
        let v1 = crate::config_action::named(&doc, "P.F.V1.Line").unwrap().id;
        let c = cc::set_value(&doc, v1, "Plug", &Datum::Str("Z".into())).unwrap();
        apply_raw(&mut doc, vec![c]);
        let g = run(&doc, root, "Report", TUTORIAL);
        assert_eq!(g.messages.len(), 1, "{:?}", g.messages);
        assert!(g.files[0].text().contains("V1"));
        // A missing resource is a message.
        let g = run(&doc, root, "Report", &TUTORIAL[..1]);
        assert!(
            g.messages.iter().any(|m| m.contains("chapter.txt")),
            "{:?}",
            g.messages
        );
    }

    #[test]
    fn a_table_has_a_row_per_station() {
        // ECC-014 AC: two row components give an HTML table of two rows; ECM-018 AC: each
        // of three stations contributes its section to the one file.
        for stations in [2, 3] {
            let mut m = M::new();
            let cs = create(&m.doc, m.lib, "Report", false).unwrap();
            m.apply(cs);
            m.text("Table", Output::Template, "table.html", &["Row"]);
            let row = m.text("Row", Output::Fragment, "row.html", &[]);
            m.param(row, "Text", "String", "=mc.name");
            let plant = m.class("Plant", cc::MECHATRONIC, &["Station"], true);
            let station = m.class("Station", cc::MECHATRONIC, &[], false);
            m.install(plant, "Parts", "L.Table", &[]);
            m.install(station, "Row", "L.Row", &[]);
            let root = m.project();
            let p = m.instance(root, "L.Plant", "Plant");
            for k in 1..=stations {
                m.instance(p, "L.Station", &format!("S{k}"));
            }
            let g = run(
                &m.doc,
                root,
                "Report",
                &[
                    (
                        "table.html",
                        "<table>\n(*{LOOP:i|dos}*)<tr><td>(*{dos.indexOf(i) + 1}*)</td>(*{i.content}*)</tr>\n(*{END_LOOP}*)</table>\n",
                    ),
                    ("row.html", "<td>#{Text}</td>"),
                ],
            );
            assert!(g.messages.is_empty(), "{:?}", g.messages);
            assert_eq!(g.files[0].path, PathBuf::from("Parts.html"));
            let rows: String = (1..=stations)
                .map(|k| format!("<tr><td>{k}</td><td>S{k}</td></tr>\n"))
                .collect();
            assert_eq!(g.files[0].text(), format!("<table>\n{rows}</table>\n"));
        }
    }

    #[test]
    fn names_links_and_one_file_for_all() {
        // ECM-035: the name parameter names folders and files, a file passed through keeps
        // its extension and its bytes. ECM-037: links lead to the referenced component's
        // document, and one file can take all contents.
        let mut m = M::new();
        let cs = create(&m.doc, m.lib, "Site", false).unwrap();
        m.apply(cs);
        let folder = m.class("Dir", "L.SiteComponent", &["Page", "Picture"], true);
        m.apply(vec![set_output(folder, Output::Folder)]);
        m.param(folder, "Label", "String", "Station 1/A");
        let text = |m: &mut M, n: &str, out: Output, resource: &str, below: &[&str]| {
            let id = m.class(n, "L.SiteComponent", below, false);
            m.apply(vec![
                set_output(id, out),
                crate::config_discipline::set_resource(id, resource),
            ]);
            id
        };
        let page = text(&mut m, "Page", Output::Template, "page.html", &["Entry"]);
        m.param(page, "Text", "String", "");
        text(&mut m, "Entry", Output::Fragment, "entry.html", &[]);
        let picture = text(&mut m, "Picture", Output::File, "art/logo.png", &[]);
        m.param(picture, "Label", "String", "Sign");
        let valve = m.class("Valve", cc::MECHATRONIC, &[], true);
        m.install(valve, "Entry", "L.Entry", &[]);
        let machine = m.class("Machine", cc::MECHATRONIC, &["Valve"], true);
        m.install(machine, "Out", "L.Dir", &[]);
        m.install(
            machine,
            "Index",
            "L.Page",
            &[("Text", "=mc.mos('L.Valve').first.link()")],
        );
        m.install(machine, "Logo", "L.Picture", &[]);
        let root = m.project();
        let k = m.instance(root, "L.Machine", "M");
        m.instance(k, "L.Valve", "V1");
        let png: &[u8] = &[0x89, b'P', 0xff, 0];
        let files = |_: ObjectId, r: &str| match r {
            "page.html" => {
                Ok(b"<a href='#{Text}'>(*{LOOP:dos}*)(*{content}*)(*{END_LOOP}*)".to_vec())
            }
            "entry.html" => Ok(b"<p id='(*{anchor}*)'>".to_vec()),
            "art/logo.png" => Ok(png.to_vec()),
            r => Err(format!("{r}: no such file")),
        };
        let run = |doc: &Document| {
            let d = discipline(doc, "Site").unwrap();
            let s = structure(doc, root, &d);
            let mut ctx = Context::new(doc).in_structure(&s);
            generate(&mut ctx, &s, &d, "Label", &mut { files })
        };
        let g = run(&m.doc);
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        assert_eq!(g.folders, [PathBuf::from("Station 1_A")]);
        let of = |n: &str| {
            let p = PathBuf::from("Station 1_A").join(n);
            g.files.iter().find(|f| f.path == p).unwrap()
        };
        assert_eq!(of("Sign.png").content, png);
        assert_eq!(
            of("Index.html").text(),
            "<a href='#P-M-V1-Entry'><p id='P-M-V1-Entry'>"
        );
        let conf = discipline(&m.doc, "Site").unwrap().id;
        m.apply(vec![Change::set(conf, SINGLE_FILE_KEY, Value::Bool(true))]);
        let g = run(&m.doc);
        assert_eq!(g.files.len(), 1);
        assert!(g.folders.is_empty());
        assert_eq!(g.files[0].path.file_stem().unwrap(), "Site");

        let p = std::path::Path::new;
        assert_eq!(way(p("a/b.html"), p("a/c d.html")), "c%20d.html");
        assert_eq!(way(p("a/b.html"), p("c/d.html")), "../c/d.html");
        assert_eq!(way(p("b.html"), p("b.html")), "");
        assert_eq!(file_name(".."), "__");
    }

    #[test]
    fn a_discipline_creates_parameters_in_its_unit() {
        // ECM-036, ECM-037: the parameter unit takes the definitions.
        let mut m = M::new();
        let cs = create(&m.doc, m.lib, "Report", false).unwrap();
        m.apply(cs);
        let line = m.text("Line", Output::Fragment, "line.txt", &[]);
        let res = crate::config_resource::Resolution {
            discipline_unit: "L.TextParameters".into(),
            create_parameters: true,
            create_units: true,
            ..Default::default()
        };
        let cs = crate::config_resource::parameters_from_text(
            &m.doc,
            line,
            "#{Integer:N=3//Count}",
            &Parser::default(),
            false,
            &res,
        )
        .unwrap();
        m.apply(cs);
        assert!(crate::config_param_def::named(&m.doc, "L.TextParameters.N").is_some());
        let c = cc::class_named(&m.doc, "L.Line").unwrap();
        let p = cc::parameters(&m.doc, c)
            .into_iter()
            .find(|p| cm::name(p) == "N")
            .unwrap();
        assert_eq!(cc::param_type(&m.doc, p), "Integer");
        assert_eq!(p.text(cc::FORMULA_KEY), "3");
    }
}
