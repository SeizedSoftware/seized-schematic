//! PDF device pages and the device tree (ADR-0102; spec PAGE-044, PAGE-048, PAGE-049): what
//! the PDF scheme configures, what each device's page says, and the device tree as bookmark
//! paths. Laying the pages out is the output crate's business.

use serde::{Deserialize, Serialize};

use crate::derived::{self, Context};
use crate::filter::Filter;
use crate::format::Choice;
use crate::function::{self, Function};
use crate::object::{Object, ObjectId};
use crate::parts::{self, Part, RecordType};
use crate::value::{Lang, MlText, Value};

/// The PDF scheme value holding the configuration (TOML).
pub const SCHEME_KEY: &str = "device_pages";

/// An area of a device page (PAGE-044).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    DeviceProperties,
    PartProperties,
    References,
}

impl Area {
    pub const ALL: [Area; 3] = [
        Area::DeviceProperties,
        Area::PartProperties,
        Area::References,
    ];

    /// Its fixed term, named through the PDF scheme's texts (PAGE-047).
    pub fn label(self) -> &'static str {
        match self {
            Area::DeviceProperties => "Device properties",
            Area::PartProperties => "Part properties",
            Area::References => "References",
        }
    }
}

/// One area row of the Device pages tab: the area, and whether it is output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AreaRow {
    pub area: Area,
    pub on: bool,
}

/// A property printed on device pages, with the name it is printed under (PAGE-049); an
/// empty name prints the property's own.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Property {
    pub key: String,
    #[serde(default)]
    pub name: MlText,
}

impl Property {
    pub fn new(key: &str) -> Property {
        Property {
            key: key.into(),
            name: MlText::default(),
        }
    }
}

/// How assemblies or modules are broken up on the Part properties tab (PAGE-049).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BreakUp {
    #[serde(default)]
    pub on: bool,
    /// Supplemental parts among the positions are printed too.
    #[serde(default)]
    pub supplemental: bool,
}

fn yes() -> bool {
    true
}

fn one() -> u32 {
    1
}

/// The Device pages, Device properties and Part properties tabs of a PDF scheme (PAGE-048,
/// PAGE-049).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// The bookmarks carry the device tree.
    #[serde(default)]
    pub tree: bool,
    /// Device pages are generated; off: the device tree only.
    #[serde(default)]
    pub generate: bool,
    /// Which devices get a page: rows on the main function's properties, AND-combined.
    #[serde(default)]
    pub filter: Filter,
    #[serde(default = "default_areas")]
    pub areas: Vec<AreaRow>,
    /// The references list the placements of the device's functions.
    #[serde(default = "yes")]
    pub function_references: bool,
    /// The references list the report entries of the device.
    #[serde(default = "yes")]
    pub report_references: bool,
    #[serde(default = "default_device_properties")]
    pub device_properties: Vec<Property>,
    #[serde(default = "default_part_properties")]
    pub part_properties: Vec<Property>,
    #[serde(default)]
    pub assemblies: BreakUp,
    #[serde(default)]
    pub modules: BreakUp,
    /// How many levels of positions are broken up.
    #[serde(default = "one")]
    pub up_to_level: u32,
}

fn default_areas() -> Vec<AreaRow> {
    Area::ALL.map(|area| AreaRow { area, on: true }).to_vec()
}

fn default_device_properties() -> Vec<Property> {
    [
        function::FUNCTION_TEXT_KEY,
        "technical_characteristics",
        "object_description",
        "mounting_site_of_mounting_panel",
    ]
    .map(Property::new)
    .to_vec()
}

fn default_part_properties() -> Vec<Property> {
    [
        parts::NUMBER_KEY,
        "part.description",
        parts::MANUFACTURER_KEY,
        "part.type_number",
        "part.order_number",
    ]
    .map(Property::new)
    .to_vec()
}

impl Default for Config {
    fn default() -> Self {
        Config {
            tree: false,
            generate: false,
            filter: Filter::default(),
            areas: default_areas(),
            function_references: true,
            report_references: true,
            device_properties: default_device_properties(),
            part_properties: default_part_properties(),
            assemblies: BreakUp::default(),
            modules: BreakUp::default(),
            up_to_level: 1,
        }
    }
}

impl Config {
    /// The configuration in scheme value text `text`; the default for none or one that does
    /// not read.
    pub fn from_text(text: &str) -> Config {
        if text.trim().is_empty() {
            return Config::default();
        }
        toml::from_str(text).unwrap_or_default()
    }

    pub fn to_text(&self) -> String {
        toml::to_string(self).expect("the configuration serializes")
    }

    /// The areas output, in order.
    pub fn shown_areas(&self) -> impl Iterator<Item = Area> + '_ {
        self.areas.iter().filter(|a| a.on).map(|a| a.area)
    }
}

/// One line of an area: a name, its value, and what clicking it reaches.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub name: String,
    pub value: String,
    /// A function placement or report entry the line links to (PAGE-043).
    pub target: Option<ObjectId>,
    /// A sub-heading, such as the part the following lines describe.
    pub heading: bool,
}

/// One area of a device page as output.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub area: Area,
    pub lines: Vec<Line>,
}

/// One device's page (PAGE-044).
#[derive(Debug, Clone, PartialEq)]
pub struct DevicePage {
    /// The main function (else the first): what the header links to and what links here.
    pub main: ObjectId,
    /// Every function of the device.
    pub functions: Vec<ObjectId>,
    /// The full DT shown in the header.
    pub tag: String,
    pub sections: Vec<Section>,
}

/// How the pages and tree name things: a property's own name and a fixed term in the
/// output language.
pub struct Names<'a> {
    /// The output languages, first to last (PAGE-050).
    pub languages: &'a [Lang],
    /// A fixed term (English) in the first output language.
    pub term: &'a dyn Fn(&str) -> String,
}

impl Names<'_> {
    /// The name of property `p` of class `class`: its own from the scheme in the first
    /// output language that has one, else the property's name translated.
    fn property(&self, ctx: &Context<'_>, class: &str, p: &Property) -> String {
        if let Some(n) = self
            .languages
            .iter()
            .find_map(|l| p.name.get_exact(l))
            .or_else(|| p.name.0.values().next().map(String::as_str))
            .filter(|n| !n.trim().is_empty())
        {
            return n.to_string();
        }
        match ctx.registry.get(class, &p.key) {
            Some(d) => (self.term)(&d.name),
            None => p.key.clone(),
        }
    }
}

/// A value as printed; none for an empty, zero or missing one (PAGE-049: such lines are
/// left out).
fn printed(v: Option<Value>, ctx: &Context<'_>, languages: &[Lang]) -> Option<String> {
    let text = match v? {
        Value::Int(0) => return None,
        Value::Dec(0.0) => return None,
        Value::MlText(m) => languages
            .iter()
            .find_map(|l| m.get_exact(l))
            .or_else(|| m.0.values().next().map(String::as_str))
            .unwrap_or_default()
            .to_string(),
        other => other.display(&ctx.display),
    };
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// The parts device page lines describe: each referenced part of the device's functions,
/// assemblies and modules broken up as configured.
fn device_parts<'a>(ctx: &Context<'a>, functions: &[ObjectId], cfg: &Config) -> Vec<&'a Object> {
    let doc = ctx.doc;
    fn expand<'a>(
        doc: &'a crate::object::Document,
        part: &'a Object,
        cfg: &Config,
        level: u32,
        out: &mut Vec<&'a Object>,
    ) {
        let kind = part
            .get(parts::RECORD_TYPE_KEY)
            .and_then(Value::as_int)
            .unwrap_or(0);
        let rule = if kind == RecordType::Assembly.code() {
            cfg.assemblies
        } else if kind == RecordType::Module.code() {
            cfg.modules
        } else {
            BreakUp::default()
        };
        let positions = crate::part_structure::components(doc, part);
        if !rule.on || level == 0 || positions.is_empty() {
            out.push(part);
            return;
        }
        for (_, p) in positions {
            if parts::is_supplemental(p) && !rule.supplemental {
                continue;
            }
            expand(doc, p, cfg, level - 1, out);
        }
    }
    let mut out = Vec::new();
    for f in functions {
        for r in crate::part_reference::references(doc, *f) {
            let Some(part) = parts::find(
                doc,
                r.text(crate::part_reference::NUMBER_KEY),
                r.text(crate::part_reference::VARIANT_KEY),
            ) else {
                continue;
            };
            expand(doc, part, cfg, cfg.up_to_level.max(1), &mut out);
        }
    }
    out
}

/// The pages of the devices `cfg` lets through, in device order (PAGE-044, PAGE-048).
pub fn pages(ctx: &Context<'_>, cfg: &Config, names: &Names<'_>) -> Vec<DevicePage> {
    let doc = ctx.doc;
    let c = &ctx.completion;
    let mut reference_format = ctx.xref.format.clone();
    reference_format.full_structure = true;
    let mut out = Vec::new();
    for d in function::devices(doc, c) {
        if d.tag.is_empty() {
            continue;
        }
        let Some(main) = d
            .main
            .or_else(|| d.functions.first().copied())
            .and_then(|id| doc.get(id))
        else {
            continue;
        };
        if !cfg.filter.matches(main, &ctx.display) {
            continue;
        }
        let mut functions: Vec<&Object> =
            d.functions.iter().filter_map(|id| doc.get(*id)).collect();
        crate::xref::graphic_order(doc, &ctx.pages, &mut functions);
        let mut sections = Vec::new();
        for area in cfg.shown_areas() {
            let lines = match area {
                Area::DeviceProperties => cfg
                    .device_properties
                    .iter()
                    .filter_map(|p| {
                        let v =
                            printed(derived::value(ctx, main, &p.key, 0), ctx, names.languages)?;
                        Some(Line {
                            name: names.property(ctx, function::CLASS, p),
                            value: v,
                            target: None,
                            heading: false,
                        })
                    })
                    .collect(),
                Area::PartProperties => {
                    let mut lines = Vec::new();
                    for part in device_parts(ctx, &d.functions, cfg) {
                        lines.push(Line {
                            name: Part(part).number().to_string(),
                            value: Part(part).variant().to_string(),
                            target: None,
                            heading: true,
                        });
                        for p in &cfg.part_properties {
                            let Some(v) = printed(part.get(&p.key).cloned(), ctx, names.languages)
                            else {
                                continue;
                            };
                            lines.push(Line {
                                name: names.property(ctx, parts::CLASS, p),
                                value: v,
                                target: None,
                                heading: false,
                            });
                        }
                    }
                    lines
                }
                Area::References => {
                    let mut lines = Vec::new();
                    if cfg.function_references {
                        for f in functions.iter().filter(|f| Function(f).is_placed(doc)) {
                            lines.push(Line {
                                name: (names.term)(Function(f).representation().label()),
                                value: format!(
                                    "{} {}",
                                    crate::xref::location(
                                        doc,
                                        f,
                                        None,
                                        &ctx.pages,
                                        &reference_format
                                    ),
                                    crate::device_tree::function_label(f)
                                ),
                                target: Some(f.id),
                                heading: false,
                            });
                        }
                    }
                    if cfg.report_references {
                        let mut seen = std::collections::BTreeSet::new();
                        for f in &functions {
                            for e in crate::report::entries_of(doc, f.id) {
                                let Some(page) = e.parent.and_then(|p| doc.get(p)) else {
                                    continue;
                                };
                                // One line per report page.
                                if !seen.insert(page.id) {
                                    continue;
                                }
                                lines.push(Line {
                                    name: (names.term)("Report"),
                                    value: crate::page::PageRef(page).full_name(&ctx.pages),
                                    target: Some(e.id),
                                    heading: false,
                                });
                            }
                        }
                    }
                    lines
                }
            };
            sections.push(Section { area, lines });
        }
        out.push(DevicePage {
            main: main.id,
            functions: d.functions.clone(),
            tag: crate::device_tag::shown(doc, main, c),
            sections,
        });
    }
    out
}

/// What a device tree node reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A function's placement.
    Placement(ObjectId),
    /// The device page of the device with this main function.
    DevicePage(ObjectId),
}

/// One bookmark of the device tree: its path below the tree's root and what it reaches.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeEntry {
    pub path: Vec<String>,
    pub target: Target,
}

/// The device tree (PAGE-044): structure, device, representation type and the placed
/// functions, as the device navigator shows them. A device and its representation types
/// reach the device's page in `pages`, else their first placement; a device with neither is
/// left out. Entries come parents first, so each node takes the first entry's target.
pub fn tree(
    ctx: &Context<'_>,
    pages: &[DevicePage],
    term: &dyn Fn(&str) -> String,
) -> Vec<TreeEntry> {
    let doc = ctx.doc;
    let mut out = Vec::new();
    for s in crate::device_tree::tree(ctx, None) {
        let structure = s.name.filter(|n| !n.is_empty());
        for d in s.devices.iter().filter(|d| !d.tag.is_empty()) {
            let page = pages
                .iter()
                .find(|p| d.functions.iter().any(|f| p.functions.contains(&f.id)))
                .map(|p| Target::DevicePage(p.main));
            let placed: Vec<&crate::device_tree::FunctionRow> =
                d.functions.iter().filter(|f| f.page.is_some()).collect();
            let Some(device_target) =
                page.or_else(|| placed.first().map(|f| Target::Placement(f.id)))
            else {
                continue;
            };
            let base: Vec<String> = structure.iter().cloned().chain([d.name.clone()]).collect();
            out.push(TreeEntry {
                path: base.clone(),
                target: device_target,
            });
            for f in placed {
                let representation = term(f.representation.label());
                let mut rep_path = base.clone();
                rep_path.push(representation);
                if !out.iter().any(|e| e.path == rep_path) {
                    out.push(TreeEntry {
                        path: rep_path.clone(),
                        target: page.unwrap_or(Target::Placement(f.id)),
                    });
                }
                let label = doc
                    .get(f.id)
                    .map(crate::device_tree::function_label)
                    .unwrap_or_else(|| f.label.clone());
                let mut path = rep_path;
                path.push(label);
                out.push(TreeEntry {
                    path,
                    target: Target::Placement(f.id),
                });
            }
        }
    }
    out
}
