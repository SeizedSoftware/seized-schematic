//! What computed properties say about objects of a small project.

use super::*;
use crate::derived;
use crate::function;
use crate::function_definitions::ReportRole;
use crate::identifier::Block;
use crate::object::{Document, ObjectId};
use crate::props::class;
use crate::settings::Settings;
use crate::value::{DisplayFormat, Lang};

fn put(
    doc: &mut Document,
    class: &str,
    parent: Option<ObjectId>,
    props: &[(&str, Value)],
) -> ObjectId {
    let mut o = Object::new(class);
    o.parent = parent;
    for (k, v) in props {
        o.props.insert_raw(k, 0, v.clone());
    }
    let id = o.id;
    doc.insert(o);
    id
}

fn t(s: &str) -> Value {
    Value::Text(s.into())
}

fn definition(role: ReportRole) -> Value {
    let library = crate::function_definitions::library();
    t(&library
        .definitions
        .iter()
        .find(|d| d.report == role && !d.deprecated)
        .unwrap()
        .key)
}

/// Property `key[slot]` of `id` as text; empty without a value.
fn read_slot(doc: &Document, id: ObjectId, key: &str, slot: u16) -> String {
    let settings = Settings::default();
    let format = DisplayFormat::from_settings(&settings, Lang("en".into()));
    let ctx = Context::new(doc, &settings, format);
    derived::value(&ctx, doc.get(id).unwrap(), key, slot)
        .map(|v| v.display(&ctx.display))
        .unwrap_or_default()
}

fn read(doc: &Document, id: ObjectId, key: &str) -> String {
    read_slot(doc, id, key, 0)
}

fn project() -> (Document, ObjectId) {
    let mut doc = Document::new();
    let root = put(&mut doc, class::PROJECT, None, &[]);
    (doc, root)
}

#[test]
fn a_nested_device_tag_comes_apart() {
    let (mut doc, root) = project();
    let id = put(
        &mut doc,
        function::CLASS,
        Some(root),
        &[
            (Block::Device.key(), t("1A2.3-4K5.6")),
            ("installation_site", t("M1.P2")),
            ("user_defined_structure", t("U7.1")),
        ],
    );
    for (key, want) in [
        ("dt_prefix", "1"),
        ("dt_identifier", "A"),
        ("dt_counter", "2"),
        ("dt_subcounter", "3"),
        ("dt_subordinate_prefix", "4"),
        ("dt_subordinate_identifier", "K"),
        ("dt_subordinate_counter", "5"),
        ("dt_subordinate_subcounter", "6"),
        ("dt_superior_without_project_structures", "1A2.3"),
        ("dt_subordinate_without_project_structures", "4K5.6"),
        ("dt_full_without_project_structures", "1A2.3-4K5.6"),
        ("installation_site_sub_identifier_complete", "P2"),
        ("user_defined_structure_main_identifier", "U7"),
    ] {
        assert_eq!(read(&doc, id, key), want, "{key}");
    }
}

#[test]
fn a_property_that_does_not_apply_has_no_value() {
    let (mut doc, root) = project();
    let id = put(
        &mut doc,
        function::CLASS,
        Some(root),
        &[(Block::Device.key(), t("M1"))],
    );
    for key in [
        "dt_subordinate_identifier",
        "plugs_number_of_pins_male_and_female_pin",
        "terminal_strips_number_of_terminals",
        "item_designation",
    ] {
        assert!(is_computed(function::CLASS, key), "{key}");
        assert_eq!(read(&doc, id, key), "", "{key}");
    }
}

#[test]
fn a_strip_counts_its_terminals_and_names_its_ends() {
    let (mut doc, root) = project();
    let strip = put(
        &mut doc,
        function::CLASS,
        Some(root),
        &[
            (Block::Device.key(), t("X1")),
            (
                function::DEFINITION_KEY,
                definition(ReportRole::TerminalStrip),
            ),
        ],
    );
    for n in ["1", "2", "3"] {
        put(
            &mut doc,
            function::CLASS,
            Some(root),
            &[
                (Block::Device.key(), t("X1")),
                ("terminal_pin_designation", t(n)),
                (function::DEFINITION_KEY, definition(ReportRole::Terminal)),
                (function::MAIN_TERMINAL_KEY, Value::Bool(true)),
            ],
        );
    }
    assert_eq!(read(&doc, strip, "terminal_strips_first_terminal"), "1");
    assert_eq!(read(&doc, strip, "terminal_strips_last_terminal"), "3");
    assert_eq!(
        read(&doc, strip, "terminal_strips_number_of_terminals"),
        "3"
    );
    assert_eq!(
        read(&doc, strip, "terminal_strips_number_of_main_terminals"),
        "3"
    );
}

#[test]
fn a_project_counts_its_pages_and_dates_its_last_change() {
    let (mut doc, root) = project();
    for (n, at) in [("1", 60), ("2", 3_660)] {
        put(
            &mut doc,
            class::PAGE,
            Some(root),
            &[
                ("page_name", t(n)),
                ("modification_date_automatic", Value::DateTime(at)),
                ("last_editor_sign_in_name", t(n)),
            ],
        );
    }
    assert_eq!(read(&doc, root, "total_no_of_pages"), "2");
    assert_eq!(read(&doc, root, "generated_report_pages"), "0");
    assert!(read(&doc, root, "modification_time").starts_with("01:01"));
    assert_eq!(read(&doc, root, "last_editor_id"), "2");
    assert!(!read(&doc, root, "date").is_empty());
}

#[test]
fn numbered_dates_give_numbered_times() {
    let (mut doc, root) = project();
    let page = put(&mut doc, class::PAGE, Some(root), &[]);
    let dates = &mut doc.get_mut(page).unwrap().props;
    dates.insert_raw(crate::revision::DATE_KEY, 1, Value::DateTime(3_600));
    dates.insert_raw(crate::revision::DATE_KEY, 3, Value::DateTime(7_200));
    let time = |slot| read_slot(&doc, page, "revision_time_change_tracking", slot);
    assert!(time(1).starts_with("01:00"));
    assert_eq!(time(2), "", "no second revision");
    assert!(time(3).starts_with("02:00"));
}

#[test]
fn a_part_names_its_manufacturer_from_the_address_book() {
    let mut doc = Document::new();
    let db = put(&mut doc, crate::parts::DATABASE_CLASS, None, &[]);
    put(
        &mut doc,
        crate::parts::ADDRESS_CLASS,
        Some(db),
        &[
            (crate::parts::SHORT_NAME_KEY, t("ACM")),
            (crate::parts::LONG_NAME_KEY, t("Acme Controls")),
        ],
    );
    let part = put(
        &mut doc,
        crate::parts::CLASS,
        Some(db),
        &[(crate::parts::MANUFACTURER_KEY, t("ACM"))],
    );
    assert_eq!(read(&doc, part, "part.manufacturer_name"), "Acme Controls");
}
