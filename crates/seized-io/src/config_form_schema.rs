//! The form UI schema (T11.42, ADR-0177 amendment; spec ECU-001, ECU-005, ECC-029): the
//! element catalogue and its nesting rules in one table, from which come the document check
//! (every problem with its line), the XSD shipped for external editors, and the content
//! assist of the XML editor (the tags allowed at the cursor, an attribute's values).

use roxmltree::{Document, Node};

/// One element of the catalogue: its name as the spec writes it, and the children it may
/// hold, `None` where the spec gives no rule (anything from the catalogue goes).
struct Rule {
    name: &'static str,
    children: Option<&'static [&'static str]>,
}

const TOOLTIP: &[&str] = &["tooltip"];

/// The catalogue with the nesting overview of the spec (ECU-005): the union of what its
/// tables and its examples use.
const RULES: &[Rule] = &[
    Rule {
        name: "uis",
        children: Some(&[
            "form",
            "messageForm",
            "fileSelectionForm",
            "formContentArea",
        ]),
    },
    Rule {
        name: "form",
        children: Some(&[
            "action",
            "browser",
            "group",
            "img",
            "include",
            "input",
            "instantiation",
            "label",
            "line",
            "loop",
            "mailto",
            "open",
            "progressBar",
            "pureTable",
            "switch",
            "tabbedPane",
            "table",
            "tabNotifications",
            "td",
            "tree",
        ]),
    },
    Rule {
        name: "tabbedPane",
        children: Some(&["tab", "loop"]),
    },
    Rule {
        name: "tab",
        children: Some(&[
            "action",
            "browser",
            "group",
            "img",
            "include",
            "input",
            "instantiation",
            "label",
            "line",
            "loop",
            "mailto",
            "open",
            "progressBar",
            "pureTable",
            "switch",
            "tabbedPane",
            "table",
            "tabNotifications",
            "td",
        ]),
    },
    Rule {
        name: "messageForm",
        children: Some(&["messageIcon", "messageText", "formButtonArea"]),
    },
    Rule {
        name: "fileSelectionForm",
        children: Some(&["fileButtonArea", "fileFilters", "pathLocation"]),
    },
    Rule {
        name: "messageIcon",
        children: Some(&[]),
    },
    Rule {
        name: "messageText",
        children: Some(&[]),
    },
    Rule {
        name: "pathLocation",
        children: Some(&[]),
    },
    Rule {
        name: "fileFilters",
        children: Some(&["ext"]),
    },
    Rule {
        name: "ext",
        children: Some(&[]),
    },
    Rule {
        name: "fileButtonArea",
        children: Some(&["okButton", "cancelButton"]),
    },
    Rule {
        name: "formButtonArea",
        children: Some(&["yesButton", "noButton", "okButton", "cancelButton"]),
    },
    Rule {
        name: "formContentArea",
        children: Some(&[
            "action",
            "browser",
            "group",
            "img",
            "include",
            "input",
            "instantiation",
            "label",
            "line",
            "loop",
            "mailto",
            "open",
            "progressBar",
            "pureTable",
            "switch",
            "table",
        ]),
    },
    Rule {
        name: "cancelButton",
        children: Some(&["performEvent"]),
    },
    Rule {
        name: "noButton",
        children: Some(&["performEvent"]),
    },
    Rule {
        name: "okButton",
        children: Some(&["performEvent"]),
    },
    Rule {
        name: "yesButton",
        children: Some(&["performEvent"]),
    },
    Rule {
        name: "group",
        children: Some(&[
            "action",
            "group",
            "img",
            "include",
            "input",
            "instantiation",
            "label",
            "line",
            "loop",
            "open",
            "progressBar",
            "table",
        ]),
    },
    Rule {
        name: "line",
        children: Some(&[
            "action",
            "gap",
            "img",
            "include",
            "input",
            "instantiation",
            "label",
            "open",
            "progressBar",
        ]),
    },
    Rule {
        name: "gap",
        children: Some(&[]),
    },
    Rule {
        name: "label",
        children: Some(&["tooltip", "link"]),
    },
    Rule {
        name: "input",
        children: Some(&["tooltip", "inputValidators"]),
    },
    Rule {
        name: "progressBar",
        children: None,
    },
    Rule {
        name: "table",
        children: Some(&["colGroup", "include", "loop", "rowGroup", "td"]),
    },
    Rule {
        name: "colGroup",
        children: Some(&["col"]),
    },
    Rule {
        name: "col",
        children: None,
    },
    Rule {
        name: "rowGroup",
        children: Some(&["row"]),
    },
    Rule {
        name: "row",
        children: None,
    },
    Rule {
        name: "td",
        children: Some(&[
            "action",
            "group",
            "img",
            "include",
            "input",
            "instantiation",
            "label",
            "line",
            "loop",
            "mailto",
            "open",
            "progressBar",
            "table",
        ]),
    },
    Rule {
        name: "pureTable",
        children: Some(&["column", "filters"]),
    },
    Rule {
        name: "column",
        children: Some(&["action", "command", "img", "input", "label", "switch"]),
    },
    Rule {
        name: "filters",
        children: Some(&["columnFilter"]),
    },
    Rule {
        name: "columnFilter",
        children: None,
    },
    Rule {
        name: "img",
        children: Some(TOOLTIP),
    },
    Rule {
        name: "tree",
        children: Some(&["treeNode", "treeNotifications"]),
    },
    Rule {
        name: "treeNode",
        children: None,
    },
    Rule {
        name: "treeNotifications",
        children: Some(&["onClickEvent"]),
    },
    Rule {
        name: "action",
        children: Some(TOOLTIP),
    },
    Rule {
        name: "tabNotifications",
        children: Some(&["onEnter"]),
    },
    Rule {
        name: "onEnter",
        children: Some(&["performEvent"]),
    },
    Rule {
        name: "onClickEvent",
        children: Some(&["performEvent"]),
    },
    Rule {
        name: "performEvent",
        children: Some(&[]),
    },
    Rule {
        name: "loop",
        children: Some(&[
            "action",
            "group",
            "img",
            "include",
            "input",
            "instantiation",
            "label",
            "line",
            "loop",
            "open",
            "tab",
            "table",
            "td",
        ]),
    },
    Rule {
        name: "switch",
        children: None,
    },
    Rule {
        name: "case",
        children: None,
    },
    Rule {
        name: "default",
        children: None,
    },
    Rule {
        name: "instantiation",
        children: Some(TOOLTIP),
    },
    Rule {
        name: "include",
        children: None,
    },
    Rule {
        name: "open",
        children: Some(&["tooltip", "dialog", "command"]),
    },
    Rule {
        name: "link",
        children: None,
    },
    Rule {
        name: "dialog",
        children: Some(&["command"]),
    },
    Rule {
        name: "command",
        children: None,
    },
    Rule {
        name: "browser",
        children: None,
    },
    Rule {
        name: "mailto",
        children: Some(TOOLTIP),
    },
    Rule {
        name: "tooltip",
        children: None,
    },
    Rule {
        name: "inputValidators",
        children: Some(&["numberRangeValidator", "contentValidator", "keyValidator"]),
    },
    Rule {
        name: "numberRangeValidator",
        children: None,
    },
    Rule {
        name: "contentValidator",
        children: None,
    },
    Rule {
        name: "keyValidator",
        children: None,
    },
];

/// The children a container holds at most once (the spec's 0..1).
const AT_MOST_ONE: &[(&str, &str)] = &[
    ("messageForm", "messageIcon"),
    ("messageForm", "messageText"),
    ("messageForm", "formButtonArea"),
    ("fileSelectionForm", "fileButtonArea"),
    ("fileSelectionForm", "fileFilters"),
    ("fileSelectionForm", "pathLocation"),
    ("formButtonArea", "yesButton"),
    ("formButtonArea", "noButton"),
    ("formButtonArea", "okButton"),
    ("formButtonArea", "cancelButton"),
    ("fileButtonArea", "okButton"),
    ("fileButtonArea", "cancelButton"),
    ("yesButton", "performEvent"),
    ("noButton", "performEvent"),
    ("okButton", "performEvent"),
    ("cancelButton", "performEvent"),
    ("tabNotifications", "onEnter"),
    ("treeNotifications", "onClickEvent"),
    ("pureTable", "filters"),
    ("tree", "treeNode"),
    ("tree", "treeNotifications"),
    ("label", "tooltip"),
    ("label", "link"),
    ("open", "dialog"),
    ("open", "command"),
    ("input", "tooltip"),
    ("action", "tooltip"),
    ("img", "tooltip"),
    ("instantiation", "tooltip"),
    ("mailto", "tooltip"),
    ("open", "tooltip"),
];

/// Tags the spec writes in two cases; both are accepted, and the schema declares both.
const ALIASES: &[(&str, &str)] = &[("colGroup", "colgroup"), ("columnFilter", "columnfilter")];

/// Attributes with predefined values, for content assist (ECC-029).
const ATTRIBUTE_VALUES: &[(&str, &[&str])] = &[
    ("align", &["center", "left", "right"]),
    ("hAlign", &["center", "left", "right"]),
    ("vAlign", &["center", "top", "bottom"]),
    ("visible", &["true", "false"]),
    ("readonly", &["true", "false"]),
    ("twistie", &["true", "false"]),
    ("expanded", &["true", "false"]),
    (
        "type",
        &[
            "text", "check", "combo", "radio", "password", "toggle", "button", "link",
        ],
    ),
];

fn rule(tag: &str) -> Option<&'static Rule> {
    RULES.iter().find(|r| r.name.eq_ignore_ascii_case(tag))
}

/// The catalogue's name of `tag` (any case), if it is in the catalogue (ECU-005).
pub fn canonical(tag: &str) -> Option<&'static str> {
    rule(tag).map(|r| r.name)
}

/// The catalogue, in the spec's order.
pub fn catalogue() -> Vec<&'static str> {
    RULES.iter().map(|r| r.name).collect()
}

/// Whether container `parent` may hold `child` (names in any case).
pub fn allows(parent: &str, child: &str) -> bool {
    match rule(parent).map(|r| r.children) {
        Some(Some(kids)) => kids.iter().any(|k| k.eq_ignore_ascii_case(child)),
        Some(None) => canonical(child).is_some(),
        None => false,
    }
}

/// The tags allowed directly in `parent` (the root's when none), for content assist.
pub fn allowed_children(parent: Option<&str>) -> Vec<&'static str> {
    match parent {
        None => vec!["uis"],
        Some(p) => match rule(p).map(|r| r.children) {
            Some(Some(kids)) => kids.to_vec(),
            Some(None) => catalogue().into_iter().filter(|t| *t != "uis").collect(),
            None => Vec::new(),
        },
    }
}

/// A problem in a document, at its 1-based line and column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub line: u32,
    pub column: u32,
    pub message: String,
}

/// Every nesting problem of form UI document `xml` (ECU-001, ECU-005): unknown elements,
/// children a container may not hold, children it holds more than once that it may hold
/// once. A document that is not well-formed is one problem.
pub fn check(xml: &str) -> Vec<Problem> {
    let doc = match Document::parse(xml) {
        Ok(d) => d,
        Err(e) => {
            return vec![Problem {
                line: e.pos().row,
                column: e.pos().col,
                message: e.to_string(),
            }];
        }
    };
    let mut out = Vec::new();
    let problem = |n: &Node, message: String| {
        let at = doc.text_pos_at(n.range().start);
        Problem {
            line: at.row,
            column: at.col,
            message,
        }
    };
    let root = doc.root_element();
    if !root.tag_name().name().eq_ignore_ascii_case("uis") {
        out.push(problem(&root, "the root element is uis".into()));
        return out;
    }
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        let parent = n.tag_name().name();
        let mut seen: Vec<String> = Vec::new();
        for c in n.children().filter(Node::is_element) {
            let t = c.tag_name().name();
            let Some(name) = canonical(t) else {
                out.push(problem(&c, format!("there is no element {t}")));
                continue;
            };
            if !allows(parent, t) {
                out.push(problem(&c, format!("{t} cannot be in {parent}")));
            } else if AT_MOST_ONE
                .iter()
                .any(|(p, k)| p.eq_ignore_ascii_case(parent) && k.eq_ignore_ascii_case(name))
            {
                if seen.iter().any(|s| s == name) {
                    out.push(problem(&c, format!("{parent} holds one {name} at most")));
                }
                seen.push(name.to_string());
            }
            stack.push(c);
        }
    }
    out.sort_by_key(|p| (p.line, p.column));
    out
}

/// The XSD of the form UI catalogue (ECU-001): every element global, holding the children
/// its rule allows (any catalogue element where the spec gives no rule), any attribute, and
/// text. The 0..1 limits are checked by [`check`] only: an XSD choice cannot say them.
pub fn xsd() -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!-- The Seized Schematic form UI schema (ECU-001). Generated from the element \
         catalogue in seized-io; do not edit by hand. -->\n\
         <xs:schema xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" elementFormDefault=\"qualified\">\n",
    );
    let refs = |kids: &[&str]| -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for k in kids {
            v.push((*k).to_string());
            if let Some((_, alias)) = ALIASES.iter().find(|(c, _)| c == k) {
                v.push((*alias).to_string());
            }
        }
        v
    };
    let mut names: Vec<(String, &Rule)> = Vec::new();
    for r in RULES {
        names.push((r.name.to_string(), r));
        if let Some((_, alias)) = ALIASES.iter().find(|(c, _)| *c == r.name) {
            names.push(((*alias).to_string(), r));
        }
    }
    for (name, r) in names {
        out.push_str(&format!("  <xs:element name=\"{name}\">\n"));
        out.push_str("    <xs:complexType mixed=\"true\">\n");
        match r.children {
            Some([]) => {}
            Some(kids) => {
                out.push_str("      <xs:choice minOccurs=\"0\" maxOccurs=\"unbounded\">\n");
                for k in refs(kids) {
                    out.push_str(&format!("        <xs:element ref=\"{k}\"/>\n"));
                }
                out.push_str("      </xs:choice>\n");
            }
            None => {
                out.push_str("      <xs:sequence>\n");
                out.push_str(
                    "        <xs:any minOccurs=\"0\" maxOccurs=\"unbounded\" processContents=\"strict\"/>\n",
                );
                out.push_str("      </xs:sequence>\n");
            }
        }
        out.push_str("      <xs:anyAttribute processContents=\"skip\"/>\n");
        out.push_str("    </xs:complexType>\n");
        out.push_str("  </xs:element>\n");
    }
    out.push_str("</xs:schema>\n");
    out
}

/// What content assist offers at byte `cursor` of `xml` (ECC-029): after `<` the tags the
/// enclosing element may hold; inside an attribute's quotes its predefined values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assist {
    Tags(Vec<&'static str>),
    Values(Vec<&'static str>),
    Nothing,
}

/// Content assist at byte `cursor` of `xml` (ECC-029). The enclosing element is found by
/// scanning the text before the cursor, so a document being typed need not be well-formed.
pub fn assist(xml: &str, cursor: usize) -> Assist {
    let before = &xml[..cursor.min(xml.len())];
    // Inside a tag: an attribute value or a tag name.
    let open = before.rfind('<');
    let close = before.rfind('>');
    if let Some(o) = open
        && close.is_none_or(|c| c < o)
    {
        let inside = &before[o + 1..];
        // In quotes: the values of the attribute before `="`.
        let quotes = inside.matches('"').count() + inside.matches('\'').count();
        if quotes % 2 == 1 {
            let q = inside.rfind(['"', '\'']).expect("an open quote");
            let name = inside[..q]
                .trim_end()
                .trim_end_matches('=')
                .trim_end()
                .rsplit(char::is_whitespace)
                .next()
                .unwrap_or_default();
            return ATTRIBUTE_VALUES
                .iter()
                .find(|(a, _)| a.eq_ignore_ascii_case(name))
                .map_or(Assist::Nothing, |(_, v)| Assist::Values(v.to_vec()));
        }
        if inside.contains(char::is_whitespace) || inside.starts_with('/') {
            return Assist::Nothing;
        }
        return Assist::Tags(allowed_children(enclosing(&before[..o]).as_deref()));
    }
    Assist::Nothing
}

/// The element open at the end of `text`: its tags read in order, closed ones popped.
fn enclosing(text: &str) -> Option<String> {
    let mut stack: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(k) = rest.find('<') {
        rest = &rest[k + 1..];
        if let Some(after) = rest.strip_prefix("!--") {
            rest = after.split_once("-->").map_or("", |(_, r)| r);
            continue;
        }
        if rest.starts_with('?') || rest.starts_with('!') {
            continue;
        }
        let end = rest.find('>').unwrap_or(rest.len());
        let tag = &rest[..end];
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| !c.is_whitespace() && *c != '/' && *c != '>')
            .collect();
        if closing {
            if let Some(p) = stack.iter().rposition(|s| s.eq_ignore_ascii_case(&name)) {
                stack.truncate(p);
            }
        } else if !tag.ends_with('/') && !name.is_empty() {
            stack.push(name);
        }
    }
    stack.pop()
}

/// The closing tag content assist inserts after an accepted tag (ECC-029).
pub fn completion(tag: &str) -> String {
    format!("<{tag}></{tag}>")
}

/// A document with one of every element where it may stand.
#[cfg(test)]
pub(crate) const EVERY: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<uis>
  <form id="all" title="All">
    <tabbedPane><tab title="T"><label>x</label></tab><loop receiver="List{}"><tab title="L"/></loop></tabbedPane>
    <group title="G"><line><gap hSizePx="4"/><label>l<tooltip>t</tooltip></label><input receiver="parameter('P')"><inputValidators><numberRangeValidator start="0" end="1" message="m"/><contentValidator javaRegEx="."/><keyValidator javaRegEx="."/></inputValidators></input><progressBar/><img src="'a.png'"/><instantiation receiver="'P'" type="link"/><open ref="all" receiver="this"/><action name="config.save"/></line><include ref="all" receiver="this"/></group>
    <table><colGroup><col/></colGroup><rowGroup><row/></rowGroup><td><label>c</label></td></table>
    <pureTable receiver="List{}"><column heading="H"><label>h</label></column><filters><columnFilter/></filters></pureTable>
    <tree root="this"><treeNode/><treeNotifications/></tree>
    <tabNotifications><onEnter><performEvent name="config.save" arguments=""/></onEnter></tabNotifications>
    <tree root="this"><treeNotifications><onClickEvent/></treeNotifications></tree>
    <switch receiver="1"><case on="1"/><default/></switch>
    <browser url="'x'"/><mailto to="a@b.c"/>
    <action name="x"><tooltip>t</tooltip></action>
    <open ref="all" receiver="this"><dialog buttons="cancel"><command event="cancel" name="config.save"/></dialog><command event="before" name="config.save"/></open>
    <label>to<link receiver="this" ref="all"/></label>
  </form>
  <messageForm id="m" title="M"><messageIcon type="Question"/><messageText text="?"/><formButtonArea><yesButton><performEvent name="config.save" arguments=""/></yesButton><noButton/><okButton/><cancelButton/></formButtonArea></messageForm>
  <fileSelectionForm id="f" title="F"><pathLocation text="."/><fileFilters><ext name="*.csv"/></fileFilters><fileButtonArea><okButton/><cancelButton/></fileButtonArea></fileSelectionForm>
  <formContentArea id="c" title="C"><label>in a pop-up</label></formContentArea>
</uis>"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nesting_rules_report_every_violation_with_its_line() {
        // ECU-001 AC: a col directly under table.
        let p = check(
            "<uis>\n<form id='a' title='A'>\n<table>\n<col/>\n</table>\n<blink/>\n\
             <tree><treeNode/><treeNode/></tree>\n</form>\n</uis>",
        );
        assert_eq!(
            p,
            [
                Problem {
                    line: 4,
                    column: 1,
                    message: "col cannot be in table".into()
                },
                Problem {
                    line: 6,
                    column: 1,
                    message: "there is no element blink".into()
                },
                Problem {
                    line: 7,
                    column: 18,
                    message: "tree holds one treeNode at most".into()
                },
            ]
        );
        assert!(check("<uis><form id='a' title='A'><table><colgroup><col/></colgroup></table></form></uis>").is_empty());
        assert_eq!(check("<uis><form>").len(), 1, "not well-formed");
    }

    #[test]
    fn the_shipped_schema_is_the_generated_one() {
        // ECU-001: the XSD beside the code is what the catalogue generates.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/formui.xsd");
        if std::env::var_os("SEIZED_BLESS").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, xsd()).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(&path).unwrap_or_default(),
            xsd(),
            "run with SEIZED_BLESS=1 to regenerate schemas/formui.xsd"
        );
    }

    #[test]
    fn a_document_with_every_element_passes() {
        // ECU-005 AC: one of every element validates.
        assert_eq!(check(EVERY), []);
        let doc = Document::parse(EVERY).unwrap();
        for name in catalogue() {
            assert!(
                doc.descendants()
                    .any(|n| n.tag_name().name().eq_ignore_ascii_case(name)),
                "{name} is in the sample"
            );
        }
    }

    #[test]
    fn xmllint_reports_the_violation_with_the_shipped_schema() {
        // ECU-001 AC with an external validator, where xmllint is installed.
        let Ok(out) = std::process::Command::new("xmllint")
            .arg("--version")
            .output()
        else {
            return;
        };
        if !out.status.success() {
            return;
        }
        let schema = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/formui.xsd");
        let dir = tempfile::tempdir().unwrap();
        let lint = |xml: &str| {
            let f = dir.path().join("d.xml");
            std::fs::write(&f, xml).unwrap();
            let o = std::process::Command::new("xmllint")
                .arg("--noout")
                .arg("--schema")
                .arg(&schema)
                .arg(&f)
                .output()
                .unwrap();
            (
                o.status.success(),
                String::from_utf8_lossy(&o.stderr).to_string(),
            )
        };
        let (ok, err) = lint("<uis><form id='a' title='A'><table><col/></table></form></uis>");
        assert!(!ok && err.contains("col"), "{err}");
        let (ok, err) = lint(EVERY);
        assert!(ok, "{err}");
    }

    #[test]
    fn content_assist_lists_what_may_stand_there() {
        // ECC-029 AC: `<` then Ctrl+Space lists only the tags valid in context.
        let xml = "<uis><form id='a' title='A'><table><";
        let Assist::Tags(t) = assist(xml, xml.len()) else {
            panic!()
        };
        assert_eq!(t, ["colGroup", "include", "loop", "rowGroup", "td"]);
        let xml = "<uis><form id='a' title='A'><line><label>x</label><!-- <table> --><";
        assert!(
            matches!(assist(xml, xml.len()), Assist::Tags(t) if t.contains(&"gap") && !t.contains(&"group"))
        );
        let xml = "<uis><form id='a' title='A'><label align=\"";
        assert_eq!(
            assist(xml, xml.len()),
            Assist::Values(vec!["center", "left", "right"])
        );
        assert_eq!(assist("<", 1), Assist::Tags(vec!["uis"]));
        assert_eq!(assist("<uis>", 5), Assist::Nothing);
        assert_eq!(completion("td"), "<td></td>");
    }
}
