//! Reading IMX files (T11.29, ADR-0179; spec ECF-045 to ECF-048): the XML read with
//! `roxmltree`, `xi:include` elements replaced by the files they name, a template's
//! `<importFragment/>` by a fragment's content, the mapping's aliases by the real names, and
//! the result turned into `seized_core::config_imx`'s import tree.

use std::path::{Path, PathBuf};

use seized_core::config_imx::{Extensions, Imx, Mo, Parameter, Project, Value, ValueType};

const XINCLUDE: &str = "http://www.w3.org/2001/XInclude";

/// An element: its local name, its attributes, its child elements.
#[derive(Debug, Clone, PartialEq)]
struct El {
    name: String,
    /// The namespace URI, for `xi:include`.
    ns: Option<String>,
    attrs: Vec<(String, String)>,
    children: Vec<El>,
    /// Where it was read, for messages.
    line: u32,
}

impl El {
    fn attr(&self, k: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.as_str())
    }

    fn need(&self, k: &str) -> Result<&str, String> {
        self.attr(k)
            .ok_or_else(|| format!("line {}: <{}> needs {k}", self.line, self.name))
    }

    fn flag(&self, k: &str, default: bool) -> Result<bool, String> {
        match self.attr(k).map(str::trim) {
            None => Ok(default),
            Some("true") => Ok(true),
            Some("false") => Ok(false),
            Some(o) => Err(format!("line {}: {k} is true or false, not {o}", self.line)),
        }
    }

    fn kids<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a El> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }
}

fn convert(
    doc: &roxmltree::Document<'_>,
    n: roxmltree::Node<'_, '_>,
    depth: usize,
) -> Result<El, String> {
    seized_core::nesting::check_depth(depth)?;
    Ok(El {
        name: n.tag_name().name().to_string(),
        ns: n.tag_name().namespace().map(str::to_string),
        attrs: n
            .attributes()
            .map(|a| (a.name().to_string(), a.value().to_string()))
            .collect(),
        children: n
            .children()
            .filter(|c| c.is_element())
            .map(|c| convert(doc, c, depth + 1))
            .collect::<Result<_, _>>()?,
        line: doc.text_pos_at(n.range().start).row,
    })
}

/// The root element of the XML file `path`.
fn load(path: &Path) -> Result<El, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_el(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn parse_el(text: &str) -> Result<El, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    convert(&doc, doc.root_element(), 0)
}

/// `href` of an inclusion in the file in `dir`: relative to it, or a `file:///` URI.
fn resolve(dir: &Path, href: &str) -> PathBuf {
    match href.strip_prefix("file://") {
        Some(p) => PathBuf::from(p),
        None => dir.join(href),
    }
}

/// `el` with its inclusions replaced by the root elements of the files they name (ECF-048),
/// recursively; a file including itself is refused.
fn include(el: El, dir: &Path, chain: &mut Vec<PathBuf>) -> Result<El, String> {
    let mut children = Vec::with_capacity(el.children.len());
    for c in el.children {
        if c.name == "include" && c.ns.as_deref() == Some(XINCLUDE) {
            let path = resolve(dir, c.need("href")?);
            let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
            if chain.contains(&canonical) {
                return Err(format!("{} includes itself", path.display()));
            }
            chain.push(canonical);
            let inner = load(&path)?;
            let sub = path.parent().unwrap_or(dir).to_path_buf();
            children.push(include(inner, &sub, chain)?);
            chain.pop();
        } else {
            children.push(include(c, dir, chain)?);
        }
    }
    Ok(El { children, ..el })
}

/// `el` with `<importFragment/>` replaced by `fragment`'s elements; how many were replaced.
fn merge(el: El, fragment: &[El], count: &mut usize) -> El {
    let mut children = Vec::with_capacity(el.children.len());
    for c in el.children {
        if c.name == "importFragment" {
            *count += 1;
            children.extend(fragment.iter().cloned());
        } else {
            children.push(merge(c, fragment, count));
        }
    }
    El { children, ..el }
}

/// The aliases of `<mapping>`: library components and parameters.
#[derive(Default)]
struct Aliases {
    classes: Vec<(String, String)>,
    parameters: Vec<(String, String)>,
}

impl Aliases {
    fn class(&self, n: &str) -> String {
        self.classes
            .iter()
            .find(|(a, _)| a == n.trim())
            .map_or_else(|| n.trim().to_string(), |(_, r)| r.clone())
    }

    /// A parameter alias names its parameter by absolute name; the part after the last
    /// period is the parameter's name.
    fn parameter(&self, n: &str) -> String {
        let real = self
            .parameters
            .iter()
            .find(|(a, _)| a == n.trim())
            .map_or(n.trim(), |(_, r)| r.as_str());
        real.rsplit('.').next().unwrap_or(real).to_string()
    }
}

/// Reads IMX file `path` (ECF-045, ECF-048).
pub fn read(path: &Path) -> Result<Imx, String> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let root = include(load(path)?, dir, &mut Vec::new())?;
    build(&root)
}

/// Reads template `template` with its `<importFragment/>` replaced by fragment file
/// `fragment` (ECF-048): the fragment's root element, or the children of a root named
/// `fragment`.
pub fn read_with_fragment(template: &Path, fragment: &Path) -> Result<Imx, String> {
    let fdir = fragment.parent().unwrap_or(Path::new("."));
    let f = include(load(fragment)?, fdir, &mut Vec::new())?;
    with_fragment(template, f)
}

/// [`read_with_fragment`] with the fragment as XML text (T11.30: a transformation's
/// output).
pub fn read_with_fragment_text(template: &Path, fragment: &str) -> Result<Imx, String> {
    with_fragment(template, parse_el(fragment)?)
}

/// Fragment XML text alone as an import (T11.30): its elements in a project without a name
/// or libraries, for an import started on a project or component.
pub fn fragment_only(fragment: &str) -> Result<Imx, String> {
    let f = parse_el(fragment)?;
    let root = El {
        name: "imx".into(),
        ns: None,
        attrs: vec![("version".into(), "1.0".into())],
        children: vec![
            El {
                name: "mapping".into(),
                ns: None,
                attrs: Vec::new(),
                children: Vec::new(),
                line: 0,
            },
            El {
                name: "project".into(),
                ns: None,
                attrs: Vec::new(),
                children: content(f),
                line: 0,
            },
        ],
        line: 0,
    };
    build(&root)
}

/// A fragment's content: the children of a `<fragment>` root, else the root itself.
fn content(f: El) -> Vec<El> {
    if f.name == "fragment" {
        f.children
    } else {
        vec![f]
    }
}

fn with_fragment(template: &Path, f: El) -> Result<Imx, String> {
    let dir = template.parent().unwrap_or(Path::new("."));
    let root = include(load(template)?, dir, &mut Vec::new())?;
    let content = content(f);
    if content.iter().any(|c| has(c, "importFragment")) {
        return Err("A fragment holds no <importFragment/>".into());
    }
    let mut count = 0;
    let merged = merge(root, &content, &mut count);
    if count == 0 {
        return Err(format!(
            "{}: the template has no <importFragment/>",
            template.display()
        ));
    }
    build(&merged)
}

/// Whether XML text `text` is a whole IMX file (its root `<imx>`), not a fragment.
pub fn is_imx(text: &str) -> bool {
    roxmltree::Document::parse(text).is_ok_and(|d| d.root_element().tag_name().name() == "imx")
}

/// Reads IMX text `text`, inclusions relative to `dir`.
pub fn parse(text: &str, dir: &Path) -> Result<Imx, String> {
    let root = include(parse_el(text)?, dir, &mut Vec::new())?;
    build(&root)
}

fn has(el: &El, name: &str) -> bool {
    el.name == name || el.children.iter().any(|c| has(c, name))
}

fn build(root: &El) -> Result<Imx, String> {
    if root.name != "imx" {
        return Err(format!("The root element is <{}>, not <imx>", root.name));
    }
    root.need("version")?;
    let mappings: Vec<&El> = root.kids("mapping").collect();
    let [mapping] = mappings.as_slice() else {
        return Err(format!(
            "<imx> holds exactly one <mapping>, not {}",
            mappings.len()
        ));
    };
    let mut aliases = Aliases::default();
    for m in &mapping.children {
        let pair = (
            m.need("alias")?.to_string(),
            m.need("realName")?.to_string(),
        );
        match m.name.as_str() {
            "moTypeClass" => aliases.classes.push(pair),
            "parameterName" => aliases.parameters.push(pair),
            other => return Err(format!("line {}: <mapping> holds no <{other}>", m.line)),
        }
    }
    let mut imx = Imx::default();
    for p in root.kids("project") {
        let mut libraries = Vec::new();
        for l in p.kids("libraries") {
            for a in l.kids("add") {
                libraries.push(a.need("value")?.trim().to_string());
            }
        }
        imx.projects.push(Project {
            name: p.attr("name").unwrap_or_default().trim().to_string(),
            mroot: p.attr("mroot").map(|m| m.trim().to_string()),
            delete: p.flag("delete", false)?,
            libraries,
            parameters: p
                .kids("parameter")
                .map(|x| parameter(x, &aliases))
                .collect::<Result<_, _>>()?,
            mos: p
                .kids("mo")
                .map(|x| mo(x, &aliases))
                .collect::<Result<_, _>>()?,
        });
    }
    Ok(imx)
}

fn mo(el: &El, aliases: &Aliases) -> Result<Mo, String> {
    let ext = el.attr("calcExtensions").unwrap_or("off");
    Ok(Mo {
        name: el.need("name")?.trim().to_string(),
        type_class: aliases.class(el.need("typeClass")?),
        extensions: Extensions::of(ext).ok_or_else(|| {
            format!(
                "line {}: calcExtensions is off, oneLevel or allLevels, not {ext}",
                el.line
            )
        })?,
        parameters: el
            .kids("parameter")
            .map(|x| parameter(x, aliases))
            .collect::<Result<_, _>>()?,
        children: el
            .kids("mo")
            .map(|x| mo(x, aliases))
            .collect::<Result<_, _>>()?,
    })
}

fn value_type(el: &El) -> Result<ValueType, String> {
    let t = el.attr("type").unwrap_or("");
    ValueType::of(t).ok_or_else(|| format!("line {}: {t} is no value type", el.line))
}

fn parameter(el: &El, aliases: &Aliases) -> Result<Parameter, String> {
    let ty = value_type(el)?;
    let value = match (el.attr("value"), el.kids("value").next()) {
        (Some(v), _) => Some(Value::Scalar(ty, v.to_string())),
        (None, Some(v)) => Some(value(v)?),
        (None, None) => None,
    };
    Ok(Parameter {
        name: aliases.parameter(el.need("name")?),
        value,
    })
}

/// A `<value>`, `<key>` or `<add>`: a nested map or list, else a typed scalar.
fn value(el: &El) -> Result<Value, String> {
    if let Some(c) = el
        .children
        .iter()
        .find(|c| c.name == "hashMap" || c.name == "arrayList")
    {
        return collection(c);
    }
    Ok(Value::Scalar(
        value_type(el)?,
        el.need("value")?.to_string(),
    ))
}

fn collection(el: &El) -> Result<Value, String> {
    match el.name.as_str() {
        "hashMap" => {
            let mut pairs = Vec::new();
            for put in el.kids("put") {
                if put.attr("key").is_some() || put.attr("value").is_some() {
                    let s = |k: &str| {
                        Value::Scalar(ValueType::String, put.attr(k).unwrap_or("").into())
                    };
                    pairs.push((s("key"), s("value")));
                }
                // Several key and value children: each key with the value after it.
                let mut key = None;
                for c in &put.children {
                    match c.name.as_str() {
                        "key" => key = Some(value(c)?),
                        "value" => {
                            let k = key.take().ok_or_else(|| {
                                format!("line {}: a <value> in <put> follows its <key>", c.line)
                            })?;
                            pairs.push((k, value(c)?));
                        }
                        other => {
                            return Err(format!("line {}: <put> holds no <{other}>", c.line));
                        }
                    }
                }
            }
            Ok(Value::Map(pairs))
        }
        _ => Ok(Value::List(
            el.kids("add").map(value).collect::<Result<_, _>>()?,
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::command::apply_raw;
    use seized_core::config_component::{self as cc, Datum, MapKind};
    use seized_core::config_imx::{Target, apply};
    use seized_core::config_model::{self as cm, AssemblyKind};
    use seized_core::object::{Document, ObjectId};

    #[test]
    fn elements_nested_too_deep_are_refused() {
        let text = "<imx>".repeat(100_000) + &"</imx>".repeat(100_000);
        let e = parse(&text, Path::new("/nowhere")).unwrap_err();
        assert!(e.contains("Nested"), "{e}");
    }

    /// Library L: a Feeder (top) installing Insert, Move and Store, with an Inspect
    /// placeholder; Inspect has an extension point for an orientation inspector, which has
    /// one for an optical sensor. The feeder has an option Opt and a map Size.
    fn library() -> Document {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let class = |doc: &mut Document, n: &str, permitted: &[&str], top: bool| {
            let (id, c) = cc::add_class(doc, lib, n, cc::MECHATRONIC, &[]).unwrap();
            apply_raw(doc, vec![c]);
            let p: Vec<String> = permitted.iter().map(|x| (*x).to_string()).collect();
            apply_raw(doc, cc::set_levels(id, &p, top));
            id
        };
        let feeder = class(
            &mut doc,
            "Feeder",
            &["Insert", "Move", "Store", "Inspect"],
            true,
        );
        let inspect = class(&mut doc, "Inspect", &["OrientationInspector"], false);
        let orient = class(
            &mut doc,
            "OrientationInspector",
            &["PositionSensorOptical"],
            false,
        );
        for n in ["Insert", "Move", "Store", "PositionSensorOptical"] {
            class(&mut doc, n, &[], false);
        }
        for n in ["Insert", "Move", "Store"] {
            let (_, c) = cc::add_installed(&doc, feeder, n, &format!("L.{n}")).unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        let (_, c) = cc::add_placeholder(&doc, feeder, "Inspect", "L.Inspect", "0..1").unwrap();
        apply_raw(&mut doc, vec![c]);
        for (owner, n, ty) in [
            (inspect, "Orientation", "L.OrientationInspector"),
            (orient, "Sensor", "L.PositionSensorOptical"),
        ] {
            let (ph, c) = cc::add_placeholder(&doc, owner, n, ty, "0..1").unwrap();
            apply_raw(&mut doc, vec![c]);
            let cs = cc::set_placeholder_options(&doc, ph, true, "").unwrap();
            apply_raw(&mut doc, cs);
        }
        for (n, ty, f) in [("Opt", "Boolean", "false"), ("Size", "Map", "")] {
            let (_, c) = cc::add_parameter(&doc, feeder, n, ty, "", f).unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        doc
    }

    const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8"?>"#;

    fn imx(mapping: &str, body: &str) -> String {
        format!(
            r#"{HEAD}
<!-- a comment -->
<imx version="1.0" xmlns:xi="http://www.w3.org/2001/XInclude">
  {mapping}
  <project name="P" mroot="Plant">
    <libraries><add type="String" value="L"/></libraries>
    {body}
  </project>
</imx>"#
        )
    }

    fn run(doc: &Document, text: &str, target: Target<'_>) -> Document {
        let x = parse(text, Path::new(".")).unwrap();
        let a = apply(doc, &x, target).unwrap();
        assert!(a.messages.is_empty(), "{:?}", a.messages);
        let mut d = doc.clone();
        apply_raw(&mut d, a.changes);
        d
    }

    fn id(doc: &Document, name: &str) -> ObjectId {
        seized_core::config_action::named(doc, name)
            .unwrap_or_else(|| panic!("no {name}"))
            .id
    }

    /// The structure below project P as names and classes.
    fn tree(doc: &Document) -> Vec<(String, String)> {
        let p = cm::assemblies(doc, AssemblyKind::Project)[0].id;
        let root = cm::mechatronic_root_of(doc, p).unwrap();
        let mut v: Vec<(String, String)> = cc::structure(doc, root)
            .into_iter()
            .map(|i| {
                let o = doc.get(i).unwrap();
                (cm::absolute_name(doc, i), o.text(cc::OF_KEY).to_string())
            })
            .collect();
        v.sort();
        v
    }

    #[test]
    fn an_alias_imports_as_the_full_name_does() {
        // ECF-045 AC.
        let doc = library();
        let aliased = run(
            &doc,
            &imx(
                r#"<mapping><moTypeClass alias="Feeder" realName="L.Feeder"/>
                   <parameterName alias="Option" realName="L.Feeder.Opt"/></mapping>"#,
                r#"<mo name="F" typeClass="Feeder"><parameter name="Option" type="Boolean" value="true"/></mo>"#,
            ),
            Target::File,
        );
        let full = run(
            &doc,
            &imx(
                "<mapping/>",
                r#"<mo name="F" typeClass="L.Feeder"><parameter name="Opt" type="Boolean" value="true"/></mo>"#,
            ),
            Target::File,
        );
        assert_eq!(tree(&aliased), tree(&full));
        assert_eq!(
            cc::value(&aliased, id(&aliased, "P.F"), "Opt"),
            Ok(Datum::Bool(true))
        );
    }

    #[test]
    fn components_parameters_and_maps() {
        // ECF-046 AC: F2 with Opt true; ECF-047 AC: Height, Width, Depth as Integers; ECT-031
        // AC: one object gives the feeder with Insert, Move, Store and an empty placeholder.
        let doc = library();
        let d = run(
            &doc,
            &imx(
                "<mapping/>",
                r#"<mo name="F2" typeClass="L.Feeder">
                     <parameter name="Opt" type="Boolean" value="true"/>
                     <parameter name="Size"><value><hashMap>
                       <put><key type="String" value="Height"/><value type="Integer" value="10"/>
                            <key type="String" value="Width"/><value type="Integer" value="20"/></put>
                       <put><key type="String" value="Depth"/><value type="Integer" value="30"/></put>
                     </hashMap></value></parameter>
                   </mo>"#,
            ),
            Target::File,
        );
        let f2 = id(&d, "P.F2");
        assert_eq!(cc::value(&d, f2, "Opt"), Ok(Datum::Bool(true)));
        let s = |k: &str| Datum::Str(k.into());
        assert_eq!(
            cc::value(&d, f2, "Size"),
            Ok(Datum::Map(
                MapKind::Map,
                vec![
                    (s("Height"), Datum::Int(10)),
                    (s("Width"), Datum::Int(20)),
                    (s("Depth"), Datum::Int(30)),
                ]
            ))
        );
        let names: Vec<String> = tree(&d).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["P.F2", "P.F2.Insert", "P.F2.Move", "P.F2.Store"]);
        // Lists, and a value that does not read is a message.
        let x = parse(
            &imx(
                "<mapping/>",
                r#"<mo name="F" typeClass="L.Feeder"><parameter name="Opt" type="Integer" value="x"/></mo>"#,
            ),
            Path::new("."),
        )
        .unwrap();
        let a = apply(&doc, &x, Target::File).unwrap();
        assert_eq!(a.messages.len(), 1, "{:?}", a.messages);
        let list = parse(
            &imx(
                "<mapping/>",
                r#"<mo name="F" typeClass="L.Feeder"><parameter name="Size"><value><arrayList>
                   <add type="Integer" value="1"/><add value="b"/></arrayList></value></parameter></mo>"#,
            ),
            Path::new("."),
        )
        .unwrap();
        let p = &list.projects[0].mos[0].parameters[0];
        assert_eq!(
            p.value,
            Some(Value::List(vec![
                Value::Scalar(ValueType::Integer, "1".into()),
                Value::Scalar(ValueType::String, "b".into())
            ]))
        );
    }

    #[test]
    fn placing_on_placeholders_and_updating_extensions() {
        // ECT-032 AC: with all levels the orientation inspector and the optical sensor are
        // placed; with one level only the inspector.
        let doc = library();
        let base = run(
            &doc,
            &imx("<mapping/>", r#"<mo name="F" typeClass="L.Feeder"/>"#),
            Target::File,
        );
        let place = |levels: &str| {
            run(
                &base,
                &imx(
                    "<mapping/>",
                    &format!(
                        r#"<mo name="F" typeClass="L.Feeder">
                             <mo name="Inspect" typeClass="L.Inspect" calcExtensions="{levels}"/>
                           </mo>"#
                    ),
                ),
                Target::File,
            )
        };
        let all = place("allLevels");
        let classes: Vec<String> = tree(&all).into_iter().map(|(_, c)| c).collect();
        assert!(
            classes.contains(&"L.OrientationInspector".to_string()),
            "{classes:?}"
        );
        assert!(
            classes.contains(&"L.PositionSensorOptical".to_string()),
            "{classes:?}"
        );
        let inspect = id(&all, "P.F.Inspect");
        assert_eq!(
            all.get(inspect).unwrap().text(cc::PLACEHOLDER_KEY),
            "Inspect"
        );
        let one = place("oneLevel");
        let classes: Vec<String> = tree(&one).into_iter().map(|(_, c)| c).collect();
        assert!(classes.contains(&"L.OrientationInspector".to_string()));
        assert!(!classes.contains(&"L.PositionSensorOptical".to_string()));
        // The file's mechatronic root must match an existing project's named root.
        let mut named = base.clone();
        let p = cm::assemblies(&named, AssemblyKind::Project)[0].id;
        let root = cm::mechatronic_root_of(&named, p).unwrap();
        let cs = cc::rename(&named, root, "Other").unwrap();
        apply_raw(&mut named, cs);
        let x = parse(&imx("<mapping/>", ""), Path::new(".")).unwrap();
        assert!(
            apply(&named, &x, Target::File)
                .unwrap_err()
                .contains("Other")
        );
    }

    #[test]
    fn a_named_import_replaces_the_project() {
        // ECU-074 AC: with a project name the project is created, or overwritten.
        let doc = library();
        let once = run(
            &doc,
            &imx("<mapping/>", r#"<mo name="A" typeClass="L.Feeder"/>"#),
            Target::Named("Q"),
        );
        let twice = run(
            &once,
            &imx("<mapping/>", r#"<mo name="B" typeClass="L.Feeder"/>"#),
            Target::Named("Q"),
        );
        assert_eq!(cm::assemblies(&twice, AssemblyKind::Project).len(), 1);
        assert!(seized_core::config_action::named(&twice, "Q.B").is_some());
        assert!(
            seized_core::config_action::named(&twice, "Q.A").is_none(),
            "overwritten"
        );
        // Into a component: the file's components go below it.
        let f = id(&twice, "Q.B");
        let into = run(
            &twice,
            &imx(
                "<mapping/>",
                r#"<mo name="Inspect" typeClass="L.Inspect"/>"#,
            ),
            Target::Object(f),
        );
        assert!(seized_core::config_action::named(&into, "Q.B.Inspect").is_some());
    }

    #[test]
    fn fragments_and_inclusions() {
        // ECF-048 AC: the fragment's parameters land under the template's <mo>; a shared
        // mapping comes in by xi:include.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir_all(dir.join("shared")).unwrap();
        std::fs::write(
            dir.join("shared/mapping.xml"),
            r#"<mapping><moTypeClass alias="Feeder" realName="L.Feeder"/></mapping>"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("template.imx"),
            imx(
                r#"<xi:include href="shared/mapping.xml"/>"#,
                r#"<mo name="F" typeClass="Feeder"><importFragment/></mo>"#,
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("fragment.xml"),
            r#"<fragment><parameter name="Opt" type="Boolean" value="true"/>
               <mo name="Inspect" typeClass="L.Inspect"/></fragment>"#,
        )
        .unwrap();
        let x = read_with_fragment(&dir.join("template.imx"), &dir.join("fragment.xml")).unwrap();
        let doc = library();
        let a = apply(&doc, &x, Target::File).unwrap();
        let mut d = doc.clone();
        apply_raw(&mut d, a.changes);
        let f = id(&d, "P.F");
        assert_eq!(cc::value(&d, f, "Opt"), Ok(Datum::Bool(true)));
        assert!(seized_core::config_action::named(&d, "P.F.Inspect").is_some());
        // A template without its insertion point, a self-inclusion, a missing mapping.
        std::fs::write(dir.join("plain.imx"), imx("<mapping/>", "")).unwrap();
        assert!(read_with_fragment(&dir.join("plain.imx"), &dir.join("fragment.xml")).is_err());
        std::fs::write(
            dir.join("loop.imx"),
            imx(r#"<xi:include href="loop.imx"/>"#, ""),
        )
        .unwrap();
        assert!(
            read(&dir.join("loop.imx"))
                .unwrap_err()
                .contains("includes itself")
        );
        assert!(parse(&format!("{HEAD}<imx version=\"1\"/>"), dir).is_err());
    }
}
