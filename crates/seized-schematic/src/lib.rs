//! Seized Schematic: the desktop application and its engine (ADR-0101). The binary calls
//! [`run`]; other programs embed the engine through [`engine`].

mod action_params;
mod actions;
mod addons;
mod app;
mod arrangement_ui;
mod assistant_ui;
mod autoconnect;
mod automated_ui;
mod automation;
mod autostart;
mod backstage;
mod backup_ui;
mod bld_area_ui;
mod bld_edit_ui;
mod bld_formula_ui;
mod bld_ui;
mod block_edit;
mod bom_nav;
mod boxes_ui;
mod bundle_ui;
mod cable_nav;
mod cable_parts_ui;
mod cable_ui;
mod canvas;
mod catalog_ui;
mod check_ui;
mod clipboard;
mod cloud_library;
mod cloud_master_data;
mod cloud_parts;
mod cloud_parts_upload;
mod cloud_services;
mod cloud_sign_in;
mod cloud_storage;
mod cloud_transfer;
mod cloud_ui;
mod cmdline;
mod code_editor;
mod collision3d_ui;
mod color_ui;
mod column_schemes;
mod comment_ui;
mod compare_ui;
mod component_ui;
mod compress_ui;
mod config_action_ui;
mod config_assembly_ui;
mod config_assist_ui;
mod config_commands_ui;
mod config_editor_ui;
mod config_exchange_ui;
mod config_files_ui;
mod config_form_source_ui;
mod config_form_ui;
mod config_generate_ui;
mod config_import_ui;
mod config_io_ui;
pub mod config_jobs;
mod config_layout3d_ui;
mod config_method_ui;
mod config_notes_ui;
mod config_page_gen;
mod config_parts_ui;
mod config_resource_edit;
mod config_resource_ui;
mod config_script_ui;
mod config_server_ui;
mod config_source_ui;
mod config_structure_ui;
mod config_text_ui;
mod config_tools_ui;
mod config_transfer_ui;
mod config_tutorial;
mod config_tutorial_macros;
#[cfg(test)]
mod config_workbench_tests;
mod config_workbench_ui;
mod connection_nav;
mod connection_numbering_ui;
mod connection_points3d_ui;
mod connection_symbols_ui;
mod construct;
mod content;
mod coord_input;
mod copper_commands3d_ui;
mod copper_ui;
mod crash;
mod curves;
mod customize_ui;
mod data_actions;
mod data_source_ui;
mod definition_point_ui;
mod delivered_content;
mod device_insert_ui;
mod device_list_ui;
mod device_nav;
mod device_selection_ui;
mod devices3d_ui;
mod dictionary_ui;
mod dimension_ui;
mod dock;
mod drilling3d_ui;
mod drilling_frame_ui;
mod dxf_import_ui;
mod dxf_macro_ui;
mod dxf_ui;
mod eclass_ui;
mod edit3d_ui;
mod editing_project;
mod egui_surface;
mod element_edit;
pub mod engine;
mod engineering_actions;
mod exchange3d_ui;
mod export3d_scheme_ui;
mod export3d_ui;
mod external_edit_ui;
mod features_ui;
mod filter_ui;
mod find_ui;
mod fluid_ui;
mod flyout_ui;
mod fonts;
mod form_editor;
mod format_actions;
mod format_copy;
mod format_editor;
mod formula_ui;
mod free_ui;
mod function_definitions_ui;
mod global_ui;
mod grid;
mod groups_ui;
mod handles3d;
mod harness_accessories_ui;
mod harness_add_to_ui;
mod harness_aim_ui;
mod harness_align_ui;
mod harness_attach_ui;
mod harness_attached_ui;
mod harness_auxiliary_ui;
mod harness_background_ui;
mod harness_bend_ui;
mod harness_board_compare_ui;
mod harness_board_objects_ui;
mod harness_board_print_ui;
mod harness_board_props_ui;
mod harness_board_sheet_ui;
mod harness_board_tools;
mod harness_board_tree_ui;
mod harness_board_ui;
mod harness_board_views_ui;
mod harness_board_visibility_ui;
mod harness_bom_ui;
mod harness_bookmarks_ui;
mod harness_boxes_ui;
mod harness_cable_ui;
mod harness_cable_units_ui;
mod harness_chooser_ui;
mod harness_complex_ui;
mod harness_connections_ui;
mod harness_cutting_ui;
mod harness_derivation_ui;
mod harness_dimension_ui;
mod harness_display_ui;
mod harness_doc_import_ui;
mod harness_doc_settings_ui;
mod harness_document_tree_ui;
mod harness_draw_ui;
mod harness_exchange_ui;
mod harness_files_ui;
mod harness_finder_ui;
mod harness_fold_ui;
mod harness_functions_ui;
mod harness_group_ui;
mod harness_html_ui;
mod harness_hub_export_ui;
mod harness_hub_filter_ui;
mod harness_hub_sources_ui;
mod harness_hub_tags_ui;
mod harness_hub_tree_ui;
mod harness_hub_ui;
mod harness_import_ui;
mod harness_instructions_ui;
mod harness_keys_ui;
mod harness_library_ui;
mod harness_library_view_ui;
mod harness_library_window_ui;
mod harness_manipulate_ui;
mod harness_marks_ui;
mod harness_master_ui;
mod harness_measure_ui;
mod harness_menu_ui;
mod harness_mouse_ui;
mod harness_nailboard_ui;
mod harness_nav;
mod harness_navigator_ui;
pub mod harness_object_ui;
mod harness_options_ui;
mod harness_organizers_ui;
mod harness_panel_layout_ui;
mod harness_part_extras_ui;
mod harness_pattern_ui;
mod harness_place_ui;
mod harness_platform_ui;
mod harness_points_ui;
mod harness_preview_ui;
mod harness_project_ui;
mod harness_properties_ui;
mod harness_protection_ui;
mod harness_prototypes_ui;
mod harness_query_ui;
mod harness_reconnect_ui;
mod harness_replace_ui;
mod harness_report_ui;
mod harness_route_ui;
mod harness_scene_ui;
mod harness_search_ui;
mod harness_sync_ui;
mod harness_table_ui;
mod harness_tags_ui;
mod harness_tasks_ui;
mod harness_terminal_strips_ui;
mod harness_translation_ui;
mod harness_trays_ui;
mod harness_tree_ui;
mod harness_visibility_ui;
mod harness_window2d_props_ui;
mod harness_window2d_table_ui;
mod harness_window2d_ui;
mod harness_window2d_view_ui;
mod harness_window3d_logic_ui;
mod harness_window3d_pins_ui;
mod harness_window3d_tools_ui;
mod harness_window3d_tree_ui;
mod harness_window3d_ui;
mod harness_window3d_view_ui;
mod harness_workdesk_ui;
mod harness_workspace_ui;
mod help;
mod hose_settings_ui;
mod hose_ui;
mod host_api;
mod hyperlink_ui;
mod i18n;
mod icons;
mod identifier_ui;
mod image_export_ui;
mod image_ui;
mod import3d_ui;
mod improvement;
mod info_page;
mod insert_center;
mod interconnect_ui;
mod interpret3d_ui;
mod interruption_ui;
mod job_server_ui;
pub mod job_worker;
mod job_worker_ui;
mod keys_ui;
mod labeling_ui;
mod layer_ui;
mod layout_copy_ui;
mod layout_space_props_ui;
mod layout_space_ui;
mod legend_ui;
mod library_files;
mod library_migration;
mod library_sync_ui;
mod list_import_ui;
mod listener;
mod log_ui;
mod logic3d_ui;
mod machining_ui;
mod macro3d_ui;
mod macro_box_ui;
mod macro_choice_ui;
mod macro_generation_ui;
mod macro_nav;
mod macro_ui;
mod maintenance_actions;
mod management_database_ui;
mod management_ui;
mod master_data_backup_ui;
mod master_data_ui;
mod mcp;
mod mcp_build;
mod mcp_check;
mod mcp_config;
#[cfg(test)]
mod mcp_conformance;
mod mcp_edit;
mod mcp_explain;
mod mcp_fix;
mod mcp_form_view;
mod mcp_live;
mod mcp_model;
mod mcp_offer;
mod mcp_progress;
mod mcp_prompts;
mod mcp_read;
mod mcp_review;
mod mcp_sessions;
mod mcp_stdio;
mod mcp_tokens;
mod mcp_tools;
mod mcp_view;
mod mcp_view3d;
mod mechanics3d_ui;
mod messages_ui;
mod model_vars_ui;
mod model_view_ui;
mod mounting_nav;
mod mouse3d;
mod multi_user_ui;
mod nav_commands;
mod nav_list;
mod navigator;
mod net_ui;
mod network_ui;
mod numbering_ui;
mod options_nav;
mod options_ui;
mod outline_ui;
mod output_actions;
mod output_ui;
mod page_copy_ui;
mod panel_layout_nav;
mod panel_layout_ui;
mod panels;
mod part_check_ui;
mod part_compare_ui;
mod part_lists_ui;
mod part_properties_ui;
mod part_protection_ui;
mod part_request_ui;
mod part_structure_ui;
mod parts_data_ui;
mod parts_editor;
mod parts_exchange_ui;
mod parts_sync_ui;
mod parts_tab;
mod parts_ui;
mod parts_use;
mod pdf_device_ui;
mod pdf_files_ui;
mod pdf_ui;
mod pick3d_ui;
mod picker;
mod piping_point_ui;
mod piping_tools_ui;
mod piping_ui;
mod placeholder_actions;
mod placeholder_nav;
mod placeholder_ui;
mod placement_ui;
mod planning_place_ui;
mod planning_ui;
mod platform;
mod plc_address_ui;
mod plc_exchange_ui;
mod plc_generation_ui;
mod plc_list_ui;
mod plc_nav;
mod plc_numbering_ui;
mod plc_ui;
mod plot_frame_editor;
mod plot_frame_files;
mod plug_ui;
mod plugin_contributions;
mod plugins;
mod prefs_ui;
mod prod_client_ui;
mod prod_order_ui;
mod prod_scene;
mod prod_view3d;
mod support_ui;
pub mod web_config;
mod web_page;
/// The plug-in conformance checklist (ECT-004), for `seized-schematic-cli plugin check`.
pub use plugins::{Check as PluginCheck, check_plugin_file};
mod bundling3d_ui;
mod busbar3d_ui;
mod loop_symbol_ui;
mod net3d_ui;
mod potential_ui;
mod preplanning_import_ui;
mod preplanning_ui;
mod print_ui;
mod production_package_ui;
mod project_actions;
mod project_data_ui;
mod project_exchange_ui;
mod project_groups_ui;
mod project_info_ui;
mod projects;
mod property_editor_ui;
mod property_panel;
mod protection_ui;
mod qr_ui;
mod recent;
mod referenced_ui;
mod remote;
mod remote_session;
mod render3d;
mod reports_ui;
mod revision_ui;
mod ribbon_ui;
mod rights_ui;
mod routing3d_ui;
mod routing_aids_ui;
mod routing_ui;
mod saved_views_ui;
mod scripting;
mod seat_admin_ui;
mod seat_monitor_ui;
mod seats;
mod seats_ui;
mod segment_definitions_ui;
mod segment_dialog_ui;
mod segment_icon;
mod segment_nav_ui;
mod segment_tabs_ui;
mod segment_template_ui;
mod selection;
mod sequence_ui;
mod session;
mod setting_tables_ui;
mod settings_choice_ui;
mod settings_ui;
mod shortcut;
mod smart_connect_ui;
mod snap;
mod spool;
mod sql_server_ui;
mod standard_change_ui;
mod state;
mod step_macro_ui;
mod stored_properties_ui;
mod strip_ui;
mod structure_sort_ui;
mod style_ui;
mod subclass_ui;
mod subprojects_ui;
mod symbol_editor;
mod symbol_libraries_ui;
mod symbol_select_ui;
mod sync_texts_ui;
mod syntax_check_ui;
mod table;
mod table_edit_ui;
mod table_filter_ui;
mod tags_ui;
mod template_conversion;
mod terminal_devices_ui;
mod terminal_numbering_ui;
mod terminal_ui;
mod text_ui;
mod thermal_ui;
mod tools;
mod tools3d_ui;
mod topology_nav;
mod topology_tabs;
mod topology_ui;
mod trade_ui;
mod translation_ui;
mod updates_ui;
mod user_props_ui;
mod value_field;
mod verification_ui;
mod view_history;
mod view_windows3d_ui;
mod viewer_publish;
mod viewer_window;
mod viewport3d;
mod widgets;
mod wirefab_machine_ui;
mod wirefab_ui;
mod wiring3d_ui;
mod wiring_commands3d_ui;
mod working_sections_ui;
mod workspace_ui;

use seized_core::APP_NAME;

/// The startup (ADR-0182): the file `-startup` names among `startup_args`, else the one
/// beside the executable named after it (if there is one), with `startup_args` after it.
pub fn read_startup(startup_args: &[String]) -> Result<seized_core::startup::Startup, String> {
    use seized_core::startup as st;
    let given = st::read_tokens(startup_args);
    let named = given
        .host
        .iter()
        .rev()
        .find(|(k, _)| k == st::STARTUP_FILE_OPTION)
        .and_then(|(_, v)| v.clone());
    let file = match named {
        Some(path) => {
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
            st::parse(&text)
        }
        None => std::env::current_exe()
            .ok()
            .map(|exe| exe.with_extension("ini"))
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| st::parse(&t))
            .unwrap_or_default(),
    };
    st::Startup::of(&file.and(given), |n| std::env::var(n).ok())
}

/// Runs the desktop application with the process's command line.
pub fn run() {
    platform::attach_console();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // ECU-036: a web page in a window runs in a process of its own on Linux.
    seized_webview::run_helper(&args);
    // ADR-0182: the startup file and the batch invocation's startup options, before
    // anything else; an unresolved %NAME% or an unreadable file ends the start.
    let (startup_args, args) = seized_core::startup::split_command_line(&args);
    let startup = match read_startup(&startup_args) {
        Ok(s) => s,
        // Without a window nobody can answer a message.
        Err(e) if !opens_window(&args) => {
            eprintln!("{APP_NAME}: startup file: {e}");
            std::process::exit(2);
        }
        Err(e) => platform::fail(&format!("startup file: {e}")),
    };
    let mut cmd = match cmdline::CommandLine::parse(&args) {
        Ok(c) => c,
        Err(e) if !opens_window(&args) => {
            eprintln!("{APP_NAME}: {e}");
            std::process::exit(2);
        }
        Err(e) => platform::fail(&e.to_string()),
    };
    cmd.startup = startup;
    // ADR-0310: from here on a panic leaves a report. The self-check comes without, because
    // it changes nothing on the computer. Without the record the program still runs.
    if !cmd.self_check
        && let Err(e) = crash::begin(&state::config_dirs(&cmd.startup).root)
    {
        eprintln!("{APP_NAME}: crash reports are off: {e}");
    }
    if let Err(e) = use_network_settings(&cmd.startup) {
        eprintln!("{APP_NAME}: network settings: {e}");
    }
    // ADR-0286: `--synchronizer DIR` keeps harness libraries in step with their master data in
    // the background, by the settings in configuration directory DIR.
    if let Some("--synchronizer") = args.first().map(String::as_str) {
        let config = args.get(1).map_or_else(
            || state::config_dirs(&cmd.startup).root,
            std::path::PathBuf::from,
        );
        let result = seized_store::library_sync::run_background(&config, &|w| {
            eprintln!("{APP_NAME}: {w}");
        });
        if let Err(e) = result {
            eprintln!("{APP_NAME}: synchronizer: {e}");
            exit(1);
        }
        exit(0);
    }
    // ADR-0194: `--mcp [project]` speaks MCP on stdio: a bridge to the running instance of
    // this user, else a headless instance on the project. ADR-0208: `--mcp --headless
    // [project]` is always the headless instance, for pipelines.
    if args.first().map(String::as_str) == Some("--mcp") {
        let startup = cmd.startup.clone();
        let stdin = std::io::BufReader::new(std::io::stdin());
        let stdout = std::io::stdout();
        let (headless, project) = mcp_stdio::stdio_args(&args);
        let running = seized_remote::registry::dir()
            .filter(|_| !headless)
            .and_then(|d| mcp_stdio::discovered(&mcp_stdio::announcements(&d)));
        let result = match running {
            Some(instance) => mcp_stdio::bridge(&instance, stdin, stdout),
            None => {
                let mut s = state::AppState::new(cmdline::environment(&cmd), &startup);
                s.begin_seats(&seats::Start {
                    silent: true,
                    ..cmd.seats.clone()
                });
                if let Err(e) = s.need_module(seized_core::features::AGENTS) {
                    eprintln!("{APP_NAME}: MCP: {e}");
                    exit(1);
                }
                if let Some(project) = project
                    && let Err(e) = s.open_project(
                        std::path::Path::new(project),
                        seized_store::project_file::OpenMode::Default,
                    )
                {
                    eprintln!("{APP_NAME}: {project}: {e}");
                    exit(2);
                }
                mcp_stdio::serve_stdio(&mut s, mcp_stdio::lines_of(stdin), Box::new(stdout))
            }
        };
        if let Err(e) = result {
            eprintln!("{APP_NAME}: MCP: {e}");
            exit(1);
        }
        exit(0);
    }
    // ADR-0187: a startup file naming a server port makes this installation the web
    // configurator (ECA-006): it serves browsers instead of opening a window.
    if let Some(port) = cmd.startup.web.port {
        let config = state::config_dirs(&cmd.startup).root;
        let result = web_config::WebOptions::from_startup(&cmd.startup.web, config)
            .and_then(web_config::WebConfigurator::new)
            .and_then(|mut w| {
                let ip = cmd
                    .startup
                    .web
                    .bind
                    .unwrap_or(std::net::Ipv4Addr::LOCALHOST.into());
                web_config::serve(&mut w, std::net::SocketAddr::new(ip, port))
            });
        if let Err(e) = result {
            eprintln!("{APP_NAME}: web configurator: {e}");
            exit(2);
        }
        exit(0);
    }
    if let Some(file) = &cmd.log_to_csv {
        // RPT-014: the standalone converter; the CSV opens in its associated application.
        match seized_store::system_log::convert_to_csv(std::path::Path::new(file)) {
            Ok(csv) => {
                println!("{}", csv.display());
                if let Err(e) = session::open_with_system(&csv) {
                    eprintln!("{APP_NAME}: {e}");
                }
                exit(0);
            }
            Err(e) => {
                eprintln!("{APP_NAME}: {e}");
                exit(2);
            }
        }
    }
    if cmd.self_check {
        // SYS-004: run the environment checks and print a report without starting the UI,
        // in the folders the startup options choose (ECA-018).
        let (config, projects) = session::checked_folders(&cmd);
        let mut failed = session::self_check(&config.root, &projects);
        failed.extend(
            seized_core::compat::this_os()
                .and_then(|os| session::os_check(&seized_core::compat::Table::shipped(), &os)),
        );
        print!("{}", session::report(&failed));
        exit(if failed.iter().any(|c| c.fatal) { 2 } else { 0 });
    }
    // API-017: clients find the program to start.
    if let Err(e) = remote::note_installation() {
        eprintln!("{APP_NAME}: this installation is not noted for remote control: {e}");
    }
    if cmd.network_settings {
        let state = state::AppState::new(cmdline::environment(&cmd), &cmd.startup);
        let tool = network_ui::Standalone::new(&state);
        let title = format!("{APP_NAME}: {}", state.i18n.tr("Network settings"));
        run_tool(tool, title, [680.0, 460.0]);
    }
    if let Some(administration) = cmd.seat_tool {
        let state = state::AppState::new(cmdline::environment(&cmd), &cmd.startup);
        let i18n = state.i18n.clone();
        let tool = seat_admin_ui::Standalone::new(state, administration);
        let title = format!("{APP_NAME}: {}", i18n.tr(tool.title()));
        run_tool(tool, title, [820.0, 620.0]);
    }
    if cmd.auto {
        // AUTO-008: run the action and exit, without a window. Failures are printed as
        // well, since nobody sees the system messages.
        let (app, ok) = app::SeizedSchematicApp::boot(&cmd);
        for e in &app.state.errors {
            eprintln!("{APP_NAME}: {e}");
        }
        // A seat is given back when the program's state goes.
        drop(app);
        exit(i32::from(!ok));
    }
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../../../packaging/icons/256.png"))
            .expect("the program icon is a PNG");
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_icon(icon)
        .with_title(APP_NAME)
        .with_app_id("seized-schematic")
        .with_inner_size([1400.0, 900.0])
        .with_min_inner_size([800.0, 500.0])
        .with_visible(cmd.frame != cmdline::Frame::Hidden)
        .with_maximized(cmd.frame == cmdline::Frame::Maximized);
    let mut options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    // HDOC-064: the driver is chosen before there is a window, so before the settings of the
    // program are read.
    let mut settings =
        seized_core::settings::Settings::new(seized_core::settings::SettingsRegistry::standard());
    seized_store::settings_store::load_file_layers(
        &mut settings,
        &state::config_dirs(&cmd.startup),
        &seized_store::project_file::SystemEnv,
    );
    if let Some(o) = render3d::driver(&settings.text(seized_core::view3d_settings::DRIVER_SETTING))
    {
        options.wgpu_options = o;
    }
    let root = state::config_dirs(&cmd.startup).root;
    let unfinished = crash::take_unfinished(&root);
    // The page shown when the program crashed may be what crashes it: the project is offered
    // for reopening instead of opened.
    if !unfinished.reports.is_empty() {
        cmd.reopen = cmdline::ReopenProjects::Never;
    }
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        platform::run_window(
            options,
            Box::new(move |cc| {
                // ADR-0118: the 3D viewport's renderer lives in eframe's own wgpu device.
                if let Some(rs) = &cc.wgpu_render_state {
                    render3d::install(rs);
                }
                let mut app = app::SeizedSchematicApp::boot(&cmd).0;
                app.state.note_unfinished_runs(unfinished);
                if !cmd.seats.silent {
                    app.state.greet_seats();
                }
                app.state.install_delivered_content_in_background();
                Ok(Box::new(app))
            }),
        )
    }));
    match ended {
        Ok(Ok(())) => crash::end(),
        Ok(Err(e)) => {
            // SYS-010, SYS-014: without a usable graphics driver, as in some virtual machines.
            crash::end();
            platform::fail(&format!(
                "The window could not be opened: {e}\nThe program needs a graphics driver for \
                 Direct3D 12, Vulkan, Metal or OpenGL, which the computer or the remote session \
                 may lack. `seized-schematic-cli` and `/Auto` work without one."
            ));
        }
        Err(_) => {
            let report = crash::report()
                .map(|p| format!("\n\nReport: {}", p.display()))
                .unwrap_or_default();
            platform::tell(&format!(
                "{APP_NAME} has stopped because of an error in the program. Changes to projects are saved as they are made. The next start offers to reopen the project.{report}"
            ));
            // The marker stays: the next start finds it.
            std::process::exit(101);
        }
    }
}

/// Shows `tool` in a window of its own, without the application, and ends the program with it.
fn run_tool(tool: impl eframe::App + 'static, title: String, size: [f32; 2]) -> ! {
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_title(title)
        .with_app_id("seized-schematic")
        .with_inner_size(size);
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    if let Err(e) = platform::run_window(options, Box::new(|_| Ok(Box::new(tool)))) {
        crash::end();
        platform::fail(&format!("The window could not be opened: {e}"));
    }
    std::process::exit(0)
}

/// Makes every request to the network as the user set it up (SYS-016), for the program and
/// the command line. With settings that cannot be read it goes on as without any.
pub fn use_network_settings(startup: &seized_core::startup::Startup) -> Result<(), String> {
    use seized_cloud::network;
    let config = state::config_dirs(startup).root;
    let read = network::Settings::load(&config);
    network::apply(read.clone().unwrap_or_default(), &config);
    read.map(drop)
}

/// Ends the program in order, so that nothing is left to report (ADR-0310).
fn exit(code: i32) -> ! {
    crash::end();
    std::process::exit(code)
}

/// Whether command line `args` ask for the window, before they are understood.
fn opens_window(args: &[String]) -> bool {
    !args.iter().any(|a| {
        a.eq_ignore_ascii_case("/Auto")
            || a == "--mcp"
            || a == "--synchronizer"
            || a == "--self-check"
    })
}

#[cfg(test)]
mod startup_tests {
    use seized_core::startup as st;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_sample_startup_file_loads_without_edits() {
        // ECA-065 AC.
        let f = st::parse(include_str!("../seized-schematic.ini.sample"));
        let s = st::Startup::of(&f, |_| None).unwrap();
        assert_eq!(s.show_location, Some(Some("Seized Schematic".into())));
        assert!(
            s.settings
                .iter()
                .any(|(k, _)| k == "user.configurator.connection")
        );
        // Only the memory line is a note: everything else is an option the program knows.
        assert_eq!(s.notes.len(), 1, "{:?}", s.notes);
        let tmp = tempfile::tempdir().unwrap();
        let mut state = crate::actions::tests::test_state(tmp.path());
        state.apply_startup(&s);
        assert!(state.errors.is_empty(), "{:?}", state.errors);
    }

    #[test]
    fn a_batch_invocation_names_another_startup_file() {
        // ECA-055 AC: the named file's options apply; the batch's own win; ECA-056 AC: the
        // alias in the title; an unresolved %NAME% or a missing named file ends the start.
        let tmp = tempfile::tempdir().unwrap();
        let other = tmp.path().join("other.ini");
        std::fs::write(&other, "-showlocation\nFromFile\n-vmargs\n-Xss2m\n").unwrap();
        let s = crate::read_startup(&args(&["-startup", other.to_str().unwrap()])).unwrap();
        assert_eq!(s.show_location, Some(Some("FromFile".into())));
        assert_eq!(s.stack_bytes, Some(2 << 20));
        let s = crate::read_startup(&args(&[
            "-startup",
            other.to_str().unwrap(),
            "-showlocation",
            "Alias",
        ]))
        .unwrap();
        let mut state = crate::actions::tests::test_state(tmp.path());
        state.apply_startup(&s);
        let title = crate::app::window_title(&state);
        assert!(title.ends_with("(Alias)"), "{title}");
        assert!(
            title.contains(&state.projects_dir.display().to_string()),
            "{title}"
        );
        assert!(crate::read_startup(&args(&["-startup", "/nowhere/x.ini"])).is_err());
        std::fs::write(&other, "-data\n%SEIZED_NO_SUCH_VARIABLE%/w\n").unwrap();
        let e = crate::read_startup(&args(&["-startup", other.to_str().unwrap()])).unwrap_err();
        assert!(e.contains("SEIZED_NO_SUCH_VARIABLE"), "{e}");
    }

    #[test]
    fn startup_settings_win_and_stay() {
        // ADR-0182: a setting the startup file sets is what readers get and cannot change.
        let tmp = tempfile::tempdir().unwrap();
        let mut state = crate::actions::tests::test_state(tmp.path());
        let s = st::Startup::of(&st::parse("-nl\nde\n"), |_| None).unwrap();
        state.apply_startup(&s);
        assert_eq!(state.settings.text("user.gui.language"), "de");
        let e = state
            .set_setting(
                "user.gui.language",
                seized_core::value::Value::Text("en".into()),
            )
            .unwrap_err();
        assert!(e.contains("startup file"), "{e}");
        assert!(state.settings.overridden("user.gui.language"));
    }
}
