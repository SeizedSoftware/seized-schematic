//! The property model's requirements (PRPA, PRPB, PRPC; T14.2): one test per requirement,
//! named after it. Each reads its table from the catalogue, so a row added to the spec is
//! tested as soon as the catalogue is regenerated.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use crate::derived::{self, Context};
use crate::object::{Document, Object, PropError, Writer};
use crate::props::{PropertyDef, PropertyRegistry, Slots, parse_value};
use crate::settings::Settings;
use crate::units::Quantity;
use crate::value::{DisplayFormat, Lang, MlText, Value, ValueType};

const SPEC: [&str; 3] = [
    include_str!("../../../docs/spec/80-property-model-parts.md"),
    include_str!("../../../docs/spec/81-property-model-functions-connections.md"),
    include_str!("../../../docs/spec/82-property-model-project-pages-forms.md"),
];

/// Read-only properties the program stores when it does the work they tell of, by catalogue
/// class: nothing derives them.
const STORED: &[(&str, &[&str])] = &[
    (
        "3d_function",
        &["thermal_design_device_power_dissipation", "total_weight"],
    ),
    (
        "component",
        &["symbol_library", "symbol_number", "symbol_variant"],
    ),
    (
        "connection",
        &[
            "exchange_source_and_target",
            "name_of_potential",
            "potential_type",
            "frequency",
            "cable_connection",
            "connection_color_multilingual",
            "connection_length_full",
            "connection_splicers_exist",
            "connection_splicers_passed_through",
            "erp_pdm_number",
            "line",
            "phase_busbar_connection",
            "type_of_administration",
        ],
    ),
    (
        "connection_point",
        &[
            "connection_point_description",
            "connection_point_designation",
        ],
    ),
    ("form", &["form_type"]),
    (
        "function",
        &[
            "device_protection",
            "function_template_template_group_multi_line",
        ],
    ),
    ("layout_space", &["last_editor_sign_in_name"]),
    (
        "page",
        &[
            "creation_date",
            "modification_date_automatic",
            "macro_name",
            "associated_revision_name_change_tracking",
            "contains_results_in_the_search_results_list",
            "frozen_report_page",
            "last_editor_sign_in_name",
        ],
    ),
    (
        "part",
        &[
            "part.favorite",
            "part.replacement_part_replaced_parts",
            "part.tags",
        ],
    ),
    (
        "part_reference",
        &[
            "part_ref.part_is_included_in_a_module",
            "part_ref.part_number",
            "part_ref.project_part",
        ],
    ),
    ("parts_database", &["parts_db.database_name"]),
    (
        "project",
        &[
            "creation_date",
            "highest_revision_index_change_tracking",
            "project_name",
            "revision_original_project_name",
            "customer",
        ],
    ),
    ("property_arrangement", &["type"]),
    (
        "segment_pre_planning",
        &[
            "segment_template",
            "segment_definition_name_identifying",
            "hook_up",
        ],
    ),
    ("structure_identifiers", &["identifier_block"]),
    ("symbol", &["name", "number", "tags"]),
    ("symbol_library", &["symbol_library"]),
    (
        "user_defined_property",
        &[
            "assignments",
            "category",
            "data_type",
            "default_value_for_selection_list",
            "display_type",
            "displayed_name",
            "do_not_use_anymore",
            "identifying_name",
            "translate_property_value",
        ],
    ),
];

/// Read-only properties without a value yet: nothing in the program knows it. The list may
/// only shrink; a key that gets its value has to leave it (KNOWN-GAPS names what is missing).
const OPEN: &[(&str, &[&str])] = &[
    (
        "3d_function",
        &[
            "item_id_relative_to_macro_template",
            "layout_space_description",
            "product_configurator_identifier",
            "routing_path_curve_automatically_generated",
            "routing_path_curve_length_automatic",
            "superior_device",
        ],
    ),
    ("bundle_connection_point", &["bundle_connection_point_data"]),
    (
        "change_entry",
        &[
            "modification_date",
            "modification_new_value",
            "modification_previous_value",
            "modification_property",
            "user_name",
        ],
    ),
    ("connection", &["trade_defined_working_sections"]),
    (
        "form",
        &[
            "cable_graphic",
            "component_graphic",
            "connection_graphic",
            "consecutive_number",
            "consecutive_number_header",
            "consecutive_number_page",
            "graphic_for_external_insertable_jumpers",
            "graphic_for_external_saddle_jumpers",
            "graphic_for_external_switching_jumpers",
            "graphic_for_external_wire_jumpers",
            "graphic_for_insertable_jumpers",
            "graphic_for_internal_insertable_jumpers",
            "graphic_for_internal_saddle_jumpers",
            "graphic_for_internal_switching_jumpers",
            "graphic_for_internal_wire_jumpers",
            "graphic_for_jumpers_female_pin_end",
            "graphic_for_jumpers_male_pin_end",
            "graphic_for_saddle_insertable_and_wire_jumpers",
            "graphic_for_saddle_jumper_slot_3",
            "graphic_for_saddle_jumper_slot_4",
            "graphic_for_saddle_jumper_slot_5",
            "graphic_for_saddle_jumpers",
            "graphic_for_wire_jumpers",
            "number_of_combined_records",
            "number_of_targets_at_target_connection_point",
            "placeholder_format",
            "result_from_value_set",
            "symbol_graphic",
        ],
    ),
    ("free_symbolic_address_in_reports", &["pre_planning"]),
    (
        "function",
        &[
            "dt_application",
            "dt_column",
            "dt_page",
            "dt_row",
            "dt_section",
            "dt_subordinate_application",
            "dt_subordinate_column",
            "dt_subordinate_page",
            "dt_subordinate_row",
            "dt_subordinate_section",
            "dt_subordinate_subpage",
            "dt_subordinate_supplementary_field",
            "dt_subpage",
            "dt_supplementary_field",
        ],
    ),
    (
        "macro_box",
        &["macro_name_automatic", "macro_version_automatic"],
    ),
    (
        "macro_box_referenced",
        &["macro_is_referenced_by_a_part", "macro_type"],
    ),
    (
        "mechanical_object",
        &[
            "file_name",
            "mechanical_model_is_obsolete",
            "schematic_link",
        ],
    ),
    ("outline_definition", &["outline.outline_type_form_type"]),
    (
        "outline_definition_point",
        &[
            "outline_pt.outline_definition_point_name",
            "outline_pt.outline_definition_point_type",
        ],
    ),
    (
        "part",
        &[
            "part.control_range_full",
            "part.flow_full",
            "part.max_working_pressure_full",
            "part.weight_in_displayed_unit",
        ],
    ),
    (
        "part_reference",
        &[
            "part_ref.number_of_units_quantity_placed",
            "part_ref.number_of_units_quantity_unplaced",
            "part_ref.wire_harness_guid",
        ],
    ),
    (
        "part_reference_summary",
        &[
            "part_ref_sum.number_of_units_quantity",
            "part_ref_sum.total_amount_number_of_units",
            "part_ref_sum.total_cable_length",
            "part_ref_sum.total_length_with_unit_of_the_project",
            "part_ref_sum.total_number_of_packagings",
            "part_ref_sum.total_purchase_price_currency_1",
            "part_ref_sum.total_purchase_price_currency_2",
        ],
    ),
    (
        "part_referenced",
        &[
            "part_source.part_number_in_accessory",
            "part_source.part_number_in_assembly",
            "part_source.part_number_in_module",
        ],
    ),
    (
        "parts_database",
        &[
            "parts_db.database_name_complete",
            "parts_db.database_version",
        ],
    ),
    ("path_function_text", &["affected_functions"]),
    ("pipe_class", &["part_number"]),
    ("placement", &["modification_time_change_tracking"]),
    ("placement_on_layer", &["placement"]),
    (
        "project",
        &[
            "application_build_number_of_the_last_modification_or_update",
            "application_version_of_the_last_modification_or_update",
            "last_editor_email",
            "last_editor_name",
            "last_editor_phone",
            "license_number_of_dongle",
            "project_name_full",
            "project_path",
            "project_path_full",
        ],
    ),
    ("protected_group", &["protected_group_part_number"]),
    ("qr_code", &["block_property_value"]),
    (
        "routing_connection_topology",
        &["topology_generated_single_line"],
    ),
    (
        "routing_path_topology",
        &[
            "topology_height_difference",
            "topology_routing_length_automatic",
        ],
    ),
    ("symbol", &["symbol_representation_type", "symbol_type"]),
    (
        "symbol_variant",
        &[
            "number_of_connecting_points",
            "symbol_description",
            "symbol_library",
            "symbol_name",
            "symbol_number",
            "variant_name",
        ],
    ),
    ("user_defined_property", &["subcategory", "subcategory_1"]),
];

struct Row {
    class: String,
    key: String,
}

/// The catalogue's rows by requirement.
fn rows(spec: &str) -> &'static [Row] {
    #[derive(serde::Deserialize)]
    struct Entry {
        class: String,
        key: String,
        spec: String,
    }
    #[derive(serde::Deserialize)]
    struct File {
        prop: Vec<Entry>,
    }
    static ROWS: OnceLock<BTreeMap<String, Vec<Row>>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let file: File = toml::from_str(include_str!("../props/catalog.toml")).unwrap();
        let mut by: BTreeMap<String, Vec<Row>> = BTreeMap::new();
        for e in file.prop {
            by.entry(e.spec).or_default().push(Row {
                class: e.class,
                key: e.key,
            });
        }
        by
    })
    .get(spec)
    .map_or(&[], Vec::as_slice)
}

fn catalog() -> &'static PropertyRegistry {
    static CATALOG: OnceLock<PropertyRegistry> = OnceLock::new();
    CATALOG.get_or_init(|| PropertyRegistry::catalog().unwrap())
}

fn listed(list: &[(&str, &[&str])], class: &str, key: &str) -> bool {
    list.iter()
        .any(|(c, keys)| *c == class && keys.contains(&key))
}

/// Whether something works `class.key` out: on the class itself, or on the class whose
/// objects carry the catalogue's class.
fn is_derived(class: &str, key: &str) -> bool {
    let on = |c: &str| crate::computed::is_computed(c, key) || derived::is_builtin_derived(c, key);
    on(class)
        || crate::computed::carried()
            .into_iter()
            .any(|(carrier, of, _)| of == class && on(carrier))
}

/// Two values of `t`, and one of another type.
fn samples(t: ValueType) -> ([Value; 2], Value) {
    let other = match t {
        ValueType::Text => Value::Int(1),
        _ => Value::Text("x".into()),
    };
    let ml = |s: &str| {
        let mut m = MlText::new();
        m.set(Lang("en".into()), s);
        Value::MlText(m)
    };
    let two = match t {
        ValueType::Text => ["Ä 1", "two"].map(|s| Value::Text(s.into())),
        ValueType::MlText => ["Ä 1", "two"].map(ml),
        ValueType::Int => [3, -4].map(Value::Int),
        ValueType::Dec => [1.5, -2.0].map(Value::Dec),
        ValueType::Bool => [true, false].map(Value::Bool),
        ValueType::Coord => [12.5, -7.0].map(Value::Coord),
        ValueType::DateTime => [86_400, 172_800].map(Value::DateTime),
        ValueType::Quantity(g) => [2.0, 40.0].map(|v| Value::Quantity(Quantity::in_base(g, v))),
        ValueType::Shape => panic!("the spec's tables have no geometry"),
    };
    (two, other)
}

/// The first and last slot, and one that is refused.
fn slots(s: Slots) -> (Vec<u16>, u16) {
    match s {
        Slots::Single => (vec![0], 1),
        Slots::Fixed(1) => (vec![1], 2),
        Slots::Fixed(n) => (vec![1, n], n + 1),
        Slots::Open => (vec![1, 5000], 0),
    }
}

/// The requirement `spec`: its table is the catalogue's, and each of its properties can be
/// read and, unless read-only, written with values of its type in its slots only.
fn verify(spec: &str) {
    let section = SPEC
        .iter()
        .find_map(|s| s.split("\n### ").find(|s| s.starts_with(spec)))
        .unwrap();
    let in_table: Vec<&str> = section.lines().filter(|l| l.starts_with("| `")).collect();
    let rows = rows(spec);
    assert_eq!(rows.len(), in_table.len(), "catalogue regenerated");
    let mut faults = BTreeSet::new();
    for (row, line) in rows.iter().zip(in_table) {
        let of_catalog = catalog().get(&row.class, &row.key).unwrap();
        assert!(line.contains(&of_catalog.description), "{line}");
        let Some(def) = PropertyRegistry::shared().get(&row.class, &row.key) else {
            faults.insert(format!("{}.{}: not defined", row.class, row.key));
            continue;
        };
        for f in faults_of(row, of_catalog, def) {
            faults.insert(format!("{}.{}: {f}", row.class, row.key));
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

fn faults_of(row: &Row, stated: &PropertyDef, def: &PropertyDef) -> Vec<String> {
    let mut out = Vec::new();
    if def.value_type != stated.value_type {
        out.push(format!("{:?} for {:?}", def.value_type, stated.value_type));
    }
    if def.slots != stated.slots {
        out.push(format!("{:?} for {:?}", def.slots, stated.slots));
    }
    if def.read_only != stated.read_only {
        out.push(format!(
            "read-only {} for {}",
            def.read_only, stated.read_only
        ));
    }
    if def.description.is_empty() {
        out.push("no description".into());
    }
    let known = [
        is_derived(&row.class, &row.key),
        listed(STORED, &row.class, &row.key),
        listed(OPEN, &row.class, &row.key),
    ];
    match known.iter().filter(|k| **k).count() {
        0 if def.read_only => out.push("read-only and nothing gives it a value".into()),
        2.. => out.push("has a value and is listed as without".into()),
        _ => {}
    }
    if def.value_type == ValueType::Shape {
        return out;
    }
    let mut o = Object::new(&row.class);
    let ([a, b], other) = samples(def.value_type);
    let (good, bad) = slots(def.slots);
    let registry = PropertyRegistry::shared();
    if def.read_only {
        if !matches!(
            o.set(registry, Writer::User, &row.key, good[0], Some(a)),
            Err(PropError::ReadOnly { .. })
        ) {
            out.push("a user may write it".into());
        }
        return out;
    }
    let mut set = |slot, v: &Value| o.set(registry, Writer::User, &row.key, slot, Some(v.clone()));
    for (slot, v) in good.iter().zip([&a, &b]) {
        if let Err(e) = set(*slot, v) {
            out.push(format!("slot {slot}: {e}"));
        }
    }
    if !matches!(set(bad, &a), Err(PropError::BadSlot { .. })) {
        out.push(format!("slot {bad} is taken"));
    }
    if !matches!(set(good[0], &other), Err(PropError::TypeMismatch { .. })) {
        out.push("another type is taken".into());
    }
    // Saved and opened again.
    let mut opened = Object::new(&row.class);
    for (key, slot, v) in o.props.iter() {
        let json = serde_json::to_string(v).unwrap();
        opened
            .props
            .insert_raw(key, slot, serde_json::from_str(&json).unwrap());
    }
    let o = opened;
    // What dialogs, texts, forms, filters and scripts read; a derived one reads its own way.
    if !is_derived(&row.class, &row.key) {
        let id = o.id;
        let mut doc = Document::new();
        doc.insert(o);
        let format = DisplayFormat::from_settings(&Settings::default(), Lang("en".into()));
        let ctx = Context::new(&doc, &Settings::default(), format.clone());
        let o = doc.get(id).unwrap();
        for (slot, v) in good.iter().zip([&a, &b]) {
            if derived::value(&ctx, o, &row.key, *slot).as_ref() != Some(v) {
                out.push(format!("slot {slot} reads differently"));
            }
        }
        if derived::slots(&ctx, o, &row.key) != good {
            out.push("its slots are not listed".into());
        }
        // Typed as it is shown (dates are set by the program).
        if def.value_type.is_typed() {
            let shown = a.display(&format);
            match parse_value(def, &shown, None, &Lang("en".into())) {
                Ok(Some(back)) if back.display(&format) == shown => {}
                other => out.push(format!("'{shown}' typed back is {other:?}")),
            }
        }
    }
    out
}

macro_rules! requirements {
    ($($name:ident: $spec:literal,)+) => {
        $(#[test]
        fn $name() {
            verify($spec);
        })+

        const REQUIREMENTS: &[&str] = &[$($spec,)+];
    };
}

requirements! {
    prpa_001_part_identity_manufacturer_supplier_and_descriptions: "PRPA-001",
    prpa_002_part_classification_listing_behaviour_service_and_user_defined_data: "PRPA-002",
    prpa_003_part_documents: "PRPA-003",
    prpa_004_part_certifications: "PRPA-004",
    prpa_005_part_trades_and_sub_trades: "PRPA-005",
    prpa_006_part_macros_schematic_symbols_and_3d_requirements: "PRPA-006",
    prpa_007_part_mounting_data_dimensions_and_graphics: "PRPA-007",
    prpa_008_part_prices_packaging_and_barcodes: "PRPA-008",
    prpa_009_part_plc_and_automation_device_data: "PRPA-009",
    prpa_010_part_extension_and_miscellaneous_data: "PRPA-010",
    prpa_011_technical_data_electrical_ratings_and_supply: "PRPA-011",
    prpa_012_technical_data_fluid_power_process_mechanical_and_measuring_data: "PRPA-012",
    prpa_013_technical_data_cables_conductors_plugs_and_terminals: "PRPA-013",
    prpa_014_technical_data_enclosure_geometry_busbars_and_thermal_management: "PRPA-014",
    prpa_015_technical_data_compliance_safety_cyber_security_and_sustainability: "PRPA-015",
    prpa_016_technical_data_building_automation_and_bus_capabilities: "PRPA-016",
    prpa_017_technical_data_construction_operation_and_miscellaneous_attributes: "PRPA-017",
    prpa_018_part_reference_placement_quantities_and_assignment: "PRPA-018",
    prpa_019_part_reference_graphics_naming_and_pricing: "PRPA-019",
    prpa_020_part_reference_functional_safety_values: "PRPA-020",
    prpa_021_part_reference_in_summarized_listings: "PRPA-021",
    prpa_022_referenced_part_data_patterns_lists_and_address_records_resolved_from_the_parts_database: "PRPA-022",
    prpa_023_part_base_object_audit_data: "PRPA-023",
    prpa_024_parts_database: "PRPA-024",
    prpa_025_function_template: "PRPA-025",
    prpa_026_connection_point_pattern_point: "PRPA-026",
    prpa_027_drilling_pattern_cut_out: "PRPA-027",
    prpa_028_drilling_pattern_header: "PRPA-028",
    prpa_029_outline_definition: "PRPA-029",
    prpa_030_outline_definition_point: "PRPA-030",
    prpa_031_mounting_panel_position: "PRPA-031",
    prpa_032_mounting_rail_position_on_busbar_adapters: "PRPA-032",
    prpa_033_mounting_point: "PRPA-033",
    prpa_034_assembly_and_module_component: "PRPA-034",
    prpa_035_accessory_entry_stored_at_the_part: "PRPA-035",
    prpa_036_accessory_list: "PRPA-036",
    prpa_037_accessory_list_entry: "PRPA-037",
    prpa_038_accessory_part_in_an_accessory_placement: "PRPA-038",
    prpa_039_3d_part_placement_thermal_design: "PRPA-039",
    prpb_001_function_data: "PRPB-001",
    prpb_002_function_plc_data: "PRPB-002",
    prpb_003_function_settings: "PRPB-003",
    prpb_004_function_function_data_uncategorized_part_bus_data_status_devices: "PRPB-004",
    prpb_005_function_formats_general_revision: "PRPB-005",
    prpb_006_function_base_object: "PRPB-006",
    prpb_007_connection_part_part_1: "PRPB-007",
    prpb_008_connection_part_part_2: "PRPB-008",
    prpb_009_connection_data: "PRPB-009",
    prpb_010_connection_devices_uncategorized_settings_function_data: "PRPB-010",
    prpb_011_connection_point: "PRPB-011",
    prpb_012_connection_definition_point: "PRPB-012",
    prpb_013_bundle_connection_point: "PRPB-013",
    prpb_014_potential_definition_point: "PRPB-014",
    prpb_015_interruption_point: "PRPB-015",
    prpb_016_symbol: "PRPB-016",
    prpb_017_symbol_variant: "PRPB-017",
    prpb_018_symbol_library: "PRPB-018",
    prpb_019_function_definition_library: "PRPB-019",
    prpb_020_macro_box: "PRPB-020",
    prpb_021_macro_box_referenced: "PRPB-021",
    prpb_022_layout_space: "PRPB-022",
    prpb_023_placement: "PRPB-023",
    prpb_024_placement_on_layer: "PRPB-024",
    prpb_025_model_view: "PRPB-025",
    prpb_026_mechanical_object: "PRPB-026",
    prpb_027_3d_function: "PRPB-027",
    prpb_028_device_list_entry: "PRPB-028",
    prpb_029_plc_communication_unit: "PRPB-029",
    prpb_030_terminal_strip_in_reports: "PRPB-030",
    prpb_031_plugs_in_reports: "PRPB-031",
    prpb_032_cables_in_reports: "PRPB-032",
    prpb_033_routing_path_topology: "PRPB-033",
    prpb_034_routing_connection_topology: "PRPB-034",
    prpb_035_copper_bundle: "PRPB-035",
    prpb_036_reference_base_object: "PRPB-036",
    prpb_037_text_base_object: "PRPB-037",
    prpb_038_text: "PRPB-038",
    prpb_039_placeholder_text: "PRPB-039",
    prpb_040_path_function_text: "PRPB-040",
    prpb_041_free_symbolic_address_in_assignment_list: "PRPB-041",
    prpb_042_free_symbolic_address_in_reports: "PRPB-042",
    prpc_001_basic_object: "PRPC-001",
    prpc_002_project_archive_and_backup: "PRPC-002",
    prpc_003_project_customer_address: "PRPC-003",
    prpc_004_project_descriptive_and_statistical_data: "PRPC-004",
    prpc_005_project_end_customer_address: "PRPC-005",
    prpc_006_project_display_and_format_templates: "PRPC-006",
    prpc_007_project_naming_structure_and_device_tag_rules: "PRPC-007",
    prpc_008_project_settings_thermal_design_and_links: "PRPC-008",
    prpc_009_project_authorship_dates_and_revision_tracking: "PRPC-009",
    prpc_010_page_descriptive_data: "PRPC-010",
    prpc_011_page_structure_identifiers_of_the_page: "PRPC-011",
    prpc_012_page_formats_and_macro_origin: "PRPC-012",
    prpc_013_page_leading_identifiers_and_counters: "PRPC-013",
    prpc_014_page_revision_and_approval: "PRPC-014",
    prpc_015_page_layout_settings: "PRPC-015",
    prpc_016_page_special_ordering_and_counting: "PRPC-016",
    prpc_017_form_base_object: "PRPC-017",
    prpc_018_form_general_table_and_output_settings: "PRPC-018",
    prpc_019_form_graphics_counters_and_messages_mostly_computed: "PRPC-019",
    prpc_020_form_jumper_drawing: "PRPC-020",
    prpc_021_form_cable_chart_layout: "PRPC-021",
    prpc_022_form_connection_diagram_layout: "PRPC-022",
    prpc_023_plot_frame: "PRPC-023",
    prpc_024_property_arrangement: "PRPC-024",
    prpc_025_project_option: "PRPC-025",
    prpc_026_project_option_section: "PRPC-026",
    prpc_027_project_options_group: "PRPC-027",
    prpc_028_user_defined_property: "PRPC-028",
    prpc_029_segment_pre_planning_segment_data_and_flags: "PRPC-029",
    prpc_030_segment_pre_planning_effort_totals_and_plc_counts: "PRPC-030",
    prpc_031_segment_pre_planning_single_component_structure_identifiers: "PRPC-031",
    prpc_032_segment_pre_planning_plc_address_slots: "PRPC-032",
    prpc_033_segment_definition_pre_planning: "PRPC-033",
    prpc_034_segment_template_pre_planning: "PRPC-034",
    prpc_035_change_entry: "PRPC-035",
    prpc_036_circle_arc_sector_and_ellipse: "PRPC-036",
    prpc_037_comment: "PRPC-037",
    prpc_038_component: "PRPC-038",
    prpc_039_deletion_markers: "PRPC-039",
    prpc_040_door_position: "PRPC-040",
    prpc_041_graphical_element: "PRPC-041",
    prpc_042_hyperlink: "PRPC-042",
    prpc_043_image: "PRPC-043",
    prpc_044_junction_for_pipings: "PRPC-044",
    prpc_045_layer: "PRPC-045",
    prpc_046_line: "PRPC-046",
    prpc_047_locked_area_position: "PRPC-047",
    prpc_048_pipe_class: "PRPC-048",
    prpc_049_piping_definition_point: "PRPC-049",
    prpc_050_polyline: "PRPC-050",
    prpc_051_protected_group: "PRPC-051",
    prpc_052_qr_code: "PRPC-052",
    prpc_053_rectangle: "PRPC-053",
    prpc_054_structure_box: "PRPC-054",
    prpc_055_structure_identifiers: "PRPC-055",
}

#[test]
fn every_requirement_of_the_property_model_has_its_test() {
    let in_spec: Vec<&str> = SPEC
        .iter()
        .flat_map(|s| s.lines())
        .filter_map(|l| l.strip_prefix("### ")?.split(' ').next())
        .collect();
    assert_eq!(in_spec, REQUIREMENTS);
}

/// The texts beside the properties once were the key again behind its type ("Flag:
/// auxiliary terminal"), which tells a reader nothing.
#[test]
fn descriptions_are_not_generated_from_the_key() {
    let mut empty = Vec::new();
    for class in catalog().classes() {
        for d in catalog().class(class) {
            let typed = [
                "Text: ",
                "Translatable text: ",
                "Flag: ",
                "Whole number: ",
                "Decimal: ",
                "Quantity with unit: ",
                "Single-axis length: ",
                "Timestamp: ",
            ];
            if typed.iter().any(|t| d.description.starts_with(t)) {
                empty.push(format!("{class}.{}: {}", d.key, d.description));
            }
        }
    }
    assert!(empty.is_empty(), "{empty:#?}");
}

#[test]
fn the_lists_of_exceptions_name_read_only_properties_once() {
    for (list, what) in [(STORED, "stored"), (OPEN, "open")] {
        let mut seen = BTreeSet::new();
        for (class, key) in list
            .iter()
            .flat_map(|(c, k)| k.iter().map(move |k| (*c, *k)))
        {
            let d = catalog().get(class, key);
            assert!(d.is_some_and(|d| d.read_only), "{what}: {class}.{key}");
            assert!(seen.insert((class, key)), "{what} twice: {class}.{key}");
        }
    }
}
