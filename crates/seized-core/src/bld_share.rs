//! Generator libraries on the organization's server and the questionnaire asked there (ADR-0309;
//! spec BLD-001, BLD-005, BLD-023, BLD-024): what is told of a library, the answers changed one
//! at a time, and the limits for a library somebody else wrote.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::bld::{Content, Library, Pick, Role, Settings, TypicalKind};
use crate::bld_plan::{Configuration, FormElement, InstanceAnswer, Spot};
use crate::bld_typicals::Instancing;

/// A library as its users see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedLibrary {
    pub id: String,
    pub name: String,
    pub description: String,
    /// The versions the caller may generate from, newest first, after the editing version, which
    /// has no number.
    pub versions: Vec<SharedVersion>,
    pub modified: i64,
    pub author: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedVersion {
    pub number: Option<u32>,
    pub published: bool,
}

impl SharedVersion {
    /// The versions of `lib` that role `role` sees.
    pub fn of(lib: &Library, role: Role) -> Vec<SharedVersion> {
        lib.visible(role)
            .into_iter()
            .map(|p| match p {
                Pick::Editing => SharedVersion {
                    number: None,
                    published: false,
                },
                Pick::Numbered(n) => SharedVersion {
                    number: Some(n),
                    published: lib.versions.iter().any(|v| v.number == n && v.published),
                },
            })
            .collect()
    }
}

/// The version `number` names; the editing version without one.
pub fn pick(number: Option<u32>) -> Pick {
    number.map_or(Pick::Editing, Pick::Numbered)
}

/// A configurator somebody may choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offered {
    pub name: String,
    /// Its name in the language asked for.
    pub label: String,
    /// It holds a script or a layout space, which only the desktop program makes (BLD-001).
    pub desktop_only: bool,
}

/// The configurators of `c`, named in `lang`.
pub fn configurators(c: &Content, lang: &str) -> Vec<Offered> {
    c.typicals
        .iter()
        .filter(|t| t.kind == TypicalKind::Configurator)
        .map(|t| Offered {
            name: t.name.clone(),
            label: t
                .display
                .get(lang)
                .filter(|d| !d.trim().is_empty())
                .unwrap_or(&t.name)
                .clone(),
            desktop_only: desktop_only(c, &t.name),
        })
        .collect()
}

/// Whether configurator `name` holds a Script or Layout Space Typical at any level.
pub fn desktop_only(c: &Content, name: &str) -> bool {
    let mut seen = BTreeSet::new();
    let mut open = vec![name];
    while let Some(name) = open.pop() {
        if !seen.insert(name) {
            continue;
        }
        for t in c.typicals.iter().filter(|t| t.name == name) {
            if matches!(t.kind, TypicalKind::Script | TypicalKind::LayoutSpace) {
                return true;
            }
            open.extend(t.elements.iter().map(|e| e.typical.as_str()));
        }
    }
    false
}

/// One change of the answers (BLD-023, BLD-024).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Change {
    /// Ticks or unticks an element of the configurator.
    Element { element: usize, include: bool },
    /// Gives an element so many instances.
    Instances { element: usize, count: usize },
    /// The same for the element at `path` inside an instance.
    Nested {
        spot: Spot,
        path: String,
        count: usize,
    },
    /// Answers a variable; an empty text takes the answer back.
    Value {
        spot: Spot,
        name: String,
        text: String,
    },
    /// Ticks or unticks a macro.
    Macro {
        spot: Spot,
        key: String,
        include: bool,
    },
    /// Gives a macro a structure identifier.
    Structure {
        spot: Spot,
        key: String,
        block: String,
        text: String,
    },
}

/// The answers with the questionnaire they give, for a page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Questions {
    /// The [`Configuration`] in JSON, which the page passes on as it is.
    pub answers: String,
    pub form: Vec<FormElement>,
    /// The keys of the structure identifiers a macro takes.
    pub blocks: Vec<&'static str>,
    /// What an import reported (BLD-026).
    pub messages: Vec<String>,
}

impl Questions {
    /// The questionnaire that `answers` give in a library with settings `s` and content `c`.
    pub fn of(
        s: &Settings,
        c: &Content,
        answers: &Configuration,
        lang: &str,
        mandatory_only: bool,
    ) -> Result<Questions, String> {
        let blocks = s.blocks().into_iter();
        Ok(Questions {
            form: crate::bld_plan::form(c, answers, lang, mandatory_only)?,
            answers: serde_json::to_string(answers).map_err(|e| e.to_string())?,
            blocks: blocks.map(|b| b.key()).collect(),
            messages: Vec::new(),
        })
    }
}

/// Instances one questionnaire may have in all, where a server evaluates it for many.
pub const MOST_INSTANCES: usize = 500;
/// What the questions and macros of one questionnaire may come to in all.
pub const MOST_ROWS: usize = 100_000;

impl Change {
    pub fn apply(self, c: &Content, cfg: &mut Configuration) -> Result<(), String> {
        let within = |count: usize| {
            if count > MOST_INSTANCES {
                Err(format!("At most {MOST_INSTANCES} instances are possible"))
            } else {
                Ok(count)
            }
        };
        match self {
            Change::Element { element, include } => {
                cfg.elements
                    .get_mut(element)
                    .ok_or("There is no such element")?
                    .include = Some(include);
                Ok(())
            }
            Change::Instances { element, count } => cfg.set_instances(c, element, within(count)?),
            Change::Nested { spot, path, count } => cfg.set_nested(c, &spot, &path, within(count)?),
            Change::Value { spot, name, text } => cfg.set_value(c, &spot, &name, &text),
            Change::Macro { spot, key, include } => cfg.include_macro(c, &spot, &key, include),
            Change::Structure {
                spot,
                key,
                block,
                text,
            } => cfg.set_macro_structure(c, &spot, &key, &block, &text),
        }
    }
}

/// How many variables and macros each typical of `c` comes to with everything it holds, one
/// instance each. Refused when a group holds itself: a library written by the program has none,
/// a file from elsewhere may.
fn rows(c: &Content) -> Result<BTreeMap<&str, usize>, String> {
    fn of<'a>(
        c: &'a Content,
        name: &'a str,
        above: &mut Vec<&'a str>,
        done: &mut BTreeMap<&'a str, usize>,
    ) -> Result<usize, String> {
        if let Some(n) = done.get(name) {
            return Ok(*n);
        }
        if above.contains(&name) || above.len() > 64 {
            return Err(format!("{name} holds itself, or its groups nest too deep"));
        }
        let t = c
            .typicals
            .iter()
            .find(|t| t.name == name)
            .ok_or_else(|| format!("There is no {name}"))?;
        above.push(name);
        let mut n = 1 + t.variables.len() + t.macros.len();
        for e in &t.elements {
            n = n.saturating_add(of(c, &e.typical, above, done)?);
        }
        above.pop();
        done.insert(name, n);
        Ok(n)
    }
    let mut done = BTreeMap::new();
    for t in &c.typicals {
        of(c, &t.name, &mut Vec::new(), &mut done)?;
    }
    Ok(done)
}

/// Checks a library somebody shares: every version can be evaluated, its configurators are not
/// too large, and its files are below the macro folder.
pub fn check(lib: &Library) -> Result<(), String> {
    let contents = std::iter::once(&lib.editing).chain(lib.versions.iter().map(|v| &v.content));
    for c in contents {
        for (name, n) in rows(c)? {
            if n > MOST_ROWS {
                return Err(format!("{name} is too large to be shared"));
            }
        }
        for file in files(c) {
            if !below(&file) {
                return Err(format!("{file} is not in the macro folder"));
            }
        }
    }
    Ok(())
}

/// Whether relative path `file` stays below the folder it starts in, on every system.
pub fn below(file: &str) -> bool {
    !file.contains([':', '\0'])
        && file
            .split(['/', '\\'])
            .all(|part| !matches!(part.trim(), "" | "." | ".."))
}

/// The files the typicals of `c` use, each once: macros, layout macros and scripts.
pub fn files(c: &Content) -> BTreeSet<String> {
    c.typicals
        .iter()
        .flat_map(|t| {
            let macros = t.macros.iter().map(|m| m.source.file.clone());
            let layout = t.layout.iter().map(|l| l.source.file.clone());
            let script = t.script.iter().map(|s| s.file.clone());
            macros.chain(layout).chain(script)
        })
        .filter(|f| !f.trim().is_empty())
        .collect()
}

/// Checks that answers `cfg` are of a size to be evaluated beside other people's requests.
pub fn check_answers(c: &Content, cfg: &Configuration) -> Result<(), String> {
    fn below(
        c: &Content,
        rows: &BTreeMap<&str, usize>,
        typical: &str,
        all: &[InstanceAnswer],
        depth: usize,
        sum: &mut (usize, usize),
    ) -> Result<(), String> {
        let n = rows
            .get(typical)
            .ok_or_else(|| format!("There is no {typical}"))?;
        sum.0 = sum.0.saturating_add(all.len());
        sum.1 = sum.1.saturating_add(n.saturating_mul(all.len()));
        if sum.0 > MOST_INSTANCES || sum.1 > MOST_ROWS || depth > 64 {
            return Err("The configuration is too large to be answered in the browser".into());
        }
        let t = c.typicals.iter().find(|t| t.name == typical);
        let Some(t) = t.filter(|_| all.iter().any(|a| !a.nested.is_empty())) else {
            return Ok(());
        };
        let inside = crate::bld_plan::nested_elements(c, t)?;
        for (path, more) in all.iter().flat_map(|a| &a.nested) {
            let e = inside.iter().find(|(p, _)| p == path);
            let (_, e) = e.ok_or_else(|| format!("{typical} has no element {path}"))?;
            below(c, rows, &e.typical, more, depth + 1, sum)?;
        }
        Ok(())
    }
    let conf = c
        .typicals
        .iter()
        .find(|t| t.name == cfg.configurator && t.kind == TypicalKind::Configurator)
        .ok_or_else(|| format!("There is no configurator {}", cfg.configurator))?;
    if conf.elements.len() != cfg.elements.len() {
        return Err("The answers are for another version of the library".into());
    }
    let rows = rows(c)?;
    let mut sum = (0, 0);
    for (e, a) in conf.elements.iter().zip(&cfg.elements) {
        if a.instances.is_empty() || (a.instances.len() > 1 && e.instances == Instancing::Off) {
            return Err(format!("{} has a wrong number of instances", e.typical));
        }
        below(c, &rows, &e.typical, &a.instances, 0, &mut sum)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bld_groups::{add_element, set_instances};
    use crate::bld_typicals::create;

    /// Configurator Line of up to so many Motors, each asking its name, and a Script.
    fn library() -> Library {
        let mut lib = Library::new("Machines").unwrap();
        let c = &mut lib.editing;
        create(c, TypicalKind::Group, "Motor").unwrap();
        crate::bld_vars::create(&mut c.typicals[0].variables, "Name").unwrap();
        create(c, TypicalKind::Configurator, "Line").unwrap();
        c.typicals[1].display.insert("de".into(), "Linie".into());
        add_element(c, "Line", "Motor").unwrap();
        set_instances(c, "Line", 0, Instancing::Unlimited).unwrap();
        create(c, TypicalKind::Script, "After").unwrap();
        create(c, TypicalKind::Group, "Both").unwrap();
        add_element(c, "Both", "After").unwrap();
        create(c, TypicalKind::Configurator, "Scripted").unwrap();
        add_element(c, "Scripted", "Both").unwrap();
        lib
    }

    #[test]
    fn versions_and_configurators_are_told_by_role() {
        let mut lib = library();
        lib.publish();
        lib.publish();
        lib.set_published(1, false).unwrap();
        let numbers = |role| {
            let v = SharedVersion::of(&lib, role);
            v.iter()
                .map(|v| (v.number, v.published))
                .collect::<Vec<_>>()
        };
        assert_eq!(numbers(Role::User), [(Some(2), true)]);
        let all = [(None, false), (Some(2), true), (Some(1), false)];
        assert_eq!(numbers(Role::Designer), all);
        let offered = configurators(&lib.editing, "de");
        assert_eq!(
            (&*offered[0].label, offered[0].desktop_only),
            ("Linie", false)
        );
        assert_eq!(
            (&*offered[1].label, offered[1].desktop_only),
            ("Scripted", true)
        );
    }

    #[test]
    fn answers_change_one_at_a_time_within_limits() {
        let lib = library();
        let c = &lib.editing;
        let mut cfg = Configuration::new(c, "Line").unwrap();
        let instances = |count| Change::Instances { element: 0, count };
        assert!(instances(usize::MAX).apply(c, &mut cfg).is_err());
        instances(3).apply(c, &mut cfg).unwrap();
        let value = Change::Value {
            spot: Spot::of(0, 2),
            name: "Name".into(),
            text: "M3".into(),
        };
        value.apply(c, &mut cfg).unwrap();
        check_answers(c, &cfg).unwrap();
        // They come back from the page as they went.
        let text = serde_json::to_string(&cfg).unwrap();
        let back: Configuration = serde_json::from_str(&text).unwrap();
        assert_eq!(back, cfg);
        let form = crate::bld_plan::form(c, &cfg, "en", false).unwrap();
        assert_eq!(
            form[0].instances[2].fields[0].value,
            cfg.elements[0].instances[2].values.get("Name").cloned()
        );
        // Answers a page makes up are not evaluated.
        let one = InstanceAnswer::default();
        cfg.elements[0].instances.resize(MOST_INSTANCES + 1, one);
        assert!(check_answers(c, &cfg).is_err());
        cfg.elements[0].instances.clear();
        assert!(check_answers(c, &cfg).is_err());
    }

    #[test]
    fn a_library_that_could_not_be_evaluated_is_refused() {
        let mut lib = library();
        check(&lib).unwrap();
        // Each group twice the one before: small to write, endless to go through.
        let c = &mut lib.editing;
        for k in 0..40 {
            create(c, TypicalKind::Group, &format!("G{k}")).unwrap();
            for _ in 0..2 {
                if k > 0 {
                    add_element(c, &format!("G{k}"), &format!("G{}", k - 1)).unwrap();
                }
            }
        }
        assert!(check(&lib).unwrap_err().contains("too large"));
        // A group that holds itself, which only a file from elsewhere can say.
        let mut lib = library();
        let e = crate::bld_typicals::Element::of("Motor");
        lib.editing.typicals[0].elements.push(e);
        assert!(check(&lib).is_err());
        for (file, inside) in [
            ("macros/A.sschwm", true),
            ("../A.sschwm", false),
            ("/etc/passwd", false),
            ("C:\\A.sschwm", false),
            ("a\\..\\b", false),
        ] {
            assert_eq!(below(file), inside, "{file}");
        }
    }
}
