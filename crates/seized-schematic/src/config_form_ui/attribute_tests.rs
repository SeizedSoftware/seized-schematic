//! Every attribute of the form UI schema has an effect (T14.26): each is rendered in a sample
//! without and with it, and what is painted has to differ. An attribute that shows only when the
//! element is used is named with the test that uses it.

use super::tests::model;
use super::*;
use crate::actions::tests::{Checked, test_state};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use seized_io::config_form_schema as schema;

/// A tag, a sample with `@` where its attributes go, and the attributes tried in it one by
/// one.
type Sample = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

const WIDTHS: &[(&str, &str)] = &[
    ("hSize", "3"),
    ("hSizeMin", "60"),
    ("hSizeMax", "3"),
    ("hSizePx", "25"),
    ("hSizeMinPx", "500"),
    ("hSizeMaxPx", "25"),
];
const HEIGHTS: &[(&str, &str)] = &[
    ("vSize", "6"),
    ("vSizeMin", "6"),
    ("vSizePx", "90"),
    ("vSizeMinPx", "90"),
];
/// Limits below the natural height, for elements that scroll what has no room.
const HEIGHT_LIMITS: &[(&str, &str)] = &[("vSizeMax", "1"), ("vSizeMaxPx", "12")];
const LOOKS: &[(&str, &str)] = &[
    ("font", "Arial-bold-20"),
    ("fColor", "200,0,0"),
    ("bColor", "0,200,0"),
];

/// What is painted differs with each of these.
const SAMPLES: &[Sample] = &[
    (
        "form",
        "<form id='main' title='Main' @><input receiver=\"parameter('Place')\"/></form>",
        &[("readonly", "true"), ("bColor", "0,200,0")],
    ),
    (
        "group",
        "<group title='G' @><input receiver=\"parameter('Place')\"/><label>a</label><label>b</label></group>",
        &[
            ("font", "Arial-bold-20"),
            ("bColor", "0,200,0"),
            ("twistie", "false"),
            ("expanded", "false"),
            ("readonly", "true"),
            ("visible", "false"),
        ],
    ),
    (
        "group",
        "<group title='G' @><input receiver=\"parameter('Place')\"/><label>a</label><label>b</label></group>",
        WIDTHS,
    ),
    (
        "group",
        "<group title='G' @><input receiver=\"parameter('Place')\"/><label>a</label><label>b</label></group>",
        HEIGHTS,
    ),
    (
        "group",
        "<group title='G' @><input receiver=\"parameter('Place')\"/><label>a</label><label>b</label></group>",
        HEIGHT_LIMITS,
    ),
    (
        "line",
        "<line @><input receiver=\"parameter('Place')\"/></line>",
        &[("readonly", "true"), ("visible", "false")],
    ),
    (
        "gap",
        "<line><label>a</label><gap @/><label>b</label></line>",
        &[("hSizePx", "70")],
    ),
    (
        "tabbedPane",
        "<tabbedPane @><tab title='T'><input receiver=\"parameter('Place')\"/></tab></tabbedPane>",
        &[("readonly", "true")],
    ),
    (
        "tab",
        "<tabbedPane><tab title='T' @><input receiver=\"parameter('Place')\"/></tab></tabbedPane>",
        &[("readonly", "true")],
    ),
    (
        "label",
        "<label @>A label with some text</label>",
        &[
            ("text", "'other'"),
            ("style", "right"),
            ("visible", "false"),
        ],
    ),
    ("label", "<label @>A label with some text</label>", LOOKS),
    ("label", "<label @>A label with some text</label>", WIDTHS),
    ("label", "<label @>A label with some text</label>", HEIGHTS),
    (
        "label",
        "<label style='vertical' @>One&#10;Two&#10;Three</label>",
        HEIGHT_LIMITS,
    ),
    (
        "input",
        "<input receiver=\"parameter('Place')\" @/>",
        &[
            ("type", "check"),
            ("key", "name"),
            ("style", "multi"),
            ("readonly", "true"),
            ("visible", "false"),
        ],
    ),
    ("input", "<input receiver=\"parameter('Place')\" @/>", LOOKS),
    (
        "input",
        "<input receiver=\"parameter('Place')\" @/>",
        WIDTHS,
    ),
    (
        "input",
        "<input receiver=\"parameter('Place')\" @/>",
        HEIGHTS,
    ),
    (
        "input",
        "<input receiver=\"parameter('Place')\" style='vertical' @/>",
        HEIGHT_LIMITS,
    ),
    (
        "input",
        "<input type='combo' values=\"'a','Hall'\" receiver=\"parameter('Place')\" @/>",
        &[
            ("editable", "true"),
            ("hSizePx", "250"),
            ("font", "Arial-italic-18"),
        ],
    ),
    (
        "input",
        "<input type='toggle' receiver=\"parameter('On')\" @/>",
        &[("text", "Pressed"), ("img", "'arrow.png'"), ("id", "named")],
    ),
    (
        "progressBar",
        "<progressBar @/>",
        &[("type", "graphic"), ("visible", "false")],
    ),
    ("progressBar", "<progressBar type='both' @/>", LOOKS),
    (
        "progressBar",
        "<progressBar type='both' @/>",
        &[
            ("hSize", "3"),
            ("hSizeMin", "60"),
            ("hSizeMax", "3"),
            ("hSizePx", "25"),
            ("hSizeMinPx", "500"),
            ("hSizeMaxPx", "25"),
            ("vSize", "6"),
            ("vSizeMin", "6"),
            ("vSizeMax", "0.5"),
            ("vSizePx", "90"),
            ("vSizeMinPx", "90"),
            ("vSizeMaxPx", "8"),
        ],
    ),
    (
        "table",
        "<table @><td><label>a</label></td><td><input receiver=\"parameter('Place')\" hSizePx='40'/></td></table>",
        &[
            ("columns", "2"),
            ("border", "3"),
            ("cellPadding", "20"),
            ("cellSpacing", "20"),
            ("readonly", "true"),
            ("visible", "false"),
        ],
    ),
    (
        "table",
        "<table width='100' border='1' @><td><label>a</label></td></table>",
        &[("align", "right"), ("boColor", "200,0,0")],
    ),
    (
        "table",
        "<table border='1' @><td><label>a</label></td></table>",
        &[("width", "50%")],
    ),
    (
        "colGroup",
        "<table columns='3' border='1'><colGroup @/><td><input receiver=\"parameter('Place')\" hSizePx='40'/></td><td><label>b</label></td><td><label>c&#10;c&#10;c</label></td></table>",
        &[
            ("width", "100"),
            ("align", "right"),
            ("valign", "top"),
            ("bColor", "0,200,0"),
            ("readonly", "true"),
        ],
    ),
    (
        "colGroup",
        "<table columns='3' border='1'><colGroup width='60' @/><td><label>a</label></td><td><label>b</label></td><td><label>c</label></td></table>",
        &[("span", "2")],
    ),
    (
        "col",
        "<table columns='3' border='1'><colGroup><col @/></colGroup><td><input receiver=\"parameter('Place')\" hSizePx='40'/></td><td><label>b</label></td><td><label>c&#10;c&#10;c</label></td></table>",
        &[
            ("width", "100"),
            ("align", "right"),
            ("valign", "bottom"),
            ("bColor", "0,200,0"),
            ("readonly", "true"),
        ],
    ),
    (
        "col",
        "<table columns='3' border='1'><colGroup><col width='60' @/></colGroup><td><label>a</label></td><td><label>b</label></td><td><label>c</label></td></table>",
        &[("span", "2")],
    ),
    (
        "rowGroup",
        "<table border='1'><rowGroup @/><td><input receiver=\"parameter('Place')\"/></td></table>",
        &[("height", "80"), ("readonly", "true")],
    ),
    (
        "row",
        "<table border='1'><rowGroup><row @/></rowGroup><td><input receiver=\"parameter('Place')\"/></td></table>",
        &[("height", "80"), ("readonly", "true")],
    ),
    (
        "td",
        "<table columns='2' border='1'><td @><input receiver=\"parameter('Place')\" hSizePx='40'/></td><td><label>b&#10;b&#10;b</label></td><td><label>c</label></td></table>",
        &[
            ("align", "center"),
            ("valign", "top"),
            ("bColor", "0,200,0"),
            ("colSpan", "2"),
            ("rowSpan", "2"),
            ("readonly", "true"),
            ("visible", "false"),
        ],
    ),
    (
        "pureTable",
        ROWS,
        &[
            ("width", "150"),
            ("height", "150"),
            ("rows", "5"),
            ("rowsMin", "9"),
            ("rowsMax", "4"),
            ("visible", "false"),
        ],
    ),
    (
        "pureTable",
        "<pureTable width='fitToForm' receiver=\"List{1,2,3,4}\" variable='x' @><column heading='H'><label text='x'/></column></pureTable>",
        &[("minWidth", "900"), ("maxWidth", "120")],
    ),
    (
        "pureTable",
        "<pureTable height='fillForm' receiver=\"List{1,2,3,4}\" variable='x' @><column heading='H'><label text='x'/></column></pureTable>",
        &[("minHeight", "900"), ("maxHeight", "120")],
    ),
    (
        "pureTable",
        "<pureTable receiver=\"List{1,2,3,4}\" variable='x' @><column heading='H'><input receiver=\"parameter('Place')\"/></column></pureTable>",
        &[("readonly", "true")],
    ),
    (
        "pureTable",
        WIDE,
        &[("freezeLeft", "1"), ("freezeRight", "1")],
    ),
    (
        "pureTable",
        "<pureTable freezeLeft='1' receiver=\"List{1,2,3,4}\" variable='x' @><column heading='A'><label text='x'/></column><column heading='B'><label text='x'/></column><column heading='C'><label text='x'/></column></pureTable>",
        &[("columnsMax", "1")],
    ),
    (
        "column",
        "<pureTable receiver=\"List{1,2,3}\" variable='x'><column heading='H' @><input receiver=\"parameter('Place')\"/></column></pureTable>",
        &[
            ("readonly", "true"),
            ("visible", "false"),
            ("hSize", "40"),
            ("hSizeMin", "40"),
            ("hSizeMax", "4"),
            ("hSizePx", "250"),
            ("hSizeMinPx", "250"),
            ("hSizeMaxPx", "35"),
        ],
    ),
    (
        "columnFilter",
        "<pureTable receiver=\"List{'a1','a2','B1'}\" variable='x'><column heading='H'><label text='x'/></column><filters><columnFilter @/></filters></pureTable>",
        &[("type", "combo"), ("filter", "a*")],
    ),
    (
        "columnFilter",
        "<pureTable receiver=\"List{'a1','a2','B1'}\" variable='x'><column heading='H'><label text='x'/></column><filters><columnFilter filter='b*' @/></filters></pureTable>",
        &[("caseSensitive", "false")],
    ),
    (
        "img",
        "<img src=\"'arrow.png'\" @/>",
        &[("visible", "false")],
    ),
    (
        "tree",
        "<tree root='this' @/>",
        &[
            ("bColor", "0,200,0"),
            ("fColor", "200,0,0"),
            ("font", "Arial-bold-20"),
            ("visible", "false"),
        ],
    ),
    (
        "tree",
        "<tree root='this' bColor='0,200,0' @><treeNode name=\"'a long name of a node'\"/></tree>",
        WIDTHS,
    ),
    ("tree", "<tree root='this' @/>", HEIGHTS),
    (
        "tree",
        "<tree root='this' @><treeNode icon=\"'tall.png'\"/></tree>",
        HEIGHT_LIMITS,
    ),
    (
        "treeNode",
        "<tree root='this'><treeNode @/></tree>",
        &[
            ("children", "List{this}"),
            ("name", "'N ' + node.name"),
            ("icon", "'arrow.png'"),
        ],
    ),
    (
        "action",
        "<action name='config.save' @>Save the model</action>",
        &[
            ("type", "button"),
            ("text", "'other'"),
            ("img", "'arrow.png'"),
            ("showIcon", "false"),
            ("showImg", "false"),
            ("readonly", "true"),
            ("visible", "false"),
        ],
    ),
    (
        "action",
        "<action name='config.save' @>Save the model</action>",
        LOOKS,
    ),
    (
        "action",
        "<action name='config.save' type='button' @>Save the model</action>",
        WIDTHS,
    ),
    (
        "action",
        "<action name='config.save' type='button' @>Save the model</action>",
        HEIGHTS,
    ),
    (
        "action",
        "<action name='config.save' type='button' font='Arial-bold-40' @>Save</action>",
        HEIGHT_LIMITS,
    ),
    (
        "instantiation",
        "<instantiation receiver=\"'Slots'\" type='link' @/>",
        &[
            ("text", "Insert"),
            ("img", "'arrow.png'"),
            ("readonly", "true"),
            ("visible", "false"),
        ],
    ),
    (
        "instantiation",
        "<instantiation receiver=\"'Slots'\" type='combo' @/>",
        &[("prefetch", "true")],
    ),
    (
        "instantiation",
        "<instantiation receiver=\"'Slots'\" type='button' text='Insert a motor' @/>",
        LOOKS,
    ),
    (
        "instantiation",
        "<instantiation receiver=\"'Slots'\" type='button' text='Insert a motor' @/>",
        WIDTHS,
    ),
    (
        "instantiation",
        "<instantiation receiver=\"'Slots'\" type='button' text='Insert a motor' @/>",
        HEIGHTS,
    ),
    (
        "instantiation",
        "<instantiation receiver=\"'Slots'\" type='button' font='Arial-bold-40' @/>",
        HEIGHT_LIMITS,
    ),
    (
        "include",
        "<include ref='part' receiver='this' @/>",
        &[
            ("showButtons", "DELETE"),
            ("readonly", "true"),
            ("visible", "false"),
        ],
    ),
    (
        "open",
        "<open ref='part' receiver='this' text='Open the part' @/>",
        &[
            ("type", "button"),
            ("img", "'arrow.png'"),
            ("readonly", "true"),
            ("visible", "false"),
        ],
    ),
    (
        "open",
        "<open ref='part' receiver='this' @/>",
        &[("text", "Other")],
    ),
    (
        "open",
        "<open ref='part' receiver='this' text='Open the part' @/>",
        LOOKS,
    ),
    (
        "open",
        "<open ref='part' type='button' receiver='this' text='Open the part' @/>",
        WIDTHS,
    ),
    (
        "open",
        "<open ref='part' type='button' receiver='this' text='Open the part' @/>",
        HEIGHTS,
    ),
    (
        "open",
        "<open ref='part' type='button' receiver='this' text='Open' font='Arial-bold-40' @/>",
        HEIGHT_LIMITS,
    ),
    (
        "browser",
        "<browser url='www.example.org' @/>",
        &[("readonly", "true"), ("visible", "false")],
    ),
    // As large as its place and 300 pixels high by itself, so its least sizes are larger here.
    (
        "browser",
        "<browser url='www.example.org' @/>",
        &[
            ("hSize", "20"),
            ("hSizeMin", "200"),
            ("hSizeMax", "20"),
            ("hSizePx", "150"),
            ("hSizeMinPx", "1500"),
            ("hSizeMaxPx", "150"),
            ("vSize", "6"),
            ("vSizeMin", "30"),
            ("vSizeMax", "6"),
            ("vSizePx", "90"),
            ("vSizeMinPx", "400"),
            ("vSizeMaxPx", "90"),
        ],
    ),
    (
        "mailto",
        "<mailto to='a@b.c' text='Write a mail' @/>",
        &[
            ("type", "button"),
            ("img", "'arrow.png'"),
            ("readonly", "true"),
            ("visible", "false"),
        ],
    ),
    ("mailto", "<mailto to='a@b.c' @/>", &[("text", "Other")]),
    (
        "mailto",
        "<mailto to='a@b.c' text='Write a mail' @/>",
        LOOKS,
    ),
    (
        "mailto",
        "<mailto to='a@b.c' type='button' text='Write a mail' @/>",
        WIDTHS,
    ),
    (
        "mailto",
        "<mailto to='a@b.c' type='button' text='Write a mail' @/>",
        HEIGHTS,
    ),
    (
        "mailto",
        "<mailto to='a@b.c' type='button' text='Write' font='Arial-bold-40' @/>",
        HEIGHT_LIMITS,
    ),
];

const ROWS: &str = "<pureTable receiver=\"List{1,2,3,4,5,6,7}\" variable='x' @><column heading='H'><label text='x'/></column></pureTable>";
const WIDE: &str = "<pureTable receiver=\"List{1,2}\" variable='x' @><column heading='A' hSizePx='300'><label text='x'/></column><column heading='B' hSizePx='300'><label text='x'/></column><column heading='C' hSizePx='300'><label text='x'/></column></pureTable>";

/// Attributes that show when their element is used, and the test that uses them.
const USED: &[(&str, &str, &str)] = &[
    (
        "form",
        "id title img visible lazy",
        "pages_tabs_popups_and_containers",
    ),
    ("tab", "title", "pages_tabs_popups_and_containers"),
    (
        "messageForm",
        "id title",
        "pages_tabs_popups_and_containers",
    ),
    ("messageIcon", "type", "pages_tabs_popups_and_containers"),
    ("messageText", "text", "pages_tabs_popups_and_containers"),
    (
        "fileSelectionForm",
        "id title",
        "pages_tabs_popups_and_containers",
    ),
    ("pathLocation", "text", "pages_tabs_popups_and_containers"),
    ("ext", "name", "pages_tabs_popups_and_containers"),
    (
        "formContentArea",
        "id title lazy",
        "pages_tabs_popups_and_containers",
    ),
    (
        "formContentArea",
        "img bColor visible readonly",
        "a_content_area_shows_its_image_and_colour",
    ),
    ("group", "title", "pages_tabs_popups_and_containers"),
    (
        "label",
        "id",
        "the_attributes_without_an_effect_are_accepted",
    ),
    ("label", "link tooltip", "fields_links_lists_and_formatting"),
    (
        "input",
        "receiver write link values autoselect tooltip",
        "fields_links_lists_and_formatting",
    ),
    (
        "input",
        "visibleItemCount",
        "lists_show_as_many_entries_as_asked",
    ),
    (
        "pureTable",
        "id receiver variable selectionMode",
        "static_and_data_tables",
    ),
    (
        "column",
        "heading selectionReceiver selectionValue",
        "static_and_data_tables",
    ),
    ("column", "tooltip", "a_column_explains_its_cells"),
    (
        "columnFilter",
        "style",
        "a_multi_filter_takes_several_values",
    ),
    (
        "img",
        "src tooltip",
        "images_trees_events_loops_and_placement",
    ),
    ("tree", "root", "images_trees_events_loops_and_placement"),
    (
        "action",
        "id name arguments",
        "a_form_page_renders_writes_runs_and_saves",
    ),
    (
        "action",
        "tooltip",
        "navigation_dialogs_mnemonics_mail_and_tooltips",
    ),
    (
        "action",
        "refresh",
        "an_action_keeps_its_caption_until_refreshed",
    ),
    (
        "performEvent",
        "name arguments",
        "images_trees_events_loops_and_placement",
    ),
    (
        "loop",
        "receiver variable",
        "images_trees_events_loops_and_placement",
    ),
    (
        "switch",
        "receiver",
        "images_trees_events_loops_and_placement",
    ),
    (
        "switch",
        "variable",
        "the_attributes_without_an_effect_are_accepted",
    ),
    ("case", "on", "images_trees_events_loops_and_placement"),
    (
        "case",
        "variable",
        "the_attributes_without_an_effect_are_accepted",
    ),
    (
        "default",
        "on variable",
        "the_attributes_without_an_effect_are_accepted",
    ),
    (
        "instantiation",
        "receiver type name alwaysShowDialog",
        "images_trees_events_loops_and_placement",
    ),
    (
        "instantiation",
        "visibleItemCount",
        "lists_show_as_many_entries_as_asked",
    ),
    (
        "instantiation",
        "tooltip",
        "an_instantiation_explains_itself",
    ),
    (
        "include",
        "ref receiver",
        "images_trees_events_loops_and_placement",
    ),
    (
        "open",
        "ref receiver tooltip",
        "navigation_dialogs_mnemonics_mail_and_tooltips",
    ),
    (
        "link",
        "ref receiver",
        "navigation_dialogs_mnemonics_mail_and_tooltips",
    ),
    (
        "dialog",
        "title buttons",
        "navigation_dialogs_mnemonics_mail_and_tooltips",
    ),
    (
        "dialog",
        "visible hSize hSizeMin hSizeMax hSizePx hSizeMinPx hSizeMaxPx vSize vSizeMin vSizeMax vSizePx vSizeMinPx vSizeMaxPx",
        "a_dialog_takes_its_size",
    ),
    (
        "command",
        "event name arguments",
        "navigation_dialogs_mnemonics_mail_and_tooltips",
    ),
    (
        "browser",
        "url",
        "navigation_dialogs_mnemonics_mail_and_tooltips",
    ),
    (
        "browser",
        "type",
        "the_attributes_without_an_effect_are_accepted",
    ),
    (
        "mailto",
        "to cc bcc subject body tooltip",
        "navigation_dialogs_mnemonics_mail_and_tooltips",
    ),
    (
        "tooltip",
        "page",
        "navigation_dialogs_mnemonics_mail_and_tooltips",
    ),
    (
        "tooltip",
        "movable resizable showMenu hSize hSizeMin hSizeMax hSizePx hSizeMinPx hSizeMaxPx vSize vSizeMin vSizeMax vSizePx vSizeMinPx vSizeMaxPx",
        "a_page_tooltip_takes_its_size_and_menu",
    ),
    (
        "numberRangeValidator",
        "start end message",
        "validators_decorators_inheritance_and_start_options",
    ),
    (
        "contentValidator",
        "javaRegEx message",
        "validators_decorators_inheritance_and_start_options",
    ),
    (
        "keyValidator",
        "javaRegEx",
        "validators_decorators_inheritance_and_start_options",
    ),
];

type H = Harness<'static, Checked>;

/// A page over component M1 of [`model`], its class with the parameters Place (`Hall`) and On
/// and the placeholder Slots, beside the images `arrow.png` and `tall.png`.
fn page_of(dir: &std::path::Path, size: egui::Vec2) -> (H, ObjectId, ObjectId) {
    for (name, w, h) in [("arrow.png", 30, 12), ("tall.png", 12, 60)] {
        image::RgbaImage::from_pixel(w, h, image::Rgba([200, 0, 0, 255]))
            .save(dir.join(name))
            .unwrap();
    }
    let mut s = test_state(dir);
    let m1 = model(&mut s, dir);
    let doc = s.config_doc().unwrap().clone();
    let motor = cc::class_named(&doc, "L.Motor").unwrap().id;
    let mut work = doc.clone();
    let mut cs = Vec::new();
    let (_, c) = cc::add_parameter(&work, motor, "On", "Boolean", "", "").unwrap();
    seized_core::command::apply_raw(&mut work, vec![c.clone()]);
    cs.push(c);
    let (_, c) = cc::add_placeholder(&work, motor, "Slots", "L.Motor", "0..9").unwrap();
    cs.push(c);
    cs.extend(cc::set_levels(motor, &["Motor".into()], true));
    s.config_commit("sample", cs).unwrap();
    s.set_config_value(m1, "Place", "Hall").unwrap();
    s.workbench().unwrap().forms.progress = 0.4;
    let h = Harness::<Checked>::builder()
        .with_size(size)
        .build_ui_state(
            move |ui: &mut egui::Ui, s: &mut Checked| show(s, ui, m1, cfm::page_key("main")),
            s,
        );
    (h, m1, motor)
}

/// Shows form UI `xml` as for the first time.
fn put(h: &mut H, motor: ObjectId, xml: &str) {
    seized_io::config_form_ui::parse(xml).unwrap_or_else(|e| panic!("{e}\n{xml}"));
    h.state_mut()
        .config_commit("form", vec![cfm::set_form_ui(motor, xml)])
        .unwrap();
    let progress = h.state_mut().workbench().unwrap().forms.progress;
    h.state_mut().workbench().unwrap().forms = FormState {
        progress,
        ..FormState::default()
    };
    h.ctx.memory_mut(|m| *m = egui::Memory::default());
    h.state_mut().tables.clear();
    h.run_steps(4);
}

fn document(body: &str) -> String {
    let page = if body.starts_with("<form") {
        body.to_string()
    } else {
        format!("<form id='main' title='Main'>{body}<label>after</label></form>")
    };
    format!(
        "<uis>{page}<form id='part' title='Part'><input receiver=\"parameter('Place')\"/></form></uis>"
    )
}

#[test]
fn every_attribute_changes_what_is_painted() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, motor) = page_of(tmp.path(), egui::vec2(700.0, 400.0));
    let mut without_effect = Vec::new();
    for (tag, sample, attributes) in SAMPLES {
        put(&mut h, motor, &document(&sample.replace(" @", "")));
        let plain = h.output().shapes.clone();
        for (name, value) in *attributes {
            let with = document(&sample.replace(" @", &format!(" {name}=\"{value}\"")));
            put(&mut h, motor, &with);
            if h.output().shapes == plain {
                without_effect.push(format!("{tag} {name}"));
            }
        }
    }
    assert!(without_effect.is_empty(), "no effect: {without_effect:#?}");
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn every_attribute_of_the_schema_is_rendered_somewhere() {
    let here = include_str!("attribute_tests.rs");
    let there = include_str!("../config_form_ui.rs");
    let mut tested: Vec<(&str, &str)> = SAMPLES
        .iter()
        .flat_map(|(tag, _, a)| a.iter().map(|(name, _)| (*tag, *name)))
        .collect();
    for (tag, names, test) in USED {
        let f = format!("fn {test}(");
        assert!(
            here.contains(&f) || there.contains(&f),
            "there is no test {test}"
        );
        for name in names.split(' ') {
            assert!(
                schema::attributes(tag).any(|a| a.name == name),
                "{tag} has no {name}"
            );
            tested.push((tag, name));
        }
    }
    let missing: Vec<String> = schema::catalogue()
        .into_iter()
        .flat_map(|tag| schema::attributes(tag).map(move |a| (tag, a.name)))
        .filter(|x| !tested.contains(x))
        .map(|(tag, name)| format!("{tag} {name}"))
        .collect();
    assert!(missing.is_empty(), "untested: {missing:#?}");
}

#[test]
fn the_attributes_without_an_effect_are_accepted() {
    // ECU-028: `on` and `variable` of the default are ignored. ECU-036: the browser engine is
    // the system's. An `id` only names the element.
    let xml = document(
        "<label id='x'>one</label><browser url='www.example.org' type='iexplorer' \
         vSizePx='90'/><pureTable receiver=\"List{1}\" variable='x'><column heading='H'>\
         <switch receiver='x' variable='y'><case on='1' variable='y'><label>two</label></case>\
         <default on='2' variable='z'><label>three</label></default></switch></column></pureTable>",
    );
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, motor) = page_of(tmp.path(), egui::vec2(700.0, 400.0));
    put(&mut h, motor, &xml);
    for shown in ["one", "two", "www.example.org"] {
        assert!(h.query_by_label(shown).is_some(), "{shown}");
    }
}

#[test]
fn a_content_area_shows_its_image_and_colour() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, m1, motor) = page_of(tmp.path(), egui::vec2(700.0, 400.0));
    let area = |attributes: &str| {
        format!(
            "<uis><form id='main' title='Main'/><formContentArea id='c' title='Area' {attributes}>\
             <input id='In' receiver=\"parameter('Place')\"/></formContentArea></uis>"
        )
    };
    let open = |h: &mut H, attributes: &str| {
        put(h, motor, &area(attributes));
        let r = h.state_mut().open_form_popup(m1, "c");
        h.run_steps(4);
        r
    };
    open(&mut h, "").unwrap();
    let plain = h.output().shapes.clone();
    open(&mut h, "bColor='0,200,0'").unwrap();
    assert!(h.output().shapes != plain);
    open(&mut h, "img='arrow.png'").unwrap();
    assert!(h.query_by_label("arrow.png").is_some(), "its image");
    open(&mut h, "readonly='true'").unwrap();
    assert!(h.get_by_label("In").accesskit_node().is_disabled());
    // A hidden area does not open.
    assert!(open(&mut h, "visible='false'").is_err());
    assert!(h.query_by_label("In").is_none());
}

#[test]
fn lists_show_as_many_entries_as_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, motor) = page_of(tmp.path(), egui::vec2(700.0, 600.0));
    let mut height = |element: &str, label: &str, entry: &str| {
        put(&mut h, motor, &document(element));
        h.get_by_label(label).click();
        h.run_steps(4);
        let _ = h
            .get_all_by_label_contains(entry)
            .next()
            .expect("the open list");
        h.ctx
            .memory(|m| {
                m.layer_ids()
                    .filter(|l| l.order == egui::Order::Foreground)
                    .filter_map(|l| m.area_rect(l.id))
                    .map(|r| r.height() as i32)
                    .max()
            })
            .expect("the open list")
    };
    let combo = |n: u32| {
        format!(
            "<input id='C' type='combo' visibleItemCount='{n}' receiver=\"parameter('Place')\" \
             values=\"'v1','v2','v3','v4','v5','v6','v7','v8','v9'\"/>"
        )
    };
    let (three, six) = (height(&combo(3), "C", "v1"), height(&combo(6), "C", "v1"));
    assert!(six > three + 30, "{three} {six}");
    let list = |n: u32| {
        format!(
            "<instantiation receiver=\"'Slots'\" type='combo' text='I' visibleItemCount='{n}'/>"
        )
    };
    // One candidate only: the list is as high as it.
    height(&list(4), "I", "L.Motor");
}

#[test]
fn a_column_explains_its_cells() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, motor) = page_of(tmp.path(), egui::vec2(700.0, 400.0));
    put(
        &mut h,
        motor,
        &document(
            "<pureTable receiver=\"List{7}\" variable='x'><column heading='H' tooltip='The number'>\
             <label text='x'/></column></pureTable>",
        ),
    );
    h.get_by_label("7").hover();
    h.run_steps(60);
    assert!(h.query_by_label("The number").is_some());
}

#[test]
fn an_instantiation_explains_itself() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, motor) = page_of(tmp.path(), egui::vec2(700.0, 400.0));
    put(
        &mut h,
        motor,
        &document(
            "<instantiation receiver=\"'Slots'\" type='button' text='Insert' tooltip='A motor'/>",
        ),
    );
    h.get_by_label("Insert").hover();
    h.run_steps(60);
    assert!(h.query_by_label("A motor").is_some());
}

#[test]
fn a_multi_filter_takes_several_values() {
    // ECU-022: a list with check boxes; the rows with any of the marked values stay.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, motor) = page_of(tmp.path(), egui::vec2(700.0, 400.0));
    put(
        &mut h,
        motor,
        &document(
            "<pureTable id='T' receiver=\"List{'a','ab','c'}\" variable='x'><column heading='H'>\
             <label text=\"'row ' + x\"/></column><filters><columnFilter type='combo' \
             style='multi'/></filters></pureTable>",
        ),
    );
    h.get_by_label("Filter H").click();
    h.run_steps(4);
    for value in ["row a", "row c"] {
        h.get_by_role_and_label(egui::Role::CheckBox, value).click();
        h.run_steps(4);
    }
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    let rows = |h: &H, t: &str| h.query_all_by_label(t).count();
    assert_eq!(
        [rows(&h, "row a"), rows(&h, "row ab"), rows(&h, "row c")],
        [1, 0, 1],
        "row ab starts like row a, and is another value"
    );
}

#[test]
fn an_action_keeps_its_caption_until_refreshed() {
    // ECU-025: `refresh="false"` keeps the element as it was built.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, m1, motor) = page_of(tmp.path(), egui::vec2(700.0, 400.0));
    put(
        &mut h,
        motor,
        &document(
            "<action name='config.save' text=\"'live ' + $Place\"/>\
             <action name='config.save' refresh='false' text=\"'kept ' + $Place\"/>",
        ),
    );
    h.state_mut().set_config_value(m1, "Place", "Yard").unwrap();
    h.run_steps(3);
    assert!(h.query_by_label("live Yard").is_some());
    assert!(h.query_by_label("kept Hall").is_some());
    h.key_press(egui::Key::F5);
    h.run_steps(3);
    assert!(h.query_by_label("kept Yard").is_some());
}

#[test]
fn a_dialog_takes_its_size() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, motor) = page_of(tmp.path(), egui::vec2(700.0, 500.0));
    let mut size = |attributes: &str| {
        put(
            &mut h,
            motor,
            &document(&format!(
                "<open ref='part' receiver='this' text='Go'><dialog title='D' buttons='cancel' \
                 {attributes}/></open>"
            )),
        );
        h.get_by_label("Go").click();
        h.run_steps(5);
        let cancel = h.query_by_label("Cancel").map(|n| n.rect());
        let title = h.query_by_label("D").map(|n| n.rect());
        cancel
            .zip(title)
            .map(|(c, t)| (c.top() - t.top(), t.left()))
    };
    let (height, left) = size("").unwrap();
    for (a, taller) in [
        ("vSize='12'", true),
        ("vSizeMin='12'", true),
        ("vSizePx='200'", true),
        ("vSizeMinPx='200'", true),
        ("vSizeMax='0.5'", false),
        ("vSizeMaxPx='8'", false),
    ] {
        let (h2, _) = size(a).unwrap();
        assert!(
            if taller {
                h2 > height + 50.0
            } else {
                h2 < height - 3.0
            },
            "{a}: {h2} {height}"
        );
    }
    // The dialog is in the middle: a wider one starts further to the left.
    for (a, wider) in [
        ("hSize='70'", true),
        ("hSizeMin='70'", true),
        ("hSizePx='600'", true),
        ("hSizeMinPx='600'", true),
        ("hSizeMax='5'", false),
        ("hSizeMaxPx='60'", false),
    ] {
        let (_, l) = size(a).unwrap();
        assert!(
            if wider {
                l < left - 20.0
            } else {
                l > left + 5.0
            },
            "{a}: {l} {left}"
        );
    }
    assert!(
        size("visible='false'").is_none(),
        "the page opens without a dialog"
    );
}

#[test]
fn a_page_tooltip_takes_its_size_and_menu() {
    // ECU-038.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, m1, motor) = page_of(tmp.path(), egui::vec2(900.0, 700.0));
    fn open(h: &mut H, motor: ObjectId, attributes: &str) -> egui::Rect {
        put(
            h,
            motor,
            &document(&format!(
                "<label>Hover<tooltip page='part' {attributes}/></label>"
            )),
        );
        h.get_by_label("Hover").hover();
        h.run_steps(5);
        let id = h
            .state_mut()
            .workbench()
            .unwrap()
            .forms
            .tip
            .clone()
            .expect("open");
        h.ctx
            .memory(|m| m.area_rect(egui::Id::unique(("config_form_tip", id.instance, id.key))))
            .unwrap()
    }
    let plain = open(&mut h, motor, "").size();
    for (a, wide, more) in [
        ("hSize='70'", true, true),
        ("hSizePx='500'", true, true),
        ("hSizeMin='70'", true, true),
        ("hSizeMinPx='500'", true, true),
        ("vSize='20'", false, true),
        ("vSizePx='300'", false, true),
        ("vSizeMin='20'", false, true),
        ("vSizeMinPx='300'", false, true),
        ("hSizeMax='30'", true, false),
        ("hSizeMaxPx='300'", true, false),
        ("vSizeMax='4'", false, false),
        ("vSizeMaxPx='70'", false, false),
    ] {
        let s = open(&mut h, motor, a).size();
        let (now, was) = if wide { (s.x, plain.x) } else { (s.y, plain.y) };
        assert!(
            if more {
                now > was + 5.0
            } else {
                now < was - 5.0
            },
            "{a}: {now} {was}"
        );
    }
    open(&mut h, motor, "showMenu='false'");
    assert!(h.query_by_label("Window").is_none());
    open(&mut h, motor, "movable='false'");
    h.get_by_label("Window").click();
    h.run_steps(3);
    assert!(h.query_by_label("Move").is_none() && h.query_by_label("Resize").is_some());
    open(&mut h, motor, "resizable='false'");
    h.get_by_label("Window").click();
    h.run_steps(3);
    assert!(h.query_by_label("Resize").is_none());
    // Move: the window follows the pointer until a click.
    h.get_by_label("Move").click();
    h.run_steps(2);
    h.hover_at(egui::pos2(400.0, 300.0));
    h.run_steps(3);
    let tip = h
        .state_mut()
        .workbench()
        .unwrap()
        .forms
        .tip
        .clone()
        .unwrap();
    assert_eq!(tip.at, [400.0, 300.0]);
    // A click on the page accepts what was changed in it; Esc takes it back.
    let place = |h: &H| cc::value(h.state().config_doc().unwrap(), m1, "Place").unwrap();
    for (escape, kept) in [(false, "Yard"), (true, "Yard")] {
        open(&mut h, motor, "");
        let value = if escape { "Attic" } else { "Yard" };
        h.state_mut().set_config_value(m1, "Place", value).unwrap();
        h.run_steps(2);
        if escape {
            h.key_press(egui::Key::Escape);
        } else {
            h.hover_at(egui::pos2(880.0, 690.0));
            h.run_steps(1);
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton {
                    pos: egui::pos2(880.0, 690.0),
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
        h.run_steps(3);
        let left = h.state_mut().workbench().unwrap().forms.tip.clone();
        assert_eq!(left, None, "Esc: {escape}");
        assert_eq!(place(&h), Datum::Str(kept.into()));
    }
}

#[test]
fn an_unlisted_value_is_marked_in_every_field_showing_it() {
    // ECU-014: a value typed into an editable list, not one of its entries, is marked there
    // and in the other fields showing it; the list that cannot take it shows nothing.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, m1, motor) = page_of(tmp.path(), egui::vec2(700.0, 400.0));
    put(
        &mut h,
        motor,
        &document(
            "<input id='E' type='combo' editable='true' values=\"'Hall','Yard'\" \
             receiver=\"parameter('Place')\"/><input id='T' receiver=\"parameter('Place')\"/>",
        ),
    );
    let yellow = h.state().config_warning_colour();
    let marked = |h: &H| {
        fn count(s: &egui::Shape, c: egui::Color32) -> usize {
            match s {
                egui::Shape::Rect(r) => usize::from(r.fill == c),
                egui::Shape::Vec(v) => v.iter().map(|s| count(s, c)).sum(),
                _ => 0,
            }
        }
        h.output()
            .shapes
            .iter()
            .map(|s| count(&s.shape, yellow))
            .sum::<usize>()
    };
    assert_eq!(marked(&h), 0);
    h.state_mut()
        .set_config_value(m1, "Place", "Attic")
        .unwrap();
    h.run_steps(4);
    assert_eq!(marked(&h), 2);
}

#[test]
fn fixed_columns_stay_while_the_others_scroll() {
    // ECU-020: the first column stays in place, two of the others are seen at once; the rows
    // of all scroll together.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, motor) = page_of(tmp.path(), egui::vec2(700.0, 400.0));
    let columns: String = ["A", "B", "C", "D", "E"]
        .iter()
        .map(|c| {
            format!("<column heading='{c}' hSizePx='100'><label text=\"'{c}' + x\"/></column>")
        })
        .collect();
    let rows: Vec<String> = (1..=40).map(|n| n.to_string()).collect();
    put(
        &mut h,
        motor,
        &document(&format!(
            "<pureTable id='F' rows='6' freezeLeft='1' freezeRight='1' columnsMax='2' \
             receiver=\"List{{{}}}\" variable='x'>{columns}</pureTable>",
            rows.join(",")
        )),
    );
    let at = |h: &H, t: &str| h.query_by_label(t).map(|n| n.rect());
    let (a, b) = (at(&h, "A1").unwrap(), at(&h, "B1").unwrap());
    let e = at(&h, "E1").unwrap();
    assert!(
        a.left() < b.left() && e.left() - a.left() < 360.0,
        "{a:?} {b:?} {e:?}"
    );
    // Down over the middle: every pane follows.
    h.hover_at(b.center());
    h.run_steps(1);
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -200.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(30);
    assert!(at(&h, "A1").is_none() && at(&h, "E1").is_none());
    let same = |h: &H, n: u32| {
        let y = ["A", "B", "E"].map(|c| at(h, &format!("{c}{n}")).map(|r| r.top()));
        assert!(y[0].is_some() && y[0] == y[1] && y[1] == y[2], "{y:?}");
    };
    same(&h, 12);
    // Sideways: the middle moves, the edges stay.
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(-60.0, 0.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(30);
    assert_eq!(at(&h, "A12").unwrap().left(), a.left());
    assert_eq!(at(&h, "E12").unwrap().left(), e.left());
    assert!(at(&h, "B12").is_none_or(|r| r.left() < b.left() - 30.0));
}

#[test]
fn a_mail_or_page_offers_attributes_in_the_xml_editor() {
    // ECC-029: after a tag's name, content assist lists the attributes it may still get.
    let xml = "<uis><form id='a' title='A'><gap ";
    assert_eq!(
        schema::assist(xml, xml.len()),
        schema::Assist::Attributes(vec!["hSizePx"])
    );
}

#[test]
fn a_table_takes_cells_from_another_page() {
    // ECU-019: an include in a table fills cells from another page, its formulas evaluated for
    // the include's receiver; so do cells the page holds outside a table.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, motor) = page_of(tmp.path(), egui::vec2(700.0, 400.0));
    put(
        &mut h,
        motor,
        &document(
            "<table columns='2'><td><label text=\"'first'\"/></td>\
             <include ref='cells' receiver='this'/><td><label text=\"'last'\"/></td></table>",
        )
        .replace(
            "</uis>",
            "<form id='cells' title='Cells'><td><label text=\"'in ' + this.name\"/></td>\
             <td><label text=\"'loose'\"/></td></form></uis>",
        ),
    );
    let at = |t: &str| h.get_by_label(t).rect();
    let (first, own, loose, last) = (at("first"), at("in Motor1"), at("loose"), at("last"));
    assert!((first.top() - own.top()).abs() < 1.0 && own.left() > first.left() + 50.0);
    assert!(loose.top() > first.bottom() && (loose.left() - first.left()).abs() < 1.0);
    assert!((last.top() - loose.top()).abs() < 1.0);
}
