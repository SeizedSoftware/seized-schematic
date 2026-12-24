//! People, organizations and what they may use on the online services (T14.30, ADR-0301; spec
//! CLD-001 … CLD-026): the products with their role sets, and the JSON types `seized-server`,
//! `seized-cloud` and the browser pages share.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::cloud_access::Role;

/// What a member can have a role in (CLD-018, CLD-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Product {
    UserManagement,
    Downloads,
    DataManagement,
    /// The machine documentation viewer.
    Documentation,
    /// The web project viewer.
    Viewer,
    Library,
    Portal,
    PartRequests,
    /// Creating access tokens for a signing service, and nothing else (CLD-012).
    Signing,
    /// The configurator's libraries, typicals and projects (CLD-026).
    Typicals,
    /// Running a worker of the job server (ADR-0311).
    Worker,
}

/// A role in a product, weakest first. A member without one has "Unassigned" (CLD-018).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ProductRole {
    Guest,
    User,
    Designer,
    Admin,
    /// Of the user management: everything but handing over the main administrator (CLD-017).
    Manage,
}

impl ProductRole {
    pub const ALL: [ProductRole; 5] = [
        ProductRole::Guest,
        ProductRole::User,
        ProductRole::Designer,
        ProductRole::Admin,
        ProductRole::Manage,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ProductRole::Guest => "Guest",
            ProductRole::User => "User",
            ProductRole::Designer => "Designer",
            ProductRole::Admin => "Admin",
            ProductRole::Manage => "Manage",
        }
    }

    pub fn from_label(s: &str) -> Option<ProductRole> {
        ProductRole::ALL.into_iter().find(|r| r.label() == s)
    }

    /// The role as the services check it.
    pub fn access(self) -> Role {
        match self {
            ProductRole::Guest => Role::Guest,
            ProductRole::User => Role::User,
            ProductRole::Designer => Role::Designer,
            ProductRole::Admin | ProductRole::Manage => Role::Admin,
        }
    }
}

impl From<Role> for ProductRole {
    fn from(r: Role) -> ProductRole {
        match r {
            Role::Guest => ProductRole::Guest,
            Role::User => ProductRole::User,
            Role::Designer => ProductRole::Designer,
            Role::Admin => ProductRole::Admin,
        }
    }
}

impl Product {
    pub const ALL: [Product; 11] = [
        Product::UserManagement,
        Product::Downloads,
        Product::DataManagement,
        Product::Documentation,
        Product::Viewer,
        Product::Library,
        Product::Portal,
        Product::PartRequests,
        Product::Signing,
        Product::Typicals,
        Product::Worker,
    ];

    /// The name shown.
    pub fn label(self) -> &'static str {
        match self {
            Product::UserManagement => "User management",
            Product::Downloads => "Downloads",
            Product::DataManagement => "Data management",
            Product::Documentation => "Machine documentation",
            Product::Viewer => "Web project viewer",
            Product::Library => "Parts library",
            Product::Portal => "Parts catalog portal",
            Product::PartRequests => "Part requests",
            Product::Signing => "Signing service",
            Product::Typicals => "Configurator",
            Product::Worker => "Job worker",
        }
    }

    /// The name stored and sent.
    pub fn key(self) -> &'static str {
        match self {
            Product::UserManagement => "UserManagement",
            Product::Downloads => "Downloads",
            Product::DataManagement => "DataManagement",
            Product::Documentation => "Documentation",
            Product::Viewer => "Viewer",
            Product::Library => "Library",
            Product::Portal => "Portal",
            Product::PartRequests => "PartRequests",
            Product::Signing => "Signing",
            Product::Typicals => "Typicals",
            Product::Worker => "Worker",
        }
    }

    pub fn from_key(s: &str) -> Option<Product> {
        Product::ALL.into_iter().find(|p| p.key() == s)
    }

    /// The roles there are in the product (CLD-018, CLD-026), weakest first. The main
    /// administrator is the organization's, not a role a member is given.
    pub fn roles(self) -> &'static [ProductRole] {
        use ProductRole::{Admin, Designer, Guest, Manage, User};
        match self {
            Product::UserManagement => &[Manage],
            Product::Downloads => &[User, Admin],
            Product::DataManagement | Product::Documentation | Product::Viewer => {
                &[Guest, User, Designer, Admin]
            }
            Product::Library | Product::Typicals => &[User, Designer],
            Product::Portal | Product::PartRequests | Product::Signing | Product::Worker => &[User],
        }
    }

    /// Whether only company organizations have it (CLD-002, CLD-014, ADR-0311).
    pub fn company_only(self) -> bool {
        matches!(self, Product::Downloads | Product::Worker)
    }

    /// The strongest role of the product that is no stronger than `r`, none when all are.
    fn at_most(self, r: ProductRole) -> Option<ProductRole> {
        self.roles().iter().copied().filter(|x| *x <= r).max()
    }
}

/// A member's roles, by product; a product that is not there is Unassigned.
pub type Roles = BTreeMap<Product, ProductRole>;

/// Checks that `roles` gives each product a role it has (CLD-018).
pub fn check_roles(roles: &Roles) -> Result<(), String> {
    match roles.iter().find(|(p, r)| !p.roles().contains(r)) {
        None => Ok(()),
        Some((p, r)) => Err(format!("{} has no role {}", p.label(), r.label())),
    }
}

/// The roles of a member of whom only a data-management role is known: a member made before
/// there were roles by product, or by `POST /accounts`. Everyone keeps what that role opened
/// then; an administrator also manages the members and runs workers.
pub fn roles_from(role: Role) -> Roles {
    let r = ProductRole::from(role);
    let mut roles = Roles::new();
    for p in [
        Product::Downloads,
        Product::DataManagement,
        Product::Documentation,
        Product::Viewer,
        Product::Library,
        Product::Typicals,
    ] {
        if let Some(r) = p.at_most(r) {
            roles.insert(p, r);
        }
    }
    // The library was readable for everyone.
    roles.entry(Product::Library).or_insert(ProductRole::User);
    roles.insert(Product::Portal, ProductRole::User);
    roles.insert(Product::PartRequests, ProductRole::User);
    if role == Role::Admin {
        roles.insert(Product::UserManagement, ProductRole::Manage);
        roles.insert(Product::Worker, ProductRole::User);
    }
    roles
}

/// The strongest role each product has in `sets` (CLD-024: of several teams, the widest).
pub fn widest<'a>(sets: impl IntoIterator<Item = &'a Roles>) -> Roles {
    let mut out = Roles::new();
    for (p, r) in sets.into_iter().flatten() {
        let e = out.entry(*p).or_insert(*r);
        *e = (*e).max(*r);
    }
    out
}

/// Whether `text` is an e-mail address as this server takes them: one `@`, a name before it,
/// a host with a dot (or `localhost`) after it, no blanks, quotes or control characters.
pub fn valid_email(text: &str) -> bool {
    let Some((name, host)) = text.split_once('@') else {
        return false;
    };
    let clean = |s: &str| {
        !s.is_empty()
            && !s.starts_with('.')
            && !s.ends_with('.')
            && !s.contains("..")
            && s.chars()
                .all(|c| !c.is_whitespace() && !c.is_control() && !"@<>()[]\\,;:\"".contains(c))
    };
    text.len() <= 254 && clean(name) && clean(host) && (host.contains('.') || host == "localhost")
}

/// The addresses in pasted `text` (CLD-020), separated by semicolon, comma, tab or newline:
/// the valid ones, each once, and what is not an address.
pub fn addresses(text: &str) -> (Vec<String>, Vec<String>) {
    let (mut good, mut bad) = (Vec::<String>::new(), Vec::new());
    for a in text
        .split([';', ',', '\t', '\n', '\r'])
        .map(str::trim)
        .filter(|a| !a.is_empty())
    {
        if !valid_email(a) {
            bad.push(a.to_string());
        } else if !good.iter().any(|g| g.eq_ignore_ascii_case(a)) {
            good.push(a.to_string());
        }
    }
    (good, bad)
}

/// The short name a team gets when none is given (CLD-023): the initials of its words, or the
/// first three letters of a single one.
pub fn short_name(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    match words.as_slice() {
        [one] => one.chars().take(3).collect::<String>(),
        many => many
            .iter()
            .filter_map(|w| w.chars().next())
            .take(5)
            .collect(),
    }
    .to_uppercase()
}

/// How an organization came to be (CLD-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrganizationKind {
    /// Made by any user: no teams, no downloads, no desktop program.
    Free,
    /// Provided by the server's operator.
    Company,
}

/// An organization of the signed-in person (CLD-009, CLD-016).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Membership {
    pub organization: String,
    pub name: String,
    pub kind: OrganizationKind,
    /// The member's id in it.
    pub account: String,
    pub main_administrator: bool,
    pub manages: bool,
    /// Whom to write to (CLD-016: contact main administrator).
    pub administrator_email: String,
    pub roles: Roles,
    /// Bytes its projects and files take.
    pub storage: u64,
    /// When it was deleted, seconds since 1970: it can be restored for 30 days.
    pub deleted: Option<i64>,
}

/// An invitation the signed-in person can accept (CLD-009).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invitation {
    pub id: String,
    pub organization: String,
    pub organization_name: String,
}

/// Personal data (CLD-009); every field optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    pub first_name: String,
    pub last_name: String,
    pub phone: String,
    pub company: String,
    pub department: String,
    pub street: String,
    pub postal_code: String,
    pub city: String,
    pub country: String,
}

impl Profile {
    /// The name shown to others.
    pub fn name(&self) -> String {
        format!("{} {}", self.first_name.trim(), self.last_name.trim())
            .trim()
            .to_string()
    }

    /// Every field with its value.
    pub fn fields(&self) -> [&str; 9] {
        [
            &self.first_name,
            &self.last_name,
            &self.phone,
            &self.company,
            &self.department,
            &self.street,
            &self.postal_code,
            &self.city,
            &self.country,
        ]
    }
}

/// A linked account of another provider (CLD-009, CLD-010).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct External {
    pub id: String,
    /// The provider's key and name.
    pub provider: String,
    pub provider_name: String,
    /// The address or name the provider gave, to tell accounts apart.
    pub label: String,
}

/// What kind of provider signs people in (CLD-004, CLD-005).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderKind {
    /// Microsoft Entra ID: work and school accounts with a directory.
    Entra,
    /// Google Workspace.
    Google,
    /// Any other OpenID Connect provider.
    OpenId,
}

impl ProviderKind {
    pub fn key(self) -> &'static str {
        match self {
            ProviderKind::Entra => "entra",
            ProviderKind::Google => "google",
            ProviderKind::OpenId => "openid",
        }
    }

    pub fn from_key(s: &str) -> Option<ProviderKind> {
        [
            ProviderKind::Entra,
            ProviderKind::Google,
            ProviderKind::OpenId,
        ]
        .into_iter()
        .find(|k| k.key() == s)
    }
}

/// A provider the sign-in offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provider {
    pub key: String,
    pub name: String,
    pub kind: ProviderKind,
}

/// What the sign-in pages need before anyone is signed in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entrance {
    pub providers: Vec<Provider>,
    /// Anyone may register; otherwise invited people and holders of a serial number.
    pub open: bool,
    /// The operator's address (CLD-007: the contact function); empty when none was given.
    pub contact: String,
}

/// What a sign-in still needs (CLD-003, CLD-011, CLD-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    /// The code of the authenticator app, or a recovery code.
    Code,
    /// An organization has to be chosen.
    Choose,
    /// The organization asks for two factors, which this person has not set up.
    Enroll,
    /// The organization takes directory accounts only.
    Directory,
    /// Signed in.
    Ready,
}

/// The signed-in person as the settings pages show them (CLD-009).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub id: String,
    /// The address mails go to: the native account's, else the provider's.
    pub email: String,
    pub name: String,
    pub profile: Profile,
    pub picture: bool,
    /// There is a native account, with password.
    pub native: bool,
    pub two_factor: bool,
    pub external: Vec<External>,
    pub organizations: Vec<Membership>,
    pub invitations: Vec<Invitation>,
    pub settings: Settings,
}

/// A sign-in in progress or done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub step: Step,
    /// None until the code is entered.
    pub identity: Option<Identity>,
    /// The chosen organization.
    pub organization: Option<String>,
    /// The person proved who they are within the last minutes, which changes to the
    /// sign-in need (CLD-010).
    pub proved: bool,
}

/// The answer to a sign-in: browsers get the secret as a cookie, programs here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedIn {
    pub session: Session,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
}

/// `POST /identity/sign-in` (CLD-003).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignIn {
    pub email: String,
    pub password: String,
    /// The program asking; none for a browser.
    #[serde(default)]
    pub program: Option<String>,
}

/// An address, to send a confirmation code to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Email {
    pub email: String,
    /// The language of the mail; English when it is not known.
    #[serde(default)]
    pub language: String,
}

/// The answer to [`Email`]: a code is on its way. It holds only together with `request`, so
/// that nobody uses up, or guesses, a code somebody else asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeSent {
    pub request: String,
}

/// The code sent to an address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confirm {
    pub request: String,
    pub email: String,
    pub code: String,
}

/// A confirmed address: the ticket creates the account, or sets a new password for `known`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confirmed {
    pub ticket: String,
    pub known: bool,
}

/// The organization a new identity starts in (CLD-002).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Start {
    /// None yet: invitations wait, or one is made later.
    None,
    Free {
        name: String,
    },
    Company {
        serial: String,
        customer: String,
    },
}

/// `POST /identity/create` (CLD-002).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Register {
    pub ticket: String,
    pub password: String,
    #[serde(default)]
    pub profile: Profile,
    pub start: Start,
}

/// A new password with the ticket that allows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewPassword {
    #[serde(default)]
    pub ticket: String,
    pub password: String,
}

/// Proof of who is asking (CLD-010): the password, and with two factors the code or a
/// recovery code.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Proof {
    pub password: String,
    pub code: String,
}

/// A code of the authenticator app or a recovery code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Code {
    pub code: String,
}

/// What an authenticator app needs (CLD-011).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Enrollment {
    pub secret: String,
    pub uri: String,
    /// The address as a QR code.
    pub svg: String,
}

/// The recovery codes, shown once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryCodes {
    pub codes: Vec<String>,
}

/// Why a provider is asked (CLD-003, CLD-010, CLD-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Purpose {
    SignIn,
    /// Add the account to the signed-in identity.
    Link,
    /// Prove who is asking.
    Prove,
    /// Permission to read the directory's users.
    Users,
    /// Permission to read the directory's users and groups.
    Groups,
}

/// `POST /identity/external`: go to provider `provider`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    pub provider: String,
    pub purpose: Purpose,
    /// The secret of the invitation link the person came with.
    #[serde(default)]
    pub invitation: Option<String>,
    /// Sign in with the account the browser is signed in with, without asking which one.
    #[serde(default)]
    pub single: bool,
}

/// The address to send the browser to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoTo {
    pub url: String,
}

/// A program asking to be signed in through the browser (CLD-003).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewDevice {
    /// What the page calls the program.
    pub name: String,
}

/// The answer: the person compares `code` in the browser at `url`; the program asks with
/// `secret` until it is signed in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub secret: String,
    pub code: String,
    pub url: String,
    pub expires: i64,
}

/// A waiting program, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceName {
    pub name: String,
}

/// The organization to work in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choose {
    pub organization: String,
}

/// How the browser pages look (CLD-013).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// The per-user settings (CLD-009, CLD-013). They change the browser pages only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// Mails about news of the product.
    pub news: bool,
    /// Taking part in the improvement program (CLD-006), asked by a program that does not
    /// know better.
    pub improvement: bool,
    /// `en` or `de`; empty for the browser's.
    pub language: String,
    pub theme: Theme,
    /// The region dates and numbers follow, such as `de-DE`; empty for the browser's.
    pub region: String,
    /// The web project viewer's line width and colour mode at its start.
    pub viewer_uniform_lines: bool,
    pub viewer_colors: String,
    /// The operating system whose downloads come first; empty for all alike.
    pub downloads_system: String,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            news: false,
            improvement: true,
            language: String::new(),
            theme: Theme::System,
            region: String::new(),
            viewer_uniform_lines: false,
            viewer_colors: String::new(),
            downloads_system: String::new(),
        }
    }
}

impl Settings {
    /// Checks the values that have a fixed set or form.
    pub fn check(&self) -> Result<(), String> {
        let one_of = |v: &str, of: &[&str], what: &str| {
            if v.is_empty() || of.contains(&v) {
                Ok(())
            } else {
                Err(format!("{v} is no {what}"))
            }
        };
        one_of(&self.language, &["en", "de"], "language")?;
        one_of(&self.viewer_colors, &["grey", "bw"], "colour mode")?;
        one_of(
            &self.downloads_system,
            &["windows", "linux", "macos"],
            "operating system",
        )?;
        let region = &self.region;
        if region.len() <= 11
            && region
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            Ok(())
        } else {
            Err(format!("{region} is no region"))
        }
    }
}

/// A personal access token in the list (CLD-012): never its secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessToken {
    pub id: String,
    pub name: String,
    pub organization: String,
    pub product: Option<Product>,
    pub created: i64,
    pub expires: Option<i64>,
}

/// A token to create (CLD-012).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAccessToken {
    pub name: String,
    pub organization: String,
    pub product: Product,
    /// How long it is valid.
    pub days: u32,
}

/// A name, for an organization, or a new one for it (CLD-016).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
}

/// Where a member's or a team's data comes from (CLD-004, CLD-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    Here,
    /// The connected directory: changed and deleted there only.
    Directory,
}

/// How far a member's invitation is (CLD-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InvitationState {
    Joined,
    /// Sent and waiting.
    Open,
    /// The mail waits for the operator's relay.
    NotSent,
    Expired,
}

/// A member in the user management (CLD-017).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub id: String,
    pub email: String,
    pub name: String,
    pub state: InvitationState,
    pub source: Source,
    pub main_administrator: bool,
    pub roles: Roles,
    pub teams: Vec<String>,
    /// When they joined or were invited, seconds since 1970; none before that was kept.
    pub since: Option<i64>,
}

/// Addresses to invite, as pasted (CLD-020).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invite {
    pub addresses: String,
}

/// What became of the addresses (CLD-020).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invited {
    pub invited: Vec<String>,
    /// Members already.
    pub members: Vec<String>,
}

/// Roles to give to members (CLD-019): only the products named change, none is Unassigned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assign {
    pub members: Vec<String>,
    pub roles: BTreeMap<Product, Option<ProductRole>>,
}

/// A team in the user management (CLD-023).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamInfo {
    pub id: String,
    pub name: String,
    pub short: String,
    pub description: String,
    pub template: Option<String>,
    pub source: Source,
    pub members: Vec<String>,
}

/// A team to create or its new state (CLD-023); without `short` it is made from the name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TeamEdit {
    pub name: String,
    pub short: String,
    pub description: String,
    pub template: Option<String>,
}

/// The members of a team, or the teams of a member, replacing those there are.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ids {
    pub ids: Vec<String>,
}

/// A role template (CLD-024).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleTemplate {
    pub id: String,
    pub name: String,
    /// Given to new members.
    pub default: bool,
    pub roles: Roles,
}

/// A template to create or its new state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoleTemplateEdit {
    pub name: String,
    pub default: bool,
    pub roles: Roles,
}

/// How members sign in and join (CLD-022).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Policy {
    /// Directory accounts only.
    pub directory: bool,
    /// Native accounts need two factors.
    pub two_factor: bool,
    /// Whoever registers with the serial and customer number joins.
    pub auto_join: bool,
}

/// A user or group of the connected directory (CLD-021).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryEntry {
    pub id: String,
    pub name: String,
    /// A user's address; empty for a group.
    pub email: String,
}

/// The answer to a directory search (CLD-021).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DirectoryAnswer {
    Found(Vec<DirectoryEntry>),
    /// Reading is not permitted yet: ask `provider` for `purpose`.
    Permission {
        provider: String,
        purpose: Purpose,
    },
}

/// Users to add from the directory (CLD-021), by their ids there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryUsers {
    pub users: Vec<String>,
}

/// Groups to invite (CLD-021), each also kept as a team when `team`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryGroups {
    pub groups: Vec<DirectoryEntry>,
    #[serde(default)]
    pub team: bool,
}

/// What a notification is about (CLD-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoticeKind {
    Published,
    OlderVersion,
    Joined,
    RolesChanged,
    MainAdministrator,
}

impl NoticeKind {
    pub const ALL: [NoticeKind; 5] = [
        NoticeKind::Published,
        NoticeKind::OlderVersion,
        NoticeKind::Joined,
        NoticeKind::RolesChanged,
        NoticeKind::MainAdministrator,
    ];

    pub fn key(self) -> &'static str {
        match self {
            NoticeKind::Published => "Published",
            NoticeKind::OlderVersion => "OlderVersion",
            NoticeKind::Joined => "Joined",
            NoticeKind::RolesChanged => "RolesChanged",
            NoticeKind::MainAdministrator => "MainAdministrator",
        }
    }

    pub fn from_key(s: &str) -> Option<NoticeKind> {
        NoticeKind::ALL.into_iter().find(|k| k.key() == s)
    }
}

/// A line of the notification list (CLD-007).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub id: i64,
    pub created: i64,
    pub kind: NoticeKind,
    /// What it is about: a project, an organization, a person.
    pub subject: String,
    pub read: bool,
}

/// A tile of the dashboard (CLD-007).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tile {
    pub product: Product,
    pub role: ProductRole,
    /// Its page on the server; none for one that the desktop program shows.
    pub page: Option<String>,
}

/// The page product `p` has on the server.
pub fn page_of(p: Product) -> Option<&'static str> {
    match p {
        Product::UserManagement => Some("/account/#users"),
        Product::Downloads => Some("/downloads"),
        Product::DataManagement => Some("/data/"),
        Product::Library => Some("/library/"),
        Product::Documentation => Some("/documentation/"),
        Product::Portal => Some("/catalog/"),
        Product::PartRequests => Some("/catalog/#tab=requests"),
        Product::Viewer => Some("/viewer/"),
        Product::Typicals => Some("/generator/"),
        Product::Signing => Some("/account/#sign-in"),
        _ => None,
    }
}

/// The tiles for `roles` (CLD-007: what is Unassigned does not show).
pub fn tiles(roles: &Roles, kind: OrganizationKind) -> Vec<Tile> {
    roles
        .iter()
        .filter(|(p, _)| **p != Product::Worker)
        .filter(|(p, _)| kind == OrganizationKind::Company || !p.company_only())
        .map(|(p, r)| Tile {
            product: *p,
            role: *r,
            page: page_of(*p).map(str::to_string),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_product_takes_its_own_roles_only() {
        // CLD-018 AC.
        let e = check_roles(&Roles::from([(Product::Library, ProductRole::Guest)])).unwrap_err();
        assert_eq!(e, "Parts library has no role Guest");
        check_roles(&Roles::from([(Product::Library, ProductRole::Designer)])).unwrap();
        for role in Role::ALL {
            check_roles(&roles_from(role)).unwrap();
        }
    }

    #[test]
    fn pasted_addresses_are_split_and_checked() {
        // CLD-020 AC.
        let (good, bad) = addresses("a@x.com; b@x.com,c");
        assert_eq!(good, ["a@x.com", "b@x.com"]);
        assert_eq!(bad, ["c"]);
        let (good, bad) = addresses("a@x.com\nA@X.com\tb@y.org\r\n<b@x.com>");
        assert_eq!(good, ["a@x.com", "b@y.org"]);
        assert_eq!(bad, ["<b@x.com>"]);
        for e in [
            "@x.com", "a@", "a@b", "a@@b.com", "a b@c.de", "a@.de", "a@b..de",
        ] {
            assert!(!valid_email(e), "{e}");
        }
    }

    #[test]
    fn several_teams_give_the_widest_role() {
        // CLD-024.
        let a = Roles::from([
            (Product::Viewer, ProductRole::Guest),
            (Product::Library, ProductRole::Designer),
        ]);
        let b = Roles::from([(Product::Viewer, ProductRole::Designer)]);
        assert_eq!(
            widest([&a, &b]),
            Roles::from([
                (Product::Viewer, ProductRole::Designer),
                (Product::Library, ProductRole::Designer),
            ])
        );
    }

    #[test]
    fn a_viewer_sees_the_viewers_tile_only() {
        // CLD-007 AC.
        let roles = Roles::from([(Product::Viewer, ProductRole::User)]);
        let t = tiles(&roles, OrganizationKind::Company);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].page.as_deref(), Some("/viewer/"));
        let roles = Roles::from([(Product::Downloads, ProductRole::User)]);
        assert!(tiles(&roles, OrganizationKind::Free).is_empty());
    }

    #[test]
    fn short_names_come_from_the_name() {
        assert_eq!(short_name("Electrical design"), "ED");
        assert_eq!(short_name("Panels"), "PAN");
        assert_eq!(short_name("!"), "");
    }

    #[test]
    fn settings_take_known_values_only() {
        Settings::default().check().unwrap();
        for s in [
            Settings {
                language: "xx".into(),
                ..Settings::default()
            },
            Settings {
                region: "<script>".into(),
                ..Settings::default()
            },
            Settings {
                viewer_colors: "red".into(),
                ..Settings::default()
            },
        ] {
            assert!(s.check().is_err());
        }
    }
}
