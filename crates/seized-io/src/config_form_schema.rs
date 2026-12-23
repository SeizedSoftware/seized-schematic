//! The form UI schema (T11.42, ADR-0177 amendment; spec ECU-001, ECU-005, ECC-029): the
//! element catalogue and its nesting rules in one table, from which come the document check
//! (every problem with its line), the XSD shipped for external editors, and the content
//! assist of the XML editor (the tags allowed at the cursor, an attribute's values).

use roxmltree::{Document, Node};

/// One element of the catalogue: its name as the spec writes it, the children it may hold,
/// `None` where the spec gives no rule (anything from the catalogue goes), and its attributes, in groups the elements share.
struct Rule {
    name: &'static str,
    attributes: &'static [&'static [Attribute]],
    children: Option<&'static [&'static str]>,
}

/// An attribute of an element: its name in the spec's case, whether the element needs it, and
/// what it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attribute {
    pub name: &'static str,
    pub required: bool,
    pub holds: Holds,
}

/// What an attribute holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    /// Text or a formula.
    Text,
    /// A number that cannot be calculated.
    Number,
    /// Text or a formula, usually one of these values, which content assist offers.
    Usually(&'static [&'static str]),
}

const fn attr(name: &'static str) -> Attribute {
    Attribute {
        name,
        required: false,
        holds: Holds::Text,
    }
}

const fn required(name: &'static str) -> Attribute {
    Attribute {
        required: true,
        ..attr(name)
    }
}

const fn number(name: &'static str) -> Attribute {
    Attribute {
        holds: Holds::Number,
        ..attr(name)
    }
}

const fn one_of(name: &'static str, values: &'static [&'static str]) -> Attribute {
    Attribute {
        holds: Holds::Usually(values),
        ..attr(name)
    }
}

const fn required_one_of(name: &'static str, values: &'static [&'static str]) -> Attribute {
    Attribute {
        required: true,
        ..one_of(name, values)
    }
}

const FLAG: &[&str] = &["true", "false"];
const ALIGNS: &[&str] = &["center", "left", "right"];
const VALIGNS: &[&str] = &["bottom", "middle", "top"];
/// The text styles of a label (ECU-013) and an input (ECU-014: a text's, then a radio
/// group's).
const LABEL_STYLES: &[&str] = &[
    "left",
    "center",
    "right",
    "multi",
    "multi center",
    "multi right",
    "horizontal",
    "vertical",
    "vertical center",
    "vertical right",
    "multi horizontal",
    "multi horizontal vertical",
    "wrap",
    "wrap vertical",
];
const INPUT_STYLES: &[&str] = &[
    "multi",
    "multi center",
    "multi right",
    "vertical",
    "vertical center",
    "vertical right",
    "horizontal",
    "wrap",
    "wrap vertical",
];

/// The attribute families of the spec: appearance, width and height.
const LOOK: &[Attribute] = &[attr("font"), attr("fColor"), attr("bColor")];
const WIDTH: &[Attribute] = &[
    number("hSize"),
    number("hSizeMin"),
    number("hSizeMax"),
    number("hSizePx"),
    number("hSizeMinPx"),
    number("hSizeMaxPx"),
];
const HEIGHT: &[Attribute] = &[
    number("vSize"),
    number("vSizeMin"),
    number("vSizeMax"),
    number("vSizePx"),
    number("vSizeMinPx"),
    number("vSizeMaxPx"),
];

const TOOLTIP: &[&str] = &["tooltip"];

/// The catalogue with the nesting overview of the spec (ECU-005): the union of what its
/// tables and its examples use.
const RULES: &[Rule] = &[
    Rule {
        name: "uis",
        attributes: &[],
        children: Some(&[
            "form",
            "messageForm",
            "fileSelectionForm",
            "formContentArea",
        ]),
    },
    Rule {
        name: "form",
        attributes: &[&[
            required("id"),
            required("title"),
            attr("img"),
            one_of("readonly", FLAG),
            attr("bColor"),
            one_of("visible", FLAG),
            one_of("lazy", FLAG),
        ]],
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
        attributes: &[&[one_of("readonly", FLAG)]],
        children: Some(&["tab", "loop"]),
    },
    Rule {
        name: "tab",
        attributes: &[&[required("title"), one_of("readonly", FLAG)]],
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
        attributes: &[&[required("id"), required("title")]],
        children: Some(&["messageIcon", "messageText", "formButtonArea"]),
    },
    Rule {
        name: "fileSelectionForm",
        attributes: &[&[required("id"), required("title")]],
        children: Some(&["fileButtonArea", "fileFilters", "pathLocation"]),
    },
    Rule {
        name: "messageIcon",
        attributes: &[&[required_one_of(
            "type",
            &["Question", "Information", "Warning", "Error"],
        )]],
        children: Some(&[]),
    },
    Rule {
        name: "messageText",
        attributes: &[&[required("text")]],
        children: Some(&[]),
    },
    Rule {
        name: "pathLocation",
        attributes: &[&[required("text")]],
        children: Some(&[]),
    },
    Rule {
        name: "fileFilters",
        attributes: &[],
        children: Some(&["ext"]),
    },
    Rule {
        name: "ext",
        attributes: &[&[attr("name")]],
        children: Some(&[]),
    },
    Rule {
        name: "fileButtonArea",
        attributes: &[],
        children: Some(&["okButton", "cancelButton"]),
    },
    Rule {
        name: "formButtonArea",
        attributes: &[],
        children: Some(&["yesButton", "noButton", "okButton", "cancelButton"]),
    },
    Rule {
        name: "formContentArea",
        attributes: &[&[
            required("id"),
            required("title"),
            attr("img"),
            one_of("readonly", FLAG),
            attr("bColor"),
            one_of("visible", FLAG),
            one_of("lazy", FLAG),
        ]],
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
        attributes: &[],
        children: Some(&["performEvent"]),
    },
    Rule {
        name: "noButton",
        attributes: &[],
        children: Some(&["performEvent"]),
    },
    Rule {
        name: "okButton",
        attributes: &[],
        children: Some(&["performEvent"]),
    },
    Rule {
        name: "yesButton",
        attributes: &[],
        children: Some(&["performEvent"]),
    },
    Rule {
        name: "group",
        attributes: &[
            &[
                required("title"),
                attr("font"),
                attr("bColor"),
                one_of("twistie", FLAG),
                one_of("expanded", FLAG),
                one_of("readonly", FLAG),
                one_of("visible", FLAG),
            ],
            WIDTH,
            HEIGHT,
        ],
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
        attributes: &[&[one_of("readonly", FLAG), one_of("visible", FLAG)]],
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
        attributes: &[&[number("hSizePx")]],
        children: Some(&[]),
    },
    Rule {
        name: "label",
        attributes: &[
            &[
                attr("id"),
                attr("text"),
                one_of("style", LABEL_STYLES),
                attr("link"),
                attr("tooltip"),
                one_of("visible", FLAG),
            ],
            LOOK,
            WIDTH,
            HEIGHT,
        ],
        children: Some(&["tooltip", "link"]),
    },
    Rule {
        name: "input",
        attributes: &[
            &[
                attr("id"),
                one_of(
                    "type",
                    &["text", "check", "combo", "radio", "password", "toggle"],
                ),
                required("receiver"),
                attr("key"),
                attr("write"),
                attr("values"),
                one_of("editable", FLAG),
                one_of("autoselect", FLAG),
                number("visibleItemCount"),
                one_of("style", INPUT_STYLES),
                attr("text"),
                attr("img"),
                attr("link"),
                one_of("readonly", FLAG),
                one_of("visible", FLAG),
                attr("tooltip"),
            ],
            LOOK,
            WIDTH,
            HEIGHT,
        ],
        children: Some(&["tooltip", "inputValidators"]),
    },
    Rule {
        name: "progressBar",
        attributes: &[
            &[
                one_of("type", &["both", "graphic", "text"]),
                one_of("visible", FLAG),
            ],
            LOOK,
            WIDTH,
            HEIGHT,
        ],
        children: None,
    },
    Rule {
        name: "table",
        attributes: &[&[
            attr("columns"),
            attr("width"),
            one_of("align", ALIGNS),
            attr("border"),
            attr("boColor"),
            attr("cellPadding"),
            attr("cellSpacing"),
            one_of("readonly", FLAG),
            one_of("visible", FLAG),
        ]],
        children: Some(&["colGroup", "include", "loop", "rowGroup", "td"]),
    },
    Rule {
        name: "colGroup",
        attributes: &[&[
            number("span"),
            attr("width"),
            one_of("align", ALIGNS),
            one_of("valign", VALIGNS),
            attr("bColor"),
            one_of("readonly", FLAG),
        ]],
        children: Some(&["col"]),
    },
    Rule {
        name: "col",
        attributes: &[&[
            number("span"),
            attr("width"),
            one_of("align", ALIGNS),
            one_of("valign", VALIGNS),
            attr("bColor"),
            one_of("readonly", FLAG),
        ]],
        children: None,
    },
    Rule {
        name: "rowGroup",
        attributes: &[&[number("height"), one_of("readonly", FLAG)]],
        children: Some(&["row"]),
    },
    Rule {
        name: "row",
        attributes: &[&[number("height"), one_of("readonly", FLAG)]],
        children: None,
    },
    Rule {
        name: "td",
        attributes: &[&[
            one_of("align", ALIGNS),
            one_of("valign", VALIGNS),
            attr("bColor"),
            attr("colSpan"),
            attr("rowSpan"),
            one_of("readonly", FLAG),
            one_of("visible", FLAG),
        ]],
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
        attributes: &[&[
            attr("id"),
            required("receiver"),
            attr("variable"),
            attr("width"),
            number("minWidth"),
            number("maxWidth"),
            attr("height"),
            number("minHeight"),
            number("maxHeight"),
            number("rows"),
            number("rowsMin"),
            number("rowsMax"),
            number("freezeLeft"),
            number("freezeRight"),
            number("columnsMax"),
            one_of("selectionMode", &["row", "cell"]),
            one_of("readonly", FLAG),
            one_of("visible", FLAG),
        ]],
        children: Some(&["column", "filters"]),
    },
    Rule {
        name: "column",
        attributes: &[
            &[
                required("heading"),
                one_of("readonly", FLAG),
                one_of("visible", FLAG),
                attr("tooltip"),
                attr("selectionReceiver"),
                attr("selectionValue"),
            ],
            WIDTH,
        ],
        children: Some(&["action", "command", "img", "input", "label", "switch"]),
    },
    Rule {
        name: "filters",
        attributes: &[],
        children: Some(&["columnFilter"]),
    },
    Rule {
        name: "columnFilter",
        attributes: &[&[
            one_of("type", &["text", "combo"]),
            attr("filter"),
            one_of("caseSensitive", FLAG),
            one_of("style", &["default", "multi"]),
        ]],
        children: None,
    },
    Rule {
        name: "img",
        attributes: &[&[required("src"), attr("tooltip"), one_of("visible", FLAG)]],
        children: Some(TOOLTIP),
    },
    Rule {
        name: "tree",
        attributes: &[
            &[
                required("root"),
                attr("bColor"),
                attr("fColor"),
                attr("font"),
                one_of("visible", FLAG),
            ],
            WIDTH,
            HEIGHT,
        ],
        children: Some(&["treeNode", "treeNotifications"]),
    },
    Rule {
        name: "treeNode",
        attributes: &[&[attr("children"), attr("name"), attr("icon")]],
        children: None,
    },
    Rule {
        name: "treeNotifications",
        attributes: &[],
        children: Some(&["onClickEvent"]),
    },
    Rule {
        name: "action",
        attributes: &[
            &[
                attr("id"),
                required("name"),
                attr("arguments"),
                one_of("type", &["link", "button"]),
                attr("text"),
                attr("img"),
                one_of("showIcon", FLAG),
                one_of("showImg", FLAG),
                one_of("readonly", FLAG),
                one_of("refresh", FLAG),
                attr("tooltip"),
                one_of("visible", FLAG),
            ],
            LOOK,
            WIDTH,
            HEIGHT,
        ],
        children: Some(TOOLTIP),
    },
    Rule {
        name: "tabNotifications",
        attributes: &[],
        children: Some(&["onEnter"]),
    },
    Rule {
        name: "onEnter",
        attributes: &[],
        children: Some(&["performEvent"]),
    },
    Rule {
        name: "onClickEvent",
        attributes: &[],
        children: Some(&["performEvent"]),
    },
    Rule {
        name: "performEvent",
        attributes: &[&[required("name"), attr("arguments")]],
        children: Some(&[]),
    },
    Rule {
        name: "loop",
        attributes: &[&[required("receiver"), attr("variable")]],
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
        attributes: &[&[required("receiver"), attr("variable")]],
        children: None,
    },
    Rule {
        name: "case",
        attributes: &[&[required("on"), attr("variable")]],
        children: None,
    },
    Rule {
        name: "default",
        attributes: &[&[attr("on"), attr("variable")]],
        children: None,
    },
    Rule {
        name: "instantiation",
        attributes: &[
            &[
                required("receiver"),
                required_one_of(
                    "type",
                    &["link", "button", "combo", "combo link", "combo button"],
                ),
                attr("name"),
                attr("text"),
                attr("img"),
                one_of("alwaysShowDialog", FLAG),
                one_of("prefetch", FLAG),
                number("visibleItemCount"),
                one_of("readonly", FLAG),
                one_of("visible", FLAG),
                attr("tooltip"),
            ],
            LOOK,
            WIDTH,
            HEIGHT,
        ],
        children: Some(TOOLTIP),
    },
    Rule {
        name: "include",
        attributes: &[&[
            required("ref"),
            required("receiver"),
            one_of("showButtons", &["DELETE", "MOVE", "DELETE|MOVE"]),
            one_of("readonly", FLAG),
            one_of("visible", FLAG),
        ]],
        children: None,
    },
    Rule {
        name: "open",
        attributes: &[
            &[
                required("ref"),
                required("receiver"),
                one_of("type", &["link", "button", "doubleclick"]),
                attr("text"),
                attr("img"),
                one_of("readonly", FLAG),
                one_of("visible", FLAG),
                attr("tooltip"),
            ],
            LOOK,
            WIDTH,
            HEIGHT,
        ],
        children: Some(&["tooltip", "dialog", "command"]),
    },
    Rule {
        name: "link",
        attributes: &[&[required("receiver"), required("ref")]],
        children: None,
    },
    Rule {
        name: "dialog",
        attributes: &[
            &[
                attr("title"),
                one_of("buttons", &["ok|cancel", "yes|no", "yes|no|cancel"]),
                one_of("visible", FLAG),
            ],
            WIDTH,
            HEIGHT,
        ],
        children: Some(&["command"]),
    },
    Rule {
        name: "command",
        attributes: &[&[
            required_one_of(
                "event",
                &[
                    "before",
                    "beforebuild",
                    "after",
                    "closed",
                    "ok",
                    "cancel",
                    "yes",
                    "no",
                    "doubleclick",
                ],
            ),
            required("name"),
            attr("arguments"),
        ]],
        children: None,
    },
    Rule {
        name: "browser",
        attributes: &[
            &[
                required("url"),
                one_of("type", &["webkit", "iexplorer"]),
                one_of("readonly", FLAG),
                one_of("visible", FLAG),
            ],
            WIDTH,
            HEIGHT,
        ],
        children: None,
    },
    Rule {
        name: "mailto",
        attributes: &[
            &[
                attr("to"),
                attr("cc"),
                attr("bcc"),
                attr("subject"),
                attr("body"),
                attr("text"),
                one_of("type", &["link", "button"]),
                attr("img"),
                one_of("readonly", FLAG),
                one_of("visible", FLAG),
                attr("tooltip"),
            ],
            LOOK,
            WIDTH,
            HEIGHT,
        ],
        children: Some(TOOLTIP),
    },
    Rule {
        name: "tooltip",
        attributes: &[
            &[
                attr("page"),
                one_of("movable", FLAG),
                one_of("resizable", FLAG),
                one_of("showMenu", FLAG),
            ],
            WIDTH,
            HEIGHT,
        ],
        children: None,
    },
    Rule {
        name: "inputValidators",
        attributes: &[],
        children: Some(&["numberRangeValidator", "contentValidator", "keyValidator"]),
    },
    Rule {
        name: "numberRangeValidator",
        attributes: &[&[required("start"), required("end"), required("message")]],
        children: None,
    },
    Rule {
        name: "contentValidator",
        attributes: &[&[required("javaRegEx"), attr("message")]],
        children: None,
    },
    Rule {
        name: "keyValidator",
        attributes: &[&[required("javaRegEx")]],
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

fn rule(tag: &str) -> Option<&'static Rule> {
    RULES.iter().find(|r| r.name.eq_ignore_ascii_case(tag))
}

/// The attributes of element `tag` (any case), in the schema's order.
pub fn attributes(tag: &str) -> impl Iterator<Item = &'static Attribute> {
    rule(tag)
        .into_iter()
        .flat_map(|r| r.attributes.iter().copied().flatten())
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

/// A problem in a document, at its 1-based line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub line: u32,
    pub message: String,
}

/// Every problem of form UI document `xml` (ECU-001, ECU-005): unknown elements and
/// attributes, attributes missing or not the number they are, children a container may not
/// hold, children it holds more than once that it may hold once. A document that is not well-formed is one problem.
pub fn check(xml: &str) -> Vec<Problem> {
    let doc = match Document::parse(xml) {
        Ok(d) => d,
        Err(e) => {
            return vec![Problem {
                line: e.pos().row,
                message: e.to_string(),
            }];
        }
    };
    let mut out = Vec::new();
    let line = |n: &Node| doc.text_pos_at(n.range().start).row;
    let root = doc.root_element();
    if !root.tag_name().name().eq_ignore_ascii_case("uis") {
        out.push(Problem {
            line: line(&root),
            message: "the root element is uis".into(),
        });
        return out;
    }
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        let parent = n.tag_name().name();
        for message in attribute_problems(&n) {
            out.push(Problem {
                line: line(&n),
                message,
            });
        }
        let mut seen: Vec<String> = Vec::new();
        for c in n.children().filter(Node::is_element) {
            let t = c.tag_name().name();
            let Some(name) = canonical(t) else {
                out.push(Problem {
                    line: line(&c),
                    message: format!("there is no element {t}"),
                });
                continue;
            };
            if !allows(parent, t) {
                out.push(Problem {
                    line: line(&c),
                    message: format!("{t} cannot be in {parent}"),
                });
            } else if AT_MOST_ONE
                .iter()
                .any(|(p, k)| p.eq_ignore_ascii_case(parent) && k.eq_ignore_ascii_case(name))
            {
                if seen.iter().any(|s| s == name) {
                    out.push(Problem {
                        line: line(&c),
                        message: format!("{parent} holds one {name} at most"),
                    });
                }
                seen.push(name.to_string());
            }
            stack.push(c);
        }
    }
    out.sort_by_key(|p| p.line);
    out
}

/// What is wrong with the attributes of `n`. Attributes of another namespace (`xml:space`, a
/// schema reference) belong to the tools that read them.
fn attribute_problems(n: &Node) -> Vec<String> {
    let tag = n.tag_name().name();
    let mut out = Vec::new();
    for a in n.attributes().filter(|a| a.namespace().is_none()) {
        match attributes(tag).find(|k| k.name == a.name()) {
            None => out.push(format!("{tag} has no attribute {}", a.name())),
            Some(k)
                if k.holds == Holds::Number
                    && !a.value().trim().parse::<f32>().is_ok_and(f32::is_finite) =>
            {
                out.push(format!(
                    "{} of {tag} is a number, not {}",
                    a.name(),
                    a.value()
                ));
            }
            Some(_) => {}
        }
    }
    for k in attributes(tag).filter(|k| k.required) {
        if n.attribute(k.name).is_none() {
            out.push(format!("{tag} needs {}", k.name));
        }
    }
    out
}

/// The XSD of the form UI catalogue (ECU-001): every element global, holding the children
/// its rule allows (any catalogue element where the spec gives no rule), its attributes, and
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
        for a in r.attributes.iter().copied().flatten() {
            out.push_str(&format!(
                "      <xs:attribute name=\"{}\" type=\"{}\"{}/>\n",
                a.name,
                match a.holds {
                    Holds::Number => "xs:decimal",
                    Holds::Text | Holds::Usually(_) => "xs:string",
                },
                if a.required { " use=\"required\"" } else { "" }
            ));
        }
        out.push_str("      <xs:anyAttribute namespace=\"##other\" processContents=\"skip\"/>\n");
        out.push_str("    </xs:complexType>\n");
        out.push_str("  </xs:element>\n");
    }
    out.push_str("</xs:schema>\n");
    out
}

/// What content assist offers at byte `cursor` of `xml` (ECC-029): after `<` the tags the
/// enclosing element may hold; after a tag's name the attributes it may still get; inside an
/// attribute's quotes its predefined values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assist {
    Tags(Vec<&'static str>),
    Attributes(Vec<&'static str>),
    Values(Vec<&'static str>),
    Nothing,
}

/// Content assist at byte `cursor` of `xml` (ECC-029). The enclosing element is found by
/// scanning the text before the cursor, so a document being typed need not be well-formed.
pub fn assist(xml: &str, cursor: usize) -> Assist {
    let before = &xml[..cursor.min(xml.len())];
    // Inside a tag: an attribute value or a tag name.
    if let Some(o) = before.rfind('<')
        && let inside = &before[o + 1..]
        && (!inside.contains('>') || open_quote(inside).is_some())
    {
        // In quotes: the values of the attribute before `="`.
        if let Some(q) = open_quote(inside) {
            let name = inside[..q]
                .trim_end()
                .trim_end_matches('=')
                .trim_end()
                .rsplit(char::is_whitespace)
                .next()
                .unwrap_or_default();
            let tag = inside.split_whitespace().next().unwrap_or_default();
            return match attributes(tag)
                .find(|a| a.name.eq_ignore_ascii_case(name))
                .map(|a| a.holds)
            {
                Some(Holds::Usually(v)) => Assist::Values(v.to_vec()),
                _ => Assist::Nothing,
            };
        }
        if inside.starts_with('/') {
            return Assist::Nothing;
        }
        // After the tag's name: the attributes it does not have yet.
        if let Some((tag, written)) = inside.split_once(char::is_whitespace) {
            return Assist::Attributes(
                attributes(tag)
                    .map(|a| a.name)
                    .filter(|a| !written.contains(&format!("{a}=")))
                    .collect(),
            );
        }
        return Assist::Tags(allowed_children(enclosing(&before[..o]).as_deref()));
    }
    Assist::Nothing
}

/// The formula the cursor is in, for the content assist of formulas (ECC-029, ECC-035).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormulaSpot {
    /// The formula from its start to the cursor.
    pub before: String,
    /// The variables the elements around it bind, outermost first, each with the formula its
    /// items come from.
    pub names: Vec<(String, String)>,
}

/// The formula at byte `cursor` of `xml`: the attribute value or the element content the
/// cursor is in.
pub fn formula_at(xml: &str, cursor: usize) -> Option<FormulaSpot> {
    let before = &xml[..cursor.min(xml.len())];
    let open = before.rfind('<')?;
    let inside = &before[open + 1..];
    let text = match open_quote(inside) {
        Some(q) => &inside[q + 1..],
        // Content is a formula where it says so.
        None => inside
            .split_once('>')
            .map(|(_, t)| t.trim_start())
            .filter(|t| t.starts_with('='))?,
    };
    let names = open_tags(before)
        .into_iter()
        .filter_map(|(_, tag)| {
            Some((
                tag_attribute(tag, "variable")?,
                tag_attribute(tag, "receiver")?,
            ))
        })
        .collect();
    Some(FormulaSpot {
        before: plain(text),
        names,
    })
}

/// Where the quote is that is open at the end of `tag`, the text of a tag from its name on.
fn open_quote(tag: &str) -> Option<usize> {
    let mut open: Option<(usize, char)> = None;
    for (k, c) in tag.char_indices() {
        match open {
            Some((_, q)) if q == c => open = None,
            None if c == '"' || c == '\'' => open = Some((k, c)),
            None if c == '>' => return None,
            _ => {}
        }
    }
    open.map(|(k, _)| k)
}

/// `text` with the entities formulas use resolved.
fn plain(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The value of attribute `name` in `tag`, the text of a start tag.
fn tag_attribute(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    while let Some(q) = rest.find(['"', '\'']) {
        let quote = rest[q..].chars().next()?;
        let written = rest[..q].trim_end().trim_end_matches('=').trim_end();
        let end = q + 1 + rest[q + 1..].find(quote)?;
        if written.rsplit(char::is_whitespace).next() == Some(name) {
            return Some(plain(&rest[q + 1..end]));
        }
        rest = &rest[end + 1..];
    }
    None
}

/// The element open at the end of `text`.
fn enclosing(text: &str) -> Option<String> {
    open_tags(text).pop().map(|(name, _)| name)
}

/// The elements open at the end of `text`, outermost first, each with the text of its start
/// tag: the tags read in order, closed ones popped.
fn open_tags(text: &str) -> Vec<(String, &str)> {
    let mut stack: Vec<(String, &str)> = Vec::new();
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
        // A `>` in an attribute's formula does not end the tag.
        let end = rest
            .match_indices('>')
            .map(|(k, _)| k)
            .find(|k| open_quote(&rest[..*k]).is_none())
            .unwrap_or(rest.len());
        let tag = &rest[..end];
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| !c.is_whitespace() && *c != '/' && *c != '>')
            .collect();
        if closing {
            if let Some(p) = stack
                .iter()
                .rposition(|(s, _)| s.eq_ignore_ascii_case(&name))
            {
                stack.truncate(p);
            }
        } else if !tag.ends_with('/') && !name.is_empty() {
            stack.push((name, tag));
        }
    }
    stack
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
             <tree root='this'><treeNode/><treeNode/></tree>\n</form>\n</uis>",
        );
        assert_eq!(
            p,
            [
                Problem {
                    line: 4,
                    message: "col cannot be in table".into()
                },
                Problem {
                    line: 6,
                    message: "there is no element blink".into()
                },
                Problem {
                    line: 7,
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
        let xml = "<uis><form id='a' title='A'><table columns='1'><td align=\"";
        assert_eq!(
            assist(xml, xml.len()),
            Assist::Values(vec!["center", "left", "right"])
        );
        assert_eq!(assist("<", 1), Assist::Tags(vec!["uis"]));
        assert_eq!(assist("<uis>", 5), Assist::Nothing);
        assert_eq!(completion("td"), "<td></td>");
        // In a formula: what is typed of it, and the variables loops bind around it.
        let xml = "<uis><form id='a' title='A'><loop receiver=\"mos->x\" variable='m'>\
                   <label visible=\"m.$A &gt; 1 and 2 > m.\"/>";
        let at = xml.find("m.\"").unwrap() + 2;
        let spot = formula_at(xml, at).unwrap();
        assert_eq!(spot.before, "m.$A > 1 and 2 > m.");
        assert_eq!(spot.names, [("m".to_string(), "mos->x".to_string())]);
        assert_eq!(formula_at("<uis><form id='a'>", 18), None);
        let xml = "<uis><form id='a'><label>=mc.";
        assert_eq!(formula_at(xml, xml.len()).unwrap().before, "=mc.");
    }
}
