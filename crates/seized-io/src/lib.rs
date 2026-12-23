//! Seized output (ADR-0015): what a page shows, drawn once against a [`paint::Surface`]
//! that the editor (egui), PDF export and later image export and printing implement.

pub mod aml;
pub mod bending_files;
pub mod bld_files;
pub mod bmecat;
pub mod config_form_schema;
pub mod config_form_ui;
pub mod config_imx;
pub mod config_table;
pub mod device_page;
pub mod drill_template;
pub mod dxf;
pub mod eclass;
pub mod export3d;
pub mod folder_archive;
pub mod harness_report;
pub mod html3d;
pub mod job_definition;
pub mod list_file;
pub mod mesh_formats;
pub mod nc_import;
pub mod nc_machines;
pub mod output;
pub mod paint;
pub mod pdf;
pub mod pdf_comments;
mod pdf_finish;
pub mod plc_aml;
pub mod qr;
pub mod raster;
pub mod raster3d;
pub mod scene;
pub mod step;
pub mod svg;
pub mod wirefab;
pub mod workbook_names;
pub mod workbook_template;
