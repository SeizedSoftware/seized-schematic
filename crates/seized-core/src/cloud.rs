//! The JSON types of the online services' API (T9.8, ADR-0146), shared by `seized-server` and
//! `seized-cloud` so both sides read and write the same shapes.

use serde::{Deserialize, Serialize};

use std::path::Path;

use crate::cloud_access::{External, Permission, Role};

/// The API's path prefix.
pub const API: &str = "/api/v1";

/// The header in which the client names its version, for the services that answer only the
/// newest ones (SYS-012, `crate::compat`).
pub const VERSION_HEADER: &str = "seized-version";

/// An error answer: `{"error": "…"}` with the matching status code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub error: String,
}

/// A member of an organization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub email: String,
    pub name: String,
    /// The data-management role (CLD-028); none when it is Unassigned (CLD-018).
    pub role: Option<Role>,
}

impl Account {
    /// Whether the member's data-management role may ever do `op`.
    pub fn may(&self, op: crate::cloud_access::Op) -> bool {
        self.role
            .is_some_and(|r| crate::cloud_access::role_allows(r, op))
    }

    /// The name of that role, shown; `Unassigned` without one (CLD-018).
    pub fn role_label(&self) -> &'static str {
        self.role
            .map_or("Unassigned", crate::cloud_access::Role::label)
    }
}

/// Who is asking: their account and organization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Me {
    pub account: Account,
    pub organization: String,
    pub organization_name: String,
    /// They may manage the members, and so invite somebody (CLD-017).
    #[serde(default)]
    pub manages: bool,
}

/// A new member (Admin only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAccount {
    pub email: String,
    pub name: String,
    pub role: Role,
}

/// A token of a member without a sign-in, as those who manage the members see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenInfo {
    pub id: String,
    /// None for one made before that was kept.
    pub created: Option<i64>,
    pub expires: Option<i64>,
}

/// A personal access token as created: the secret is shown this once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    pub secret: String,
    /// Seconds since 1970, none for a token without end.
    pub expires: Option<i64>,
}

/// A token to create, ending no later than the token that creates it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NewToken {
    pub expires: Option<i64>,
}

/// A team (CLD-029: grants to it reach its members).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    pub id: String,
    pub name: String,
    pub members: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewTeam {
    pub name: String,
    pub members: Vec<String>,
}

/// A folder of project storage (CLD-035): visible to every member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: String,
    pub parent: Option<String>,
    pub name: String,
    pub owner: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewFolder {
    pub parent: Option<String>,
    pub name: String,
}

/// The largest upload the server takes (CLD-030): 2 GiB.
pub const MAX_UPLOAD: u64 = 2 << 30;

/// What an item in project storage is (CLD-030, CLD-036).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemKind {
    /// A project backup archive.
    Project,
    /// Any other file.
    File,
}

impl ItemKind {
    /// The kind's segment in upload paths.
    pub fn segment(self) -> &'static str {
        match self {
            ItemKind::Project => "projects",
            ItemKind::File => "files",
        }
    }
}

/// A project or file in a folder (ADR-0148), as the caller sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub folder: String,
    pub name: String,
    pub kind: ItemKind,
    pub size: u64,
    pub sha256: String,
    /// The account that uploaded the content last.
    pub author: String,
    /// The account that created the item.
    pub owner: String,
    /// Seconds since 1970 of the last upload.
    pub modified: i64,
    /// Published to the web viewer since the last upload (CLD-033).
    pub published: bool,
    /// It is in the web viewer, though perhaps not as uploaded last.
    #[serde(default)]
    pub viewer: bool,
    /// The older project format a copy was generated for (CLD-032).
    pub format: Option<i64>,
    /// The caller's permission on the item; none for an administrator seeing it without a
    /// grant (CLD-030).
    pub permission: Option<Permission>,
}

/// A request for a copy in an older format (CLD-032).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Older {
    pub format: i64,
}

/// How far work is that the server does beside the requests (ADR-0304).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Progress {
    /// Nothing is being done, or it is finished.
    #[default]
    Idle,
    Running,
    /// Why the last attempt came to nothing.
    Failed(String),
}

/// A new folder for a project or file (CLD-028).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveItem {
    pub folder: String,
}

/// Somebody invited into the organization while a project or file is shared with them
/// (CLD-029).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareInvitation {
    pub email: String,
    pub permission: Permission,
    pub until: Option<i64>,
}

/// Somebody who has a grant and has not joined yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvitedMember {
    pub account: String,
    pub email: String,
}

/// Who an internal grant is for (CLD-037).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Subject {
    Account(String),
    Team(String),
}

/// A grant to a member or team (CLD-037).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub subject: Subject,
    pub permission: Permission,
    /// Seconds since 1970 the grant ends at; none for no end.
    pub until: Option<i64>,
}

/// A grant to an external recipient (CLD-037).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalGrant {
    pub email: String,
    pub access: External,
    pub until: Option<i64>,
    /// The link's secret (see [`link_page`]), returned once, when the grant is created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// Everything an item is shared with; replaced whole by the share dialog's Apply (CLD-037).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shares {
    pub internal: Vec<Grant>,
    pub external: Vec<ExternalGrant>,
    /// Those of `internal` who are invited and no members yet; the server fills it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invited: Vec<InvitedMember>,
}

/// The path (below [`API`]) that answers when the server works; it needs no sign-in.
pub const HEALTH: &str = "/health";

/// The path prefix (below [`API`]) of what an external link opens, asked with the link's secret
/// in the place of a token: a server's log holds addresses, and no secrets.
pub const LINK: &str = "/link";

/// The page an external link opens, on the server at `url`. The secret is behind the `#`, which
/// a browser sends to nobody.
pub fn link_page(url: &str, secret: &str) -> String {
    format!("{}/shared/#{secret}", url.trim_end_matches('/'))
}

/// What an external link opens (CLD-029, CLD-037).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedItem {
    pub name: String,
    pub kind: ItemKind,
    pub size: u64,
    pub modified: i64,
    pub access: External,
    pub until: Option<i64>,
    pub organization: String,
}

/// A folder's new name (CLD-035).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rename {
    pub name: String,
}

/// A folder's new parent; none for the top level (CLD-035).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Move {
    pub parent: Option<String>,
}

/// What deleting a folder removed (CLD-035: the confirmation shows the project count).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Removed {
    pub folders: u64,
    pub projects: u64,
    pub files: u64,
}

/// In the refusal of a change based on a revision the file is no longer at (ADR-0149); the
/// revision it is at follows.
pub const MOVED_ON: &str = "changed meanwhile: it is at revision";

/// A parts database (CLD-038, ADR-0149) or a configurator model (ECM-002, ADR-0289) on the
/// server: every change makes a new revision of the whole file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionedFile {
    pub id: String,
    pub name: String,
    pub description: String,
    pub revision: i64,
    pub size: u64,
    pub sha256: String,
    /// Seconds since 1970 of the last change.
    pub modified: i64,
    /// The account that changed it last.
    pub author: String,
}

/// Such a file to create online.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewRevisionedFile {
    pub name: String,
    pub description: String,
}

/// A part variant as the server lists it (CLD-039).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartRow {
    pub number: String,
    pub variant: String,
    /// The part is an accessory (PART-022).
    pub accessory: bool,
}

/// A part variant to create or change in the server (CLD-039): property values as text, read
/// with each property's own parser; an empty text clears a value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartEdit {
    pub number: String,
    pub variant: String,
    pub properties: std::collections::BTreeMap<String, String>,
    /// The language multilingual texts are given in; English when empty.
    #[serde(default)]
    pub language: String,
}

/// A part's accessories, replacing the ones it has (CLD-039).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Accessories {
    pub number: String,
    pub variant: String,
    /// The accessory parts, by number and variant, in order.
    pub accessories: Vec<(String, String)>,
}

/// A master data scheme in the cloud (CLD-040, MD-004, ADR-0149).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudScheme {
    pub id: String,
    pub name: String,
    /// Seconds since 1970 of the last upload into it.
    pub modified: i64,
}

/// A file of a master data scheme, by its `/`-separated path below the scheme (MD-006).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemeFile {
    pub path: String,
    pub sha256: String,
    pub size: u64,
    /// The file's own modification time, seconds since 1970.
    pub modified: i64,
}

/// The suffix of a cloud master data scheme's name (MD-004).
pub const CLOUD_SUFFIX: &str = " (cloud)";

/// What a library element is (CLD-060, ADR-0150).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ElementKind {
    /// A part variant.
    Part,
    Document,
    AccessoryList,
    Placement,
}

/// A library element's state (CLD-062).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ElementState {
    Draft,
    Released,
}

/// A part a list, placement or part's accessories name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub part: String,
    pub variant: String,
}

/// An element's content: the desktop's property keys with text values; ordered entries (a
/// part's accessories, a list's or placement's parts); a document's file by its SHA-256.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementContent {
    #[serde(default)]
    pub properties: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub entries: Vec<LibraryEntry>,
    #[serde(default)]
    pub document: Option<String>,
}

/// A library element as the caller sees it (ADR-0150): a Designer the draft when there is
/// one, a User the release only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryElement {
    pub id: String,
    pub kind: ElementKind,
    /// The part number, or the list's, placement's or document's name.
    pub key: String,
    /// The part variant; empty for other kinds.
    pub variant: String,
    pub state: ElementState,
    /// Its version: "1.0" the first release, "1.1" the draft after it (CLD-067).
    #[serde(default)]
    pub version: String,
    pub content: ElementContent,
    /// Valid, or why not (CLD-064).
    pub problems: Vec<String>,
    pub created: i64,
    pub modified: i64,
    pub author: String,
    /// When it was released last; none when never.
    pub released: Option<i64>,
}

/// A new library element (CLD-062, CLD-068, CLD-069).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewElement {
    pub kind: ElementKind,
    pub key: String,
    #[serde(default)]
    pub variant: String,
    #[serde(default)]
    pub content: ElementContent,
}

/// A duplicate of a part under a new number (CLD-062).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Duplicate {
    pub key: String,
    #[serde(default)]
    pub keep_collections: bool,
}

/// Releasing an element (CLD-062): with `all`, the unreleased elements it refers to too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    #[serde(default)]
    pub all: bool,
}

/// A collection of parts (CLD-066).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Shared with all users; otherwise only Designers see it.
    pub shared: bool,
    /// Its parts, by number.
    pub parts: Vec<String>,
}

/// A collection to create or the new state of one (CLD-066).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionEdit {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub shared: bool,
    #[serde(default)]
    pub parts: Vec<String>,
}

/// How a search sorts (CLD-061).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortBy {
    Created,
    Modified,
    #[default]
    Name,
}

/// A library search (CLD-061).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibrarySearch {
    #[serde(default)]
    pub kind: Option<ElementKind>,
    /// Text found in the number or name, type number or designation.
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub manufacturer: String,
    #[serde(default)]
    pub product_group: String,
    #[serde(default)]
    pub record_type: String,
    /// Valid only, Invalid only, or both.
    #[serde(default)]
    pub valid: Option<bool>,
    /// Only the parts of this collection.
    #[serde(default)]
    pub collection: Option<String>,
    #[serde(default)]
    pub sort: SortBy,
    #[serde(default)]
    pub descending: bool,
    /// Released content only, also for Designers (CLD-065: what the desktop downloads).
    #[serde(default)]
    pub released_only: bool,
}

/// A saved filter (CLD-061).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedFilter {
    pub name: String,
    pub search: LibrarySearch,
}

/// A member's library settings (CLD-060).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibrarySettings {
    /// The decimal separator is a comma.
    pub comma: bool,
    pub places: u8,
    /// The part properties the lists of the browser show beside the number, by key.
    #[serde(default)]
    pub columns: Vec<String>,
}

impl Default for LibrarySettings {
    fn default() -> Self {
        LibrarySettings {
            comma: false,
            places: 2,
            columns: Vec::new(),
        }
    }
}

/// A kind of data a catalog part carries (CLD-042).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DataType {
    CommercialData,
    FunctionTemplate,
    LogicMacro,
    Graphics2d,
    Graphics3d,
    Dxf,
    ConnectionPoints,
    DrillingPattern,
}

impl DataType {
    pub const ALL: [DataType; 8] = [
        DataType::CommercialData,
        DataType::FunctionTemplate,
        DataType::LogicMacro,
        DataType::Graphics2d,
        DataType::Graphics3d,
        DataType::Dxf,
        DataType::ConnectionPoints,
        DataType::DrillingPattern,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DataType::CommercialData => "Commercial data",
            DataType::FunctionTemplate => "Function template",
            DataType::LogicMacro => "Logic macro",
            DataType::Graphics2d => "2D graphics",
            DataType::Graphics3d => "3D graphics",
            DataType::Dxf => "DXF",
            DataType::ConnectionPoints => "Connection point pattern",
            DataType::DrillingPattern => "Drilling pattern",
        }
    }
}

/// A part of the catalog portal (CLD-042, CLD-044).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogPart {
    pub id: String,
    pub manufacturer: String,
    pub number: String,
    pub variant: String,
    pub type_number: String,
    pub order_number: String,
    pub product_group: String,
    pub designation: String,
    pub data_types: Vec<DataType>,
    /// The data set follows the open data standard (a badge, not a certification).
    pub conformant: bool,
    /// The manufacturer's data sheet page.
    pub data_sheet: Option<String>,
    /// The accessory parts the package names, by number.
    pub accessories: Vec<String>,
    /// The manufacturer's catalog it is in.
    #[serde(default)]
    pub catalog: String,
    /// Its classes in standard classifications, such as "ECLASS 27-37-10-03".
    #[serde(default)]
    pub classes: Vec<String>,
}

/// What the portal's filters offer: every value the catalog has, in order (CLD-042).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogFilters {
    pub manufacturers: Vec<String>,
    pub product_groups: Vec<String>,
    pub catalogs: Vec<String>,
    pub classes: Vec<String>,
}

/// A manufacturer's way to a part (CLD-043).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selector {
    pub id: String,
    pub manufacturer: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub way: SelectorWay,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelectorWay {
    /// Narrows the manufacturer's parts by the values of these part properties, in this
    /// order: the name of each question and its property.
    Guide(Vec<Criterion>),
    /// A page of the manufacturer's: `{part}` in its address stands for the part number to
    /// configure, `{return}` for where it goes with the result.
    Configurator(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Criterion {
    pub name: String,
    pub property: String,
}

/// What was answered in a guide, by property.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answers {
    #[serde(default)]
    pub values: std::collections::BTreeMap<String, String>,
    /// From 0.
    #[serde(default)]
    pub page: usize,
}

/// Where a guide is after some answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Narrowed {
    /// The questions with the values that still lead to parts.
    pub questions: Vec<Question>,
    pub total: usize,
    pub rows: Vec<CatalogPart>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub name: String,
    pub property: String,
    pub values: Vec<String>,
}

/// A catalog search (CLD-042).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogSearch {
    /// Free text with `+`, `-` and quoted phrases.
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub manufacturer: String,
    #[serde(default)]
    pub product_group: String,
    #[serde(default)]
    pub catalog: String,
    /// A class of a standard classification.
    #[serde(default)]
    pub class: String,
    /// Parts carrying every one of these.
    #[serde(default)]
    pub data_types: Vec<DataType>,
    #[serde(default)]
    pub conformant_only: bool,
    /// From 0.
    #[serde(default)]
    pub page: usize,
    /// Rows per page; 0 for the server's default.
    #[serde(default)]
    pub page_size: usize,
}

/// A page of hits (CLD-042, CLD-045).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogPage {
    pub total: usize,
    pub rows: Vec<CatalogPart>,
}

/// What a member may use of the portal (CLD-041, CLD-050).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortalAccess {
    pub portal: bool,
    pub requests: bool,
}

/// Feedback about a catalog part to its manufacturer (CLD-049).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Feedback {
    pub kind: String,
    pub text: String,
    /// Consent to the data protection terms; nothing is sent without it.
    pub consent: bool,
}

/// A request for a part the catalog lacks (CLD-050).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartRequest {
    pub manufacturer: String,
    pub part_number: String,
    #[serde(default)]
    pub type_number: String,
    #[serde(default)]
    pub order_number: String,
    #[serde(default)]
    pub text: String,
    /// Consent to forwarding the contact data.
    pub consent: bool,
}

/// A part request as listed for the organization (CLD-050).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartRequestRow {
    pub id: String,
    pub request: PartRequest,
    pub requested_by: String,
    pub created: i64,
    pub status: String,
}

/// One HTTP exchange with the server (ADR-0146): the client's calls go through it. The
/// application uses an HTTP connection; tests hand requests to the server's router in-process,
/// so they need no network at all.
pub trait Transport: Send + Sync {
    /// Sends `method` to `path` (below [`API`]) with bearer token `token` and an optional JSON
    /// body; returns the status code and the body.
    fn send(
        &self,
        method: &str,
        path: &str,
        token: &str,
        body: Option<Vec<u8>>,
    ) -> Result<(u16, Vec<u8>), String>;

    /// Sends the file at `file` as the body of `method` to `path`, streamed (ADR-0148); returns
    /// the status code and the answer's body.
    fn upload(
        &self,
        method: &str,
        path: &str,
        token: &str,
        file: &Path,
    ) -> Result<(u16, Vec<u8>), String>;

    /// GETs `path` and streams a successful answer's body into the file at `to`; returns the
    /// status code, and the body of an unsuccessful answer (nothing written then).
    fn download(&self, path: &str, token: &str, to: &Path) -> Result<(u16, Vec<u8>), String>;
}

// The job server (ADR-0199). Paths below [`API`]: `POST /jobs` submits, `GET /jobs` lists,
// `GET /jobs/{id}` reads one; `POST /jobs/workers` registers a worker, `GET /jobs/workers`
// lists them, `POST /jobs/workers/{id}/take` hands the worker its next job (or null) and
// `POST /jobs/workers/{id}/finish/{job}` reports one finished.

/// A job definition a worker has, as it reports it (ECC-038).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobDefinitionInfo {
    /// The file name in the worker's definitions folder: what a submission names.
    pub file: String,
    pub name: String,
    /// `low`, `normal`, `high` or `highest` (ECS-037).
    pub priority: String,
    pub worker_mutex: Option<String>,
    pub global_mutex: Option<String>,
    /// Whether it has a web service trigger (ECS-042): only then may a web request start it
    /// without a token.
    #[serde(default)]
    pub web: bool,
    /// The key of a request's body holding the job's JSON (ECS-042).
    #[serde(default)]
    pub json_alias: Option<String>,
    /// A digest of the file's content: same-named definitions must agree (ECC-043).
    #[serde(default)]
    pub digest: String,
    /// Why the file does not read; it cannot run then (ECC-043, ECT-036).
    #[serde(default)]
    pub error: Option<String>,
    /// The custom status page's HTML (ECS-049).
    #[serde(default)]
    pub status_page: Option<String>,
    /// The details shown expanded (ECC-043): incoming folder, model, output and failed
    /// folders, status page.
    #[serde(default)]
    pub details: std::collections::BTreeMap<String, String>,
    /// Who is mailed when a job succeeds, and when it fails (ECS-038).
    #[serde(default)]
    pub success_mail: Vec<String>,
    #[serde(default)]
    pub failed_mail: Vec<String>,
}

/// A worker registering (ECC-038, ECA-011): its alias, slots and definitions. Registering
/// again under the same alias updates the worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerRegistration {
    pub alias: String,
    pub slots: u32,
    pub definitions: Vec<JobDefinitionInfo>,
}

/// A registered worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerInfo {
    pub id: String,
    pub alias: String,
    pub slots: u32,
    pub running: u32,
    /// When the worker was last heard from (seconds since 1970).
    pub last_seen: i64,
    pub definitions: Vec<String>,
    /// `unavailable`, `idle`, `working` or `full` (ECC-042).
    #[serde(default)]
    pub status: String,
}

/// One worker's definition of one name, as the job server shows it (ECC-043).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionState {
    pub worker: String,
    pub alias: String,
    pub file: String,
    /// `same`, `differs` (yellow) or `error` (red).
    pub marker: String,
    /// The reference worker of a differing definition, or the error.
    pub text: String,
    pub details: std::collections::BTreeMap<String, String>,
    /// What the reference has where `details` differ from it; empty text for nothing.
    #[serde(default)]
    pub expected: std::collections::BTreeMap<String, String>,
    /// The addresses of the details that name a place in the network.
    #[serde(default)]
    pub links: std::collections::BTreeMap<String, String>,
}

/// A line of the job server's log (ECC-045).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    pub time: i64,
    /// `info`, `startstop`, `error`, `warning` or `detail`.
    pub severity: String,
    pub text: String,
}

/// A line of a job's log (ECC-045), with the severities of [`LogLine`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobLogLine {
    pub severity: String,
    pub text: String,
}

/// The job server's settings as its pages show them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobServerSettings {
    pub cleanup_days: u32,
}

/// A job to submit: a definition by file name, and the file that triggered it, if any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewJob {
    pub definition: String,
    pub file: Option<String>,
}

/// A job a worker takes (ADR-0199): who it is and what to run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobOrder {
    pub id: String,
    pub definition: String,
    pub file: Option<String>,
    /// `_yyMMdd_HHmm_ssSSS` (ECS-036), appended to the definition's name.
    pub suffix: String,
    /// A web request's parameters (ECS-039, ECS-043).
    #[serde(default)]
    pub params: std::collections::BTreeMap<String, String>,
    /// A web request's JSON, as text (ECS-042).
    #[serde(default)]
    pub json: Option<String>,
}

/// What a running job's commands set (ECU-086): reported while it runs and when it ends.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct JobProgress {
    pub message: String,
    /// The result data, a JSON object.
    pub result: serde_json::Map<String, serde_json::Value>,
    /// Files marked for download, relative to the job's folder, or URLs (ECS-047).
    pub downloads: Vec<String>,
}

/// A worker's report of a finished job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobFinished {
    pub ok: bool,
    /// The job's name: the definition's name with the suffix.
    pub name: String,
    /// The folder the job's results were filed into, if any.
    pub folder: Option<String>,
    pub log: Vec<String>,
    #[serde(default)]
    pub progress: JobProgress,
}

/// A REST job request (ECS-044): `params`, the JSON under the definition's alias (`json` by
/// default) and a callback, `{"href": url}`, under `callback` or `portalCallback`. Read by
/// the server from the request body as it is, so the alias may be any key.
pub const CALLBACK_KEYS: [&str; 2] = ["callback", "portalCallback"];

/// A file offered for download (ECS-047): its title and its link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Download {
    pub title: String,
    pub href: String,
}

/// A job's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    Queued,
    Running,
    Succeeded,
    Failed,
    /// Ended by a user (ECC-044): never run, or stopped and not queued again.
    Cancelled,
}

impl JobState {
    /// Whether the job is over.
    pub fn is_over(self) -> bool {
        !matches!(self, JobState::Queued | JobState::Running)
    }
}

/// A job in the job list (ECS-036).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobInfo {
    pub id: String,
    pub definition: String,
    /// While queued, what it came by: the file's name, a web request's
    /// [`QUEUED_NAME`](crate::config_job::QUEUED_NAME), else the definition's name. From its
    /// start on, the definition's name with the suffix (ECC-044).
    pub name: String,
    pub state: JobState,
    pub priority: String,
    pub worker: Option<String>,
    pub submitted: i64,
    pub finished: Option<i64>,
    pub folder: Option<String>,
    pub log: Vec<String>,
    /// The last progress message (ECS-045, ECU-086).
    #[serde(default)]
    pub message: String,
    /// The input: a web request's parameters and callback (ECS-045).
    #[serde(default)]
    pub params: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub callback: Option<String>,
    /// The result data the job's commands set (ECU-086).
    #[serde(default)]
    pub result: serde_json::Map<String, serde_json::Value>,
    /// How long a finished job ran, in milliseconds (ECS-045).
    #[serde(default)]
    pub duration_ms: Option<i64>,
    /// The files offered for download (ECS-047).
    #[serde(default)]
    pub downloads: Vec<Download>,
    /// A free text users keep with the job (ECC-044).
    #[serde(default)]
    pub note: String,
    /// This job's status, `/api/v1/jobs/{id}`.
    #[serde(default)]
    pub link: String,
}
