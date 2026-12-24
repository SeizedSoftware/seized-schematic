//! The review of the program's actions for agents (MCP-003, MCP-010, MCP-014, ADR-0298):
//! which of them are tools, what each does to the project and the world, what type its
//! parameters have, and which calls the user is asked about first.
//!
//! An action's registration says what it is for the menus and scripts; whether it only opens
//! something at the window, or reaches outside the project, was read from its handler and
//! from a run without parameters. The contract test fails for an action that is neither in
//! these lists nor declares its effect, and for a name here that no action has any more.

use std::path::Path;
use std::sync::LazyLock;

use seized_core::action::{ActionDef, Effect, Param};
use serde_json::{Value as J, json};

use crate::state::AppState;

/// Actions that show something at the window or wait for a click there: a dialog, a panel, a
/// drawing tool, the view. An agent would get an empty answer and leave the user with a
/// window they did not open. Other programs may still call them (remote control, API-002).
const WINDOW: &str = "\
CleanWorkspace InformationPortal InsertDevice OpenWorkspace PartSelection Preview SaveWorkspace
StartInteraction UpdatesOpen app.backstage app.exit config.open_popup configurator.workbench
data.align_connection_designations data.cables data.cloud data.cloud_master_data
data.compare_projects data.comparison_results data.connection_tables data.connections_navigator
data.correct_main_functions data.delete_connection_designations data.designate_connections
data.device_selection data.devices data.external_edit data.external_import data.harness_navigator
data.interconnect_devices data.interruption_points data.layout_spaces_navigator
data.macro_navigator data.mounting_layout_3d_navigator data.panel_layout_navigator data.parts
data.parts_sync data.pipings_navigator data.place_definition_points data.placeholder_navigator
data.plc data.plc_address data.plc_assignment_list data.plc_export data.plc_generate_schematic
data.plc_import data.plc_schemes data.plc_start_addresses data.plugs data.potentials
data.preplanning_navigator data.project_option_section data.project_options
data.project_options_navigator data.reference_generate data.revision_complete_pages
data.revision_complete_project data.revision_delete_markers data.revision_deleted_pages
data.revision_edit data.revision_generate data.segment_definitions data.segment_template_navigator
data.structure_identifiers data.sync_function_texts data.sync_representations data.terminal_strips
data.topology_navigator data.user_properties draw.arc draw.arc3 draw.circle draw.circle3
draw.complete draw.dim_aligned draw.dim_angular draw.dim_baseline draw.dim_continued
draw.dim_incremental draw.dim_linear draw.dim_radius draw.dxf draw.ellipse draw.ellipse3
draw.hyperlink draw.image draw.line draw.path_function_text draw.point draw.polygon draw.polyline
draw.qr draw.rectangle draw.rectangle_center draw.sector draw.special_text draw.spline draw.text
edit.block_properties edit.cable edit.chamfer edit.change_length edit.cut_off edit.direct_editing
edit.dock_text edit.duplicate edit.edit_in_table edit.exchange_macro_variant edit.fillet edit.find
edit.global_editing edit.go_to_all_representations edit.go_to_cross_referenced
edit.go_to_part_assemblies edit.grid edit.grouping edit.history edit.legend_items
edit.linked_segment edit.mirror edit.move edit.multi_level_terminals edit.number_pins
edit.number_terminals edit.open_hyperlink edit.optimize_distributed edit.paste edit.piping_route
edit.placeholder_assign_set edit.plug edit.properties edit.properties_global edit.protection
edit.rotate edit.save_macro edit.scale edit.select_area edit.show_results edit.stretch
edit.terminal_strip file.export_3d file.export_3d_pdf file.export_design_space
file.export_production_planning harness.add_to_cable_unit harness.add_window2d harness.attach
harness.attach_accessory harness.attach_graphical harness.backward harness.bend_segment
harness.cable_drawing_create harness.display_configurations harness.draw_bundle harness.draw_twist
harness.draw_wire harness.forward harness.free_drawing harness.free_grid harness.group
harness.hide harness.hide_others harness.hub harness.invisible_grid harness.key_points
harness.library_reload harness.library_window harness.merge_bundles harness.merge_points
harness.nailboard_create harness.place_cable harness.place_cable_duct harness.place_cable_tray
harness.place_loop harness.place_protection harness.project_structure harness.project_wizard
harness.prototype_cable harness.prototype_capacitor harness.prototype_connectable
harness.prototype_fuse harness.prototype_light harness.prototype_resistor
harness.prototype_ribbon_cable harness.prototype_splice harness.prototype_wire harness.reconnect
harness.remove_highlight harness.remove_highlights harness.remove_special harness.remove_window2d
harness.replace harness.report_create harness.save harness.save_all harness.show harness.show_all
harness.split harness.to_back harness.to_front harness.translation_editor harness.ungroup
harness.update_parts harness.visible_grid help.about help.last_action insert.angle
insert.break_point insert.bundle_connection_point insert.cable insert.cable_planning_object
insert.comment_polygon insert.comment_rectangle insert.comment_text
insert.connection_definition_point insert.container insert.container_box
insert.container_connection_point insert.device_box insert.device_box_polygon
insert.diagonal_connection insert.direction_arrow insert.distributed_terminal
insert.double_junction insert.drilling_pattern_frame insert.drilling_pattern_frame_polygon
insert.form_area_conditional insert.form_area_data insert.form_area_data_footer
insert.form_area_data_header insert.form_area_footer insert.form_area_header insert.form_next_form
insert.form_placeholder insert.form_special_text insert.frame_column_text insert.frame_field
insert.frame_row_text insert.grafcet_action insert.grafcet_connected_action
insert.grafcet_convergence insert.grafcet_divergence insert.grafcet_step
insert.grafcet_step_with_transition insert.grafcet_transition insert.insert_center
insert.interruption_point insert.jumper insert.junction_gap insert.locked_area insert.macro
insert.macro_box insert.macro_box_polygon insert.mounting_panel insert.net_definition_point
insert.partial_routing_path_down insert.partial_routing_path_up insert.phase_busbar insert.pin
insert.piping_definition_point insert.piping_interruption insert.piping_junction
insert.piping_junction_angular insert.piping_planning_object insert.place_functional
insert.place_functional_macro insert.placeholder insert.planning_object_box
insert.planning_object_polygon insert.plc_box insert.plc_box_polygon insert.plc_bus_port
insert.plc_point_ai insert.plc_point_ao insert.plc_point_cps insert.plc_point_di
insert.plc_point_do insert.plc_point_ps insert.plug_definition insert.potential_connection_point
insert.potential_definition_point insert.routing_path insert.routing_point insert.sequence_and
insert.sequence_arrow insert.sequence_or insert.sequence_signal insert.shield insert.structure_box
insert.structure_box_polygon insert.structure_routing_point insert.structure_segment_box
insert.structure_segment_polygon insert.symbol insert.symbol_point insert.symbol_property
insert.t_node insert.terminal insert.terminal_strip_definition insert.topology_function
layout_space.import_design_space layout_space.import_step macros.from_dxf macros.prepare
master.backup_master_data master.close_form_editor master.close_plot_frame_editor
master.close_symbol_editor master.copy_form master.copy_plot_frame master.copy_symbols
master.export_symbols master.form_properties master.forms master.function_definitions
master.import_symbol master.import_symbol_library master.new_form master.new_plot_frame
master.new_symbol master.new_symbol_library master.new_variant master.parts
master.plot_frame_properties master.plot_frames master.print_forms master.print_plot_frames
master.print_symbol_library master.restore_master_data master.scale_symbol_library
master.symbol_arrangements master.symbol_contact_image master.symbol_libraries
master.symbol_library_properties master.symbol_properties master.symbols
master.synchronize_project master.synchronize_system master.tags master.update_symbol_libraries
page.copy_from_project page.delete page.insert_macro page.new page.number page.open_in_window
page.properties page.rename page.save_macro parts.catalog project.change_standard project.copy
project.delete project.export_xml project.import_dxf project.import_xml project.info_complete
project.info_condensed project.management project.management_database project.print
project.read_customer_data project.reorganize project.restore project.save_basic
project.show_users project.store_files project.subprojects project.sync_data
project.working_sections project.working_sections_admin routing3d.wiring_manager
tools.automation_run tools.check tools.clean_up tools.comments_import tools.comments_navigator
tools.compress tools.connection_numbering tools.designation_sets tools.dictionary
tools.generate_cables tools.identifier_subclasses tools.identifiers tools.labeling
tools.machining_export tools.messages tools.number_cables tools.number_plc tools.numbering
tools.numbering_formats tools.parts_database tools.production_client tools.project_generator
tools.property_arrangements tools.remove_translation tools.reports tools.sql_server
tools.translate tools.translation_settings tools.translation_test tools.verify_project
topology.change_route view.back view.base_point view.cable_connection_points
view.connection_directions_3d view.connection_points_3d view.coordinate_input
view.customize_ribbon view.drilling_view_3d view.edit_background view.empty_texts
view.external_targets view.form_paths view.forward view.further_navigators view.grid
view.hide_placeholders view.increment view.insertion_points view.invisible view.layers
view.minimize_ribbon view.mounting_aids view.navigator view.net_tracking view.next_panel
view.potential_tracking view.power_density_3d view.preview view.properties
view.properties_as_numbers view.relative_input view.reset_layout view.rotated_placements
view.routing_network_3d view.signal_tracking view.synchronize_selection view.system_messages
view.view3d view.workspaces view.zoom_in view.zoom_out view.zoom_page view.zoom_window
view3d.activate_surface view3d.adjust_x_axis view3d.adjust_y_axis view3d.adopt_length
view3d.area_size view3d.auxiliary_line view3d.base_point view3d.bottom view3d.busbars
view3d.c_rail view3d.change_length view3d.connection_point view3d.connection_point_direction
view3d.cutout view3d.cutout_pattern view3d.duplicate view3d.enclosure view3d.exchange_surfaces
view3d.field_size view3d.fit view3d.front view3d.handle view3d.home view3d.insert_macro
view3d.left view3d.line_up_end view3d.locked_area view3d.measure view3d.mounting_grid
view3d.mounting_line view3d.mounting_point view3d.mounting_rail view3d.mounting_surface
view3d.move view3d.ne view3d.next_handle view3d.nw view3d.only_copper view3d.only_doors
view3d.only_mounting_panels view3d.panel view3d.parallel_line view3d.place_centred
view3d.place_devices view3d.placement_area view3d.rear view3d.restricted_area view3d.right
view3d.rotate view3d.rotate_mode view3d.routing_path view3d.routing_path_properties
view3d.saved_view_1 view3d.saved_view_10 view3d.saved_view_2 view3d.saved_view_3
view3d.saved_view_4 view3d.saved_view_5 view3d.saved_view_6 view3d.saved_view_7
view3d.saved_view_8 view3d.saved_view_9 view3d.se view3d.set_home view3d.show_all
view3d.surface_size view3d.sw view3d.top view3d.turn_ccw view3d.turn_cw view3d.user_rail
view3d.wire_duct view3d.wiring_comb view3d.zoom_in view3d.zoom_out";

/// Actions that change neither the project nor anything outside it.
const READ: &str = "\
ClosePages GetPageProperty GetPlaceholderValue GetProjectProperty GetProperty
GetSubordinateTemplates RedrawEditor config.abort_on_error config.open config.open_schematic
config.progress config.start_cache config.stop_cache configurator.navigate draw.cancel edit.copy
edit.copy_format edit.go_to_counterpiece edit.insert_into_results edit.macro_box_select
edit.mark_form_conditional edit.mark_form_data edit.mark_form_data_footer
edit.mark_form_data_header edit.mark_form_footer edit.mark_form_header edit.next_result
edit.placeholder_select edit.previous_result edit.select_form_area_objects edit.select_same_type
jobserver.set_progress_message master.check_form master.next_symbol master.previous_symbol
master.update_macro_collection page.next page.open page.previous production.open_link search
selectionset textdiscipline.open_internal";

/// Actions that change the open project and nothing else, so a dry run can take them back.
const EDIT: &str = "\
CalcEnclosureWeight CorrectConnections CreateEngravingText EngravingText FormatComponentTexts
FormatConnections FormatGraphics FormatText GenerateFunctions GenerateModelViewPages
InsertBundleConnectionPoint InsertModelView InterconnectDevices NumberFluidItems PlacePartsOnPanel
RemoveRevisionData RemoveSuperfluousNetPoints RemoveUnusedUserProperties Renumber SetFluidCircuit
SetPlaceholderValue SetProjectLanguage SetReportForm SetSubordinateTemplates SwitchProjectType
Topology UniteNetPoints UpdateDetailEngineering UpdateMacros UpdateModelViews
UpdateSegmentsFilling changelayer check compress config.clear_values config.create_instance
config.import_libraries config.io_overwrite config.io_regenerate config.io_reset config.io_update
config.new_project config.remove_extensions config.remove_libraries
config.remove_libraries_and_extensions config.update_extensions config.update_variants
config.write_json data.configure_hose_lines data.exchange_devices data.function_list_properties
data.plc_copy_network_names data.plc_fill_data_types data.plc_reuse data.plc_use_addresses
data.revision_add_markers data.revision_complete_section data.revision_delete_permanently
data.revision_remove_protection data.sync_device data.update_connections edit.align_grid
edit.align_horizontally edit.align_vertically edit.assign_format edit.assign_main_function
edit.assign_to_form_area edit.background edit.block edit.break_up edit.convert_to_graphic edit.cut
edit.delete edit.delete_placement edit.device_protection_off edit.device_protection_on
edit.disconnect_multi_level edit.exchange_source_target edit.fit_texts edit.flip_horizontal
edit.flip_vertical edit.foreground edit.generate_drilling_patterns edit.group edit.group_device
edit.macro_box_assign edit.macro_box_discard edit.multi_level_terminal
edit.overwrite_bundle_points edit.placeholder_assign_macro edit.placeholder_assign_objects
edit.replace_path_texts edit.reset_property_arrangement edit.space_horizontally
edit.space_vertically edit.swap_representation edit.undock_text edit.ungroup
edit.update_all_macros edit.update_copper_lengths edit.update_macro edit.update_main_elements
generate generator.generate harness.add_bookmark harness.report_new harness.toggle_cutting
harness.wire_harness_create harness.wire_harness_propagate insert.connected_functions
insert.window_legends jobserver.put_result layout_space.new layout_space.unite
master.check_symbols master.complete_project master.delete_variant master.number_symbol_points
master.update_project page.count_per_property page.update_paths preparemacros reports route
routing3d.delete_automatic routing3d.delete_routes routing3d.direction_automatic
routing3d.direction_down routing3d.direction_left routing3d.direction_right routing3d.direction_up
routing3d.generate routing3d.route synchronize tools.cables_to_manual
tools.delete_automatic_cables tools.enclosure_weight
tools.power_distribution_check tools.project_reports topology.route view3d.align_horizontal
view3d.align_on_grid view3d.align_vertical view3d.delete view3d.group view3d.line_up_bottom
view3d.line_up_left view3d.line_up_right view3d.line_up_top view3d.rotate_90
view3d.space_horizontal view3d.space_vertical view3d.ungroup";

/// Actions that write or read files anywhere, change the parts database or the master data,
/// open or close projects, or start programs.
const EXTERNAL: &str = "\
ConvertTemplates DeviceSelection ExecuteScript ExportConnectionsForEdit
ExportEnclosureMachiningAml ExportFunctionsForEdit ExportNCData ExportPagesForEdit
ExportPartsForEdit ExportRibbon ExportSegmentsTemplate ExportUserProperties ExternalEditExport
ExternalEditImport GraphicalLayerTable ImportConnectionList ImportDeviceList ImportPartsFromEdit
ImportPrePlanningData ImportRibbon ImportSegmentsTemplate ImportUserProperties JobWorkerStart
JobWorkerStop ProjectAction ProjectOpen RaiseEvent RegisterAddon RegisterModule
RegisterPropertyEditor RegisterScript RemoveRepresentationType SetPartsDataSource
UnregisterAddon UnregisterScript UpgradeProjects backup config.compare_reference
config.copy_files config.create_project_from_changes config.export_model
config.export_model_variables config.export_problem_report config.export_project_changes
config.generate config.generate_and_open config.generate_and_open_pages config.generate_code
config.generate_from_typical config.generate_instructions config.generate_layout3d
config.generate_macro_archive config.generate_pages config.generate_parts_archive
config.generate_project config.generate_structure config.import_csv config.import_excel
config.import_imx config.import_imx_with_template config.import_json config.import_model
config.import_model_variables config.import_project_changes config.import_xml
config.open_resource config.run_external_script config.save config.update_pages
config.write_tutorial config.zip customizing.get_parts_data customizing.sync_parts_xml_to_db
devicelist edit edit.macro_box_save export export3D exportProductionWiring exportToGraphics
file.publish_viewer generatemacros generator.add_macro generator.export_library
generator.import_library generator.library_report generator.set_layout_macro
generator.set_script generator.sync_macros harness.library_new harness.library_open
harness.project_from_schematic harness.project_new import import3d
jobserver.mark_file_for_download label macros.generate master.install_examples master.save_forms
master.save_plot_frames master.save_symbols masterdata parts.library_delete_local
parts.library_update parts.upload_to_library partslist partsmanagementapi plcservice print
production.create_order project.backup project.close project.close_all project.export_dxf
project.export_images project.export_pdf project.new project.open projectmanagement restore
subprojects textdiscipline.generate_code textdiscipline.generate_structure
textdiscipline.open_os translate";

/// Actions agents never get, whatever they declare (ADR-0195, ADR-0197): they would reach the
/// settings (the server's, the tokens, the profiles) or the rights, or take back steps of the
/// user, which `history.undo` refuses.
fn withheld(id: &str) -> bool {
    id.starts_with("mcp.")
        || id.starts_with("settings.")
        || matches!(
            id,
            "SetSetting"
                | "SetProjectSetting"
                | "ImportSettings"
                | "ExportSettings"
                | "tools.automation_settings"
        )
}

/// What the review says about an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reviewed {
    Window,
    Does(Effect),
}

/// The lists as one table, by action.
static REVIEW: LazyLock<std::collections::HashMap<&'static str, Reviewed>> = LazyLock::new(|| {
    [
        (WINDOW, Reviewed::Window),
        (READ, Reviewed::Does(Effect::Read)),
        (EDIT, Reviewed::Does(Effect::Edit)),
        (EXTERNAL, Reviewed::Does(Effect::External)),
    ]
    .into_iter()
    .flat_map(|(names, r)| names.split_whitespace().map(move |n| (n, r)))
    .collect()
});

/// Whether other programs may call action `def` (API-002): scripts may, and it is not
/// withheld.
pub(crate) fn offered_to_programs(def: &ActionDef) -> bool {
    def.channels.script
        && !def.ui_only
        && !withheld(def.id)
        && !crate::mcp_tools::curated().any(|t| t.name == def.id)
}

/// Whether action `def` is an agent's tool (ADR-0195, ADR-0298): other programs may call it,
/// it does its work without the window, and it does not pass by `history.undo`.
pub fn offered_to_agents(def: &ActionDef) -> bool {
    offered_to_programs(def)
        && !matches!(def.id, "edit.undo" | "edit.redo")
        && REVIEW.get(def.id) != Some(&Reviewed::Window)
}

/// What action `def` does (ADR-0298): what it declares, else what the review found. An action
/// of a script or plug-in that says nothing may do anything.
pub(crate) fn effect(def: &ActionDef) -> Effect {
    def.declared_effect.unwrap_or(match REVIEW.get(def.id) {
        Some(Reviewed::Does(e)) => *e,
        // Only other programs get here.
        Some(Reviewed::Window) => Effect::Edit,
        None => Effect::External,
    })
}

/// Parameters that hold a whole number, in every action that has them.
const INTEGERS: &str = "\
COLORDEPTH COLORID CONNECTIONPOINTS Circuit GROUP_1 IMAGEWIDTH Increment NUMBER Percent
PropertyIndex propertyIndex RECREPEAT STARTVALUE STARTVALUE_1 STEPVALUE STEPVALUE_1 Start
TASKREPEAT steps variant";

/// Parameters that hold a number.
const NUMBERS: &str = "\
DX DY SCALE TEXTHEIGHT X XOFFSET XSCALE Y YOFFSET YSCALE";

/// Parameters that hold `true` or `false`.
const FLAGS: &str = "\
AllLevels IncludeModel InstantiateExtensions Overwrite SendViaEmail UpdateExisting
WithExtensions";

/// Parameters that hold an object's id.
const OBJECTS: &str = "CABINET";

fn among(names: &str, name: &str) -> bool {
    names.split_whitespace().any(|n| n == name)
}

/// The JSON type of parameter `p` (MCP-003). A parameter whose default is no value of that
/// type ("?" leaves a format as it is) stays a text.
fn json_type(p: &Param) -> &'static str {
    let holds = |ok: fn(&str) -> bool| p.default.is_empty() || ok(p.default);
    let whole = |t: &str| t.parse::<i64>().is_ok();
    if !p.allowed.is_empty() {
        let mut sorted = p.allowed.to_vec();
        sorted.sort_unstable();
        return if sorted == ["0", "1"] || sorted == ["false", "true"] {
            "boolean"
        } else if p.allowed.iter().all(|a| whole(a)) {
            "integer"
        } else {
            "string"
        };
    }
    if among(FLAGS, p.name) {
        "boolean"
    } else if among(INTEGERS, p.name) && holds(|t| t.parse::<i64>().is_ok()) {
        "integer"
    } else if among(NUMBERS, p.name) && holds(|t| t.parse::<f64>().is_ok()) {
        "number"
    } else {
        "string"
    }
}

/// `text` as a value of JSON type `ty`.
fn of_type(ty: &str, text: &str) -> J {
    match ty {
        "boolean" => json!(matches!(text, "1" | "true")),
        "integer" => text.parse::<i64>().map_or(json!(text), |n| json!(n)),
        "number" => text.parse::<f64>().map_or(json!(text), |n| json!(n)),
        _ => json!(text),
    }
}

/// The schema of parameter `p` (MCP-003).
pub(crate) fn param_schema(p: &Param) -> J {
    let ty = json_type(p);
    let mut prop = json!({"type": ty, "description": p.description});
    if !p.allowed.is_empty() && ty != "boolean" {
        prop["enum"] = p.allowed.iter().map(|a| of_type(ty, a)).collect();
    }
    if p.optional && !p.default.is_empty() {
        prop["default"] = of_type(ty, p.default);
    }
    if among(OBJECTS, p.name) {
        prop["format"] = json!("object-id");
    }
    prop
}

/// The schema of parameter `p` for a caller whose arguments are all texts.
pub(crate) fn text_schema(p: &Param) -> J {
    let mut prop = json!({"type": "string"});
    if !p.allowed.is_empty() {
        prop["enum"] = json!(p.allowed);
    }
    prop
}

/// Argument `v` of action `def` as the text its handler reads: a truth value in the spelling
/// the parameter names.
pub(crate) fn argument_text(def: &ActionDef, name: &str, v: &J) -> Option<String> {
    let numeric = || {
        def.params
            .iter()
            .find(|p| p.name == name)
            .is_some_and(|p| p.allowed.contains(&"1"))
    };
    match v {
        J::Null => None,
        J::String(t) => Some(t.clone()),
        J::Bool(b) if numeric() => Some(if *b { "1" } else { "0" }.into()),
        other => Some(other.to_string()),
    }
}

/// The files and folders actions write, as `action.parameter`; with `?`, without the
/// parameter the action writes where a scheme or setting says.
const WRITTEN: &str = "\
ConvertTemplates.TargetFolder? ExportConnectionsForEdit.Destination?
ExportEnclosureMachiningAml.FILENAME ExportFunctionsForEdit.Destination?
ExportNCData.TARGETDIRECTORY? ExportPagesForEdit.Destination? ExportPartsForEdit.DESTINATION
ExportRibbon.FileName? ExportSegmentsTemplate.FILENAME ExportUserProperties.XMLFile
ExternalEditExport.Destination? GraphicalLayerTable.EXPORTFILE
RemoveRepresentationType.Destination backup.DESTINATIONPATH config.copy_files.Destination
config.export_model.FileName config.export_model_variables.FileName
config.export_project_changes.FileName config.generate_instructions.Target
config.generate_macro_archive.Target config.generate_parts_archive.Target
config.write_tutorial.Folder devicelist.EXPORTFILE export.DESTINATIONPATH export.EXPORTFILE
export3D.DESTINATIONPATH exportProductionWiring.FILENAME? exportToGraphics.DESTINATIONPATH
generatemacros.PAGEMACRODIR generatemacros.WINDOWMACRODIR generator.export_library.File
generator.library_report.File import.DESTINATIONPATH label.DESTINATIONFILE? partslist.EXPORTFILE
partsmanagementapi.EXPORTFILE plcservice.ASSIGNMENTLISTFILE plcservice.DESTINATIONFILE
print.DESTINATIONFILE project.backup.target project.export_dxf.dir project.export_images.dir
project.export_pdf.file projectmanagement.FILENAME restore.DESTINATIONPATH
subprojects.DESTINATIONPATH translate.EXPORTFILE";

/// Actions that close the open project, or put another one in front of the user.
const LEAVES: &str = "\
ProjectAction ProjectOpen config.create_project_from_changes config.generate
config.generate_and_open config.generate_and_open_pages config.generate_from_typical
config.generate_project edit harness.project_from_schematic harness.project_new project.close
project.close_all project.new project.open restore";

impl AppState {
    /// What the user is asked before an agent runs action `def` with `args` (MCP-010): it
    /// would leave the project open at the window, or replace files.
    pub(crate) fn action_question(
        &self,
        def: &ActionDef,
        args: &J,
        at_window: bool,
    ) -> Option<String> {
        let text = |name: &str| {
            args.as_object()?
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .and_then(|(k, v)| argument_text(def, k, v))
                .filter(|t| !t.is_empty())
        };
        if at_window && let Some(open) = &self.project {
            let other = text("PROJECTNAME")
                .filter(|_| def.params.iter().any(|p| p.name == "PROJECTNAME"))
                .filter(|n| self.open_project_named(n).as_deref() != Some(&*open.path));
            if let Some(n) = other {
                return Some(format!(
                    "run {} in project {n}, in place of this one",
                    def.id
                ));
            }
            // `edit` with the open project, or without one, only shows a page of it.
            if among(LEAVES, def.id) && def.id != "edit" {
                return Some(format!("run {}, which leaves this project", def.id));
            }
        }
        for w in WRITTEN.split_whitespace() {
            let (w, by_scheme) = w.strip_suffix('?').map_or((w, false), |w| (w, true));
            let Some(param) = w.strip_prefix(def.id).and_then(|r| r.strip_prefix('.')) else {
                continue;
            };
            let Some(given) = text(param) else {
                if by_scheme {
                    return Some(format!(
                        "run {}, which writes where its scheme says and replaces what is there",
                        def.id
                    ));
                }
                continue;
            };
            let path = seized_store::settings_store::program_path_vars(
                &self.config,
                &self.settings,
                self.env.as_ref(),
            )
            .expand(&given)
            .unwrap_or(given);
            let path = Path::new(&path);
            if path.is_file() {
                return Some(format!("run {} and replace {}", def.id, path.display()));
            }
            if std::fs::read_dir(path).is_ok_and(|mut d| d.next().is_some()) {
                return Some(format!(
                    "run {} into {}, which holds files it may replace",
                    def.id,
                    path.display()
                ));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use std::collections::BTreeSet;

    /// The actions the program itself registers and offers to other programs.
    fn built_in(s: &AppState) -> Vec<ActionDef> {
        s.actions
            .defs()
            .filter(|d| offered_to_programs(d))
            .cloned()
            .collect()
    }

    #[test]
    fn every_action_is_reviewed_once_and_no_name_is_stale() {
        // MCP-014 (contract). A failure here is yours to settle when you add an action: call
        // `.effect(…)` on its definition, or `.ui_only()` when it only opens a window.
        let tmp = tempfile::tempdir().unwrap();
        let s = test_state(tmp.path());
        let defs = built_in(&s);
        let missing: Vec<&str> = defs
            .iter()
            .filter(|d| {
                d.declared_effect.is_none()
                    && !REVIEW.contains_key(d.id)
                    && !matches!(d.id, "edit.undo" | "edit.redo")
            })
            .map(|d| d.id)
            .collect();
        assert!(missing.is_empty(), "say what these do: {missing:#?}");
        let mut seen = BTreeSet::new();
        for list in [WINDOW, READ, EDIT, EXTERNAL] {
            for n in list.split_whitespace() {
                assert!(seen.insert(n), "{n} is listed twice");
                let def = s.actions.get(n);
                assert!(def.is_some_and(offered_to_programs), "{n} is no action");
                assert!(
                    list == WINDOW || def.is_some_and(|d| d.declared_effect.is_none()),
                    "{n} declares its effect itself"
                );
            }
        }
        let has = |action: &str, param: &str| {
            s.actions
                .get(action)
                .is_some_and(|d| d.params.iter().any(|p| p.name == param))
        };
        for w in WRITTEN.split_whitespace() {
            let (action, param) = w.trim_end_matches('?').rsplit_once('.').unwrap();
            assert!(has(action, param), "{w}");
        }
        for a in LEAVES.split_whitespace() {
            assert!(s.actions.get(a).is_some(), "{a}");
        }
        let unused: Vec<&str> = [INTEGERS, NUMBERS, FLAGS, OBJECTS]
            .into_iter()
            .flat_map(str::split_whitespace)
            .filter(|p| !defs.iter().any(|d| d.params.iter().any(|q| q.name == *p)))
            .collect();
        assert!(unused.is_empty(), "no action has {unused:?}");
    }

    #[test]
    fn parameters_have_types_and_reach_the_action_as_it_reads_them() {
        const PARAMS: &[Param] = &[
            Param::optional("Quiet", "A flag", "0").one_of(&["0", "1"]),
            Param::optional("Overwrite", "A flag in words", "false"),
            Param::optional("DX", "A distance", "2.5"),
            Param::optional("COLORID", "A format, ? leaves it", "?"),
            Param::optional("Level", "One of some", "2").one_of(&["2", "4"]),
        ];
        let def = ActionDef::new("test.types", "Types", "A test").params(PARAMS);
        let schema = |k: usize| param_schema(&PARAMS[k]);
        assert_eq!(schema(0)["type"], "boolean");
        assert_eq!(schema(0)["default"], false);
        assert_eq!(schema(1)["type"], "boolean");
        assert_eq!(schema(2)["type"], "number");
        assert_eq!(schema(2)["default"], 2.5);
        assert_eq!(schema(3)["type"], "string", "? is no number");
        assert_eq!(schema(4)["enum"], json!([2, 4]));
        let text = |name: &str, v: J| argument_text(&def, name, &v);
        assert_eq!(text("Quiet", json!(true)).as_deref(), Some("1"));
        assert_eq!(text("Overwrite", json!(true)).as_deref(), Some("true"));
        assert_eq!(text("DX", json!(3)).as_deref(), Some("3"));
        assert_eq!(text("DX", J::Null), None);
    }

    #[test]
    fn files_are_replaced_and_projects_left_only_after_a_question() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ask = |s: &AppState, action: &str, args: J| {
            s.action_question(s.actions.get(action).unwrap(), &args, true)
        };
        assert_eq!(ask(&s, "project.open", json!({"path": "x.ssch"})), None);
        s.create_project(tmp.path(), "P").unwrap();
        assert!(ask(&s, "project.open", json!({"path": "x.ssch"})).is_some());
        assert!(ask(&s, "project.close", json!({})).is_some());
        assert!(ask(&s, "Renumber", json!({"PROJECTNAME": "Other"})).is_some());
        assert_eq!(ask(&s, "Renumber", json!({"PROJECTNAME": "P"})), None);
        let file = tmp.path().join("out.pdf");
        let args = json!({"file": file});
        assert_eq!(ask(&s, "project.export_pdf", args.clone()), None);
        std::fs::write(&file, "x").unwrap();
        assert!(
            ask(&s, "project.export_pdf", args)
                .unwrap()
                .contains("out.pdf")
        );
        let empty = tmp.path().join("empty");
        std::fs::create_dir(&empty).unwrap();
        assert_eq!(ask(&s, "project.export_dxf", json!({"dir": empty})), None);
        assert!(ask(&s, "project.export_dxf", json!({"dir": tmp.path()})).is_some());
        assert!(ask(&s, "label", json!({})).is_some(), "the scheme's file");
    }

    #[test]
    fn every_editing_and_reading_action_answers_as_its_schema_says() {
        // MCP-014 (contract): each such action without a required parameter runs as an agent
        // calls it, with nothing selected and with a whole page selected. It answers by its
        // schema or with a coded error, opens nothing for the user, and changes only what its
        // effect allows: a read nothing, a dry run nothing that lasts.
        use crate::mcp::{Caller, Reply};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let st = s.structure_of(None);
        let page = s
            .create_page_in("1", seized_core::PageType::SchematicMultiLine, "", &st)
            .unwrap();
        let (text, change) = seized_core::text::new_text(page, seized_geom::pt(9.0, 9.0), []);
        let session = &mut s.project.as_mut().unwrap().session;
        session.commit("text", vec![change]).unwrap();
        let agent = Caller {
            client: "contract".into(),
            session: "contract".into(),
            profile: Effect::Edit,
            can_ask: false,
        };
        let defs: Vec<ActionDef> = built_in(&s)
            .into_iter()
            .filter(|d| offered_to_agents(d) && effect(d) <= Effect::Edit)
            .filter(|d| d.params.iter().all(|p| p.optional))
            .collect();
        assert!(defs.len() > 150, "{}", defs.len());
        let mut problems = Vec::new();
        for ids in [vec![], vec![text]] {
            for d in &defs {
                if s.session().is_none() {
                    problems.push(format!("{}: closed the project", d.id));
                    break;
                }
                s.select_objects(&ids, false).unwrap();
                let edits = effect(d) == Effect::Edit;
                let args = if edits {
                    json!({"dry_run": true})
                } else {
                    json!({})
                };
                let steps = s.session().unwrap().history.top_seq();
                let call = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": {"name": d.id, "arguments": args}});
                let Reply::Answer(a) = s.mcp_message(&agent, &call) else {
                    problems.push(format!("{}: asks", d.id));
                    continue;
                };
                let content = &a["result"]["structuredContent"];
                if a["result"]["isError"] == J::Bool(true) {
                    if !matches!(content["error"].as_str(), Some("failed")) {
                        problems.push(format!("{}: {content}", d.id));
                    }
                } else {
                    let answer = if edits { &content["result"] } else { content };
                    let schema = &crate::mcp_tools::action_tool(d)["outputSchema"];
                    if let Err(e) = crate::mcp_conformance::conforms(schema, answer) {
                        problems.push(format!("{}: {e}", d.id));
                    }
                }
                if s.session().is_some_and(|x| x.history.top_seq() != steps) {
                    problems.push(format!("{}: left a step", d.id));
                }
                if s.dialog.take().is_some() || s.backstage.take().is_some() {
                    problems.push(format!("{}: opened a dialog", d.id));
                }
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");
    }
}
