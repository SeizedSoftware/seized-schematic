//! Application state and its operations (used by actions and dialogs).

use std::path::{Path, PathBuf};

use seized_core::PageType;
use seized_core::command::Session;
use seized_core::files::FileRef;
use seized_core::identifier::Block;
use seized_core::object::ObjectId;
use seized_core::page::{self, NewPage, PageIndex, PageRef, PageScheme, PageStructure};
use seized_core::settings::{Layer, Settings, SettingsRegistry};
use seized_core::value::{Lang, Value};
use seized_store::ProjectDb;
use seized_store::project_file::{self, Environment, OpenMode, OpenProject, Presence};
use seized_store::settings_store::{self, ConfigDirs};

use crate::canvas::CanvasView;
use crate::dock::{self, Layout};
use crate::i18n::I18n;
use crate::keys_ui::KeysUi;
use crate::settings_ui::SettingsUi;
use crate::shortcut::Keymap;
use indexmap::IndexSet;
use seized_core::scheme::{SchemeOrigin, SchemeSet};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

/// Page content by page, keyed by document revision, settings revision, edited background and
/// what a harness drawing shows for now.
type ContentKey = (
    u64,
    u64,
    bool,
    crate::harness_board_visibility_ui::BoardView,
);
type ContentCache =
    std::collections::HashMap<ObjectId, (ContentKey, Rc<seized_io::scene::PageContent>)>;

/// A modal dialog currently shown.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    /// Asks before opening a project that lies in a file-synchronisation folder (SYS-006).
    ConfirmOpen {
        path: PathBuf,
        mode: OpenMode,
        message: String,
    },
    /// Asks before importing a project of an older version (NEWS-022): Yes keeps its old
    /// database beside it, upgrades and opens it; No leaves it closed.
    ConfirmUpgrade {
        path: PathBuf,
        mode: OpenMode,
    },
    /// New page (PAGE-012): Apply creates and stays open, OK creates and closes.
    NewPage {
        name: String,
        page_type: PageType,
        description: String,
        /// Structure identifier per block (all of `PAGE_BLOCKS`).
        structure: Vec<(Block, String)>,
        /// File of an external document page (PAGE-011).
        document: String,
        /// Copy the file into the project's documents folder.
        store_document: bool,
        error: Option<String>,
    },
    /// Renaming a structure identifier from its navigator node (PDAT-012): the block, the
    /// identifier and its new name; like the identifier editor, a permanent update.
    RenameIdentifier {
        block: seized_core::identifier::Block,
        old: String,
        new: String,
        /// The sub-identifiers are renamed too (PDAT-007); offered only when there are any.
        subs: Option<bool>,
        error: Option<String>,
    },
    /// Confirmation before deleting pages (PAGE-014).
    ConfirmDeletePages {
        ids: Vec<ObjectId>,
    },
    /// The identifiers of a structure box (EDT-031).
    StructureBox(crate::boxes_ui::StructureBoxDialog),
    LayoutSpace(crate::layout_space_props_ui::LayoutSpaceDialog),
    MacroBox(crate::macro_box_ui::MacroBoxDialog),
    /// Updating a placed macro whose box is subordinate asks first (MAC-003, MAC-010).
    ConfirmSubordinateUpdate {
        element: ObjectId,
        letter: Option<char>,
    },
    /// Settings: Update macros / Exchange macro variant (MAC-010).
    MacroUpdateSettings(crate::macro_box_ui::UpdateSettingsDialog),
    /// Generate macros automatically and Prepare for automatic generation (MAC-008).
    GenerateMacros(crate::macro_generation_ui::GenerateDialog),
    GeneratePlc(crate::plc_generation_ui::GenerateDialog),
    ProjectOptions(crate::options_ui::OptionsDialog),
    ProjectSection(crate::options_ui::SectionDialog),
    GenerateRevision(crate::revision_ui::GenerateDialog),
    CompleteRevision(crate::revision_ui::CompleteDialog),
    RemoveWriteProtection,
    /// The last action run, with its parameters (API-006: diagnostics).
    LastAction,
    /// The loaded scripts, to unload or to run their menu items (AUTO-016).
    Scripts,
    /// The add-in manager (API-004).
    Plugins,
    /// Asks before the program closes (ECA-020).
    ConfirmExit,
    /// Asks whether an agent's held call may run (MCP-010).
    McpConfirm,
    /// The model variables editor (ECA-033).
    ModelVariables(crate::model_vars_ui::ModelVarsDialog),
    EditRevisions(crate::revision_ui::EditDialog),
    DeleteRevisionMarkers(crate::revision_ui::DeleteMarkersDialog),
    DeletedPages(crate::revision_ui::DeletedPagesDialog),
    /// What an edit in a revision project changed (PDAT-052).
    DescribeChange(crate::revision_ui::DescribeDialog),
    Dictionary(crate::dictionary_ui::DictionaryDialog),
    Translate(crate::translation_ui::TranslateDialog),
    RemoveTranslation(crate::translation_ui::RemoveDialog),
    TranslationSettings(crate::translation_ui::SettingsDialog),
    TranslationTest(crate::translation_ui::TestDialog),
    Multilingual(crate::translation_ui::MultilingualDialog),
    Comment(crate::comment_ui::CommentDialog),
    ImportPdfComments(crate::comment_ui::PdfImport),
    ProjectRules(crate::compress_ui::RulesDialog),
    AutomationRun(crate::automated_ui::RunDialog),
    Verify(Box<crate::verification_ui::VerifyDialog>),
    ExternalEdit(Box<crate::external_edit_ui::EditDialog>),
    WorkingSections(Box<crate::working_sections_ui::SectionsDialog>),
    Subprojects(crate::subprojects_ui::SubprojectsDialog),
    ImportProjectXml(crate::project_exchange_ui::ImportDialog),
    CustomerData(crate::project_info_ui::CustomerDialog),
    PartsEditImport(crate::external_edit_ui::PartsImportDialog),
    VerifyResults(crate::verification_ui::ResultsDialog),
    AutomationSettings(Box<crate::automated_ui::SettingsDialog>),
    GenerateReference(crate::compare_ui::ReferenceDialog),
    CompareProjects(crate::compare_ui::CompareDialog),
    ComparisonResults(crate::compare_ui::ResultsDialog),
    PrepareMacros(crate::macro_generation_ui::PrepareDialog),
    /// The Placeholder object tab and Assign value set (MAC-018…021).
    Placeholder(crate::placeholder_ui::PlaceholderDialog),
    AssignValueSet(crate::placeholder_ui::AssignSetDialog),
    /// Open symbols in the symbol editor (MD-017).
    OpenSymbol(crate::symbol_editor::OpenSymbolDialog),
    /// A new symbol (MD-018).
    NewSymbol(crate::symbol_editor::NewSymbolDialog),
    /// The properties of the symbol being edited (MD-018).
    SymbolProperties(Box<crate::symbol_editor::SymbolPropertiesDialog>),
    /// A new variant of the symbol being edited (MD-019).
    NewVariant(crate::symbol_editor::NewVariantDialog),
    /// Symbol library files (MD-015, MD-016, MD-022; ADR-0029).
    NewSymbolLibrary(crate::library_files::NewLibraryDialog),
    SymbolLibraryProperties(crate::library_files::PropertiesDialog),
    ImportSymbolLibrary(crate::library_files::ImportLibraryDialog),
    PrintSymbolLibrary(crate::library_files::PrintLibraryDialog),
    ScaleSymbolLibrary(crate::library_files::ScaleDialog),
    ExportSymbols(crate::library_files::ExportSymbolsDialog),
    ImportSymbol(crate::library_files::ImportSymbolDialog),
    /// Find (EDT-035).
    Find(Box<crate::find_ui::FindDialog>),
    /// Customizing the insert center (DEV-016).
    InsertCenterScheme(Box<crate::insert_center::SchemeDialog>),
    /// The table editing schemes (EDT-047).
    TableScheme(Box<crate::table_edit_ui::SchemeDialog>),
    /// The tags of one symbol (DEV-007), and the tag management (DEV-008).
    AssignTags(crate::tags_ui::AssignDialog),
    TagManagement(Box<crate::tags_ui::ManagementDialog>),
    /// Copying symbols within or between libraries (MD-022).
    CopySymbols(crate::symbol_editor::CopySymbolsDialog),
    /// The arrangements of the variant being edited (MD-021).
    SymbolArrangements(crate::symbol_editor::ArrangementsDialog),
    SymbolContactImage(crate::symbol_editor::ContactImageDialog),
    NumberingFormats(crate::numbering_ui::FormatsDialog),
    DeviceNumbering(crate::numbering_ui::DeviceNumberingDialog),
    ConnectionNumbering(crate::connection_numbering_ui::RunDialog),
    MultiLevel(crate::terminal_ui::MultiLevelDialog),
    StripEditor(crate::strip_ui::StripEditor),
    NumberTerminals(crate::terminal_numbering_ui::NumberDialog),
    PlugEditor(crate::plug_ui::PlugEditor),
    GenerateCables(crate::cable_nav::GenerateDialog),
    NumberCables(crate::cable_nav::NumberDialog),
    EditCable(crate::cable_nav::EditCableDialog),
    /// The Edit rack dialog (PLC-034).
    EditRack(crate::plc_nav::EditRackDialog),
    /// Use existing PLC points (PLC-026).
    PlcReuse(crate::plc_nav::ReuseDialog),
    /// Move PLC inputs/outputs (PLC-028).
    PlcMoveIo(crate::plc_nav::MoveIoDialog),
    /// Address PLC connection points (PLC-019, PLC-021).
    PlcAddress(crate::plc_address_ui::AddressDialog),
    /// Start addresses of PLC cards (PLC-022).
    PlcStarts(crate::plc_address_ui::StartsDialog),
    /// PLC-specific settings (PLC-058).
    PlcSchemes(crate::plc_address_ui::SchemeDialog),
    /// The assignment list (PLC-029).
    PlcAssignment(crate::plc_list_ui::AssignmentDialog),
    /// Using addresses blockwise (PLC-027).
    PlcUseAddresses(crate::plc_list_ui::UseAddressesDialog),
    /// Correct main functions (EDT-062).
    CorrectMains(crate::global_ui::CorrectDialog),
    /// Synchronize representations (EDT-063).
    SyncRepresentations(crate::global_ui::SyncDialog),
    OptimizeDistributed(crate::terminal_ui::OptimizeDialog),
    Identifiers(crate::numbering_ui::IdentifiersDialog),
    /// Number using PLC data and its preview (NUM-042).
    /// Smart connect's interruption point symbol schemes (CON-038).
    InterruptionSchemes(Box<crate::smart_connect_ui::SchemesDialog>),
    PlcNumbering(Box<crate::plc_numbering_ui::RunDialog>),
    PlcNumberingPreview(Box<crate::plc_numbering_ui::PreviewDialog>),
    /// The parts database and its settings (PART-002).
    PartsSource(Box<crate::parts_ui::SourceDialog>),
    /// Device selection (FUN-039).
    DeviceSelection(Box<crate::device_selection_ui::DeviceSelection>),
    /// Add part to a device with parts: extend or replace (FUN-027).
    AddPart(crate::device_list_ui::AddPart),
    /// Change route (CAB-056).
    Reroute(crate::routing_ui::RerouteDialog),
    /// A segment's tab (PRE-002, PRE-003).
    Segment(Box<crate::segment_dialog_ui::SegmentDialog>),
    /// PRE-020, PRE-025: which variants of planning objects' macros are placed.
    MacroPlacement(Box<crate::planning_place_ui::MacroPlacement>),
    /// PRE-024: Update detailed planning.
    UpdateDetailed(crate::planning_place_ui::DetailedUpdate),
    /// Configure segment definitions (PRE-006).
    SegmentDefinitions(crate::segment_definitions_ui::DefinitionsDialog),
    /// Synchronize parts (FUN-045).
    PartsSync(crate::parts_sync_ui::SyncDialog),
    /// Delete stored part properties (FUN-047).
    DeleteStoredProperties(crate::stored_properties_ui::DeleteDialog),
    /// The device list (FUN-023).
    DeviceList(Box<crate::device_list_ui::DeviceListDialog>),
    /// New device (FUN-014): a part chosen, its device generated under a structure.
    NewDevice(Box<crate::device_insert_ui::NewDevice>),
    /// The Reports dialog (RPT-022).
    Reports(Box<crate::reports_ui::ReportsDialog>),
    /// Manufacturing data export / labeling (RPT-044).
    Labeling(Box<crate::labeling_ui::LabelingDialog>),
    /// Run check (RPT-005).
    RunCheck(Box<crate::check_ui::RunDialog>),
    /// Identifier subclass schemes (NUM-022, NUM-032).
    Subclasses(Box<crate::subclass_ui::SubclassesDialog>),
    Designations(crate::numbering_ui::DesignationsDialog),
    /// A connection point of the symbol being edited (MD-020).
    SymbolPoint(crate::symbol_editor::PointDialog),
    /// The prompt of a connection symbol's insertion or its variant list (CON-004…007).
    Junction(crate::connection_symbols_ui::JunctionDialog),
    /// The properties of a connection definition point (CON-027).
    DefinitionPoint(Box<crate::definition_point_ui::DefinitionPointDialog>),
    /// The project's connection colours and cross-sections (CON-030, CON-032).
    ConnectionTables(Box<crate::definition_point_ui::TablesDialog>),
    /// A new unplaced connection (CON-033).
    NewConnection(Box<crate::connection_nav::NewDialog>),
    /// The Place device options (CON-022).
    PlaceDevice(crate::device_nav::PlaceDeviceDialog),
    /// The properties of a potential definition or connection point (CON-049).
    PotentialPoint(Box<crate::potential_ui::PointDialog>),
    PipingPoint(Box<crate::piping_point_ui::PointDialog>),
    /// Carry a connection designation over to the other connections of a potential (CON-009).
    CarryDesignation {
        designation: String,
        name: String,
        ids: Vec<ObjectId>,
    },
    /// Confirmation before deleting a potential's points (CON-051).
    ConfirmDeletePotential {
        ids: Vec<ObjectId>,
    },
    /// The properties of an interruption point (CON-017).
    InterruptionPoint(Box<crate::interruption_ui::PointDialog>),
    BundlePoint(Box<crate::bundle_ui::PointDialog>),
    /// Sorting the interruption points of one name (CON-021).
    SortInterruptionPoints(crate::interruption_ui::SortDialog),
    /// Confirmation before deleting interruption points (CON-020).
    ConfirmDeleteInterruptionPoints {
        ids: Vec<ObjectId>,
    },
    /// Confirmation before deleting unplaced connections (CON-036).
    ConfirmDeleteConnections {
        ids: Vec<ObjectId>,
    },
    /// Delete piping definition points, asked for in the pipings navigator (PRE-058).
    ConfirmDeletePiping {
        ids: Vec<ObjectId>,
    },
    /// The piping-oriented connection logic was switched: regenerate now? (PRE-042)
    RegenerateConnections,
    /// Which property the symbol editor places (MD-021).
    PlaceSymbolProperty(crate::symbol_editor::PlacePropertyDialog),
    /// Numbering the connection points of a variant (MD-020).
    NumberSymbolPoints(seized_core::symbol_page::Numbering),
    /// Closing the symbol editor: save the symbols first? (MD-015)
    CloseSymbolEditor,
    /// The form editor's dialogs (MD-035…040, MD-044).
    NewForm(crate::form_editor::NewFormDialog),
    OpenForm(crate::form_editor::OpenFormDialog),
    CopyForm(crate::form_editor::CopyFormDialog),
    FormProperties(Box<crate::form_editor::FormPropertiesDialog>),
    FormPlaceholder(Box<crate::form_editor::PlaceholderDialog>),
    FormSpecial(crate::form_editor::SpecialDialog),
    FormNextForm(Box<crate::form_editor::NextFormDialog>),
    FormArea(crate::form_editor::AreaDialog),
    FormMessages(crate::form_editor::FormMessages),
    /// The plot frame editor's dialogs (MD-046).
    Frames(crate::plot_frame_editor::FramesDialog),
    FrameProperties(Box<crate::plot_frame_editor::FramePropertiesDialog>),
    FrameField(crate::plot_frame_editor::FieldDialog),
    /// The outline editor's dialogs (ADR-0250).
    Outline(Box<crate::outline_ui::OutlineDialog>),
    /// The properties of a cut-out or locked area (P3D-019…021).
    Area(Box<crate::drilling3d_ui::AreaDialog>),
    /// New functions in the device navigator (FUN-017).
    GenerateFunctions(crate::device_nav::GenerateDialog),
    /// Automatic cable selection (CAB-024).
    CableSelection(crate::cable_parts_ui::SelectionDialog),
    /// Add up cable lengths (CAB-031).
    CableLengths(crate::cable_parts_ui::LengthsDialog),
    /// New terminals (devices) (TRM-033).
    NewTerminals(crate::terminal_devices_ui::NewTerminals),
    RenameDevice(crate::device_nav::RenameDialog),
    /// Confirmation before deleting functions in the device navigator (FUN-014).
    ConfirmDeleteFunctions {
        ids: Vec<ObjectId>,
    },
    /// Structure adaptation before pasting pages (PAGE-019).
    PastePages(crate::page_copy_ui::PasteDialog),
    /// Pages to copy from another project (PAGE-018).
    CopyFromProject(crate::page_copy_ui::CopyFromDialog),
    /// Copy a project (PRJ-019).
    CopyProject(crate::management_ui::CopyDialog),
    /// Back up projects (PRJ-049).
    Backup(crate::backup_ui::BackupDialog),
    /// Restore projects (PRJ-050).
    Restore(crate::backup_ui::RestoreDialog),
    /// Columns of the page list (UI-034).
    ListColumns(crate::navigator::ColumnsDialog),
    /// Reorganize projects (PRJ-012).
    Reorganize(crate::project_data_ui::ReorganizeDialog),
    /// Synchronize project data from another project (PRJ-013).
    SyncProjectData(crate::project_data_ui::SyncDialog),
    /// Number pages (PAGE-020) with preview on collisions (PAGE-021).
    NumberPages(NumberDialog),
    /// Jump to a position in a chosen coordinate system (GED-038).
    CoordInput(crate::coord_input::CoordDialog),
    /// Move the cursor by a distance or an angle and length (GED-039).
    RelativeInput(crate::coord_input::RelativeDialog),
    /// Change layer assignment (PDAT-018).
    LayerAssign(crate::layer_ui::AssignDialog),
    /// The layer selection dialog (PDAT-021).
    LayerPick(crate::layer_ui::PickDialog),
    /// A colour of the palette for a colour property (UI-039).
    Color(crate::color_ui::ColorDialog),
    /// Insert or edit a text (GED-041, GED-042).
    Text(crate::text_ui::TextDialog),
    /// Choose what a special text shows (GED-009).
    SpecialText(crate::text_ui::SpecialDialog),
    /// A block's name and break up (GED-056).
    Block(crate::groups_ui::BlockDialog),
    /// Copy an image into the project or keep its source (GED-043).
    CopyImage(crate::image_ui::CopyImageDialog),
    /// Multiple clipboards: the description of what is copied or cut (GED-024).
    ClipDescription(crate::clipboard::DescribeClip),
    /// Save as for macros (MAC-013).
    SaveMacro(Box<crate::macro_ui::SaveMacroDialog>),
    /// The variant a placed macro is exchanged for (MAC-010).
    ExchangeMacro(crate::macro_ui::ExchangeMacroDialog),
    /// The macros to insert, with a preview (MAC-015).
    ChooseMacro(Box<crate::macro_choice_ui::MacroChoice>),
    /// The variant of a macro file to insert (MAC-001).
    InsertMacro(crate::macro_ui::InsertMacroDialog),
    /// Multiple clipboards: which one to paste (GED-024).
    ChooseClip(crate::clipboard::ChooseClip),
    /// How the devices of a paste or a duplicate are numbered (NUM-027, NUM-028), before
    /// `copy` is made.
    InsertionMode {
        copy: crate::element_edit::Copying,
        mode: seized_core::numbering::CopyMode,
        number_prefix: bool,
        /// FLU-019: fluid devices take the next free circuits.
        number_circuit: bool,
        always: bool,
    },
    /// An image's file, size and angle (GED-044).
    Image(crate::image_ui::ImageDialog),
    /// Whether to update path designations after pages were added (PAGE-024).
    UpdatePaths,
    /// PDF export (PAGE-045).
    ExportPdf(crate::pdf_ui::PdfDialog),
    /// Image export (PAGE-041).
    ExportImages(crate::image_export_ui::ImageDialog),
    /// Printing (PAGE-054).
    Print(Box<crate::print_ui::PrintDialog>),
    /// DXF/DWG export (PAGE-028).
    ExportDxf(Box<crate::dxf_ui::DxfDialog>),
    ImportDxf(Box<crate::dxf_import_ui::DxfImportDialog>),
    DxfMacros(crate::dxf_macro_ui::DxfMacroDialog),
    SqlServer(crate::sql_server_ui::SqlServerDialog),
    /// Settings: Project management database (PRJ-016).
    ManagementDatabase(crate::management_database_ui::DatabaseDialog),
    /// The referenced file storage dialog (PAGE-026).
    ReferencedFiles(crate::referenced_ui::ReferencedFilesDialog),
    /// A hyperlink's document, text and description (GED-046).
    Hyperlink(crate::hyperlink_ui::HyperlinkDialog),
    /// A QR code's content (GED-047).
    Qr(crate::qr_ui::QrDialog),
    /// The function definition library, browsed (FUN-012).
    FunctionDefinitions(crate::function_definitions_ui::DefinitionsDialog),
    /// Synchronize the function texts of a device (DEV-046).
    SyncTexts(crate::sync_texts_ui::SyncDialog),
    PropertyArrangements(crate::arrangement_ui::ConfigDialog),
    /// The properties of a function (DEV-039).
    Component(Box<crate::component_ui::ComponentDialog>),
    /// Block editing of several objects chosen in a navigator or the results list (EDT-042).
    BlockEdit(crate::block_edit::BlockEditDialog),
    /// Which of a selection's bus ports and PLC connection points to edit (NEWS-015).
    ObjectSelection(crate::block_edit::ObjectSelectionDialog),
    /// Choose a symbol to place (DEV-026).
    SymbolSelect(crate::symbol_select_ui::SymbolDialog),
    /// The project's symbol libraries (MD-013).
    SymbolLibraries(crate::symbol_libraries_ui::LibrariesDialog),
    /// Updating the project's libraries from their changed files (DEV-021).
    UpdateSymbolLibraries(crate::symbol_libraries_ui::UpdateDialog),
    /// PRJ-039: the project's master data against the pool.
    MasterDataSync(Box<crate::master_data_ui::SyncDialog>),
    /// MD-007: the user's master data against the shipped.
    ShippedMasterData(Box<crate::master_data_ui::ShippedDialog>),
    /// MD-007: the first start's question when shipped data would overwrite the user's.
    ShippedPrompt,
    /// PRJ-052: backing up and restoring master data categories.
    BackupMasterData(Box<crate::master_data_backup_ui::BackupDialog>),
    RestoreMasterData(Box<crate::master_data_backup_ui::RestoreDialog>),
    /// The keyboard cursor's increment (GED-040).
    Increment(crate::grid::IncrementDialog),
    /// The last value of an element edit: scaling factor, number of duplicates (T2.12).
    EditElements(crate::element_edit::EditDialog),
    /// Page properties of one or several pages (PAGE-013, PAGE-023). Name and structure are
    /// editable only for a single page; other fields apply to all selected pages.
    PageProperties {
        ids: Vec<ObjectId>,
        name: String,
        page_type: PageType,
        description: String,
        plot_frame: String,
        form: String,
        structure: Vec<(Block, String)>,
        error: Option<String>,
    },
}

impl Dialog {
    /// The project's objects this dialog shows the properties of (PRJ-054): they are locked
    /// while it is open. None for dialogs that edit no given object.
    pub fn edited(&self) -> Vec<ObjectId> {
        use crate::{comment_ui, text_ui};
        match self {
            Dialog::Component(d) => vec![d.id],
            Dialog::DefinitionPoint(d) => vec![d.id],
            Dialog::PotentialPoint(d) => vec![d.id],
            Dialog::PipingPoint(d) => vec![d.id],
            Dialog::BundlePoint(d) => d.ids.clone(),
            Dialog::InterruptionPoint(d) => std::iter::once(d.id)
                .chain(d.others.iter().copied())
                .collect(),
            Dialog::BlockEdit(d) => d.ids.clone(),
            Dialog::PageProperties { ids, .. } => ids.clone(),
            Dialog::Text(d) => match d.target {
                text_ui::TextTarget::Edit(id) => vec![id],
                text_ui::TextTarget::Insert => Vec::new(),
            },
            Dialog::Comment(d) => match d.target {
                comment_ui::Target::Edit(id) => vec![id],
                comment_ui::Target::New { .. } => Vec::new(),
            },
            Dialog::Hyperlink(d) => d.id.into_iter().collect(),
            _ => Vec::new(),
        }
    }

    /// Whether the dialog is Properties (global) (EDT-059).
    pub fn is_global(&self) -> bool {
        match self {
            Dialog::Component(d) => d.global,
            Dialog::DefinitionPoint(d) => d.global,
            Dialog::InterruptionPoint(d) => d.global,
            _ => false,
        }
    }
}

/// State of the page numbering dialog (PAGE-020, PAGE-021).
#[derive(Debug, Clone, PartialEq)]
pub struct NumberDialog {
    pub ids: Vec<ObjectId>,
    pub opts: page::RenumberOptions,
    /// Shown when the plan has collisions; targets are editable.
    pub preview: Option<Vec<page::RenumberRow>>,
    pub error: Option<String>,
}

/// Everything the actions operate on. Kept separate from the action registry so handlers can
/// borrow it mutably while the registry is borrowed immutably.
pub struct AppState {
    pub env: Box<dyn Environment>,
    /// The current project (T1.28: commands, settings and schemes apply to it).
    pub project: Option<OpenProject>,
    /// The other open projects.
    pub others: Vec<crate::projects::OtherProject>,
    /// Pages of other projects selected along with the current project's (PAGE-001).
    pub other_selection: Vec<(PathBuf, ObjectId)>,
    /// The graphical editor's command (T2.4).
    pub tools: crate::tools::Tools,
    /// The input box next to the cursor, while open (GED-013).
    pub input_box: Option<crate::coord_input::InputBox>,
    /// "Edit background": elements on background layers can be selected (GED-027).
    pub edit_background: bool,
    /// The layer management panel (PDAT-016).
    pub layer_ui: crate::layer_ui::LayerUi,
    /// Design mode (GED-020): edit commands start by picking the element, not from the
    /// selection.
    pub design_mode: bool,
    /// Quick snap (GED-019): while Q is held, placed symbols' connection points are
    /// pulled onto possible connection lines and insertion points snap strongly.
    pub quick_snap: bool,
    /// Orthogonal mode of the graphical editor (GED-021).
    pub ortho: crate::grid::Ortho,
    /// The base point of a base point shift and its page (GED-017): coordinates are shown
    /// relative to it until another page is opened or the command is repeated.
    pub base_point: Option<(ObjectId, seized_geom::Point)>,
    /// Elements selected in the graphical editor (T2.11).
    pub element_selection: crate::selection::ElementSelection,
    pub selected_page: Option<ObjectId>,
    pub canvas: CanvasView,
    /// How full page names are built in the open project (PRJ-026).
    pub page_structure: PageStructure,
    pub show_about: bool,
    pub show_undo_list: bool,
    pub exit_requested: bool,
    /// The user confirmed the exit (ECA-020), or nothing needs confirming.
    pub exit_confirmed: bool,
    pub status: String,
    pub dialog: Option<Dialog>,
    /// The dialog that opened `dialog` over itself; it comes back when that one closes.
    pub waiting_dialog: Option<Box<Dialog>>,
    pub projects_dir: PathBuf,
    /// Default folder for basic projects (`user.templates_dir`, expanded).
    pub templates_dir: PathBuf,
    /// Folder of the symbol libraries (`user.symbols_dir`, expanded).
    pub symbols_dir: PathBuf,
    /// The function definitions on offer (ADR-0254).
    pub definitions: crate::function_definitions_ui::Offered,
    /// Folder of the forms (`user.forms_dir`, expanded; ADR-0066).
    pub forms_dir: PathBuf,
    /// Folder of the macros (`user.macros_dir`, expanded; ADR-0086).
    pub macros_dir: PathBuf,
    /// The macro file saved or inserted last (MAC-013: Save as presets from it).
    pub last_macro: Option<PathBuf>,
    /// The 3D macro and its variant used last (P3D-044).
    pub last_macro3d: Option<(PathBuf, char)>,
    /// The macro collection (DEV-013) and when it was read; none: not yet.
    pub macro_collection: Option<(
        Vec<seized_store::macro_collection::Entry>,
        std::time::Instant,
    )>,
    /// Macro previews by file and variant, decoded once (MAC-015).
    pub macro_previews:
        std::collections::HashMap<(PathBuf, char), Option<eframe::egui::TextureHandle>>,
    /// The variants of the macro files of the parts shown, read once: letter and
    /// representation type.
    pub macro_variants: std::collections::HashMap<PathBuf, Vec<(char, Option<i64>)>>,
    /// Page macros waiting for their structure adaptation dialog (MAC-015).
    pub page_macro_queue: Vec<PathBuf>,
    /// A page macro's value sets are being assigned: the next page macro follows (MAC-024).
    pub page_macro_value_sets_pending: bool,
    /// Ctrl held while a macro is placed: the circling that cycles its variants (MAC-015).
    pub circling: Option<crate::macro_ui::Circling>,
    /// The Save as dialog waiting for its handle to be picked (MAC-013).
    pub macro_dialog_pending: Option<Box<crate::macro_ui::SaveMacroDialog>>,
    /// A macro box's dialog waiting for its handle to be picked (MAC-006).
    pub macro_box_pending: Option<Box<crate::macro_box_ui::MacroBoxDialog>>,
    /// Folder of the plot frames (`user.plot_frames_dir`, expanded; ADR-0076).
    pub plot_frames_dir: PathBuf,
    /// The DT syntax error dialog over the dialog that applies identifiers (DEV-069).
    pub syntax_error: Option<crate::syntax_check_ui::SyntaxErrorDialog>,
    /// The project generator's window (T12.10).
    pub generator: Option<crate::bld_area_ui::GeneratorUi>,
    /// The production order shown (T12.12, BLD-031).
    pub production: Option<crate::prod_order_ui::ProductionView>,
    /// The production client's application mode (T12.13, BLD-051); none in the editor.
    pub production_client: Option<crate::prod_client_ui::ProductionClient>,
    /// The production client's 3D view (T12.18, BLD-042).
    pub production3d: crate::prod_view3d::ProductionView3d,
    /// The schematic page of the order looked at (BLD-036, BLD-037).
    pub production_schematic: Option<crate::prod_client_ui::schematic::SchematicPage>,
    /// The user ignored the syntax errors: the asking dialog applies again without the
    /// check (and closes when this is true).
    pub syntax_ignored: Option<bool>,
    pub lang: Lang,
    /// Dialog language of this session from the command line (`/Language`); the stored
    /// setting stays as it is.
    pub lang_override: Option<String>,
    pub settings: Settings,
    pub config: ConfigDirs,
    pub i18n: Rc<I18n>,
    /// Fonts of the font slots (GED-053).
    pub fonts: crate::fonts::FontLibrary,
    /// Decoded images of image elements (GED-043).
    pub images: crate::image_ui::ImageCache,
    /// Background drawings and images read for the 3D view (HPRJ-047, HPRJ-048).
    pub harness_backgrounds: crate::harness_background_ui::Cache,
    /// Shift is held in the editor: it reaches single members of groups (GED-025).
    pub shift_held: bool,
    /// The device navigator (FUN-013).
    pub device_nav: crate::device_nav::DeviceNav,
    pub strip_nav: crate::strip_ui::StripNav,
    pub plug_nav: crate::plug_ui::PlugNav,
    pub cable_nav: crate::cable_nav::CableNav,
    /// The bill of materials navigator (PDAT-023).
    pub bom_nav: crate::bom_nav::BomNav,
    /// Message management (RPT-007).
    pub messages_panel: crate::messages_ui::MessagesPanel,
    pub plc_nav: crate::plc_nav::PlcNav,
    /// The connections navigator (CON-039).
    pub connection_nav: crate::connection_nav::ConnectionNav,
    /// The macro navigator (MAC-011).
    pub macro_nav: crate::macro_nav::MacroNav,
    /// The placeholder objects navigator (MAC-023).
    pub placeholder_nav: crate::placeholder_nav::PlaceholderNav,
    pub panel_layout_nav: crate::panel_layout_nav::PanelLayoutNav,
    /// FLU-013: the Interconnect devices dialog.
    pub interconnect: Option<crate::interconnect_ui::Interconnect>,
    /// PART-037: the Select trade question.
    pub select_trade: Option<crate::trade_ui::SelectTrade>,
    /// The hose line configurator (FLU-045).
    pub hose: Option<crate::hose_ui::HoseConfig>,
    /// The hose line configurator settings (FLU-048, FLU-049).
    pub hose_settings: Option<crate::hose_settings_ui::HoseSettings>,
    pub preplanning_nav: crate::segment_nav_ui::PreplanningNav,
    pub topology_nav: crate::topology_nav::TopologyNav,
    pub harness_nav: crate::harness_nav::HarnessNav,
    /// The Edit revision marker window of the navigators (CON-051).
    pub marker_dialog: Option<crate::nav_commands::MarkerDialog>,
    pub template_nav: crate::segment_template_ui::TemplateNav,
    /// PRE-054: the delete planning objects dialog after a macro variant exchange.
    pub planning_deletion: Option<Vec<seized_core::segment_graphics::DeleteRow>>,
    /// TRN-031: the change-of-standard wizard.
    pub standard_change: Option<crate::standard_change_ui::Wizard>,
    /// The stored change-of-standard assignments dialog (TRN-038).
    pub stored_assignments: Option<crate::standard_change_ui::StoredDialog>,
    /// The page and device structure schemes at hand are those of a change of standard's
    /// target (TRN-037): the open project, its source, takes none of them.
    pub target_schemes: bool,
    /// The signed-in user's rights (ADR-0117); everything until the database is read.
    pub rights: seized_core::rights::Effective,
    /// The rights database read at start (PART-041).
    pub rights_db: Option<seized_core::rights::Database>,
    /// The name the user is signed in with (PART-040), empty while nobody is.
    pub signed_in: String,
    /// The window being drawn may change nothing (PART-043, [`AppState::in_window`]).
    pub window_locked: bool,
    pub rights_dialog: Option<crate::rights_ui::RightsDialog>,
    /// The net definition point dialog (CON-047).
    pub net_point: Option<crate::net_ui::NetPointDialog>,
    /// The pre-planning import (PRE-037).
    pub segment_import: Option<crate::preplanning_import_ui::ImportDialog>,
    /// The device or wiring list import dialog (MFG-035).
    pub list_import: Option<crate::list_import_ui::ListImportDialog>,
    /// The Model views dialog (P3D-053).
    pub model_views: crate::model_view_ui::Windows,
    /// T8.22: the outline editor (ADR-0125) and whether its window is shown.
    pub outline_editor: Option<crate::outline_ui::OutlineEditor>,
    /// T8.23: the drilling pattern frame window (MFG-037).
    pub frame_dialog: Option<crate::drilling_frame_ui::FrameDialog>,
    /// Busbar (bending) and the copper rail window (MFG-024, MFG-026).
    pub copper_place: crate::copper_ui::CopperPlace,
    /// The rail the copper rail window shows.
    pub copper_edit: Option<ObjectId>,
    /// The bending tables editor (MFG-028).
    pub bending_tables_edit: Option<crate::copper_ui::TablesEdit>,
    /// The thermal design and weight results (MFG-042, MFG-043, MFG-045).
    pub thermal_report: Option<crate::thermal_ui::ThermalReport>,
    pub power_dialog: Option<crate::thermal_ui::PowerDialog>,
    /// The production-planning export dialog (NEWS-019).
    pub production_dialog: Option<crate::thermal_ui::ProductionDialog>,
    /// The production package dialog (MFG-020).
    pub package_dialog: Option<crate::production_package_ui::PackageDialog>,
    /// The Export PLC data dialog (PLC-041).
    pub plc_export_dialog: Option<crate::plc_exchange_ui::PlcExportDialog>,
    /// The Import PLC data dialog (PLC-043).
    pub plc_import_dialog: Option<crate::plc_exchange_ui::PlcImportDialog>,
    /// The data-management window (CLD-027).
    pub cloud_dialog: Option<crate::cloud_ui::CloudDialog>,
    /// The dialog "Upload parts data" (PART-038).
    pub parts_upload: Option<crate::cloud_parts_upload::UploadDialog>,
    /// The question before local cloud data are deleted (PART-038): the parts databases with
    /// changes the cloud lacks.
    pub cloud_delete_local: Option<Vec<String>>,
    /// Master data going up or coming down in the background (MD-004).
    pub cloud_transfer: Option<crate::cloud_transfer::Transfer>,
    /// The assistant's window (CLD-008).
    pub(crate) assistant: crate::assistant_ui::Assistant,
    /// The online services of the signed-in member (UI-026).
    pub services: crate::cloud_services::Services,
    /// Opens a web page in the program named, the default browser without a name; tests put
    /// their own here.
    pub open_page: fn(&str, &str) -> Result<(), String>,
    /// What the improvement program would report (CLD-006).
    pub(crate) usage: crate::improvement::Usage,
    /// The network settings tool while it is open (SYS-016).
    pub network_tool: Option<Box<crate::network_ui::NetworkTool>>,
    /// Which modules may be used, and the seat that gives them (ADR-0307).
    pub seats: crate::seats::Seats,
    pub seat_tools: crate::seat_admin_ui::Tools,
    /// How the data-management client reaches the server: HTTP to the connection's URL when
    /// none; tests set the server in-process (ADR-0146).
    pub cloud_transport: Option<std::sync::Arc<dyn seized_core::cloud::Transport>>,
    /// The cloud parts database's synchronization prompt (CLD-038).
    pub cloud_parts_prompt: Option<crate::cloud_parts::State>,
    /// The start-up question about newer cloud master data: how many items (MD-006).
    pub cloud_master_data_prompt: Option<usize>,
    /// The cloud master data synchronization dialog (MD-006).
    pub cloud_master_data_dialog: Option<crate::cloud_master_data::SyncDialog>,
    /// The library migration dialog (CLD-067).
    pub library_migration: Option<crate::library_migration::MigrationDialog>,
    /// The parts catalog portal window (CLD-041).
    pub portal_dialog: Option<crate::catalog_ui::PortalDialog>,
    /// The insert center's portal window (DEV-012).
    pub center_portal: Option<crate::catalog_ui::PortalDialog>,
    /// The web viewer inside the program (CLD-070).
    pub viewer_window: Option<crate::viewer_window::ViewerWindow>,
    /// The open harness library (T10.1, ADR-0153), its window and its New or Connect dialog.
    pub harness_library: Option<crate::harness_library_ui::OpenLibrary>,
    pub harness_window: Option<crate::harness_library_ui::LibraryWindow>,
    pub harness_dialog: Option<crate::harness_library_ui::Dialog>,
    /// The synchronizer inside the program and the controller's window (ADR-0286).
    pub library_sync: crate::library_sync_ui::Synchronizer,
    /// A library part's open 3D window (T10.19, ADR-0160).
    pub harness_w3d: Option<crate::harness_window3d_ui::Window3d>,
    /// A library part's 2D windows (T10.23, ADR-0160).
    pub harness_w2d: Option<crate::harness_window2d_ui::Window2d>,
    /// The harness project's structure tab and the new-project wizard (T10.5, ADR-0155).
    pub harness_structure: Option<crate::harness_project_ui::StructureTab>,
    /// HDOC-063: the project the last auto backup was of, and when.
    pub harness_backup: Option<(std::path::PathBuf, i64)>,
    /// The export of 3D documents to an HTML file (HPRJ-051).
    pub harness_html: Option<crate::harness_html_ui::HtmlExport>,
    pub harness_new_project: Option<crate::harness_project_ui::NewProject>,
    /// The open harness 3D document's panel (T10.6, ADR-0156).
    pub harness_panel: Option<crate::harness_workspace_ui::Panel>,
    /// The mouse in harness 3D documents (ADR-0280).
    pub harness_mouse: crate::harness_mouse_ui::Mouse,
    pub harness_navigator: Option<crate::harness_place_ui::PartNavigator>,
    /// The user's part bookmarks (HPRJ-030), opened on first use.
    pub harness_bookmarks: Option<seized_store::parts_store::PartsDb>,
    pub harness_drawing: Option<crate::harness_draw_ui::Drawing>,
    /// The path Add control point puts its point on at the next click (HWS-024).
    pub harness_add_point: Option<ObjectId>,
    /// The routing commands' target toggles (HPRJ-053).
    pub harness_targets: seized_core::harness_routing::Targets,
    /// Alt is held this frame (HPRJ-074: a control point move a fixed length blocks goes
    /// ahead).
    pub alt_held: bool,
    /// The connections editor (HPRJ-073).
    pub harness_connections_editor: Option<crate::harness_connections_ui::Editor>,
    /// The Auto place attached parts window (HPRJ-059).
    pub harness_auto_place: Option<crate::harness_attached_ui::AutoPlace>,
    /// The Accessories dialog (HWS-017).
    pub harness_accessory_dialog: Option<crate::harness_accessories_ui::AccessoryDialog>,
    /// The import into the harness document (HPRJ-043).
    pub harness_import: Option<crate::harness_doc_import_ui::ImportWizard>,
    /// Restore backup and Delete project from history (HPRJ-012, HPRJ-011).
    pub harness_restore: Option<crate::harness_files_ui::RestoreBackup>,
    pub harness_delete: Option<crate::harness_files_ui::DeleteProject>,
    /// The pictures of nodes without a preview image (HPRJ-017).
    /// The window of the work instructions (HPRJ-068), what was copied in it, and the
    /// pictures of the steps.
    pub harness_instructions: Option<crate::harness_instructions_ui::InstructionsWindow>,
    pub harness_instructions_clip: Option<seized_core::harness_instructions::Clip>,
    pub harness_step_pictures: crate::harness_instructions_ui::StepPictures,
    pub harness_pictures: crate::harness_properties_ui::Pictures,
    /// The drawing or image waiting for its place (HPRJ-047, HPRJ-048).
    pub harness_background_placing: Option<crate::harness_background_ui::Placing>,
    /// Bend path segment (HWS-032).
    pub harness_bend: Option<crate::harness_bend_ui::Bend>,
    /// Reconnect in progress (HPRJ-073).
    /// The name of the cutting plane that waits for the surface it goes through (HPRJ-069).
    pub harness_cutting_pick: Option<String>,
    pub harness_reconnect: Option<crate::harness_reconnect_ui::Reconnect>,
    /// Add to cable unit waiting for its objects (HWS-033).
    pub harness_cable_unit: Option<crate::harness_cable_units_ui::Adding>,
    /// Why the last Replace was refused (HPRJ-063), until it is read.
    pub harness_mismatch: Option<crate::harness_replace_ui::DataMismatch>,
    /// Update parts from library, while its window is open (HPRJ-064).
    pub harness_updating: Option<crate::harness_replace_ui::Updating>,
    /// What the panel of the tasks list holds (HWS-037).
    pub harness_tasks: crate::harness_tasks_ui::Panel,
    /// The rapid prototype in hand (HWS-052).
    pub harness_prototype: Option<crate::harness_prototypes_ui::Prototype>,
    /// The surface protection that clicks stretch onto bundles and shrink off them (HPRJ-084).
    pub harness_reshape: Option<ObjectId>,
    /// The part being attached to what is clicked (HWS-014 … HWS-019).
    pub harness_attaching: Option<crate::harness_attach_ui::Attaching>,
    /// The command waiting for points of paths (HPRJ-077).
    pub harness_points: Option<crate::harness_points_ui::PointClicks>,
    /// The alignment waiting for clicks (HPRJ-070), and the path whose shape was copied.
    pub harness_align: Option<crate::harness_align_ui::Align>,
    pub harness_shape: Option<crate::harness_align_ui::Shape>,
    /// The auxiliary object or annotation being placed by clicks (HWS-020, HWS-021).
    pub harness_aid: Option<crate::harness_auxiliary_ui::Aid>,
    /// Objects waiting for the box, complex entity or strip they go into (HWS-031).
    pub harness_adding: Option<crate::harness_add_to_ui::Adding>,
    /// Objects going into a complex entity with what is related to them (HWS-034).
    pub harness_relating: Option<crate::harness_add_to_ui::Relating>,
    /// A complex entity copied, to paste into any open 3D document (HWS-034).
    pub harness_entity_clipboard: Option<seized_core::harness_complex::Fragment>,
    /// What was copied in a library part's 2D or 3D window (HLIB-004).
    pub library_clip: Option<crate::harness_keys_ui::LibraryClip>,
    /// The routing command taking clicks in the 3D view (HPRJ-054 … HPRJ-056).
    pub harness_route_clicks: Option<crate::harness_route_ui::RouteClicks>,
    /// The integration hub's loaded source and its window (ADR-0157).
    pub harness_hub: Option<crate::harness_hub_ui::Hub>,
    pub harness_hub_window: Option<crate::harness_hub_ui::HubWindow>,
    /// The nailboard wizard and the open nailboard (ADR-0158).
    pub harness_new_nailboard: Option<crate::harness_nailboard_ui::NewNailboard>,
    pub harness_nailboard: Option<ObjectId>,
    /// The page the drawing windows last followed (HDOC-001).
    pub board_page: Option<ObjectId>,
    /// The display configurations being edited (HDOC-011).
    pub harness_display: Option<crate::harness_display_ui::DisplayWindow>,
    /// The library part being chosen for the project (T14.25).
    pub part_chooser: Option<crate::harness_chooser_ui::Chooser>,
    /// The settings of nailboard tables being edited (T14.24).
    pub harness_tables: Option<crate::harness_table_ui::TableWindow>,
    /// The report wizard and the open report (ADR-0159).
    pub harness_new_report: Option<crate::harness_report_ui::NewReport>,
    pub harness_report: Option<crate::harness_report_ui::ReportWindow>,
    /// The translation file as last read and its editor (HDOC-049, ADR-0171).
    pub harness_translation: Option<crate::harness_translation_ui::Loaded>,
    pub translation_editor: Option<crate::harness_translation_ui::TranslationEditor>,
    /// What the harness drawing commands place (T14.24).
    pub board_options: crate::harness_board_tools::BoardOptions,
    /// The Nailboard window's tree, its selection's properties and its views.
    pub board_tree: crate::harness_board_tree_ui::TreeView,
    pub board_view: crate::harness_board_visibility_ui::BoardView,
    pub board_sources: crate::harness_nailboard_ui::SourcesView,
    pub board_props: crate::harness_board_props_ui::PropsView,
    /// The hatch being edited for the open drawing alone (HDOC-045).
    pub board_styles: crate::style_ui::StylePanel,
    pub board_views: crate::harness_board_views_ui::ViewsView,
    pub board_print: crate::harness_board_print_ui::PrintView,
    /// The open nailboard's comparison (HDOC-039).
    pub board_compare: BTreeMap<ObjectId, crate::harness_board_compare_ui::CompareView>,
    /// The nailboard whose comparison the wizard sets up.
    pub board_compare_wizard: Option<ObjectId>,
    /// The configurator workbench and its model (ADR-0172).
    pub config_workbench: Option<crate::config_workbench_ui::Workbench>,
    /// The resources of components open in an editor (ECM-010).
    pub config_edits: Vec<crate::config_resource_edit::ResourceEdit>,
    pub harness_remembered: seized_core::harness_paths::Remembered,
    /// Whether this member may use the parts catalog portal, as the server said last; none
    /// when not asked (no connection).
    pub portal_allowed: Option<bool>,
    /// The 3D export dialog (P3D-047).
    pub export3d_dialog: Option<crate::export3d_ui::Export3dDialog>,
    /// The 3D import dialog and its running import (P3D-048).
    pub import3d_dialog: Option<crate::import3d_ui::ImportDialog>,
    /// Making 3D macros of STEP files (P3D-044).
    pub step_macros: Option<crate::step_macro_ui::StepMacroDialog>,
    /// The machining export dialog (MFG-001).
    pub nc_export_dialog: Option<crate::machining_ui::NcExportDialog>,
    /// Update detailed planning asked for these segments (PRE-024).
    /// The segments, templates and PLC addresses still to assign (PRE-021).
    pub assigning: Vec<seized_core::planning_place::Item>,
    /// Functions being placed in a representation type of their own, whatever the page's
    /// (PRE-020).
    pub placed_as: Option<(Vec<ObjectId>, seized_core::function::Representation)>,
    pub options_nav: crate::options_nav::OptionsNav,
    /// The search results (EDT-036).
    pub results: crate::find_ui::Results,
    /// The table editing window (EDT-045), while open.
    pub table_edit: Option<crate::table_edit_ui::TableEdit>,
    /// The format editor with what its format is for (EDT-050), while open.
    pub format_editor: Option<
        Box<(
            crate::format_editor::Target,
            crate::format_editor::FormatEditor,
        )>,
    >,
    /// A copied block format (EDT-050: copy and paste formats).
    pub block_format_clipboard: Option<seized_core::block_format::BlockFormat>,
    /// The variant placed last per function category (DEV-061), for the session.
    pub retained_variants: std::collections::HashMap<String, seized_core::symbol::VariantName>,
    /// Where a press-drag of multi-connect started while placing a symbol (DEV-022).
    pub multi_connect: Option<seized_geom::Point>,
    /// The last choice per connection symbol, which the mixed drawing mode starts from
    /// (CON-004, CON-009), for the session.
    pub junction_choices: std::collections::HashMap<u32, seized_core::connection_symbol::Placement>,
    /// The variant of the interruption point inserted last (CON-018: the next insertion
    /// reuses it).
    pub last_interruption_variant: Option<seized_core::symbol::VariantName>,
    /// The interruption points navigator (CON-020).
    pub interruption_nav: crate::interruption_ui::InterruptionNav,
    /// A designation to offer to the potential's other connections once the dialog that set
    /// it has closed (CON-009).
    pub pending_carry: Option<(Vec<ObjectId>, String)>,
    /// The potential or signal being tracked (CON-050).
    pub highlight: Option<crate::potential_ui::Highlight>,
    /// The potentials navigator (CON-051).
    pub potential_nav: crate::potential_ui::PotentialNav,
    pub pipings_nav: crate::piping_ui::PipingsNav,
    /// What the tools for pipings keep between frames (ADR-0114).
    pub piping_working: crate::piping_tools_ui::Working,
    /// The protection dialog (DEV-067), while open.
    pub protection: Option<crate::protection_ui::ProtectionDialog>,
    /// The configuration of user-defined properties (EDT-057), while open.
    pub user_props: Option<crate::user_props_ui::UserPropsDialog>,
    /// A project replacement text table being edited (EDT-049).
    pub replacement_table: Option<crate::format_editor::TableDialog>,
    /// The insert center panel (DEV-001).
    pub insert_center: crate::insert_center::InsertCenter,
    /// The page and point under the pointer when it is over an editor (dropped files).
    pub editor_pointer: Option<(ObjectId, seized_geom::Point)>,
    /// The in-place editing frame, when open (GED-070).
    pub direct_edit: Option<crate::text_ui::DirectEdit>,
    /// A click on the selected text that opens the editing frame unless a double-click
    /// follows: the text (a component's placed property, GED-071) and when (GED-070).
    pub pending_direct_edit: Option<(ObjectId, Option<seized_io::scene::PlacedRef>, f64)>,
    pub settings_ui: SettingsUi,
    pub keys_ui: KeysUi,
    /// Shortcut bindings; defaults come from the action registry (see `SeizedSchematicApp`).
    pub keymap: Keymap,
    /// The first key of a two-key shortcut, pressed and waiting for the second (ECU-088).
    pub key_pending: Option<String>,
    /// Every action (ADR-0093): shared, so code holding the state runs actions through
    /// [`AppState::run_action`] while the registry is borrowed.
    pub actions: Rc<seized_core::action::ActionRegistry<AppState>>,
    /// Docked panel arrangement (UI-015, UI-017).
    pub dock: Layout,
    /// The panel with keyboard focus, as of the last frame.
    pub focused_tab: Option<dock::Tab>,
    /// Named layouts (UI-033), stored as schemes of group `workspace`.
    pub workspaces: SchemeSet,
    pub show_workspaces: bool,
    pub selected_workspace: String,
    last_layout: String,
    /// Internal failures reported this session (see [`AppState::report_error`]); shown as
    /// system messages (UI-012).
    pub errors: Vec<String>,
    /// The system message log of this workstation (RPT-014), opened on first use.
    pub system_log: Option<seized_store::system_log::SystemLog>,
    pub system_log_tried: bool,
    /// The log viewer (RPT-014).
    pub log_view: crate::log_ui::LogView,
    /// How many of `errors` the user has seen in the System messages window.
    pub messages_seen: usize,
    pub show_messages: bool,
    /// The user manual's window (UI-004).
    pub help: crate::help::HelpUi,
    /// Failed startup checks (SYS-004); fatal ones block work until resolved.
    pub startup_checks: Vec<crate::session::Check>,
    /// What the start tells about a crash of an earlier run (ADR-0310).
    pub crash_notice: Option<crate::support_ui::CrashNotice>,
    /// The problem report being filled in (ECC-036).
    pub problem_report: Option<crate::support_ui::ProblemReport>,
    /// Pending settings migration from an older version (UI-003).
    pub migration: Option<crate::session::Migration>,
    /// Recently used and pinned projects (PRJ-009).
    pub recent: crate::recent::Recent,
    /// File and folder dialogs (native in the app, preset answers in tests).
    pub picker: Box<dyn crate::picker::FilePicker>,
    /// The system's printers (PAGE-054, ADR-0016).
    pub spooler: Rc<dyn crate::spool::Spooler>,
    /// Property overview state (UI-021).
    pub prop_ui: crate::property_panel::PropUi,
    /// Property configurations (UI-035): schemes of group `properties`, one key list per class.
    pub prop_schemes: SchemeSet,
    pub prop_scheme: String,
    /// Page structure schemes (PRJ-029): group `structure.pages`, key `blocks`.
    pub page_schemes: SchemeSet,
    /// Device structure schemes (PRJ-030, ADR-0023): group `structure.devices`, key
    /// `blocks`.
    pub device_schemes: SchemeSet,
    /// The project's preselection lists of parts (FUN-042).
    pub preselections: SchemeSet,
    /// The project's check schemes (RPT-002, ADR-0070).
    pub check_schemes: SchemeSet,
    /// The compression schemes (PRJ-040) and clean-up schemes (PRJ-044).
    pub compress_schemes: SchemeSet,
    /// Settings comparison schemes of project verification (PRJ-067).
    pub verification_schemes: SchemeSet,
    /// External editing schemes (PRJ-061).
    pub external_edit_schemes: SchemeSet,
    /// The application editing an exported file in the round trip, watched (PRJ-058).
    pub external_editor: Option<std::process::Child>,
    /// Work temporarily in the entire project, past the working section (PRJ-077).
    pub section_entire: bool,
    /// The pages of the user's working section while one limits them (ADR-0098).
    pub section_cache: Option<std::collections::BTreeSet<ObjectId>>,
    /// Automated processing schemes (AUTO-003, ADR-0094).
    pub automation_schemes: SchemeSet,
    pub cleanup_schemes: SchemeSet,
    /// Column schemes of the page list (UI-034); the user's.
    pub list_columns: SchemeSet,
    /// PDF export schemes (PAGE-046, PAGE-047).
    pub pdf_schemes: SchemeSet,
    /// Image export schemes (PAGE-042).
    pub image_schemes: SchemeSet,
    /// DXF/DWG schemes (PAGE-032).
    pub dxf_schemes: SchemeSet,
    /// Insert center schemes (DEV-016).
    pub insert_schemes: SchemeSet,
    /// The schemes of Update macros and Exchange macro variant (MAC-010).
    pub macro_update_schemes: SchemeSet,
    /// Property comparison schemes (PDAT-043).
    pub comparison_schemes: SchemeSet,
    /// Table editing schemes for functions (EDT-047): the user's.
    pub table_schemes: SchemeSet,
    /// User-defined configurations of the properties dialog's table (DEV-039).
    pub component_table_schemes: SchemeSet,
    /// The Edit plug dialog's column schemes (TRM-044).
    pub plug_column_schemes: SchemeSet,
    /// The column schemes of the connection point pattern tab (CAB-060).
    pub pattern_column_schemes: SchemeSet,
    /// The connection point table's column schemes (P3D-035).
    pub point_column_schemes: SchemeSet,
    /// The central parts database, once opened (PART-002, ADR-0064).
    pub parts: Option<seized_store::parts_store::PartsDb>,
    /// The open parts database's format; only the current one is edited (NEWS-001).
    pub parts_format: seized_store::parts_store::Format,
    /// The parts database of the other use, part selection or parts management (PART-003).
    pub parts_aside: crate::parts_use::PartsAside,
    /// The parts editor waits for the answer to the upgrade question (NEWS-001).
    pub parts_upgrade_prompt: bool,
    /// The check after an abnormal end of the parts editor (NEWS-002).
    pub parts_check: Option<crate::parts_ui::PartsCheck>,
    /// The 3D view worked in (ADR-0118).
    pub view3d: crate::viewport3d::Viewport3d,
    /// Whose view that is, and the views of the other windows (P3D-004).
    pub active_view3d: crate::view_windows3d_ui::Slot,
    pub views3d:
        std::collections::BTreeMap<crate::view_windows3d_ui::Slot, crate::viewport3d::Viewport3d>,
    /// The focused tab the 3D commands followed last.
    pub focused_view3d: Option<crate::dock::Tab>,
    /// Part models loaded for the 3D view, by hash (ADR-0120: stored files never change, so
    /// a loaded model stays valid).
    /// The 3D items selected in the layout space navigator (P3D-026).
    pub selection3d: Vec<ObjectId>,
    /// The layout spaces selected (ctrl-click) in the layout space navigator, which the
    /// production-planning export takes (NEWS-019).
    pub layout_space_selection: Vec<ObjectId>,
    /// The layout space navigator's device logic inputs (P3D-027…033).
    pub logic_ui: crate::logic3d_ui::LogicUi,
    /// The 3D mounting layout navigator's inputs (P3D-006).
    pub place_ui: crate::devices3d_ui::PlaceUi,
    /// Exchange parts of enclosures while it asks (P3D-042).
    pub exchange3d: Option<crate::exchange3d_ui::Exchange>,
    pub mounting_nav: crate::mounting_nav::MountingNav,
    /// The mouse commands of the 3D view (ADR-0236).
    pub tools3d: crate::tools3d_ui::Tools3d,
    /// The report of the last Generate routing path network, open (RTE-019).
    pub network_report: Option<Vec<seized_core::routing3d::Report>>,
    /// The wiring manager's filter and selection (RTE-006).
    pub wiring_ui: crate::wiring3d_ui::WiringUi,
    /// The layout space navigator's editing inputs (T8.11).
    pub edit3d_ui: crate::edit3d_ui::EditUi,
    /// The cut or copied layout space (P3D-007).
    pub layout_clipboard: Option<crate::layout_copy_ui::LayoutClipboard>,
    /// The layout space navigator's paste options (P3D-007).
    pub layout_copy_ui: crate::layout_copy_ui::LayoutCopyUi,
    /// The dialog of the automatic interpretation (P3D-034).
    pub interpret: Option<crate::interpret3d_ui::InterpretDialog>,
    /// The routing aids inputs of the layout space navigator (ADR-0133).
    /// The shape of the routing aid whose properties are open.
    pub aid_properties: Option<crate::routing_aids_ui::AidProperties>,
    /// The dialogs of phase busbars, net optimisation and bundling (T14.10).
    pub busbar_ui: crate::busbar3d_ui::BusbarUi,
    pub net_ui: crate::net3d_ui::NetUi,
    pub bundling_ui: crate::bundling3d_ui::BundlingUi,
    /// T8.23: the cut-out dialog's values (P3D-019).
    pub cutout_ui: crate::drilling3d_ui::CutoutUi,
    /// T8.21: wire fabrication machine settings.
    pub wirefab_ui: crate::wirefab_ui::WirefabUi,
    pub models3d: std::collections::HashMap<String, std::sync::Arc<seized_geom::model3d::Model>>,
    /// Those a 3D view has drawn, made ready for it (ADR-0245).
    pub drawn3d: std::collections::HashMap<String, std::sync::Arc<seized_geom::drawn::Drawn>>,
    /// The SQL Server password of this session (ADR-0105: never stored).
    pub sql_password: String,
    /// The SQL Server connection string of this session, which may hold a password too.
    pub sql_connection_string: String,
    /// The same of the project management database's server (PRJ-016).
    pub management_password: String,
    /// The projects read from that server last.
    pub management_shown: std::cell::RefCell<Option<crate::management_database_ui::Shown>>,
    /// The property editors add-ins registered (API-032), for this session.
    pub property_editors: Vec<crate::property_editor_ui::CustomEditor>,
    /// The part selection an action opened (API-035).
    pub part_request: Option<crate::part_request_ui::PartRequest>,
    /// The dictionary, once opened (TRN-001, ADR-0091).
    pub dictionary: crate::dictionary_ui::DictionaryState,
    /// The comments navigator (PRJ-074).
    pub comments_nav: crate::comment_ui::NavState,
    /// The parts editor window, while open (PART-004).
    pub parts_editor: Option<crate::parts_editor::PartsEditor>,
    /// The parts the parts editor has selected, for the graphical preview (UI-040).
    pub part_preview: Vec<ObjectId>,
    /// The parts editor's filters (PART-007); the user's.
    pub parts_filter: crate::filter_ui::FilterChoice,
    /// The parts editor's tree configurations (PART-006); the user's.
    pub parts_trees: SchemeSet,
    /// The user's schemes of part properties (PART-020).
    pub part_property_schemes: SchemeSet,
    /// The user's field assignment schemes for parts import (PART-036).
    pub assignment_schemes: SchemeSet,
    /// The ECLASS import schemes (PART-039), the user's.
    pub eclass_schemes: SchemeSet,
    /// The schemes of Delete stored part properties (FUN-047).
    pub delete_property_schemes: SchemeSet,
    /// The manufacturing data export and labeling schemes (RPT-036).
    pub labeling_schemes: SchemeSet,
    /// UI-036: the search property schemes of the part-oriented dialogs, and the name typed
    /// in their toolbar.
    pub find_schemes: SchemeSet,
    pub find_scheme_name: String,
    /// MD-003: the directory schemes, and the name typed in their toolbar.
    pub directory_schemes: SchemeSet,
    pub directory_scheme_name: String,
    /// Properties and values copied from a properties dialog's table (DEV-039).
    pub property_clipboard: Vec<(String, String)>,
    /// Structure identifier management window (PDAT-003), when open.
    pub identifier_editor: Option<crate::identifier_ui::Editor>,
    /// The conflict window (PRJ-054).
    pub conflict: Option<crate::multi_user_ui::ConflictWindow>,
    /// What the open properties dialog edits, locked or held by another user (PRJ-054).
    pub dialog_lock: Option<crate::multi_user_ui::DialogLock>,
    /// Refresh was asked for while a properties dialog shows held data: it asks again.
    pub dialog_refresh: bool,
    /// The objects other users hold in the current project, as of the last refresh.
    pub held: std::collections::HashSet<ObjectId>,
    /// Copied or cut pages (PAGE-017).
    pub page_clipboards: crate::clipboard::Clipboards<crate::page_copy_ui::PageClipboard>,
    /// The format taken by "Copy format" (GED-032).
    pub format_clipboard: Option<crate::format_copy::CopiedFormat>,
    /// Copied or cut elements of the graphical editor (GED-024), with their properties.
    /// The element clipboards (GED-024).
    pub clipboards: crate::clipboard::Clipboards<crate::clipboard::Elements>,
    /// The operating system's clipboard (GED-009, GED-024).
    pub system_clipboard: Rc<dyn crate::clipboard::SystemClipboard>,
    /// Text last put on the system clipboard, and text the platform handed over with a
    /// paste: a paste of other text inserts it as a text (GED-009).
    pub copied_text: Option<String>,
    pub pasted_text: Option<String>,
    /// The page list's table has the keyboard: Copy copies its cells (GED-024).
    pub list_has_keys: bool,
    /// Elements being placed with the mouse that are not the clipboard's: an inserted
    /// drawing (PAGE-030) or macro (ADR-0086).
    pub inserting: Option<crate::macro_ui::Insertion>,
    /// The insertion mode of the paste running, over the project's: chosen in the prompt
    /// (NUM-027: further clicks reuse it) or set by a command placing copies whose DTs it
    /// has decided (macro update, PLC generation).
    pub paste_mode: Option<seized_core::numbering::CopyMode>,
    /// Where the segments of the paste or macro being placed go (PRE-054), once chosen.
    pub sorting: Option<crate::element_edit::Sorting>,
    /// A segment just drawn whose definition is asked for, and the one chosen (PRE-022).
    pub drawn_segment: Option<(crate::preplanning_ui::Drawn, String)>,
    /// The symbol the loop on the cursor is placed with; none: the one of its PCT type.
    pub loop_symbol: Option<crate::loop_symbol_ui::LoopSymbol>,
    /// Segments whose last placement was deleted: whether they go too is asked (PRE-022).
    pub unplaced_segments: Option<Vec<ObjectId>>,
    /// The Select structure window (PRE-054).
    pub structure_sort: Option<crate::structure_sort_ui::StructureSort>,
    /// The undocked editor designated main working window (UI-016).
    pub main_window: Option<egui_stack::SurfaceIndex>,
    /// The view and filter of each additional navigator (UI-046), and while one draws, the
    /// group whose projects it shows.
    pub extra_navs:
        std::collections::HashMap<u8, (crate::navigator::NavUi, crate::filter_ui::FilterChoice)>,
    pub nav_group: Option<i64>,
    /// Panels pinned to a margin (UI-017), and the one shown now.
    pub flyouts: dock::Flyouts,
    pub flyout_open: Option<dock::Tab>,
    /// The flyout shown was opened by a command, not by pointing: it stays until the pointer
    /// has been over it, or Esc (DEV-011: Insert).
    pub flyout_held: bool,
    /// A panel to pin, asked in its pop-up menu (UI-017).
    pub flyout_request: Option<(dock::Tab, dock::Side)>,
    /// A tab to dock back into the main window, asked in its pop-up menu (UI-017).
    pub dock_request: Option<crate::dock::Tab>,
    /// Pages in undocked editors this frame, with their window (UI-016, UI-008).
    pub undocked: Vec<(ObjectId, egui_stack::SurfaceIndex)>,
    /// Where undocked editors left room for their ribbon this frame: layer and rect.
    pub ribbon_slots: Vec<(eframe::egui::LayerId, eframe::egui::Rect)>,
    /// Back and forward through views (GED-007).
    pub views: crate::view_history::ViewHistory,
    /// A window zoom's area on a page, for its editor to show (GED-008).
    pub zoom_request: Option<(ObjectId, seized_geom::Point, seized_geom::Point)>,
    /// Page filters and the active one (PAGE-010).
    pub page_filter: crate::filter_ui::FilterChoice,
    /// Filters of the identifier picker (PDAT-013).
    pub identifier_filter: crate::filter_ui::FilterChoice,
    /// Filters of project management (PRJ-020); user schemes, loaded when it opens.
    pub project_filter: crate::filter_ui::FilterChoice,
    /// The symbol selection's filters (DEV-026); the user's, across projects.
    pub symbol_filter: crate::filter_ui::FilterChoice,
    /// The device navigator's filters (FUN-013).
    pub function_filter: crate::filter_ui::FilterChoice,
    /// The project-data navigators' filters, one set per navigator.
    pub nav_filters: BTreeMap<crate::filter_ui::NavList, crate::filter_ui::FilterChoice>,
    /// The objects the graphical preview shows (UI-040, FUN-018): what a navigator selected
    /// last.
    pub preview_ids: Vec<ObjectId>,
    /// The column configuration of a navigator list, while open.
    pub nav_columns: Option<crate::nav_list::ColumnsDialog>,
    pub filter_dialog: Option<crate::filter_ui::FilterDialog>,
    /// The connection numbering settings (NUM-005), a window of its own so the commands'
    /// dialogs can open it.
    pub connection_settings: Option<crate::connection_numbering_ui::SettingsDialog>,
    /// The terminals being placed are distributed terminals (TRM-024).
    pub placing_distributed: bool,
    /// The part whose device the placing command inserts (FUN-027): repeated after the
    /// device's last function, restarted with Space.
    pub inserting_device: Option<(String, String)>,
    /// Its functions go in one by one, the next device's too, although the part may have a
    /// macro (FUN-029).
    pub inserting_functions: bool,
    /// The scheme import waiting for the user to decide about a same-named one (NEWS-009).
    pub undecided_import: std::cell::RefCell<Option<crate::numbering_ui::UndecidedImport>>,
    /// A cable part being inserted as a device, step by step (CAB-012).
    pub inserting_cable: Option<crate::cable_parts_ui::CableInsertion>,
    /// Set while a cable insertion starts its next tool, so starting it does not end it.
    pub starting_cable_step: bool,
    /// The DT of the strip the last placed terminal went to (TRM-022: Shift reuses it).
    pub last_strip: Option<Vec<(seized_core::identifier::Block, String)>>,
    pub identifier_picker: Option<crate::filter_ui::IdentifierPicker>,
    /// A value chosen in the identifier picker, for the dialog that opened it.
    pub picked_identifier: Option<(Block, String)>,
    /// The symbol editor while symbols are open (ADR-0027).
    pub symbol_editor: Option<crate::symbol_editor::SymbolEditor>,
    /// The form editor while forms are open (ADR-0075).
    pub form_editor: Option<crate::form_editor::FormEditor>,
    /// The filter scheme chosen for the next report (RPT-024).
    pub report_filter_name: Option<String>,
    /// The report block a global edit from a report page updates when its dialog closes
    /// (EDT-061).
    pub report_refresh: Option<ObjectId>,
    /// The device filter scheme chosen for new reports (RPT-024).
    pub report_device_filter_name: Option<String>,
    /// The plot frame editor while plot frames are open (ADR-0076).
    pub plot_frame_editor: Option<crate::plot_frame_editor::PlotFrameEditor>,
    /// The special text last inserted in a form, suggested again (MD-037).
    pub last_special_text: Option<seized_core::form::SpecialText>,
    /// What to open outside: a file with the program the system associates with it
    /// (PAGE-011), a web page or a new mail (GED-045), as a URL.
    pub launch: Option<String>,
    /// The listener the browser renders form pages through (ECU-002, ADR-0187), once one was
    /// opened that way.
    pub local_web: Option<crate::web_config::LocalWeb>,
    /// Wakes the window for a request to one of the servers below (ADR-0223).
    pub wake: crate::listener::Wake,
    /// The 3D mice (HLIB-047).
    pub mouse3d: crate::mouse3d::Mouse3d,
    /// The MCP server while it runs (MCP-001, ADR-0194).
    pub mcp: Option<crate::mcp::McpServer>,
    /// Remote control (API-017, API-018, ADR-0223): the server while it runs, where it was to
    /// listen when it was last started, what the command line says about it, and the folder it
    /// is announced in.
    pub remote: Option<crate::remote::RemoteServer>,
    pub remote_place: Option<Result<crate::remote::Place, String>>,
    pub remote_options: crate::remote::Options,
    pub remote_dir: Option<PathBuf>,
    /// An agent's batch running one call per frame, and the one that ended last (ADR-0196).
    pub mcp_running: Option<crate::mcp::Running>,
    pub mcp_finished: Option<crate::mcp::Running>,
    /// The client on standard input, while it is served.
    pub(crate) mcp_pipe: Option<std::rc::Rc<std::cell::RefCell<crate::mcp_progress::Pipe>>>,
    /// What long operations report their steps to (MCP-012).
    pub progress: crate::mcp_progress::Progress,
    /// Whether the client on standard input can ask its own user (ADR-0298).
    pub mcp_stdio_elicits: bool,
    /// The window of the connected agents is open.
    pub mcp_sessions_open: bool,
    /// What agents changed last, and when: drawn highlighted for a while (MCP-002).
    pub agent_marks: Option<(Vec<ObjectId>, std::time::Instant)>,
    /// Agents' checkpoints and the user's review of their steps (MCP-011).
    pub checkpoints: Vec<crate::mcp_review::Checkpoint>,
    /// What the user decided about agents' steps, by project and step.
    pub agent_decisions: BTreeMap<(PathBuf, u64), crate::mcp_review::Decision>,
    pub agent_review: Option<crate::mcp_review::Review>,
    /// Agents' subscriptions and the notifications they are owed (MCP-009).
    pub mcp_subscribers: crate::mcp_live::Subscribers,
    /// The method runs in progress, innermost last, each with its unit of work (ADR-0181).
    pub script_runs: Vec<crate::config_script_ui::ScriptRun>,
    /// The form UI perspective (ECU-003): the page shown alone, while `shown`.
    pub form_kiosk: Option<crate::config_form_ui::Kiosk>,
    /// Pages were added while paths are numbered through the project or per structure and
    /// others no longer follow: asked once no dialog is open (PAGE-024).
    pub paths_prompt: bool,
    /// What dropping the pages being dragged would do, for the status bar (UI-022).
    pub drag_hint: Option<String>,
    /// The project management window (PRJ-017).
    pub management_open: bool,
    pub management_ui: crate::management_ui::ManagementUi,
    pub prop_config_open: bool,
    /// Objects selected besides the current page (multi-selection in navigators), in
    /// selection order. A set, because every visible navigator row asks whether it is
    /// selected, and "select all" can hold tens of thousands of pages (PAGE-001).
    pub extra_selection: IndexSet<ObjectId>,
    /// Page order of the open project, cached per document revision (see `page_index`).
    page_index: RefCell<Option<Rc<PageIndex>>>,
    /// What the editors draw, per page, document revision and whether invisible elements
    /// are shown (ADR-0007).
    pub(crate) content_cache: RefCell<ContentCache>,
    /// Pages with out-of-date connections, per document revision (UI-012).
    pub(crate) stale_cache: RefCell<crate::autoconnect::StaleCache>,
    /// Layout spaces with an outdated routing path network (UI-012).
    pub(crate) stale_networks: RefCell<crate::autoconnect::NetworkCache>,
    /// The page the connection update last saw open (CON-036: update on switching pages).
    pub(crate) connections_page: Option<ObjectId>,
    /// Page navigator state (T1.17).
    pub nav: crate::navigator::NavUi,
    /// Canvas views of open pages other than the current one (zoom/pan per page).
    pub canvases: std::collections::HashMap<ObjectId, CanvasView>,
    /// The page whose view is currently in `canvas`.
    pub canvas_owner: Option<ObjectId>,
    /// Page tab that had focus last frame (to follow focus changes only).
    pub last_focused_tab: Option<ObjectId>,
    /// Open backstage (File) view, covering the window (T0.11).
    pub backstage: Option<crate::backstage::Backstage>,
    /// Remembered table layouts by table id (UI-031), from `user.tables`.
    pub tables: BTreeMap<String, crate::table::TableMemory>,
    /// Ribbon, quick access toolbar and their Customize dialog (T0.10).
    pub ribbon: crate::ribbon_ui::RibbonUi,
    /// When the session (project and page) was last written, in egui seconds (see
    /// `session::remember`).
    pub session_saved_at: Option<f64>,
    /// An action requested from inside a panel, run by the app after the frame.
    pub pending_action: Option<(String, seized_core::action::ActionContext)>,
    /// The last action the program ran, with its parameters (API-006: the diagnostics).
    pub last_action: Option<(String, seized_core::action::ActionContext)>,
    /// The loaded scripts (AUTO-015, ADR-0093).
    pub scripts: Vec<std::sync::Arc<crate::scripting::Script>>,
    /// The loaded plugins (ADR-0096).
    pub plugins: Vec<crate::plugins::PluginRef>,
    /// Whether the desktop frame exists, so plugins get their GUI initialisation (API-002).
    pub gui_started: bool,
    /// The macro file the graphical preview shows (AUTO-045), until something else than
    /// these pages is selected.
    pub preview_macro: Option<(PathBuf, Vec<ObjectId>)>,
    /// The add-ons shipped with the program (UI-054).
    pub vendor_addons_dir: PathBuf,
    /// The events whose handlers are running (API-002).
    pub events_running: Vec<String>,
    /// Script actions waiting to be registered or removed until no action runs.
    pub(crate) registry_changes: Vec<crate::scripting::RegistryChange>,
    /// The job being run, for the job server's commands (ECU-086).
    pub(crate) running_job: Option<crate::config_jobs::RunningJob>,
    /// The job server worker started from the program (ECC-041, ECA-030).
    pub(crate) job_worker: Option<crate::job_worker::Background>,
    /// The view of the job server (ECC-042).
    pub(crate) job_server: Box<crate::job_server_ui::JobServerView>,
    /// The update check and the download manager (UI-002, ADR-0228).
    pub(crate) updates: crate::updates_ui::Updates,
    /// The delivered content being installed after the first start (T14.7).
    pub(crate) delivered_content: Option<std::thread::JoinHandle<Result<usize, String>>>,
    /// The programs processing harness reports, each with the file it writes (HDOC-051).
    pub(crate) report_processing: Vec<std::thread::JoinHandle<Result<std::path::PathBuf, String>>>,
    /// What the startup file set beyond settings (ADR-0182): the title's location, the
    /// console log, the pause-calculation button.
    pub(crate) startup: seized_core::startup::Startup,
}

impl AppState {
    /// Starts with the real environment and the user's stored settings.
    /// Real program start with the operating system's environment (or one standing in for
    /// another user, `/User`).
    /// What the startup file sets (ADR-0182) comes in `startup`: its configuration folder is
    /// used, and its settings override the stored ones, before anything else happens.
    pub fn new(env: Box<dyn Environment>, startup: &seized_core::startup::Startup) -> Self {
        let mut s = Self::with_config(env, config_dirs(startup));
        s.picker = Box::new(crate::picker::NativePicker);
        s.spooler = Rc::new(crate::spool::SystemSpooler);
        s.system_clipboard = Rc::new(crate::clipboard::OsClipboard::default());
        let warnings = settings_store::load_file_layers(&mut s.settings, &s.config, s.env.as_ref());
        for w in warnings {
            s.report_error(format!("Settings: {w}"));
        }
        s.apply_startup(startup);
        s.apply_settings();
        s.restore_scripts();
        s.restore_plugins();
        s.register_new_addons();
        s.autostart_job_worker();
        s
    }

    /// Test constructor: given environment, settings kept under `projects_dir`.
    #[cfg(test)]
    pub fn with_env(env: Box<dyn Environment>, projects_dir: PathBuf) -> Self {
        // $(DOCUMENTS) inside the folder too: the master data folders default below it.
        let config = ConfigDirs::at(projects_dir.join(".seized-config"))
            .with_documents(projects_dir.join("documents"));
        let mut s = Self::with_config(env, config);
        s.remote_dir = Some(projects_dir.join(".seized-remote"));
        settings_store::load_file_layers(&mut s.settings, &s.config, s.env.as_ref());
        // Pin the projects folder in the (test-local) settings so applying settings can never
        // redirect a test to the real user folder.
        s.settings
            .set(
                "user.projects_dir",
                Value::Text(projects_dir.display().to_string()),
            )
            .expect("projects folder setting");
        s.projects_dir = projects_dir;
        s
    }

    pub(crate) fn with_config(env: Box<dyn Environment>, config: ConfigDirs) -> Self {
        Self {
            env,
            project: None,
            others: Vec::new(),
            other_selection: Vec::new(),
            tools: Default::default(),
            element_selection: Default::default(),
            base_point: None,
            ortho: Default::default(),
            design_mode: false,
            quick_snap: false,
            layer_ui: Default::default(),
            edit_background: false,
            input_box: None,
            selected_page: None,
            canvas: CanvasView::default(),
            page_structure: PageStructure::default(),
            show_about: false,
            show_undo_list: false,
            exit_requested: false,
            exit_confirmed: false,
            status: "Ready".into(),
            dialog: None,
            waiting_dialog: None,
            projects_dir: default_projects_dir(),
            templates_dir: default_projects_dir(),
            symbols_dir: default_projects_dir(),
            definitions: Default::default(),
            forms_dir: default_projects_dir(),
            macros_dir: default_projects_dir(),
            last_macro: None,
            last_macro3d: None,
            macro_dialog_pending: None,
            macro_box_pending: None,
            circling: None,
            page_macro_queue: Vec::new(),
            page_macro_value_sets_pending: false,
            macro_collection: None,
            macro_previews: Default::default(),
            macro_variants: Default::default(),
            plot_frames_dir: default_projects_dir(),
            syntax_error: None,
            generator: None,
            production: None,
            production_client: None,
            production3d: Default::default(),
            production_schematic: None,
            syntax_ignored: None,
            lang: Lang::new("en"),
            lang_override: None,
            settings: Settings::new(SettingsRegistry::standard()),
            usage: crate::improvement::Usage::new(&config.root),
            config,
            i18n: Rc::new(I18n::new("en")),
            fonts: crate::fonts::FontLibrary::new(Box::<crate::fonts::SystemFonts>::default()),
            images: Default::default(),
            harness_backgrounds: Default::default(),
            shift_held: false,
            device_nav: Default::default(),
            strip_nav: Default::default(),
            plug_nav: Default::default(),
            cable_nav: Default::default(),
            bom_nav: Default::default(),
            messages_panel: Default::default(),
            plc_nav: Default::default(),
            connection_nav: Default::default(),
            macro_nav: Default::default(),
            placeholder_nav: Default::default(),
            panel_layout_nav: Default::default(),
            interconnect: None,
            select_trade: None,
            hose: None,
            hose_settings: None,
            preplanning_nav: Default::default(),
            topology_nav: Default::default(),
            harness_nav: Default::default(),
            marker_dialog: None,
            template_nav: Default::default(),
            planning_deletion: None,
            standard_change: None,
            stored_assignments: None,
            target_schemes: false,
            rights: Default::default(),
            rights_db: None,
            signed_in: String::new(),
            window_locked: false,
            rights_dialog: None,
            parts_format: Default::default(),
            parts_aside: Default::default(),
            parts_upgrade_prompt: false,
            parts_check: None,
            view3d: Default::default(),
            active_view3d: None,
            views3d: Default::default(),
            focused_view3d: None,
            models3d: Default::default(),
            drawn3d: Default::default(),
            selection3d: Vec::new(),
            logic_ui: Default::default(),
            place_ui: Default::default(),
            exchange3d: None,
            mounting_nav: Default::default(),
            tools3d: Default::default(),
            network_report: None,
            wiring_ui: Default::default(),
            edit3d_ui: Default::default(),
            layout_clipboard: None,
            layout_copy_ui: Default::default(),
            interpret: None,
            aid_properties: None,
            busbar_ui: Default::default(),
            net_ui: Default::default(),
            bundling_ui: Default::default(),
            cutout_ui: Default::default(),
            wirefab_ui: Default::default(),
            net_point: None,
            segment_import: None,
            list_import: None,
            model_views: Default::default(),
            outline_editor: None,
            frame_dialog: None,
            copper_place: Default::default(),
            copper_edit: None,
            bending_tables_edit: None,
            thermal_report: None,
            power_dialog: None,
            layout_space_selection: Vec::new(),
            production_dialog: None,
            package_dialog: None,
            plc_export_dialog: None,
            plc_import_dialog: None,
            cloud_dialog: None,
            cloud_transfer: None,
            parts_upload: None,
            cloud_delete_local: None,
            assistant: Default::default(),
            services: Default::default(),
            open_page: crate::session::open_page,
            network_tool: None,
            seats: Default::default(),
            seat_tools: Default::default(),
            cloud_transport: None,
            cloud_parts_prompt: None,
            cloud_master_data_prompt: None,
            cloud_master_data_dialog: None,
            library_migration: None,
            portal_dialog: None,
            center_portal: None,
            viewer_window: None,
            harness_library: None,
            harness_bookmarks: None,
            harness_window: None,
            harness_w3d: None,
            harness_w2d: None,
            harness_dialog: None,
            library_sync: Default::default(),
            harness_backup: None,
            harness_structure: None,
            harness_html: None,
            harness_new_project: None,
            harness_panel: None,
            harness_mouse: Default::default(),
            harness_navigator: None,
            harness_drawing: None,
            harness_add_point: None,
            alt_held: false,
            harness_targets: seized_core::harness_routing::Targets {
                into_bundles: true,
                ..Default::default()
            },
            harness_route_clicks: None,
            harness_connections_editor: None,
            harness_import: None,
            harness_restore: None,
            harness_delete: None,
            harness_instructions: None,
            harness_instructions_clip: None,
            harness_step_pictures: Default::default(),
            harness_pictures: Default::default(),
            harness_background_placing: None,
            harness_bend: None,
            harness_cutting_pick: None,
            harness_reconnect: None,
            harness_prototype: None,
            harness_mismatch: None,
            harness_updating: None,
            harness_tasks: Default::default(),
            harness_cable_unit: None,
            harness_reshape: None,
            harness_attaching: None,
            harness_points: None,
            harness_align: None,
            harness_shape: None,
            harness_aid: None,
            harness_adding: None,
            harness_relating: None,
            harness_entity_clipboard: None,
            library_clip: None,
            harness_accessory_dialog: None,
            harness_auto_place: None,
            harness_hub: None,
            harness_hub_window: None,
            harness_new_nailboard: None,
            harness_nailboard: None,
            board_page: None,
            harness_display: None,
            part_chooser: None,
            harness_tables: None,
            harness_new_report: None,
            harness_report: None,
            harness_translation: None,
            translation_editor: None,
            board_options: Default::default(),
            board_tree: Default::default(),
            board_view: Default::default(),
            board_sources: Default::default(),
            board_props: Default::default(),
            board_styles: Default::default(),
            board_views: Default::default(),
            board_print: Default::default(),
            board_compare: BTreeMap::new(),
            board_compare_wizard: None,
            config_workbench: None,
            config_edits: Vec::new(),
            harness_remembered: Default::default(),
            portal_allowed: None,
            export3d_dialog: None,
            import3d_dialog: None,
            step_macros: None,
            nc_export_dialog: None,
            assigning: Vec::new(),
            placed_as: None,
            options_nav: Default::default(),
            insert_center: Default::default(),
            results: Default::default(),
            table_edit: None,
            format_editor: None,
            block_format_clipboard: None,
            replacement_table: None,
            user_props: None,
            protection: None,
            retained_variants: Default::default(),
            junction_choices: Default::default(),
            last_interruption_variant: None,
            interruption_nav: Default::default(),
            highlight: None,
            pending_carry: None,
            potential_nav: Default::default(),
            pipings_nav: Default::default(),
            piping_working: Default::default(),
            multi_connect: None,
            editor_pointer: None,
            direct_edit: None,
            pending_direct_edit: None,
            settings_ui: SettingsUi::default(),
            keys_ui: KeysUi::default(),
            keymap: Keymap::from_defs(std::iter::empty()),
            key_pending: None,
            actions: Rc::new(crate::actions::build_registry()),
            dock: dock::default_layout(),
            focused_tab: None,
            workspaces: SchemeSet::new(
                "workspace",
                workspace_values(&dock::default_layout(), &Vec::new(), ""),
            ),
            show_workspaces: false,
            selected_workspace: seized_core::scheme::DEFAULT_SCHEME.into(),
            last_layout: String::new(),
            errors: Vec::new(),
            system_log: None,
            system_log_tried: false,
            log_view: Default::default(),
            messages_seen: 0,
            show_messages: false,
            help: Default::default(),
            script_runs: Vec::new(),
            form_kiosk: None,
            startup_checks: Vec::new(),
            crash_notice: None,
            problem_report: None,
            migration: None,
            recent: crate::recent::Recent::default(),
            picker: Box::new(crate::picker::NoPicker::default()),
            spooler: Rc::new(crate::spool::NoPrinters),
            prop_ui: crate::property_panel::PropUi::default(),
            prop_schemes: default_prop_schemes(),
            page_schemes: default_page_schemes(),
            device_schemes: default_device_schemes(),
            preselections: crate::parts_editor::default_preselections(),
            check_schemes: seized_core::check::default_schemes(),
            compress_schemes: seized_core::compress::default_schemes(),
            verification_schemes: seized_core::verification::settings_schemes(),
            external_edit_schemes: seized_core::external_edit::default_schemes(),
            external_editor: None,
            section_entire: false,
            section_cache: None,
            automation_schemes: seized_core::automated::default_schemes(),
            cleanup_schemes: seized_core::cleanup::default_schemes(),
            list_columns: crate::navigator::default_column_schemes(),
            pdf_schemes: crate::pdf_ui::default_schemes(),
            image_schemes: crate::image_export_ui::default_schemes(),
            dxf_schemes: crate::dxf_ui::default_schemes(),
            insert_schemes: crate::insert_center::default_schemes(),
            macro_update_schemes: crate::macro_ui::default_update_schemes(),
            comparison_schemes: crate::compare_ui::default_schemes(),
            table_schemes: seized_core::table_edit::default_schemes(),
            component_table_schemes: SchemeSet::new(
                seized_core::function::TABLE_SCHEME_GROUP,
                std::collections::BTreeMap::new(),
            ),
            plug_column_schemes: crate::plug_ui::COLUMN_TABLE.default_schemes(),
            pattern_column_schemes: crate::topology_tabs::COLUMN_TABLE.default_schemes(),
            point_column_schemes: crate::connection_points3d_ui::COLUMN_TABLE.default_schemes(),
            parts: None,
            sql_password: String::new(),
            sql_connection_string: String::new(),
            management_password: String::new(),
            management_shown: std::cell::RefCell::default(),
            property_editors: Vec::new(),
            part_request: None,
            dictionary: Default::default(),
            comments_nav: Default::default(),
            parts_editor: None,
            part_preview: Vec::new(),
            parts_filter: crate::filter_ui::FilterChoice::new(crate::parts_editor::FILTER_GROUP),
            parts_trees: crate::parts_editor::default_tree_schemes(),
            part_property_schemes: seized_core::part_properties::default_schemes(),
            assignment_schemes: crate::parts_exchange_ui::default_assignment_schemes(),
            eclass_schemes: crate::parts_exchange_ui::default_eclass_schemes(),
            delete_property_schemes: seized_core::parts_sync::delete_schemes(),
            labeling_schemes: crate::labeling_ui::default_schemes(),
            directory_schemes: crate::master_data_ui::default_directory_schemes(),
            find_schemes: crate::parts_editor::default_find_schemes(),
            find_scheme_name: String::new(),
            directory_scheme_name: String::new(),
            property_clipboard: Vec::new(),
            identifier_editor: None,
            conflict: None,
            page_clipboards: Default::default(),
            dialog_lock: None,
            dialog_refresh: false,
            held: Default::default(),
            clipboards: Default::default(),
            system_clipboard: Rc::new(crate::clipboard::NoClipboard),
            copied_text: None,
            pasted_text: None,
            list_has_keys: false,
            inserting: None,
            paste_mode: None,
            sorting: None,
            structure_sort: None,
            drawn_segment: None,
            loop_symbol: None,
            unplaced_segments: None,
            views: Default::default(),
            main_window: None,
            extra_navs: Default::default(),
            nav_group: None,
            flyouts: Vec::new(),
            flyout_open: None,
            flyout_held: false,
            flyout_request: None,
            dock_request: None,
            undocked: Vec::new(),
            ribbon_slots: Vec::new(),
            zoom_request: None,
            format_clipboard: None,
            page_filter: crate::filter_ui::FilterChoice::new("filter.pages"),
            identifier_filter: crate::filter_ui::FilterChoice::new("filter.identifiers"),
            project_filter: crate::filter_ui::FilterChoice::new("filter.projects"),
            symbol_filter: crate::filter_ui::FilterChoice::new("filter.symbols"),
            function_filter: crate::filter_ui::FilterChoice::new(FUNCTION_FILTERS),
            nav_filters: nav_filters(),
            nav_columns: None,
            preview_ids: Vec::new(),
            filter_dialog: None,
            connection_settings: None,
            placing_distributed: false,
            inserting_device: None,
            inserting_functions: false,
            undecided_import: Default::default(),
            inserting_cable: None,
            starting_cable_step: false,
            last_strip: None,
            identifier_picker: None,
            picked_identifier: None,
            symbol_editor: None,
            form_editor: None,
            plot_frame_editor: None,
            report_filter_name: None,
            report_refresh: None,
            report_device_filter_name: None,
            last_special_text: None,
            launch: None,
            local_web: None,
            wake: Default::default(),
            mouse3d: Default::default(),
            mcp: None,
            remote: None,
            remote_place: None,
            remote_options: Default::default(),
            remote_dir: seized_remote::registry::dir(),
            mcp_running: None,
            mcp_finished: None,
            mcp_pipe: None,
            progress: Default::default(),
            mcp_stdio_elicits: false,
            mcp_sessions_open: false,
            agent_marks: None,
            checkpoints: Vec::new(),
            agent_decisions: Default::default(),
            agent_review: None,
            mcp_subscribers: Default::default(),
            paths_prompt: false,
            drag_hint: None,
            management_open: false,
            management_ui: Default::default(),
            prop_scheme: seized_core::scheme::DEFAULT_SCHEME.into(),
            prop_config_open: false,
            extra_selection: IndexSet::new(),
            page_index: RefCell::new(None),
            content_cache: RefCell::new(std::collections::HashMap::new()),
            stale_cache: Default::default(),
            stale_networks: Default::default(),
            connections_page: None,
            session_saved_at: None,
            ribbon: crate::ribbon_ui::RibbonUi::default(),
            backstage: None,
            tables: BTreeMap::new(),
            nav: crate::navigator::NavUi::default(),
            canvases: std::collections::HashMap::new(),
            canvas_owner: None,
            last_focused_tab: None,
            pending_action: None,
            last_action: None,
            scripts: Vec::new(),
            registry_changes: Vec::new(),
            running_job: None,
            job_worker: None,
            job_server: Box::default(),
            updates: Default::default(),
            delivered_content: None,
            report_processing: Vec::new(),
            startup: Default::default(),
            plugins: Vec::new(),
            gui_started: false,
            preview_macro: None,
            vendor_addons_dir: crate::prefs_ui::install_dir().join(crate::addons::VENDOR_DIR),
            events_running: Vec::new(),
        }
    }

    /// Reports an internal failure (I/O, persistence, configuration): shown in the status bar
    /// and recorded in `errors`, which tests assert to be empty. User mistakes (an invalid
    /// name, a duplicate page) are not reported here; they go to the status or dialog only.
    pub fn report_error(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.status = message.clone();
        self.log_message(
            seized_store::system_log::modules::APPLICATION,
            1,
            seized_store::system_log::Severity::Error,
            &message,
            None,
        );
        self.errors.push(message);
    }

    /// Runs action `id` (ADR-0093), through `channel` when given (refused when the action
    /// is not offered there), on the project its `PROJECTNAME` names (AUTO-018). The registry
    /// is shared, so an action may run actions.
    pub fn run_action(
        &mut self,
        channel: Option<seized_core::action::Channel>,
        id: &str,
        context: &mut seized_core::action::ActionContext,
    ) -> seized_core::action::ActionResult {
        crate::crash::note_action(id);
        self.usage.ran(id, channel);
        // ADR-0307: a module that is not available, or a seat that is lost.
        self.need_command(id).map_err(crate::actions::fail)?;
        let logged = self
            .settings
            .bool(EXTENDED_LOG_SETTING)
            .then(std::time::Instant::now);
        let actions = Rc::clone(&self.actions);
        if let Some(def) = actions
            .get(id)
            .filter(|d| channel.is_none_or(|c| d.channels.offers(c)))
        {
            self.enter_project(def, context)?;
        }
        // PART-003: parts management may have a database other than part selection's.
        let managing = Self::is_parts_management_action(id).then(|| self.enter_parts_management());
        let result = match channel {
            Some(c) => actions.execute_via(c, self, id, context),
            None => actions.execute(self, id, context),
        };
        if let Some(turn) = managing {
            self.leave_parts_management(turn);
        }
        drop(actions);
        // Scripts loaded or unloaded by the action change the registry now that it is free.
        self.apply_registry_changes();
        if let Some(from) = logged {
            // Only the parameters' names: a value may be a password.
            let names: Vec<&str> = context.params().map(|(k, _)| k).collect();
            let how = if result.is_ok() { "done" } else { "failed" };
            let text = format!(
                "{id} ({}) {how} after {} ms",
                names.join(", "),
                from.elapsed().as_millis()
            );
            self.log_message(
                seized_store::system_log::modules::APPLICATION,
                4,
                seized_store::system_log::Severity::Note,
                &text,
                None,
            );
        }
        result
    }

    /// Whether action `id` exists and may run now.
    pub fn action_enabled(&self, id: &str) -> bool {
        self.offers(id) && self.actions.is_enabled(self, id)
    }

    /// Reports an action that failed (API-059): shown in the status bar and written to the
    /// system messages. Unlike [`Self::report_error`] it is no internal failure: most are the
    /// user's (a disabled command, a missing parameter).
    pub fn report_action_error(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.status = message.clone();
        self.log_message(
            seized_store::system_log::modules::APPLICATION,
            2,
            seized_store::system_log::Severity::Warning,
            &message,
            None,
        );
    }

    /// Records a system message in the log of this workstation (RPT-014), opened on first
    /// use in the system message folder; returns its id, a parent for messages under it.
    /// Nothing is recorded when the log cannot be opened (the message still shows).
    pub fn log_message(
        &mut self,
        module: u32,
        sequence: u32,
        severity: seized_store::system_log::Severity,
        text: &str,
        parent: Option<i64>,
    ) -> Option<i64> {
        // ECA-056: with -consoleLog the messages go to the console as well.
        if self.startup.console_log {
            eprintln!("{severity:?}: {text}");
        }
        if self.system_log.is_none() && !self.system_log_tried {
            self.system_log_tried = true;
            let dir =
                settings_store::program_path_vars(&self.config, &self.settings, self.env.as_ref())
                    .expand(&self.settings.text("station.messages_dir"))
                    .ok()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| self.config.root.join("messages"));
            self.system_log = seized_store::system_log::SystemLog::open(
                &dir.join(SYSTEM_LOG_FILE),
                self.env.pid(),
                &self.editor(),
                &self.env.host(),
                self.env.now(),
            )
            .ok();
        }
        let now = self.env.now();
        self.system_log
            .as_ref()?
            .log(module, sequence, severity, text, parent, now)
            .ok()
    }

    /// Loads the user's workspaces, list columns and last layout (once at startup).
    pub fn load_workspaces(&mut self) {
        let user = self.env.user();
        let mut warnings =
            seized_store::scheme_store::load(&mut self.workspaces, &self.config, &user, None);
        warnings.extend(seized_store::scheme_store::load(
            &mut self.list_columns,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.pdf_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.image_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.dxf_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.insert_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.macro_update_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.comparison_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.table_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.component_table_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.plug_column_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.pattern_column_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.point_column_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.symbol_filter.schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.parts_filter.schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.parts_trees,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.part_property_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.assignment_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.eclass_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.delete_property_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.compress_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.automation_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.verification_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.external_edit_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.cleanup_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.labeling_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.find_schemes,
            &self.config,
            &user,
            None,
        ));
        warnings.extend(seized_store::scheme_store::load(
            &mut self.directory_schemes,
            &self.config,
            &user,
            None,
        ));
        // MD-004: downloaded cloud schemes are directory schemes again, write-protected.
        self.register_cloud_mirrors();
        for w in warnings {
            self.report_error(w);
        }
        self.load_last_layout();
    }

    /// Arranges the panels as the settings remember them (UI-017).
    fn load_last_layout(&mut self) {
        let last = self.settings.text("user.workspace.last");
        if !last.is_empty() {
            self.dock = dock::from_json(&last);
        }
        self.flyouts = dock::flyouts_from_text(&self.settings.text("user.workspace.flyouts"));
        dock::settle(&mut self.dock, &self.flyouts);
        self.last_layout = self.layout_shape();
    }

    /// Starts with the default window layout without replacing the stored one
    /// (`/NoLoadWorkspace`).
    pub fn use_default_layout(&mut self) {
        self.dock = dock::default_layout();
        self.last_layout = dock::shape(&self.dock);
    }

    /// Saves the arrangement when the set of panels or their placement changed and no drag is
    /// in progress (UI-017 persistence). Cached screen rectangles are ignored, so resizing the
    /// window does not cause writes.
    pub fn remember_layout(&mut self, ctx: &eframe::egui::Context) {
        if ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let shape = self.layout_shape();
        if shape != self.last_layout {
            self.last_layout = shape;
            let json = dock::to_json(&self.dock);
            let flyouts = dock::flyouts_to_text(&self.flyouts);
            if let Err(e) = self
                .set_setting("user.workspace.last", Value::Text(json))
                .and_then(|()| self.set_setting("user.workspace.flyouts", Value::Text(flyouts)))
            {
                self.report_error(format!("Saving the window layout failed: {e}"));
            }
        }
    }

    /// The arrangement to keep: docked panels and flyouts.
    fn layout_shape(&self) -> String {
        format!(
            "{}|{}",
            dock::shape(&self.dock),
            dock::flyouts_to_text(&self.flyouts)
        )
    }

    /// Applies a named workspace (UI-033).
    pub fn apply_workspace(&mut self, name: &str) -> Result<(), String> {
        let s = self
            .workspaces
            .get(name)
            .ok_or_else(|| format!("no workspace '{name}'"))?;
        let json = s
            .values
            .get("layout")
            .and_then(Value::as_text)
            .unwrap_or_default();
        let ribbon = s
            .values
            .get("ribbon")
            .and_then(Value::as_text)
            .map(str::to_string);
        self.dock = dock::from_json(json);
        self.flyouts = dock::flyouts_from_text(
            s.values
                .get("flyouts")
                .and_then(Value::as_text)
                .unwrap_or_default(),
        );
        dock::settle(&mut self.dock, &self.flyouts);
        // Workspaces saved before the ribbon existed keep the current ribbon.
        if let Some(text) = ribbon {
            self.set_setting("user.ribbon.customization", Value::Text(text))?;
        }
        self.selected_workspace = name.to_string();
        self.status = format!("Workspace {name}");
        Ok(())
    }

    /// Saves the current arrangement as workspace `name` (UI-033), replacing one of that name.
    pub fn save_workspace(&mut self, name: &str) -> Result<(), String> {
        use seized_core::scheme::SchemeOrigin;
        let values = workspace_values(
            &self.dock,
            &self.flyouts,
            &self.settings.text("user.ribbon.customization"),
        );
        let set = &mut self.workspaces;
        let saved = if set.get(name).is_some() {
            set.save(name, values).map(drop)
        } else {
            set.create(name, "", SchemeOrigin::User, values).map(drop)
        };
        saved.map_err(|e| e.to_string())?;
        self.selected_workspace = name.to_string();
        self.save_user_schemes(&self.workspaces)
    }

    /// Writes a scheme group that is only ever the user's (workspaces, list columns).
    pub fn save_user_schemes(&self, set: &SchemeSet) -> Result<(), String> {
        seized_store::scheme_store::save_user(set, &self.config, &self.env.user())
            .map_err(|e| e.to_string())
    }

    /// Applies settings that drive app state (UI language, projects folder).
    pub fn apply_settings(&mut self) {
        self.config_pools_from_settings();
        let ui_lang = self
            .lang_override
            .clone()
            .unwrap_or_else(|| self.settings.text("user.gui.language"));
        let ui_lang = match seized_core::features::language(&ui_lang) {
            Some(m) if !self.permits(m) => "en".into(),
            _ => ui_lang,
        };
        if self.i18n.lang() != ui_lang {
            self.i18n = Rc::new(I18n::new(&ui_lang));
        }
        self.lang = Lang::new(ui_lang);
        self.keymap
            .apply_overrides(&self.settings.text("user.keys.overrides"));
        self.load_ribbon();
        // PRJ-057: without code and name the sign-in name must be used.
        if !self.settings.bool("user.identity.use_sign_in")
            && self.settings.text("user.identity.code").trim().is_empty()
            && self.settings.text("user.identity.name").trim().is_empty()
        {
            self.status = "Enter a user code or name to record them instead of the sign-in \
                name; the sign-in name stays in use."
                .into();
            if let Err(e) = self.set_setting("user.identity.use_sign_in", Value::Bool(true)) {
                self.report_error(format!("Saving the user settings failed: {e}"));
            }
        }
        self.load_page_structure();
        self.tables = crate::table::parse_memory(&self.settings.text("user.tables"));
        let vars =
            settings_store::program_path_vars(&self.config, &self.settings, self.env.as_ref());
        match vars.expand(&self.settings.text("user.templates_dir")) {
            Ok(p) => self.templates_dir = PathBuf::from(p),
            Err(e) => self.report_error(format!("Basic projects folder: {e}")),
        }
        match vars.expand(&self.settings.text("user.forms_dir")) {
            Ok(p) => self.forms_dir = PathBuf::from(p),
            Err(e) => self.report_error(format!("Forms folder: {e}")),
        }
        match vars.expand(&self.settings.text(crate::macro_ui::DIR_SETTING)) {
            Ok(p) => self.macros_dir = PathBuf::from(p),
            Err(e) => self.report_error(format!("Macros folder: {e}")),
        }
        match vars.expand(&self.settings.text("user.plot_frames_dir")) {
            Ok(p) => self.plot_frames_dir = PathBuf::from(p),
            Err(e) => self.report_error(format!("Plot frames folder: {e}")),
        }
        match vars.expand(&self.settings.text("user.symbols_dir")) {
            Ok(p) => self.symbols_dir = PathBuf::from(p),
            Err(e) => self.report_error(format!("Symbol libraries folder: {e}")),
        }
        match vars.expand(&self.settings.text("user.projects_dir")) {
            Ok(p) => self.projects_dir = PathBuf::from(p),
            Err(e) => self.report_error(format!("Projects folder: {e}")),
        }
        let tracking = self.revision_tracking();
        if let Some(p) = self.project.as_mut() {
            p.session.history.limit = self.settings.int("user.undo.limit").max(1) as usize;
            p.session.connections = seized_core::connection::Options::from_settings(&self.settings);
            p.session.tracking = Some(tracking);
        }
        self.install_rules();
        self.install_parts_rules();
    }

    /// Gives the project's session its rules: Project BOM IDs of placed harness parts
    /// (HPRJ-019), the online checks of its check scheme (RPT-004, RPT-006) when a message
    /// runs online, and AutoCorrect and translation of typed texts (TRN-011, TRN-017) when
    /// they are on and a dictionary is chosen.
    pub fn install_rules(&mut self) {
        if self.project.is_none() {
            return;
        }
        let scheme = self
            .check_schemes
            .get(&self.check_scheme())
            .map(|s| s.values.clone())
            .unwrap_or_default();
        let online = seized_core::check::OnlineChecks {
            scheme,
            completion: self.completion(),
            settings: self.settings.clone(),
            limit: self.settings.int(seized_core::check::LIMIT_SETTING).max(1) as usize,
        };
        // HPRJ-019: placed harness parts get their Project BOM IDs.
        let mut rules: Vec<Box<dyn seized_core::command::Rules>> =
            vec![Box::new(seized_core::harness_bom::Rules)];
        if online.any() {
            rules.push(Box::new(online));
        }
        let translate = self
            .settings
            .bool(seized_core::translation::ON_INPUT_SETTING);
        let autocorrect = self
            .settings
            .bool(seized_core::dictionary::AUTOCORRECT_SETTING);
        if (translate || autocorrect)
            && let Ok(d) = self.dictionary()
        {
            let d = d.dict.clone();
            let registry = self
                .session()
                .map(|s| s.registry.clone())
                .unwrap_or_else(seized_core::props::PropertyRegistry::standard);
            rules.push(Box::new(seized_core::translation::OnInput::new(
                &d,
                seized_core::translation::Config::of(&self.settings),
                registry,
                translate,
                autocorrect,
            )));
        }
        let rules: Option<Box<dyn seized_core::command::Rules>> = match rules.len() {
            0 => None,
            1 => rules.pop(),
            _ => Some(Box::new(seized_core::command::RuleSet(rules))),
        };
        if let Some(p) = self.project.as_mut() {
            p.session.set_rules(rules);
        }
    }

    /// Applies the startup file (ADR-0182): its settings as overrides, the formula nesting its
    /// stack size allows; what has no effect goes to the system messages.
    pub fn apply_startup(&mut self, startup: &seized_core::startup::Startup) {
        self.startup = startup.clone();
        for (path, value) in &startup.settings {
            if let Err(e) = self.settings.set_override(path, value.clone()) {
                self.report_error(format!("Startup file: {e}"));
            }
        }
        if let Some(bytes) = startup.stack_bytes {
            seized_core::config_formula::set_max_nesting(
                seized_core::config_formula::nesting_for_stack(bytes),
            );
        }
        for n in &startup.notes {
            self.log_message(
                seized_store::system_log::modules::APPLICATION,
                1,
                seized_store::system_log::Severity::Note,
                &format!("Startup file: {n}"),
                None,
            );
        }
    }

    /// Changes a setting and saves its layer immediately. Page structure settings are
    /// checked first: signs must be valid, and page names must stay unique (PRJ-027). A
    /// change to what completes DTs (device structures, inheritance) re-derives every DT
    /// (ADR-0023, ADR-0024).
    pub fn set_setting(&mut self, path: &str, value: Value) -> Result<(), String> {
        if let Some(why) = self
            .setting_locked(path)
            .or_else(|| self.rights_location_locked(path))
        {
            return Err(why);
        }
        let before = self.project.is_some().then(|| self.completion());
        let was_macro = seized_core::macro_box::is_macro_project(&self.settings);
        self.store_setting(path, value)?;
        // MAC-002: switching the project type regenerates the connections, which macro
        // projects make within pages only.
        if seized_core::macro_box::is_macro_project(&self.settings) != was_macro && self.can_edit()
        {
            self.update_connections(true)?;
        }
        if let Some(old) = before {
            let new = self.completion();
            if old.structures != new.structures || old.inheritance != new.inheritance {
                let p = self.project.as_mut().ok_or("no project is open")?;
                let changes =
                    seized_core::device_structure::restructure(&p.session.doc, &old, &new);
                let n = changes.len();
                p.session
                    .commit_permanent(changes)
                    .map_err(|e| e.to_string())?;
                self.status = format!("Device tags re-derived ({n} change(s))");
            }
        }
        Ok(())
    }

    fn store_setting(&mut self, path: &str, value: Value) -> Result<(), String> {
        // UI-045: one user at a time changes the project's settings.
        if self.settings.registry.get(path).map(|d| d.layer) == Some(Layer::Project) {
            self.lock_project()?;
        }
        if path.starts_with(STRUCTURE_SETTINGS) {
            let mut candidate = self.settings.clone();
            candidate
                .set(path, value.clone())
                .map_err(|e| e.to_string())?;
            self.check_structure(&candidate)?;
        }
        self.settings.set(path, value).map_err(|e| e.to_string())?;
        let layer = self.settings.registry.get(path).map(|d| d.layer);
        self.persist_settings(layer == Some(Layer::Project))
    }

    /// Writes the changed settings to their stores (the project's database with `project`,
    /// else the setting files) and applies them to the program.
    pub(crate) fn persist_settings(&mut self, project: bool) -> Result<(), String> {
        if project {
            let p = self.project.as_ref().ok_or("no project is open")?;
            if p.is_read_only() {
                return Err("the project is open read-only".into());
            }
            let mut db = ProjectDb::open(&p.db_path(), false).map_err(|e| e.to_string())?;
            settings_store::save_project_layer(&mut self.settings, &mut db, self.env.now())
                .map_err(|e| e.to_string())?;
        } else {
            settings_store::save_file_layers(&mut self.settings, &self.config, self.env.as_ref())
                .map_err(|e| e.to_string())?;
        }
        self.apply_settings();
        Ok(())
    }

    /// Refuses `candidate` settings whose page structure is invalid or would give pages the
    /// same name (PRJ-027).
    pub(crate) fn check_structure(&self, candidate: &Settings) -> Result<(), String> {
        let new = PageStructure::from_settings(candidate)?;
        if let Some(s) = self.session()
            && let Err(clashes) = page::check_structure_change(&s.doc, &self.page_structure, &new)
        {
            return Err(format!(
                "Pages would get the same name; rename them first:\n{}",
                clashes.join("\n")
            ));
        }
        Ok(())
    }

    /// Imports a settings file (UI-044) and saves the affected layers.
    /// With `backup`, the current values of the settings the file holds are written there
    /// first (HLIB-065); with `only`, no other settings of the file are taken.
    pub fn import_settings(
        &mut self,
        path: &Path,
        only: Option<&[&str]>,
        backup: Option<&Path>,
    ) -> Result<String, String> {
        let allow_project = self.can_edit();
        let location = self.rights_location();
        let layout = |s: &Settings| {
            (
                s.text("user.workspace.last"),
                s.text("user.workspace.flyouts"),
            )
        };
        let before = layout(&self.settings);
        let (n, rejected) =
            settings_store::import_into(&mut self.settings, path, allow_project, only, backup)
                .map_err(|e| e.to_string())?;
        self.keep_rights_location(location)?;
        // Else the panels as they stand now would replace the imported arrangement on exit.
        if layout(&self.settings) != before {
            self.load_last_layout();
        }
        settings_store::save_file_layers(&mut self.settings, &self.config, self.env.as_ref())
            .map_err(|e| e.to_string())?;
        if self.settings.is_dirty(Layer::Project)
            && let Some(p) = self.project.as_ref().filter(|p| !p.is_read_only())
        {
            let mut db = ProjectDb::open(&p.db_path(), false).map_err(|e| e.to_string())?;
            settings_store::save_project_layer(&mut self.settings, &mut db, self.env.now())
                .map_err(|e| e.to_string())?;
        }
        self.apply_settings();
        Ok(if rejected.is_empty() {
            format!("Imported {n} setting(s)")
        } else {
            format!("Imported {n} setting(s); skipped: {}", rejected.join("; "))
        })
    }

    /// The unit lengths are shown and typed in (mm or inch, user setting).
    pub fn length_unit(&self) -> &'static seized_core::units::Unit {
        use seized_core::units::UnitGroup;
        UnitGroup::Length
            .unit(&self.settings.text("user.display.length_unit"))
            .unwrap_or(UnitGroup::Length.base())
    }

    /// Formats a length in millimetres with the user's display unit and decimals (UI-050).
    pub fn fmt_length(&self, mm: f64) -> String {
        let unit = self.length_unit();
        let decimals = self.settings.int("user.display.decimals").clamp(0, 8) as usize;
        let number = format!("{:.decimals$}", unit.from_base(mm));
        self.display_format().with_unit(&number, unit.symbol)
    }

    /// Resets a setting or group to defaults and saves (UI-043).
    pub fn reset_settings(&mut self, prefix: &str) -> Result<(), String> {
        let location = self.rights_location();
        self.settings.reset(prefix);
        self.keep_rights_location(location)?;
        // HPRJ-030: resetting the user's settings deletes their bookmarks.
        if crate::harness_bookmarks_ui::BOOKMARKS_PATH.starts_with(prefix) {
            self.harness_bookmarks = None;
            seized_store::harness_bookmarks::delete(&self.config, &self.env.user())?;
        }
        settings_store::save_file_layers(&mut self.settings, &self.config, self.env.as_ref())
            .map_err(|e| e.to_string())?;
        if self.settings.is_dirty(Layer::Project)
            && let Some(p) = self.project.as_ref().filter(|p| !p.is_read_only())
        {
            let mut db = ProjectDb::open(&p.db_path(), false).map_err(|e| e.to_string())?;
            settings_store::save_project_layer(&mut self.settings, &mut db, self.env.now())
                .map_err(|e| e.to_string())?;
        }
        self.apply_settings();
        Ok(())
    }

    pub fn session(&self) -> Option<&Session> {
        self.project.as_ref().map(|p| &p.session)
    }

    pub fn has_project(&self) -> bool {
        self.project.is_some()
    }

    /// Whether the project may be changed: open for writing and not write-protected by its
    /// completion (ADR-0090).
    pub fn can_edit(&self) -> bool {
        // ADR-0117: editing needs the right to edit project data.
        self.rights.allows(seized_core::rights::EDIT_PROJECT)
            && !self.window_locked
            && self.project.as_ref().is_some_and(|p| {
                !p.is_read_only() && !seized_core::revision::is_protected(&p.session.doc)
            })
    }

    pub fn source_lang(&self) -> Lang {
        Lang::new(self.settings.text("project.language.source"))
    }

    /// `text` as typed in a dialog: a multilingual text in the source language, trimmed;
    /// empty when nothing was typed.
    pub fn source_text(&self, text: &str) -> seized_core::value::MlText {
        if text.trim().is_empty() {
            seized_core::value::MlText::default()
        } else {
            seized_core::value::MlText::single(self.source_lang(), text.trim())
        }
    }

    /// How values are shown: display languages and the project's date, time and number
    /// format (PRJ-015).
    /// What completes displayed DTs in the current project (ADR-0021).
    pub fn completion(&self) -> seized_core::device_tag::Completion {
        seized_core::device_tag::Completion::new(self.page_structure.syntax.clone(), &self.settings)
    }

    /// What computing derived properties needs (ADR-0031); `None` without a project. Names
    /// output in a language without dialogs take the alternative language (EDT-052).
    pub fn derived(&self) -> Option<seized_core::derived::Context<'_>> {
        self.derived_in(self.lang.clone())
    }

    /// [`Self::derived`] with values written in language `lang` (RPT-044: the export's
    /// output language).
    pub fn derived_in(
        &self,
        lang: seized_core::value::Lang,
    ) -> Option<seized_core::derived::Context<'_>> {
        let sess = self.session()?;
        Some(self.derived_of(&sess.doc, lang))
    }

    /// [`Self::derived_in`] reading `doc` with the open project's settings and properties
    /// (RPT-034: a report project reads its source project's data its own way).
    pub fn derived_of<'a>(
        &'a self,
        doc: &'a seized_core::object::Document,
        lang: seized_core::value::Lang,
    ) -> seized_core::derived::Context<'a> {
        let alt = self.settings.text("user.gui.alt_language");
        let fmt = seized_core::value::DisplayFormat::from_settings(&self.settings, lang);
        let ctx = seized_core::derived::Context::new(doc, &self.settings, fmt).with_translate(
            Box::new(move |lang: &str, english: &str| {
                let lang = if crate::i18n::I18n::is_available(lang) {
                    lang
                } else {
                    &alt
                };
                crate::i18n::translate(lang, english)
            }),
        );
        match self.session() {
            Some(s) => ctx.with_registry(&s.registry),
            None => ctx,
        }
    }

    pub fn display_format(&self) -> seized_core::value::DisplayFormat {
        seized_core::value::DisplayFormat::from_settings(&self.settings, self.lang.clone())
    }

    /// How values of the harness library are shown and typed: in the library's units
    /// (HLIB-071, HPRT-005), all else as [`AppState::display_format`].
    pub fn library_format(&self) -> seized_core::value::DisplayFormat {
        seized_core::value::DisplayFormat {
            units: seized_core::harness_unit_prefs::library(&self.settings),
            ..self.display_format()
        }
    }

    /// The name written to Creator and Last editor (PRJ-057): the sign-in name, or with
    /// "Use sign-in name for changes" off, the user code (else the name).
    pub fn editor(&self) -> String {
        if self.settings.bool("user.identity.use_sign_in") {
            return self.env.user();
        }
        let code = self.settings.text("user.identity.code");
        let name = self.settings.text("user.identity.name");
        [code.trim(), name.trim()]
            .into_iter()
            .find(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| self.env.user())
    }

    /// This session as other users see it in the project's user list (PRJ-038).
    fn presence(&self, mode: OpenMode) -> Presence {
        let s = &self.settings;
        Presence {
            sign_in: self.env.user(),
            name: s.text("user.identity.name"),
            phone: s.text("user.identity.phone"),
            email: s.text("user.identity.email"),
            computer: self.env.host(),
            mode,
        }
    }

    /// The sessions that have the open project open, this one included (PRJ-038).
    pub fn project_users(&self) -> Result<Vec<Presence>, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        project_file::present_users(&p.path).map_err(|e| e.to_string())
    }

    /// Creates a project from a basic project (PRJ-006) and remembers the basic project for
    /// the next time.
    pub fn create_project_from_basic(
        &mut self,
        dir: &Path,
        name: &str,
        basic: &Path,
        options: &seized_store::basic_project::CreateOptions,
    ) -> Result<(), String> {
        let p = seized_store::basic_project::create_project(
            dir,
            name,
            basic,
            options,
            self.env.as_ref(),
        )
        .map_err(|e| e.to_string())?;
        self.status = format!(
            "Created project {} from {}",
            p.path.display(),
            basic.display()
        );
        let mut recent = self.recent_basic_projects();
        recent.retain(|r| r != basic);
        recent.insert(0, basic.to_path_buf());
        recent.truncate(RECENT_BASIC_PROJECTS);
        let text = recent
            .iter()
            .map(|r| r.display().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        if let Err(e) = self.set_setting("user.templates.recent", Value::Text(text)) {
            self.report_error(format!("Saving the recent basic projects failed: {e}"));
        }
        self.set_project(p);
        Ok(())
    }

    /// The last basic projects used (most recent first) that still exist (PRJ-006).
    pub fn recent_basic_projects(&self) -> Vec<PathBuf> {
        self.settings
            .text("user.templates.recent")
            .lines()
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .collect()
    }

    /// Saves the open project as a basic project (PRJ-008).
    pub fn save_basic_project(&mut self, target: &Path) -> Result<(), String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        seized_store::basic_project::save(p, target, &self.project_path_vars())
            .map_err(|e| e.to_string())?;
        self.status = format!("Saved basic project {}", target.display());
        Ok(())
    }

    pub fn create_project(&mut self, dir: &Path, name: &str) -> Result<(), String> {
        let creator = self.editor();
        let p = project_file::create_as(dir, name, &creator, self.env.as_ref())
            .map_err(|e| e.to_string())?;
        self.status = format!("Created project {}", p.path.display());
        self.set_project(p);
        Ok(())
    }

    /// Loads the recent and pinned lists from the user settings.
    pub fn load_recent(&mut self) {
        self.recent = crate::recent::Recent::parse(
            &self.settings.text("user.recent.projects"),
            &self.settings.text("user.recent.pinned"),
        );
        self.recent.prune_missing();
    }

    pub(crate) fn save_recent(&mut self) {
        let entries = self.recent.entries_text();
        let pinned = self.recent.pinned_text();
        for (path, value) in [
            ("user.recent.projects", entries),
            ("user.recent.pinned", pinned),
        ] {
            if self.settings.text(path) != value
                && let Err(e) = self.set_setting(path, Value::Text(value))
            {
                self.report_error(format!("Saving the recent projects failed: {e}"));
            }
        }
    }

    /// Pages currently open in the graphical editor.
    pub fn open_pages(&self) -> Vec<ObjectId> {
        dock::page_tabs(&self.dock)
    }

    /// Opens a page in its own editor tab and makes it current (PAGE-015). An external
    /// document page opens its file in the program the system associates with it (PAGE-011).
    pub fn open_page(&mut self, id: ObjectId) {
        // RPT-032: a report page may be updated as it opens.
        let id = self.updated_on_open(id);
        let Some(page) = self.session().and_then(|s| s.doc.get(id)).map(PageRef) else {
            return;
        };
        if page.page_type() == PageType::External {
            let reference = page.0.text(page::EXTERNAL_DOCUMENT_KEY).to_string();
            if let Some(p) = &self.project {
                let file = seized_store::documents::resolve(
                    &p.path,
                    &reference,
                    &self.project_path_vars(),
                );
                self.launch = Some(file_url(&file));
            }
            self.focus_page(id);
            return;
        }
        if self.base_point.is_some_and(|(page, _)| page != id) {
            self.base_point = None;
        }
        let first_open = !dock::page_tabs(&self.dock).contains(&id);
        dock::open_editor_tab(&mut self.dock, crate::dock::Tab::Page(id));
        self.focus_page(id);
        // P3D-052: a page with an out-of-date model view says so as it opens.
        self.model_view_notice(id);
        if first_open {
            self.lock_opened_page(id, "page");
        }
        if first_open {
            crate::panels::sync_canvas(self);
            self.canvas.request_fit();
            self.fire_event(crate::scripting::PAGE_OPENED);
        }
    }

    /// Opens a page in a window of its own (UI-016): in the main working window when one is
    /// designated, else in a new undocked editor. External document pages open their file.
    pub fn open_in_new_window(&mut self, id: ObjectId) {
        let Some(page) = self.session().and_then(|s| s.doc.get(id)).map(PageRef) else {
            return;
        };
        if page.page_type() == PageType::External {
            self.open_page(id);
            return;
        }
        let first_open = !dock::page_tabs(&self.dock).contains(&id);
        dock::open_in_window(&mut self.dock, id, self.main_window);
        self.focus_page(id);
        if first_open {
            self.lock_opened_page(id, "page");
        }
        if first_open {
            crate::panels::sync_canvas(self);
            self.canvas.request_fit();
        }
    }

    /// Makes a page current (keeps a multi-selection that contains it).
    pub fn focus_page(&mut self, id: ObjectId) {
        if !self.extra_selection.contains(&id) {
            self.extra_selection.clear();
        }
        self.selected_page = Some(id);
        self.last_focused_tab = Some(id);
    }

    /// Opens the next (`step = 1`) or previous (`-1`) page in output order (PAGE-015),
    /// skipping pages the page filter hides (PAGE-010). Stays put at either end.
    pub fn step_page(&mut self, step: i64) -> Result<(), String> {
        let index = self.page_index().ok_or("no project is open")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let all = index.order();
        if all.is_empty() {
            return Err("the project has no pages".into());
        }
        let mut at = self
            .selected_page
            .and_then(|id| index.position(id))
            .map(|i| i as i64)
            .unwrap_or(-step);
        loop {
            at += step;
            if at < 0 || at >= all.len() as i64 {
                return Ok(());
            }
            let id = all[at as usize];
            // External documents cannot be reached by paging (PAGE-011).
            if doc.get(id).is_some_and(|o| {
                self.page_visible(o) && PageRef(o).page_type() != PageType::External
            }) {
                self.open_page(id);
                return Ok(());
            }
        }
    }

    /// Asks for confirmation before deleting the selected pages (PAGE-014). Every delete
    /// path (menu, navigator, project node) goes through this dialog.
    pub fn confirm_delete_pages(&mut self, ids: Vec<ObjectId>) {
        if !ids.is_empty() {
            self.dialog = Some(Dialog::ConfirmDeletePages { ids });
        }
    }

    /// Deletes the given pages as one undoable step (PAGE-014).
    pub fn delete_pages(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        if ids.is_empty() {
            return Err("no page selected".into());
        }
        // The page that becomes current: the first remaining page after the first deleted
        // one, else the last remaining page. Linear, as "delete all pages" may delete 20,000.
        let next = {
            let index = self.page_index().ok_or("no project is open")?;
            let doomed: HashSet<ObjectId> = ids.iter().copied().collect();
            let from = index.position(ids[0]).map_or(0, |i| i + 1);
            let order = index.order();
            order[from.min(order.len())..]
                .iter()
                .chain(order.iter().rev())
                .copied()
                .find(|id| !doomed.contains(id))
        };
        let p = self.project.as_mut().ok_or("no project is open")?;
        let changes = page::delete_pages(&p.session.doc, ids).map_err(|e| e.to_string())?;
        let gone: Vec<ObjectId> = changes
            .iter()
            .filter(|c| matches!(c, seized_core::command::Change::Remove(_)))
            .map(seized_core::command::Change::target)
            .collect();
        let edit = seized_core::command::Edit {
            system: seized_core::segment_graphics::promote(&p.session.doc, &gone),
            user: changes,
        };
        p.session
            .commit_edit(&format!("Delete {} page(s)", ids.len()), edit)
            .map_err(|e| e.to_string())?;
        self.extra_selection.clear();
        self.selected_page = next;
        self.status = format!("Deleted {} page(s)", ids.len());
        Ok(())
    }

    /// Objects shown in the property overview: the explicit multi-selection, or the page.
    pub fn selection(&self) -> Vec<ObjectId> {
        if self.extra_selection.is_empty() {
            self.selected_page.into_iter().collect()
        } else {
            self.extra_selection.iter().copied().collect()
        }
    }

    /// Whether an object is part of [`AppState::selection`], without building it.
    pub fn is_selected(&self, id: ObjectId) -> bool {
        if self.extra_selection.is_empty() {
            self.selected_page == Some(id)
        } else {
            self.extra_selection.contains(&id)
        }
    }

    /// Number of selected objects, without building the selection.
    pub fn selection_len(&self) -> usize {
        if self.extra_selection.is_empty() {
            usize::from(self.selected_page.is_some())
        } else {
            self.extra_selection.len()
        }
    }

    /// The remembered layout of a table (defaults for a table not arranged yet).
    pub fn table_memory(&self, id: &str) -> crate::table::TableMemory {
        self.tables.get(id).cloned().unwrap_or_default()
    }

    /// Stores a table's layout in the user settings ("dialog memory", UI-031).
    pub fn set_table_memory(&mut self, id: &str, memory: crate::table::TableMemory) {
        let mut all = self.tables.clone();
        all.insert(id.to_string(), memory);
        let text = crate::table::memory_text(&all);
        if let Err(e) = self.set_setting("user.tables", Value::Text(text)) {
            self.report_error(format!("Saving the table layout failed: {e}"));
        }
    }

    /// Pages of the open project in page order. Sorting all pages is far too slow to repeat
    /// every frame (PAGE-001), so the index is rebuilt only when the document's revision
    /// changed since the last call.
    pub fn page_index(&self) -> Option<Rc<PageIndex>> {
        let doc = &self.session()?.doc;
        let mut cache = self.page_index.borrow_mut();
        if cache
            .as_ref()
            .is_none_or(|i| i.revision() != doc.revision() || i.structure() != &self.page_structure)
        {
            *cache = Some(Rc::new(PageIndex::build(doc, &self.page_structure)));
        }
        cache.clone()
    }

    /// Sets a property on several objects as one undoable step (UI-021). Page identity
    /// properties are validated by the page rules; pages get modification stamps.
    pub fn set_property(
        &mut self,
        ids: &[ObjectId],
        key: &str,
        slot: u16,
        value: Option<Value>,
    ) -> Result<(), String> {
        let user = self.editor();
        let now = self.env.now();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let mut edit = seized_core::command::Edit::default();
        for id in ids {
            let obj = p.session.doc.get(*id).ok_or("object no longer exists")?;
            if obj.class == seized_core::props::class::PAGE {
                // Validate each page against the document including earlier pages' edits
                // would need a scratch copy; identity edits are applied one page at a time.
                let e = page::set_page_property(
                    &p.session.doc,
                    *id,
                    key,
                    slot,
                    value.clone(),
                    &user,
                    now,
                    &self.page_structure,
                )
                .map_err(|e| e.to_string())?;
                edit.user.extend(e.user);
                edit.system.extend(e.system);
            } else {
                // CAB-002: a point going Individual passes the cable DT it gave on.
                if key == seized_core::cable::ASSOCIATION_KEY
                    && value.as_ref().and_then(Value::as_int)
                        == Some(seized_core::cable::ASSOCIATION_INDIVIDUAL)
                {
                    edit.system
                        .extend(seized_core::cable::release_dt(&p.session.doc, obj));
                }
                edit.user.push(seized_core::command::Change::SetProp {
                    id: *id,
                    key: key.into(),
                    slot,
                    value: value.clone(),
                });
            }
        }
        if ids.len() > 1 && page::is_identity_key(key) {
            return Err("page names and structure must be changed one page at a time".into());
        }
        let name = p
            .session
            .registry
            .get(
                &p.session
                    .doc
                    .get(ids[0])
                    .map(|o| o.class.clone())
                    .unwrap_or_default(),
                key,
            )
            .map(|d| d.name.clone())
            .unwrap_or_else(|| key.to_string());
        p.session
            .commit_edit(&format!("Change {name}"), edit)
            .map_err(|e| e.to_string())?;
        self.status = format!("Changed {name}");
        Ok(())
    }

    /// Takes the page structure from the settings; invalid settings (only possible through
    /// an imported or hand-edited file) keep the previous structure.
    fn load_page_structure(&mut self) {
        match PageStructure::from_settings(&self.settings) {
            Ok(st) => self.page_structure = st,
            Err(e) => self.report_error(format!("Page structure: {e}")),
        }
    }

    /// Gives the project the page structure of a scheme (PRJ-026); refused if page names
    /// would clash (PRJ-027).
    pub fn set_page_scheme(&mut self, name: &str, scheme: &PageScheme) -> Result<(), String> {
        self.set_setting(
            "project.structure.page_blocks",
            Value::Text(scheme.to_text()),
        )?;
        self.set_setting("project.structure.page_scheme", Value::Text(name.into()))?;
        self.status = format!("Page structure: {name}");
        Ok(())
    }

    /// Gives the project device structures `new` (PRJ-026, ADR-0023): every function's DT
    /// follows, keeping what components show, permanently (the undo history is cleared, as
    /// the settings it would leave behind are not undone; see [`Self::set_setting`]).
    pub fn set_device_structures(
        &mut self,
        new: &seized_core::device_structure::DeviceStructures,
    ) -> Result<(), String> {
        use seized_core::device_structure::DeviceCategory;
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let old = self.completion().structures;
        for c in DeviceCategory::ALL {
            if old.of(c) != new.of(c) {
                self.set_setting(c.setting(), Value::Text(new.of(c).to_text()))?;
            }
            if let Some(key) = c.superior_setting()
                && old.superior(c) != new.superior(c)
            {
                self.set_setting(key, Value::Bool(new.superior(c)))?;
            }
        }
        Ok(())
    }

    /// Saves a scheme group: user schemes to the user's file, project schemes into the
    /// project.
    pub fn save_scheme_set(&self, set: &SchemeSet) -> Result<(), String> {
        let user = self.env.user();
        seized_store::scheme_store::save_user(set, &self.config, &user)
            .map_err(|e| e.to_string())?;
        // With several projects open, the filter sets hold no project schemes (UI-023):
        // writing them would erase the project's.
        let hidden = self.target_schemes || !self.others.is_empty() && is_filter_group(&set.group);
        if let Some(p) = self.project.as_ref().filter(|p| !p.is_read_only())
            && !hidden
        {
            let mut db = ProjectDb::open(&p.db_path(), false).map_err(|e| e.to_string())?;
            seized_store::scheme_store::save_project(set, &mut db, self.env.now())
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Saves property configurations into the project (they are project-specific, UI-035).
    pub fn save_prop_schemes(&mut self) -> Result<(), String> {
        let p = self
            .project
            .as_ref()
            .ok_or("open a project to save property configurations")?;
        if p.is_read_only() {
            return Err("the project is open read-only".into());
        }
        let mut db = ProjectDb::open(&p.db_path(), false).map_err(|e| e.to_string())?;
        seized_store::scheme_store::save_project(&self.prop_schemes, &mut db, self.env.now())
            .map_err(|e| e.to_string())
    }

    /// Pins or unpins a project in the Open view (PRJ-009).
    pub fn toggle_pin(&mut self, path: &Path) -> Result<bool, String> {
        let max = self.settings.int("user.gui.recent_count").max(0) as usize;
        let pinned = self.recent.toggle_pin(path, max)?;
        self.save_recent();
        Ok(pinned)
    }

    /// Opens a project; asks for confirmation first if it lies in a sync folder (SYS-006).
    pub fn open_project(&mut self, path: &Path, mode: OpenMode) -> Result<(), String> {
        // NEWS-022: a project of an older version is upgraded only when confirmed.
        if Self::project_needs_upgrade(path)? {
            self.dialog = Some(Dialog::ConfirmUpgrade {
                path: path.to_path_buf(),
                mode,
            });
            return Ok(());
        }
        if let Some(message) = settings_store::sync_folder_warning(path) {
            self.dialog = Some(Dialog::ConfirmOpen {
                path: path.to_path_buf(),
                mode,
                message,
            });
            return Ok(());
        }
        self.open_project_confirmed(path, mode)
    }

    /// Whether project `path` has an older database (NEWS-022).
    pub fn project_needs_upgrade(path: &Path) -> Result<bool, String> {
        let db = project_file::db_path_of(path).map_err(|e| e.to_string())?;
        if !db.is_file() {
            // Not a project database at all: opening reports it.
            return Ok(false);
        }
        let version = seized_store::ProjectDb::schema_version_at(&db)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(version < seized_store::SCHEMA_VERSION)
    }

    /// Import of an older project confirmed (NEWS-022): its old database kept beside it, the
    /// database upgraded, the project opened.
    pub fn open_upgraded_project(&mut self, path: &Path, mode: OpenMode) -> Result<(), String> {
        self.upgrade_project(path, false)?;
        self.open_project(path, mode)
    }

    /// Opens a project beside the open ones and makes it current. A project already open is
    /// closed first, so our own lock does not block reopening it in another mode.
    pub fn open_project_confirmed(&mut self, path: &Path, mode: OpenMode) -> Result<(), String> {
        // NEWS-022: opening would upgrade an older project without a back-up.
        if Self::project_needs_upgrade(path)? {
            return Err(format!(
                "{}: {}",
                path.display(),
                self.i18n
                    .tr("The project was made by an older version and has to be imported first")
            ));
        }
        let from = std::time::Instant::now();
        self.close_path(path);
        // A completed or filed-off project opens read-only (PDAT-051, PRJ-048).
        let p = match project_file::open(path, mode, self.env.as_ref()) {
            Err(project_file::ProjectError::NotOpenable(
                s @ (project_file::ProjectState::Completed | project_file::ProjectState::FiledOff),
            )) => {
                self.status = self
                    .i18n
                    .tr(if s == project_file::ProjectState::FiledOff {
                        "The project is filed off for external editing and opened read-only"
                    } else {
                        "The project is completed and opened read-only"
                    })
                    .to_string();
                project_file::open(path, OpenMode::ReadOnly, self.env.as_ref())
            }
            other => other,
        }
        .map_err(|e| e.to_string())?;
        // A copy with the same objects (a restored backup next to its original) would make
        // object ids ambiguous between the two.
        if let Some(twin) = self
            .open_projects()
            .find(|o| o.file.project_id == p.file.project_id)
        {
            return Err(format!(
                "{} is the same project as the open {}; close that one first",
                p.path.display(),
                twin.path.display()
            ));
        }
        self.status = format!(
            "Opened {}{}",
            p.path.display(),
            if p.is_read_only() { " (read-only)" } else { "" }
        );
        self.set_project(p);
        self.usage.took("project.open", from.elapsed());
        Ok(())
    }

    /// Loads the open project's settings and schemes (on open, and after project data was
    /// synchronized into it, PRJ-013).
    pub(crate) fn load_project_data(&mut self, db_path: &Path) {
        let rejected = match ProjectDb::open(db_path, true) {
            Ok(db) => settings_store::load_project_layer(&mut self.settings, &db),
            Err(e) => vec![e.to_string()],
        };
        if !rejected.is_empty() {
            self.status = format!("Project settings ignored: {}", rejected.join(", "));
        }
        self.prop_schemes = default_prop_schemes();
        self.page_schemes = default_page_schemes();
        self.device_schemes = default_device_schemes();
        self.preselections = crate::parts_editor::default_preselections();
        self.check_schemes = seized_core::check::default_schemes();
        self.page_filter = crate::filter_ui::FilterChoice::new("filter.pages");
        self.identifier_filter = crate::filter_ui::FilterChoice::new("filter.identifiers");
        self.function_filter = crate::filter_ui::FilterChoice::new(FUNCTION_FILTERS);
        self.nav_filters = nav_filters();
        if let Ok(db) = ProjectDb::open(db_path, true) {
            let user = self.env.user();
            let mut warnings = Vec::new();
            for set in [
                &mut self.prop_schemes,
                &mut self.page_schemes,
                &mut self.device_schemes,
                &mut self.preselections,
                &mut self.check_schemes,
                &mut self.page_filter.schemes,
                &mut self.identifier_filter.schemes,
                &mut self.function_filter.schemes,
            ]
            .into_iter()
            .chain(self.nav_filters.values_mut().map(|c| &mut c.schemes))
            {
                warnings.extend(seized_store::scheme_store::load(
                    set,
                    &self.config,
                    &user,
                    Some(&db),
                ));
            }
            for w in warnings {
                self.report_error(w);
            }
        }
        // UI-023: with several projects open, project-specific filters are unavailable.
        if !self.others.is_empty() {
            for choice in [
                &mut self.page_filter,
                &mut self.identifier_filter,
                &mut self.function_filter,
            ]
            .into_iter()
            .chain(self.nav_filters.values_mut())
            {
                for scheme in choice.schemes.of_origin(SchemeOrigin::Project) {
                    let _ = choice.schemes.delete(&scheme.name);
                }
            }
        }
        // The page structure must be known before the first page is looked up.
        self.load_page_structure();
        // The page filter used last (PAGE-010); one that no longer exists is dropped.
        let last = self.settings.text("user.filter.pages");
        if !last.is_empty() && self.page_filter.activate(Some(&last)).is_err() {
            self.page_filter.active = None;
        }
    }

    /// Makes a newly opened or created project current; the current one stays open.
    fn set_project(&mut self, p: OpenProject) {
        self.open_project_as(p, true);
        self.note_project();
        self.fire_event(crate::scripting::PROJECT_OPENED);
    }

    /// Opens the symbol editor's editing project: like any project, but not one to list
    /// among the recent ones (ADR-0027).
    pub(crate) fn open_project_quietly(&mut self, p: OpenProject) {
        self.open_project_as(p, false);
    }

    fn open_project_as(&mut self, mut p: OpenProject, remember: bool) {
        // ADR-0090: deletion markers name who deleted.
        p.session.author = self.editor();
        self.stash_current();
        self.load_project_data(&p.db_path());
        // Missing from the user list is no reason to refuse the project (a read-only share
        // cannot take the entry), so a failure is only noted. Joined, the session shares the
        // project with others (ADR-0095) before it writes anything.
        let who = self.presence(p.mode);
        if let Err(e) = p.announce(&who) {
            self.status = format!("Not listed as a user of the project: {e}");
        } else if let Err(e) = crate::multi_user_ui::join(&mut p, &who) {
            self.report_error(format!("Sharing the project with other users failed: {e}"));
        }
        // Pages of projects made before the identifier tables existed (T1.13) bring their
        // values into the tables; the history is empty at this point, so nothing is lost by
        // making it permanent.
        if !p.is_read_only() {
            let changes = seized_core::identifier_db::register_used(&p.session.doc, p.root);
            if let Err(e) = p.session.commit_permanent(changes) {
                self.report_error(format!("Registering structure identifiers failed: {e}"));
            }
        }
        self.selected_page = page::pages(&p.session.doc, &self.page_structure)
            .first()
            .map(PageRef::id);
        if remember {
            let max = self.settings.int("user.gui.recent_count").max(0) as usize;
            self.recent.opened(&p.path, p.mode, self.env.now(), max);
        }
        self.project = Some(p);
        self.load_checkpoints();
        if remember {
            self.save_recent();
        }
        // PRJ-076: a project with working sections on asks for the user's section.
        self.update_section_scope();
        if self
            .settings
            .bool(seized_core::working_section::ACTIVE_SETTING)
            && self.dialog.is_none()
        {
            self.dialog = Some(Dialog::WorkingSections(Box::new(
                self.sections_dialog(false),
            )));
        }
        if let Some(id) = self.selected_page {
            self.open_page(id);
        }
        self.canvas.request_fit();
        self.apply_settings();
        // The symbol editor's own editing project is never synchronized.
        if remember {
            self.synchronize_master_data_on_open();
            // PRE-005: the built-in segment definitions, once, opened writable.
            self.ensure_segment_definitions();
        }
    }

    /// Drops the cached page order and page content (another document may have the same
    /// revision).
    pub(crate) fn reset_page_index(&mut self) {
        *self.page_index.borrow_mut() = None;
        self.content_cache.borrow_mut().clear();
    }

    /// Next free page name in the given structure (simple numbering; refined in T1.16).
    pub fn suggest_page_name(&self, structure: &[(Block, String)]) -> String {
        let Some(s) = self.session() else {
            return "1".into();
        };
        // A subpage on the current page continues its series (PAGE-005).
        let current = self
            .selected_page
            .and_then(|id| s.doc.get(id))
            .map(|o| PageRef(o).name());
        let style = self.subpage_style();
        page::suggest_name(&s.doc, structure, current, style, &self.page_structure)
    }

    /// How the project names subpages (PAGE-005).
    pub fn subpage_style(&self) -> page::SubpageStyle {
        page::SubpageStyle::from_key(&self.settings.text("project.page.subpage_mode"))
            .unwrap_or_default()
    }

    /// Grid of a new page (PAGE-024): that of the selected page if it has the same type,
    /// else the project's default for the type's group.
    pub(crate) fn new_page_grid(&self, page_type: PageType) -> f64 {
        let selected = self
            .selected_page
            .and_then(|id| self.session()?.doc.get(id))
            .map(PageRef)
            .filter(|p| p.page_type() == page_type);
        if let Some(p) = selected {
            return p.grid_mm();
        }
        let key = match page_type.grid_group() {
            page::GridGroup::Electrical => "project.page.grid_electrical",
            page::GridGroup::Fluid => "project.page.grid_fluid",
            page::GridGroup::Pid => "project.page.grid_pid",
            page::GridGroup::Other => "project.page.grid_other",
        };
        self.settings.dec(key)
    }

    /// The identifying and describing structure identifiers of a page (or empty values), in
    /// the order of the project's page structure.
    pub fn structure_of(&self, obj: Option<&seized_core::object::Object>) -> Vec<(Block, String)> {
        self.page_structure
            .shown
            .iter()
            .map(|(b, _)| {
                (
                    *b,
                    obj.map(|o| o.text(b.key()).to_string()).unwrap_or_default(),
                )
            })
            .collect()
    }

    /// New-page dialog pre-filled from the selected page's structure (PAGE-012).
    pub fn new_page_dialog(&self, page_type: PageType) -> Dialog {
        let structure = self.structure_of(
            self.selected_page
                .and_then(|id| self.session()?.doc.get(id)),
        );
        Dialog::NewPage {
            name: self.suggest_page_name(&structure),
            page_type,
            description: String::new(),
            structure,
            document: String::new(),
            store_document: true,
            error: None,
        }
    }

    /// Page-properties dialog for the current selection (PAGE-013).
    pub fn page_properties_dialog(&self) -> Option<Dialog> {
        self.page_properties_for(self.selection())
    }

    /// Page-properties dialog for pages `ids`; other objects among them are left out.
    pub fn page_properties_for(&self, ids: Vec<ObjectId>) -> Option<Dialog> {
        let ids: Vec<ObjectId> = ids
            .into_iter()
            .filter(|id| {
                self.session()
                    .and_then(|s| s.doc.get(*id))
                    .is_some_and(|o| o.class == seized_core::props::class::PAGE)
            })
            .collect();
        let first = self.session()?.doc.get(*ids.first()?)?;
        let p = PageRef(first);
        let common = |key: &str| {
            let v = first.text(key).to_string();
            let same = ids.iter().all(|id| {
                self.session()
                    .and_then(|s| s.doc.get(*id))
                    .is_some_and(|o| o.text(key) == v)
            });
            if same { v } else { String::new() }
        };
        Some(Dialog::PageProperties {
            name: p.name().to_string(),
            page_type: p.page_type(),
            description: if ids.len() == 1 {
                p.description(&self.lang, &self.source_lang()).to_string()
            } else {
                String::new()
            },
            plot_frame: common("plot_frame_name"),
            form: common("form_name"),
            structure: self.structure_of(Some(first)),
            ids,
            error: None,
        })
    }

    /// Applies the page-properties dialog as one undoable step. Empty fields on a
    /// multi-selection mean "leave unchanged".
    #[allow(clippy::too_many_arguments)]
    pub fn apply_page_properties(
        &mut self,
        ids: &[ObjectId],
        name: &str,
        page_type: PageType,
        description: &str,
        plot_frame: &str,
        form: &str,
        structure: &[(Block, String)],
    ) -> Result<(), String> {
        let user = self.editor();
        let now = self.env.now();
        let lang = self.lang.clone();
        let single = ids.len() == 1;
        let adopted = self.adopt_plot_frame(plot_frame)?;
        let st = &self.page_structure;
        let p = self.project.as_mut().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let mut edit = seized_core::command::Edit::default();
        edit.user.extend(adopted);
        let mut add = |e: seized_core::command::Edit| {
            edit.user.extend(e.user);
            if edit.system.is_empty() {
                edit.system = e.system;
            }
        };
        for &id in ids {
            let obj = doc.get(id).ok_or("page no longer exists")?;
            if single {
                let mut values: Vec<(&str, String)> = structure
                    .iter()
                    .map(|(b, v)| (b.key(), v.clone()))
                    .collect();
                values.push(("page_name", name.to_string()));
                add(page::set_page_identity(doc, id, &values, &user, now, st)
                    .map_err(|e| e.to_string())?);
            }
            let mut set = |key: &str, value: Option<Value>| -> Result<(), String> {
                if obj.get(key) == value.as_ref() {
                    return Ok(());
                }
                add(
                    page::set_page_property(doc, id, key, 0, value, &user, now, st)
                        .map_err(|e| e.to_string())?,
                );
                Ok(())
            };
            if PageRef(obj).page_type() != page_type {
                set("page_type", Some(Value::Text(page_type.key().into())))?;
            }
            for (key, text) in [("plot_frame_name", plot_frame), ("form_name", form)] {
                if single || !text.is_empty() {
                    set(
                        key,
                        (!text.is_empty()).then(|| Value::Text(text.to_string())),
                    )?;
                }
            }
            if single || !description.is_empty() {
                let mut m = obj
                    .get("page_description")
                    .and_then(Value::as_ml)
                    .cloned()
                    .unwrap_or_default();
                m.set(lang.clone(), description);
                set(
                    "page_description",
                    (!m.is_empty()).then_some(Value::MlText(m)),
                )?;
            }
        }
        // Stamps for every edited page (the edit may also add structure identifiers).
        let stamped: std::collections::BTreeSet<ObjectId> = edit
            .user
            .iter()
            .map(seized_core::command::Change::target)
            .filter(|id| ids.contains(id))
            .collect();
        edit.system = stamped
            .into_iter()
            .flat_map(|id| page::touch(id, &user, now))
            .collect();
        let label = format!("Page properties ({} page(s))", ids.len());
        self.commit_page_structure_edit(&label, edit, ids)?;
        self.status = format!("Changed {} page(s)", ids.len());
        Ok(())
    }

    /// Commits `edit` of pages `pages`, which may change their structure identifiers: the
    /// components on them keep their displayed DTs, completed by the new identifiers, in the
    /// same step (ADR-0021, T3.13).
    pub(crate) fn commit_page_structure_edit(
        &mut self,
        label: &str,
        edit: seized_core::command::Edit,
        pages: &[ObjectId],
    ) -> Result<(), String> {
        let completion = self.completion();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let mut before = seized_core::adoption::Snapshot::default();
        for page in pages {
            before.extend(seized_core::adoption::snapshot(
                &p.session.doc,
                *page,
                &completion,
            ));
        }
        p.session
            .commit_edit_then(label, edit, |doc| {
                seized_core::adoption::refresh(doc, &before, &completion)
            })
            .map_err(|e| e.to_string())
    }

    /// Numbering dialog for the selected pages, suggesting the next free number (PAGE-020).
    pub fn number_pages_dialog(&self) -> Option<Dialog> {
        let ids = self.selection();
        if ids.is_empty() {
            return None;
        }
        Some(Dialog::NumberPages(NumberDialog {
            ids,
            opts: page::RenumberOptions::default(),
            preview: None,
            error: None,
        }))
    }

    /// Applies a collision-free numbering plan as one undoable step.
    pub fn apply_renumber(&mut self, rows: &[page::RenumberRow]) -> Result<(), String> {
        let user = self.editor();
        let now = self.env.now();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let edit = page::apply_renumber(rows, &user, now).map_err(|e| e.to_string())?;
        p.session
            .commit_edit(&format!("Number {} page(s)", rows.len()), edit)
            .map_err(|e| e.to_string())?;
        self.status = format!("Numbered {} page(s)", rows.len());
        Ok(())
    }

    /// Renames one page; the description is unchanged (PAGE-022).
    pub fn rename_page(&mut self, id: ObjectId, name: &str) -> Result<(), String> {
        let user = self.editor();
        let now = self.env.now();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let edit = page::rename_page(&p.session.doc, id, name, &user, now, &self.page_structure)
            .map_err(|e| e.to_string())?;
        p.session
            .commit_edit(&format!("Rename page to {}", name.trim()), edit)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Test/automation convenience: create a page in a function/location structure.
    pub fn create_page(
        &mut self,
        name: &str,
        page_type: PageType,
        description: &str,
        function: &str,
        location: &str,
    ) -> Result<ObjectId, String> {
        let mut structure = self.structure_of(None);
        for (k, v) in &mut structure {
            if *k == Block::FunctionDesignation {
                *v = function.to_string();
            }
            if *k == Block::LocationDesignation {
                *v = location.to_string();
            }
        }
        self.create_page_in(name, page_type, description, &structure)
    }

    /// Creates a page with the given structure identifiers and opens it (PAGE-012).
    pub fn create_page_in(
        &mut self,
        name: &str,
        page_type: PageType,
        description: &str,
        structure: &[(Block, String)],
    ) -> Result<ObjectId, String> {
        self.create_page_with(name, page_type, description, structure, None)
    }

    /// Creates an external document page for `file` (PAGE-011), first copying the file into
    /// the project's documents folder when `store` is set.
    pub fn create_document_page(
        &mut self,
        name: &str,
        description: &str,
        structure: &[(Block, String)],
        file: &Path,
        store: bool,
    ) -> Result<ObjectId, String> {
        // A reference written with path variables keeps them (PAGE-011); the file they
        // name now is what is checked and copied.
        let written = file.to_string_lossy().into_owned();
        let actual = PathBuf::from(self.project_path_vars().expand_reference(&written));
        let p = self.project.as_ref().ok_or("no project is open")?;
        if !actual.is_file() {
            return Err(format!("{} is not a file", actual.display()));
        }
        let reference = if store {
            FileRef::manual(
                seized_store::documents::store(&p.path, &actual).map_err(|e| e.to_string())?,
                written,
            )
        } else {
            // A file already in the documents folder is stored, its original unknown.
            let r = seized_store::documents::reference_for(&p.path, &actual);
            if seized_store::documents::is_stored(&r) {
                FileRef::manual(r, "")
            } else if written.contains("$(") {
                FileRef::referenced(written)
            } else {
                FileRef::referenced(r)
            }
        };
        self.create_page_with(
            name,
            PageType::External,
            description,
            structure,
            Some(reference),
        )
    }

    /// External document pages for dropped files (UI-022): in the selected page's
    /// structure, numbered on, files copied into the documents folder.
    pub fn insert_documents(&mut self, files: &[PathBuf]) -> Result<(), String> {
        let structure = self.structure_of(
            self.selected_page
                .and_then(|id| self.session()?.doc.get(id)),
        );
        for f in files {
            let name = self.suggest_page_name(&structure);
            let description = f
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.create_document_page(&name, &description, &structure, f, true)?;
        }
        Ok(())
    }

    pub(crate) fn create_page_with(
        &mut self,
        name: &str,
        page_type: PageType,
        description: &str,
        structure: &[(Block, String)],
        document: Option<FileRef>,
    ) -> Result<ObjectId, String> {
        let lang = self.lang.clone();
        let user = self.editor();
        let now = self.env.now();
        let grid = self.new_page_grid(page_type);
        let plot_frame = self.settings.text("project.page.plot_frame");
        let adopted = self.adopt_plot_frame(&plot_frame)?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        if !adopted.is_empty() {
            p.session
                .commit_system("Plot frame", adopted)
                .map_err(|e| e.to_string())?;
        }
        let spec = NewPage {
            name: name.into(),
            page_type,
            description: (!description.is_empty()).then(|| (lang, description.to_string())),
            structure: structure.to_vec(),
            grid_mm: Some(grid),
            plot_frame: Some(plot_frame),
            document,
            creator: user,
            now,
        };
        let (id, mut changes) =
            page::create_page(&p.session.doc, p.root, &spec, &self.page_structure)
                .map_err(|e| e.to_string())?;
        // PAGE-024: the new page is numbered where it lands.
        let paths =
            seized_core::plot_frame::PathOptions::from_settings(&p.session.doc, &self.settings);
        for c in &mut changes {
            if let seized_core::command::Change::Insert(o) = c
                && o.id == id
            {
                seized_core::plot_frame::designate_new(
                    &p.session.doc,
                    &self.page_structure,
                    &paths,
                    o,
                );
            }
        }
        p.session
            .commit_system(&format!("New page {}", name.trim()), changes)
            .map_err(|e| e.to_string())?;
        if paths.mode != seized_core::plot_frame::PathMode::Page
            && !seized_core::plot_frame::update(&p.session.doc, &self.page_structure, &paths, None)
                .is_empty()
        {
            self.paths_prompt = true;
        }
        // PAGE-012: the new page opens in the graphical editor; an external document is not
        // launched just because its page was made.
        if page_type == PageType::External {
            self.focus_page(id);
        } else {
            self.open_page(id);
        }
        self.status = format!("Created page {}", name.trim());
        Ok(id)
    }

    /// Update path designations (PRJ-007, MD-047): every page numbered by the current
    /// settings, as one undoable step. Returns how many pages changed.
    pub fn update_path_designations(&mut self) -> Result<usize, String> {
        let label = self.i18n.tr("Update path designations").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let paths =
            seized_core::plot_frame::PathOptions::from_settings(&p.session.doc, &self.settings);
        let changes =
            seized_core::plot_frame::update(&p.session.doc, &self.page_structure, &paths, None);
        // Two changes per page: first path and suffix.
        let n = changes.len() / 2;
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        self.status = format!("Updated the path designations of {n} page(s)");
        Ok(n)
    }

    /// What Undo and Redo act on: the harness library while a part's window covers the work
    /// area (HLIB-004), else the project.
    pub fn undo_session(&self) -> Option<&Session> {
        if self.library_part_open() {
            return self.harness_library.as_ref().map(|l| &l.db.session);
        }
        self.session().filter(|_| self.can_edit())
    }

    fn undo_session_mut(&mut self) -> Result<&mut Session, String> {
        if self.library_part_open() {
            let l = self.harness_library.as_mut();
            return Ok(&mut l.ok_or("Open a harness library first")?.db.session);
        }
        let p = self.project.as_mut().ok_or("no project is open")?;
        Ok(&mut p.session)
    }

    pub fn undo(&mut self, steps: usize) -> Result<(), String> {
        let s = self.undo_session_mut()?;
        let n = s.undo_many(steps).map_err(|e| e.to_string())?;
        self.status = format!("Undid {n} step(s)");
        self.fix_selection();
        Ok(())
    }

    pub fn redo(&mut self, steps: usize) -> Result<(), String> {
        let s = self.undo_session_mut()?;
        let n = s.redo_many(steps).map_err(|e| e.to_string())?;
        self.status = format!("Redid {n} step(s)");
        self.fix_selection();
        Ok(())
    }

    /// Keeps the selection pointing at an existing page after undo/redo.
    pub(crate) fn fix_selection(&mut self) {
        let Some(s) = self.session() else { return };
        if self.selected_page.and_then(|id| s.doc.get(id)).is_none() {
            self.selected_page = self
                .page_index()
                .and_then(|index| index.order().first().copied());
        }
    }
}

/// Whether `group` holds filters that drop their project-specific schemes while several
/// projects are open (UI-023): the page, identifier, function and navigator filters.
fn is_filter_group(group: &str) -> bool {
    ["filter.pages", "filter.identifiers", FUNCTION_FILTERS].contains(&group)
        || crate::filter_ui::NavList::ALL
            .iter()
            .any(|n| n.group() == group)
}

/// Fresh filter sets of the project-data navigators.
fn nav_filters() -> BTreeMap<crate::filter_ui::NavList, crate::filter_ui::FilterChoice> {
    crate::filter_ui::NavList::ALL
        .into_iter()
        .map(|n| (n, crate::filter_ui::FilterChoice::new(n.group())))
        .collect()
}

/// The scheme group of the device navigator's filters (FUN-013).
const FUNCTION_FILTERS: &str = "filter.functions";

/// Prefix of the page structure settings, which [`AppState::set_setting`] checks.
pub(crate) const STRUCTURE_SETTINGS: &str = "project.structure.";

/// The shipped page structure schemes (PRJ-029). `Default` follows IEC 81346 with the
/// document type of EN 61355.
fn default_page_schemes() -> SchemeSet {
    use seized_core::scheme::Scheme;
    let values = |blocks: &[Block]| {
        BTreeMap::from([(
            "blocks".to_string(),
            Value::Text(PageScheme::identifying(blocks).to_text()),
        )])
    };
    use Block::*;
    let mut set = SchemeSet::new(
        "structure.pages",
        values(&[FunctionDesignation, LocationDesignation, DocumentType]),
    );
    set.merge(
        [
            (
                "Function and location",
                &[FunctionDesignation, LocationDesignation][..],
            ),
            (
                "All blocks",
                &[
                    FunctionalAssignment,
                    FunctionDesignation,
                    InstallationSite,
                    LocationDesignation,
                    DocumentType,
                    UserDefined,
                ][..],
            ),
            ("Page name only", &[][..]),
            // PRJ-029, ADR-0026: the sample structure with the object identifier.
            (
                "Object identifier and document type",
                &[ObjectIdentifier, DocumentType][..],
            ),
        ]
        .map(|(name, blocks)| Scheme {
            name: name.into(),
            description: String::new(),
            origin: SchemeOrigin::Shipped,
            values: values(blocks),
        }),
    );
    set
}

/// The shipped device structure schemes (PRJ-030, ADR-0023). `Default` is function and
/// location designation, both identifying.
fn default_device_schemes() -> SchemeSet {
    use seized_core::device_structure::DeviceScheme;
    use seized_core::scheme::Scheme;
    let values = |scheme: DeviceScheme| {
        BTreeMap::from([("blocks".to_string(), Value::Text(scheme.to_text()))])
    };
    use Block::*;
    let mut set = SchemeSet::new(
        "structure.devices",
        values(DeviceScheme::identifying(&[
            FunctionDesignation,
            LocationDesignation,
        ])),
    );
    set.merge(
        [
            ("Function designation", &[FunctionDesignation][..]),
            ("Location designation", &[LocationDesignation][..]),
            (
                "All blocks",
                &[
                    FunctionalAssignment,
                    FunctionDesignation,
                    InstallationSite,
                    LocationDesignation,
                    UserDefined,
                ][..],
            ),
            ("Device identifier only", &[][..]),
        ]
        .map(|(name, blocks)| Scheme {
            name: name.into(),
            description: String::new(),
            origin: SchemeOrigin::Shipped,
            values: values(DeviceScheme::identifying(blocks)),
        }),
    );
    set
}

/// The device scheme stored in a scheme of group `structure.devices`.
pub fn device_scheme_of(
    s: &seized_core::scheme::Scheme,
) -> Result<seized_core::device_structure::DeviceScheme, String> {
    seized_core::device_structure::DeviceScheme::parse(
        s.values
            .get("blocks")
            .and_then(Value::as_text)
            .unwrap_or(""),
    )
}

/// The page scheme stored in a scheme of group `structure.pages`.
pub fn page_scheme_of(s: &seized_core::scheme::Scheme) -> Result<PageScheme, String> {
    PageScheme::parse(
        s.values
            .get("blocks")
            .and_then(Value::as_text)
            .unwrap_or(""),
    )
}

/// The shipped property configuration: the important properties of projects and pages.
fn default_prop_schemes() -> SchemeSet {
    let t = |s: &str| Value::Text(s.into());
    SchemeSet::new(
        "properties",
        BTreeMap::from([
            (
                "page".to_string(),
                t(
                    "page_name,page_description,page_type,function_designation,location_designation,\
                   document_type,plot_frame_name,form_name,scale,grid,creator,modification_date_automatic",
                ),
            ),
            (
                "project".to_string(),
                t(
                    "project_name,project_description,job_number,commission,customer_name,creator,creation_date",
                ),
            ),
        ]),
    )
}

/// What a workspace stores: the panel arrangement, and the ribbon and quick access
/// customization (UI-011, UI-028: part of a workspace once saved into it).
pub(crate) fn workspace_values(
    layout: &Layout,
    flyouts: &dock::Flyouts,
    ribbon: &str,
) -> BTreeMap<String, Value> {
    BTreeMap::from([
        ("layout".to_string(), Value::Text(dock::to_json(layout))),
        (
            "flyouts".to_string(),
            Value::Text(dock::flyouts_to_text(flyouts)),
        ),
        ("ribbon".to_string(), Value::Text(ribbon.to_string())),
    ])
}

/// How many recently used basic projects the Create-project page offers (PRJ-006).
pub const RECENT_BASIC_PROJECTS: usize = 8;

/// The URL that opens `file` with the program the system associates with it: an absolute
/// `file:` URL, percent-encoded so names with spaces or non-ASCII letters survive.
pub fn file_url(file: &std::path::Path) -> String {
    let mut path = file.to_string_lossy().into_owned();
    if cfg!(windows) {
        path = path.replace('\\', "/");
    }
    let mut url = String::from(if path.starts_with('/') {
        "file://"
    } else {
        "file:///"
    });
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:".contains(&b) {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    url
}

/// `~/Seized Schematic Projects` (falls back to the current directory).
/// The folders a start with startup options `startup` uses (ADR-0182, ADR-0200): the
/// configuration folder `-configuration` names, else the system's; with `-data`, the workspace
/// stands for `$(DOCUMENTS)`, so every folder that defaults below the user's documents lies in
/// it and a start writes only into workspace and configuration (ECA-018).
pub fn config_dirs(startup: &seized_core::startup::Startup) -> ConfigDirs {
    let mut dirs = match &startup.configuration {
        Some(dir) => ConfigDirs::at(dir),
        None => ConfigDirs::system(),
    };
    if let Some(w) = &startup.workspace {
        dirs.documents = Some(w.clone());
    }
    dirs
}

/// The projects folder before the settings are read: replaced by the setting's value when they
/// are applied.
pub fn default_projects_dir() -> PathBuf {
    std::env::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Seized Schematic Projects")
}

/// Every command run is written to the system message log (UI-012).
pub const EXTENDED_LOG_SETTING: &str = "user.gui.extended_log";
/// The system message log's file in the system message folder (RPT-014).
pub const SYSTEM_LOG_FILE: &str = "system_log.db";

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::PageType;
    use seized_core::value::Value;

    #[test]
    fn user_code_replaces_the_sign_in_name_in_stamps() {
        // PRJ-057 acceptance: with "Use sign-in name for changes" off and code "AB", new
        // pages record creator "AB".
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.set_setting("user.identity.code", Value::Text("AB".into()))
            .unwrap();
        s.set_setting("user.identity.use_sign_in", Value::Bool(false))
            .unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        let id = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(id).unwrap().text("creator"), "AB");
        let root = s.project.as_ref().unwrap().root;
        assert_eq!(doc.get(root).unwrap().text("creator"), "AB");
    }

    #[test]
    fn switching_off_the_sign_in_name_needs_a_code_or_name() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.set_setting("user.identity.use_sign_in", Value::Bool(false))
            .unwrap();
        assert!(
            s.settings.bool("user.identity.use_sign_in"),
            "switched back on"
        );
        assert!(s.status.contains("user code"), "{}", s.status);
        assert_eq!(s.editor(), s.env.user());
    }

    use seized_core::settings::SettingsRegistry;

    /// Every setting path the app reads or writes must be declared; otherwise writes fail
    /// at run time and only show up as a status message.
    #[test]
    fn referenced_setting_paths_are_declared() {
        let reg = SettingsRegistry::standard();
        let sources = [
            include_str!("state.rs"),
            include_str!("app.rs"),
            include_str!("actions.rs"),
            include_str!("keys_ui.rs"),
            include_str!("settings_ui.rs"),
            include_str!("workspace_ui.rs"),
            include_str!("info_page.rs"),
        ];
        let mut missing = Vec::new();
        for src in sources {
            for part in src.split('"').skip(1).step_by(2) {
                let looks_like_path = (part.starts_with("user.")
                    || part.starts_with("project.")
                    || part.starts_with("station.")
                    || part.starts_with("company."))
                    && part.matches('.').count() >= 2
                    // A prefix such as "project.structure." names a group, not a setting.
                    && !part.ends_with('.')
                    && part
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c == '.' || c == '_');
                if looks_like_path && reg.get(part).is_none() {
                    missing.push(part.to_string());
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "undeclared settings: {missing:?}");
    }

    #[test]
    fn file_urls_are_percent_encoded() {
        assert_eq!(
            super::file_url(std::path::Path::new(
                "/home/a/Seized Schematic Projects/Plant #2.pdf"
            )),
            "file:///home/a/Seized%20Schematic%20Projects/Plant%20%232.pdf"
        );
        assert_eq!(
            super::file_url(std::path::Path::new("C:/Docs/M\u{fc}ller.pdf")),
            "file:///C:/Docs/M%C3%BCller.pdf"
        );
    }
}
