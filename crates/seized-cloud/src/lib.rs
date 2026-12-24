//! The client of the online services (T9.8, ADR-0146): typed, blocking calls of the server's
//! JSON API with a personal access token, for the desktop application and the command line.
//! Requests go through a [`Transport`]: [`Http`] over the network, or any other (the server's
//! in-process transport in tests).

mod assistant;
pub mod fetch;
mod identity;
pub use identity::browser_step;
pub mod network;
pub mod private_file;
pub mod seats;

use std::path::Path;
use std::sync::Arc;

use seized_core::bld_share::SharedLibrary;
use seized_core::cloud::{
    Answers, CatalogFilters, CatalogPage, CatalogPart, CatalogSearch, Feedback, Narrowed,
    PartRequest, PartRequestRow, PortalAccess, Selector,
};
use seized_core::cloud::{
    Collection, CollectionEdit, Duplicate, ElementContent, LibraryElement, LibrarySearch,
    LibrarySettings, NewElement, Release, SavedFilter,
};

use seized_core::cloud::{
    API, Accessories, Account, CloudScheme, ErrorBody, Folder, Item, ItemKind, LINK, Me, Move,
    MoveItem, NewAccount, NewFolder, NewRevisionedFile, NewTeam, NewToken, Older, PartEdit,
    PartRow, Progress, Removed, Rename, RevisionedFile, SchemeFile, ShareInvitation, Shares,
    Subject, Team, Token, Transport, VERSION_HEADER,
};
use seized_core::markup;
use serde::Serialize;
use serde::de::DeserializeOwned;

/// The host of `url`, without scheme, port and path.
fn host(url: &str) -> &str {
    let rest = url.trim();
    let rest = rest.split_once("://").map_or(rest, |(_, r)| r);
    if rest.starts_with('[') {
        return rest
            .split_once(']')
            .map_or(rest, |(h, _)| h)
            .trim_start_matches('[');
    }
    rest.split(['/', ':']).next().unwrap_or("")
}

/// Whether `url` names this machine's loopback interface.
pub fn loopback(url: &str) -> bool {
    let h = host(url);
    h == "localhost"
        || h.parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Whether `url` sends the token in the clear to another machine: plain `http://` to anything
/// but the loopback interface (ADR-0146: the client warns).
pub fn insecure(url: &str) -> bool {
    url.trim().starts_with("http://") && !loopback(url)
}

/// `s` encoded as one URL path segment.
pub fn segment(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// A `/`-separated path with each segment encoded.
fn path_segments(path: &str) -> String {
    path.split('/').map(segment).collect::<Vec<_>>().join("/")
}

/// The network transport: HTTP(S) to the server at a URL.
pub struct Http {
    base: String,
    /// Or why the network settings give none.
    agent: Result<ureq::Agent, String>,
}

impl Http {
    /// How the server at `url` is asked.
    fn config(
        url: &str,
    ) -> Result<ureq::config::ConfigBuilder<ureq::typestate::AgentScope>, String> {
        Ok(network::agent(url)?
            // SYS-012: parts data is served to the newest versions only.
            .middleware(
                |mut request: ureq::http::Request<ureq::SendBody>,
                 next: ureq::middleware::MiddlewareNext| {
                    request.headers_mut().insert(
                        VERSION_HEADER,
                        ureq::http::HeaderValue::from_static(seized_core::APP_VERSION),
                    );
                    next.handle(request)
                },
            )
            .http_status_as_error(false)
            // A connection that goes quiet is given up; a transfer that keeps moving is not,
            // since a 2 GB archive takes as long as the line needs (ADR-0148).
            .timeout_recv_response(Some(std::time::Duration::from_secs(120))))
    }

    pub fn new(url: &str) -> Http {
        Http {
            base: url.trim().trim_end_matches('/').to_string(),
            agent: Http::config(url).map(|c| c.build().new_agent()),
        }
    }
}

impl Http {
    fn url(&self, path: &str) -> String {
        format!("{}{API}{path}", self.base)
    }

    fn reached(
        r: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<ureq::http::Response<ureq::Body>, String> {
        r.map_err(|e| format!("{UNREACHABLE}: {e}"))
    }

    fn whole(mut r: ureq::http::Response<ureq::Body>) -> Result<(u16, Vec<u8>), String> {
        let status = r.status().as_u16();
        let bytes = r
            .body_mut()
            .read_to_vec()
            .map_err(|e| format!("The server's answer cannot be read: {e}"))?;
        Ok((status, bytes))
    }
}

impl Transport for Http {
    fn send(
        &self,
        method: &str,
        path: &str,
        token: &str,
        body: Option<Vec<u8>>,
    ) -> Result<(u16, Vec<u8>), String> {
        let agent = self.agent.as_ref().map_err(Clone::clone)?;
        let url = self.url(path);
        let auth = format!("Bearer {token}");
        let json = "application/json";
        let b = body.unwrap_or_default();
        let r = match method {
            "GET" => agent.get(&url).header("Authorization", &auth).call(),
            "DELETE" => agent.delete(&url).header("Authorization", &auth).call(),
            "POST" => agent
                .post(&url)
                .header("Authorization", &auth)
                .header("Content-Type", json)
                .send(b),
            "PUT" => agent
                .put(&url)
                .header("Authorization", &auth)
                .header("Content-Type", json)
                .send(b),
            m => return Err(format!("{m} is not used by the API")),
        };
        Self::whole(Self::reached(r)?)
    }

    fn upload(
        &self,
        method: &str,
        path: &str,
        token: &str,
        file: &Path,
    ) -> Result<(u16, Vec<u8>), String> {
        if method != "PUT" {
            return Err(format!("{method} is not used for uploads"));
        }
        let f = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let r = self
            .agent
            .as_ref()
            .map_err(Clone::clone)?
            .put(self.url(path))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/octet-stream")
            .send(f);
        Self::whole(Self::reached(r)?)
    }

    fn download(&self, path: &str, token: &str, to: &Path) -> Result<(u16, Vec<u8>), String> {
        let r = self
            .agent
            .as_ref()
            .map_err(Clone::clone)?
            .get(self.url(path))
            .header("Authorization", &format!("Bearer {token}"))
            .call();
        let mut r = Self::reached(r)?;
        if !r.status().is_success() {
            return Self::whole(r);
        }
        let status = r.status().as_u16();
        let mut f = std::fs::File::create(to).map_err(|e| format!("{}: {e}", to.display()))?;
        std::io::copy(&mut r.body_mut().as_reader(), &mut f)
            .map_err(|e| format!("The download broke off: {e}"))?;
        Ok((status, Vec::new()))
    }
}

/// How the error starts when no server answered, as opposed to one that refused.
pub const UNREACHABLE: &str = "The server cannot be reached";

/// A connection to one server with one token.
#[derive(Clone)]
pub struct Client {
    transport: Arc<dyn Transport>,
    token: String,
}

impl Client {
    /// A client for the server at `url` (`https://host[:port]`) with token `token`.
    pub fn new(url: &str, token: &str) -> Client {
        Client::with(Arc::new(Http::new(url)), token)
    }

    /// A client over `transport`.
    pub fn with(transport: Arc<dyn Transport>, token: &str) -> Client {
        Client {
            transport,
            token: token.trim().to_string(),
        }
    }

    fn answer<T: DeserializeOwned>(r: (u16, Vec<u8>)) -> Result<T, String> {
        let (status, body) = r;
        if (200..300).contains(&status) {
            serde_json::from_slice(&body)
                .map_err(|e| format!("The server's answer is not understood: {e}"))
        } else {
            Err(serde_json::from_slice::<ErrorBody>(&body)
                .map(|b| b.error)
                .unwrap_or_else(|_| format!("The server answered {status}")))
        }
    }

    /// An answer without a body (204), or the server's error.
    fn done(r: (u16, Vec<u8>)) -> Result<(), String> {
        if (200..300).contains(&r.0) {
            Ok(())
        } else {
            Self::answer::<serde_json::Value>(r).map(|_| ())
        }
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, String> {
        Self::answer(self.transport.send("GET", path, &self.token, None)?)
    }

    fn post<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, String> {
        let b = serde_json::to_vec(body).map_err(|e| e.to_string())?;
        Self::answer(self.transport.send("POST", path, &self.token, Some(b))?)
    }

    pub fn me(&self) -> Result<Me, String> {
        self.get("/me")
    }

    pub fn accounts(&self) -> Result<Vec<Account>, String> {
        self.get("/accounts")
    }

    pub fn add_account(&self, a: &NewAccount) -> Result<Account, String> {
        self.post("/accounts", a)
    }

    /// A new token for member `account`, who has no sign-in (Admin only).
    pub fn token_for(&self, account: &str, expires: Option<i64>) -> Result<Token, String> {
        self.post(
            &format!("/accounts/{account}/tokens"),
            &NewToken { expires },
        )
    }

    pub fn teams(&self) -> Result<Vec<Team>, String> {
        self.get("/teams")
    }

    pub fn add_team(&self, t: &NewTeam) -> Result<Team, String> {
        self.post("/teams", t)
    }

    pub fn folders(&self) -> Result<Vec<Folder>, String> {
        self.get("/folders")
    }

    pub fn add_folder(&self, f: &NewFolder) -> Result<Folder, String> {
        self.post("/folders", f)
    }

    /// Renames folder `id` (CLD-035).
    pub fn rename_folder(&self, id: &str, name: &str) -> Result<(), String> {
        let b = serde_json::to_vec(&Rename {
            name: name.to_string(),
        })
        .map_err(|e| e.to_string())?;
        Self::done(self.transport.send(
            "POST",
            &format!("/folders/{}/rename", segment(id)),
            &self.token,
            Some(b),
        )?)
    }

    /// Moves folder `id` below `parent`, the top level for none (CLD-035).
    pub fn move_folder(&self, id: &str, parent: Option<&str>) -> Result<(), String> {
        let b = serde_json::to_vec(&Move {
            parent: parent.map(str::to_string),
        })
        .map_err(|e| e.to_string())?;
        Self::done(self.transport.send(
            "POST",
            &format!("/folders/{}/move", segment(id)),
            &self.token,
            Some(b),
        )?)
    }

    /// Deletes folder `id` with everything below it (CLD-035).
    pub fn delete_folder(&self, id: &str) -> Result<Removed, String> {
        Self::answer(self.transport.send(
            "DELETE",
            &format!("/folders/{}", segment(id)),
            &self.token,
            None,
        )?)
    }

    /// The projects and files the caller sees (CLD-030).
    pub fn items(&self) -> Result<Vec<Item>, String> {
        self.get("/items")
    }

    /// Uploads the file at `file` as `name` of `kind` into `folder`, replacing what has that
    /// name there (CLD-030, CLD-036).
    pub fn upload(
        &self,
        folder: &str,
        kind: ItemKind,
        name: &str,
        file: &Path,
    ) -> Result<Item, String> {
        let path = format!(
            "/folders/{}/{}/{}",
            segment(folder),
            kind.segment(),
            segment(name)
        );
        Self::answer(self.transport.upload("PUT", &path, &self.token, file)?)
    }

    /// [`Client::upload`] of a project backup. With `unpack`, its documents and images also go
    /// into `Documents` and `Images` below a folder named after it (CLD-030).
    pub fn upload_project(
        &self,
        folder: &str,
        name: &str,
        file: &Path,
        unpack: bool,
    ) -> Result<Item, String> {
        let path = format!(
            "/folders/{}/{}/{}?unpack={unpack}",
            segment(folder),
            ItemKind::Project.segment(),
            segment(name)
        );
        Self::answer(self.transport.upload("PUT", &path, &self.token, file)?)
    }

    /// Downloads item `id` into the file at `to` (CLD-031).
    pub fn download(&self, id: &str, to: &Path) -> Result<(), String> {
        let path = format!("/items/{}/content", segment(id));
        Self::done(self.transport.download(&path, &self.token, to)?)
    }

    /// Deletes item `id` for everyone (CLD-034).
    pub fn delete_item(&self, id: &str) -> Result<(), String> {
        Self::done(self.transport.send(
            "DELETE",
            &format!("/items/{}", segment(id)),
            &self.token,
            None,
        )?)
    }

    /// The organization's production orders (BLD-028, ADR-0213).
    pub fn orders(&self) -> Result<Vec<seized_core::prod_order::OrderSummary>, String> {
        self.get("/orders")
    }

    /// Which of the 3D models `hashes` the server lacks for an order's layout (BLD-042).
    pub fn missing_order_models(&self, hashes: &[&str]) -> Result<Vec<String>, String> {
        self.post("/order-models/missing", &hashes)
    }

    /// Sends 3D model `hash` in `file`.
    pub fn send_order_model(&self, hash: &str, file: &Path) -> Result<(), String> {
        let path = format!("/order-models/{}", segment(hash));
        Self::done(self.transport.upload("PUT", &path, &self.token, file)?)
    }

    /// Fetches 3D model `hash` of an order's layout into file `to`.
    pub fn order_model(&self, hash: &str, to: &Path) -> Result<(), String> {
        let path = format!("/order-models/{}", segment(hash));
        Self::done(self.transport.download(&path, &self.token, to)?)
    }

    /// Creates an order (BLD-029).
    pub fn create_order(
        &self,
        n: &seized_core::prod_order::NewOrder,
    ) -> Result<seized_core::prod_order::Order, String> {
        self.post("/orders", n)
    }

    /// Creates a series of up to 30 orders from one source (BLD-029).
    pub fn create_order_series(
        &self,
        n: &seized_core::prod_order::NewSeries,
    ) -> Result<Vec<seized_core::prod_order::OrderSummary>, String> {
        self.post("/orders/series", n)
    }

    /// Order `id` with its data.
    pub fn order(&self, id: &str) -> Result<seized_core::prod_order::Order, String> {
        self.get(&format!("/orders/{}", segment(id)))
    }

    /// Opens order `id` for work: it shows in use (BLD-028).
    pub fn open_order(&self, id: &str) -> Result<seized_core::prod_order::Order, String> {
        self.post(&format!("/orders/{}/open", segment(id)), &())
    }

    /// Closes order `id`: no longer in use.
    pub fn close_order(&self, id: &str) -> Result<(), String> {
        Self::done(self.transport.send(
            "POST",
            &format!("/orders/{}/close", segment(id)),
            &self.token,
            None,
        )?)
    }

    /// Updates order `id` from newer data (BLD-030); the summary.
    pub fn update_order(
        &self,
        id: &str,
        u: &seized_core::prod_order::UpdateRequest,
    ) -> Result<seized_core::prod_order::UpdateSummary, String> {
        self.post(&format!("/orders/{}/update", segment(id)), u)
    }

    /// Switches order `id`'s check mode or modification mode.
    pub fn order_settings(
        &self,
        id: &str,
        s: &seized_core::prod_order::OrderSettings,
    ) -> Result<seized_core::prod_order::Order, String> {
        self.post(&format!("/orders/{}/settings", segment(id)), s)
    }

    /// Works in `step` of order `id` (BLD-030 locks).
    pub fn enter_order_step(
        &self,
        id: &str,
        step: seized_core::prod_order::WorkStep,
    ) -> Result<seized_core::prod_order::Order, String> {
        self.post(
            &format!("/orders/{}/steps", segment(id)),
            &seized_core::prod_order::StepRequest { step },
        )
    }

    /// Leaves the step of order `id`.
    pub fn leave_order_step(&self, id: &str) -> Result<(), String> {
        Self::done(self.transport.send(
            "POST",
            &format!("/orders/{}/steps/leave", segment(id)),
            &self.token,
            None,
        )?)
    }

    /// Whether access code `code` opens the production administration (BLD-050).
    pub fn production_unlock(&self, code: &str) -> Result<(), String> {
        self.admin_send("POST", "/production/unlock", code, &())
    }

    /// The production settings (BLD-050).
    pub fn production_settings(
        &self,
        code: &str,
    ) -> Result<seized_core::prod_admin::ProductionSettings, String> {
        self.post(
            "/production/settings/read",
            &seized_core::prod_admin::Admin {
                code: code.to_string(),
                request: (),
            },
        )
    }

    /// Stores production settings and, if given, a new access code (BLD-050).
    pub fn set_production_settings(
        &self,
        code: &str,
        change: &seized_core::prod_admin::SettingsChange,
    ) -> Result<seized_core::prod_admin::ProductionSettings, String> {
        self.put(
            "/production/settings",
            &seized_core::prod_admin::Admin {
                code: code.to_string(),
                request: change.clone(),
            },
        )
    }

    /// Runs the storage clean-up (BLD-050); the orders removed.
    pub fn production_cleanup(&self, code: &str) -> Result<Vec<String>, String> {
        self.post(
            "/production/cleanup",
            &seized_core::prod_admin::Admin {
                code: code.to_string(),
                request: (),
            },
        )
    }

    /// The production help URL.
    pub fn production_help(&self) -> Result<seized_core::prod_admin::Help, String> {
        self.get("/production/help")
    }

    fn admin_send<T: Serialize>(
        &self,
        method: &str,
        path: &str,
        code: &str,
        request: &T,
    ) -> Result<(), String> {
        let body = serde_json::to_vec(&seized_core::prod_admin::Admin {
            code: code.to_string(),
            request,
        })
        .map_err(|e| e.to_string())?;
        Self::done(self.transport.send(method, path, &self.token, Some(body))?)
    }

    /// Work on open order `id` (BLD-035, BLD-036): the order after it and the item to open
    /// next.
    pub fn order_work(
        &self,
        id: &str,
        action: &seized_core::prod_work::WorkAction,
    ) -> Result<seized_core::prod_work::WorkAnswer, String> {
        self.post(&format!("/orders/{}/work", segment(id)), action)
    }

    /// Adds the instructions of template rows `rows` to order `id` (BLD-032).
    pub fn import_instructions(
        &self,
        id: &str,
        rows: Vec<Vec<String>>,
    ) -> Result<seized_core::prod_order::Order, String> {
        self.post(
            &format!("/orders/{}/instructions", segment(id)),
            &seized_core::prod_notes::ImportInstructions { rows },
        )
    }

    /// Removes instructions `indexes` of order `id` (BLD-032).
    pub fn delete_instructions(
        &self,
        id: &str,
        indexes: &[usize],
    ) -> Result<seized_core::prod_order::Order, String> {
        self.post(
            &format!("/orders/{}/instructions/delete", segment(id)),
            &indexes,
        )
    }

    /// Puts a tag on items of open order `id`, or takes it off (BLD-034).
    pub fn tag_order_items(
        &self,
        id: &str,
        r: &seized_core::prod_notes::TagRequest,
    ) -> Result<seized_core::prod_order::Order, String> {
        self.post(&format!("/orders/{}/tags", segment(id)), r)
    }

    /// The workflow switches and schemes (BLD-045, BLD-046).
    pub fn production_workflow(&self) -> Result<seized_core::prod_schemes::WorkflowView, String> {
        self.get("/production/workflow")
    }

    /// Reads the wire-fabrication machine's CSV into order `id` (BLD-048).
    pub fn order_holders(
        &self,
        id: &str,
        csv: &str,
    ) -> Result<seized_core::prod_devices::HolderResult, String> {
        self.post(
            &format!("/orders/{}/holders", segment(id)),
            &seized_core::prod_devices::MachineFile {
                csv: csv.to_string(),
            },
        )
    }

    /// Signs in at workplace `id` with `pin` (BLD-048).
    pub fn workplace_sign_in(
        &self,
        id: u16,
        pin: &str,
    ) -> Result<seized_core::prod_devices::SignedIn, String> {
        self.post(
            "/production/sign_in",
            &seized_core::prod_devices::SignIn {
                id,
                pin: pin.to_string(),
            },
        )
    }

    /// Mails comments of order `id` with their files (BLD-033).
    pub fn mail_order_comments(
        &self,
        id: &str,
        r: &seized_core::prod_notes::MailComments,
    ) -> Result<(), String> {
        let body = serde_json::to_vec(r).map_err(|e| e.to_string())?;
        Self::done(self.transport.send(
            "POST",
            &format!("/orders/{}/comments/mail", segment(id)),
            &self.token,
            Some(body),
        )?)
    }

    /// The monitoring for seconds `from..=to` since 1970 (BLD-049).
    pub fn monitoring(
        &self,
        from: i64,
        to: i64,
    ) -> Result<seized_core::prod_check::Monitoring, String> {
        self.get(&format!("/monitoring?from={from}&to={to}"))
    }

    /// Order `id`'s status report as CSV (BLD-049).
    pub fn order_report(&self, id: &str) -> Result<String, String> {
        self.get(&format!("/orders/{}/report", segment(id)))
    }

    /// A bulk action on several orders (BLD-028).
    pub fn bulk_orders(&self, b: &seized_core::prod_order::BulkRequest) -> Result<(), String> {
        let body = serde_json::to_vec(b).map_err(|e| e.to_string())?;
        Self::done(
            self.transport
                .send("POST", "/orders/bulk", &self.token, Some(body))?,
        )
    }

    /// Has the server draw project `id` as the next version in the web viewer (CLD-033). It
    /// goes on after the answer: [`Client::publishing`].
    pub fn publish(&self, id: &str) -> Result<Progress, String> {
        self.post(&format!("/items/{}/publish", segment(id)), &())
    }

    /// How far publishing project `id` is.
    pub fn publishing(&self, id: &str) -> Result<Progress, String> {
        self.get(&format!("/items/{}/publish", segment(id)))
    }

    /// Moves item `id` into folder `folder` (CLD-028).
    pub fn move_item(&self, id: &str, folder: &str) -> Result<Item, String> {
        let to = MoveItem {
            folder: folder.to_string(),
        };
        self.post(&format!("/items/{}/move", segment(id)), &to)
    }

    /// Invites somebody into the organization and shares item `id` with them (CLD-029).
    pub fn invite_to_item(&self, id: &str, n: &ShareInvitation) -> Result<Shares, String> {
        self.post(&format!("/items/{}/invite", segment(id)), n)
    }

    /// A copy of project `id` in older format `format` (CLD-032).
    pub fn older(&self, id: &str, format: i64) -> Result<Item, String> {
        self.post(&format!("/items/{}/older", segment(id)), &Older { format })
    }

    /// What item `id` is shared with (CLD-037).
    pub fn shares(&self, id: &str) -> Result<Shares, String> {
        self.get(&format!("/items/{}/shares", segment(id)))
    }

    /// Replaces what item `id` is shared with; new external recipients' links are in the
    /// answer, this once (CLD-037).
    pub fn set_shares(&self, id: &str, shares: &Shares) -> Result<Shares, String> {
        let b = serde_json::to_vec(shares).map_err(|e| e.to_string())?;
        Self::answer(self.transport.send(
            "PUT",
            &format!("/items/{}/shares", segment(id)),
            &self.token,
            Some(b),
        )?)
    }

    /// Fetches what external link `secret` shares into the file at `to`, as its recipient does.
    pub fn follow_link(&self, secret: &str, to: &Path) -> Result<(), String> {
        let path = format!("{LINK}/content");
        Self::done(self.transport.download(&path, secret, to)?)
    }

    fn put<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, String> {
        let b = serde_json::to_vec(body).map_err(|e| e.to_string())?;
        Self::answer(self.transport.send("PUT", path, &self.token, Some(b))?)
    }

    /// The organization's cloud parts databases (CLD-038).
    pub fn parts_databases(&self) -> Result<Vec<RevisionedFile>, String> {
        self.get("/parts-databases")
    }

    /// Creates an empty parts database online (CLD-038).
    pub fn create_parts_database(&self, n: &NewRevisionedFile) -> Result<RevisionedFile, String> {
        self.post("/parts-databases", n)
    }

    /// Downloads parts database `id` at `revision` into `to`; refused when it has moved on.
    pub fn download_parts_database(
        &self,
        id: &str,
        revision: i64,
        to: &Path,
    ) -> Result<(), String> {
        let path = format!(
            "/parts-databases/{}/content?revision={revision}",
            segment(id)
        );
        Self::done(self.transport.download(&path, &self.token, to)?)
    }

    /// Uploads `file` as the next revision of parts database `id`, based on revision `base`;
    /// refused when the database is no longer at it (ADR-0149).
    pub fn upload_parts_database(
        &self,
        id: &str,
        base: i64,
        file: &Path,
    ) -> Result<RevisionedFile, String> {
        let path = format!("/parts-databases/{}/content?base={base}", segment(id));
        Self::answer(self.transport.upload("PUT", &path, &self.token, file)?)
    }

    /// The organization's configurator models (ECM-002, ADR-0289).
    pub fn config_models(&self) -> Result<Vec<RevisionedFile>, String> {
        self.get("/config-models")
    }

    /// Creates an empty configurator model on the server.
    pub fn create_config_model(&self, n: &NewRevisionedFile) -> Result<RevisionedFile, String> {
        self.post("/config-models", n)
    }

    /// Downloads configurator model `id` at `revision` into `to`; refused when it has moved on.
    pub fn download_config_model(&self, id: &str, revision: i64, to: &Path) -> Result<(), String> {
        let path = format!("/config-models/{}/content?revision={revision}", segment(id));
        Self::done(self.transport.download(&path, &self.token, to)?)
    }

    /// Uploads `file` as the next revision of configurator model `id`, based on revision
    /// `base`; refused with [`MOVED_ON`](seized_core::cloud::MOVED_ON) when it is not at it.
    pub fn upload_config_model(
        &self,
        id: &str,
        base: i64,
        file: &Path,
    ) -> Result<RevisionedFile, String> {
        let path = format!("/config-models/{}/content?base={base}", segment(id));
        Self::answer(self.transport.upload("PUT", &path, &self.token, file)?)
    }

    /// The parts of cloud database `id` (CLD-039).
    pub fn cloud_parts(&self, id: &str) -> Result<Vec<PartRow>, String> {
        self.get(&format!("/parts-databases/{}/parts", segment(id)))
    }

    /// Creates a part in cloud database `id` (CLD-039).
    pub fn create_cloud_part(&self, id: &str, e: &PartEdit) -> Result<RevisionedFile, String> {
        self.post(&format!("/parts-databases/{}/parts", segment(id)), e)
    }

    /// Changes a part's properties in cloud database `id` (CLD-039).
    pub fn change_cloud_part(&self, id: &str, e: &PartEdit) -> Result<RevisionedFile, String> {
        self.put(&format!("/parts-databases/{}/parts", segment(id)), e)
    }

    /// Deletes a part variant from cloud database `id` (CLD-039).
    pub fn delete_cloud_part(
        &self,
        id: &str,
        number: &str,
        variant: &str,
    ) -> Result<RevisionedFile, String> {
        let path = format!(
            "/parts-databases/{}/parts?number={}&variant={}",
            segment(id),
            segment(number),
            segment(variant)
        );
        Self::answer(self.transport.send("DELETE", &path, &self.token, None)?)
    }

    /// Replaces a part's accessories in cloud database `id` (CLD-039).
    pub fn set_cloud_accessories(
        &self,
        id: &str,
        a: &Accessories,
    ) -> Result<RevisionedFile, String> {
        self.put(&format!("/parts-databases/{}/accessories", segment(id)), a)
    }

    /// The organization's master data schemes (MD-004).
    pub fn schemes(&self) -> Result<Vec<CloudScheme>, String> {
        self.get("/schemes")
    }

    /// The files of master data scheme `id` (MD-006).
    pub fn scheme_files(&self, id: &str) -> Result<Vec<SchemeFile>, String> {
        self.get(&format!("/schemes/{}/files", segment(id)))
    }

    /// Uploads `file` as `path` of master data scheme `scheme` (by name, made by its first
    /// file), dated `modified` (MD-004).
    pub fn upload_scheme_file(
        &self,
        scheme: &str,
        path: &str,
        modified: i64,
        file: &Path,
    ) -> Result<SchemeFile, String> {
        let url = format!(
            "/schemes/by-name/{}/files/{}?modified={modified}",
            segment(scheme),
            path_segments(path)
        );
        Self::answer(self.transport.upload("PUT", &url, &self.token, file)?)
    }

    /// Downloads `path` of master data scheme `id` into `to` (MD-004, MD-006).
    pub fn download_scheme_file(&self, id: &str, path: &str, to: &Path) -> Result<(), String> {
        let url = format!("/schemes/{}/files/{}", segment(id), path_segments(path));
        Self::done(self.transport.download(&url, &self.token, to)?)
    }

    /// Creates a library element, a Draft (CLD-062).
    pub fn create_element(&self, n: &NewElement) -> Result<LibraryElement, String> {
        self.post("/library/elements", n)
    }

    /// New content for library element `id`; a released one becomes a Draft (CLD-063).
    pub fn edit_element(&self, id: &str, c: &ElementContent) -> Result<LibraryElement, String> {
        self.put(&format!("/library/elements/{}", segment(id)), c)
    }

    /// Releases element `id`; with `all`, what it refers to too (CLD-062).
    pub fn release_element(&self, id: &str, all: bool) -> Result<LibraryElement, String> {
        self.post(
            &format!("/library/elements/{}/release", segment(id)),
            &Release { all },
        )
    }

    /// Discards element `id`'s draft (CLD-062).
    pub fn discard_draft(&self, id: &str) -> Result<LibraryElement, String> {
        self.post(&format!("/library/elements/{}/discard", segment(id)), &())
    }

    /// Duplicates element `id` under `d.key` (CLD-062).
    pub fn duplicate_element(&self, id: &str, d: &Duplicate) -> Result<LibraryElement, String> {
        self.post(&format!("/library/elements/{}/duplicate", segment(id)), d)
    }

    /// Deletes element `id` (CLD-062).
    pub fn delete_element(&self, id: &str) -> Result<(), String> {
        Self::done(self.transport.send(
            "DELETE",
            &format!("/library/elements/{}", segment(id)),
            &self.token,
            None,
        )?)
    }

    /// Uploads `file` as library document `name` (CLD-068).
    pub fn upload_document(&self, name: &str, file: &Path) -> Result<LibraryElement, String> {
        let url = format!("/library/documents/{}", path_segments(name));
        Self::answer(self.transport.upload("PUT", &url, &self.token, file)?)
    }

    /// Downloads document element `id`'s file into `to` (CLD-068).
    pub fn download_document(&self, id: &str, to: &Path) -> Result<(), String> {
        let url = format!("/library/elements/{}/document", segment(id));
        Self::done(self.transport.download(&url, &self.token, to)?)
    }

    /// Searches the library (CLD-061).
    pub fn search_library(&self, q: &LibrarySearch) -> Result<Vec<LibraryElement>, String> {
        self.post("/library/search", q)
    }

    /// The collections the caller sees (CLD-066).
    pub fn collections(&self) -> Result<Vec<Collection>, String> {
        self.get("/library/collections")
    }

    pub fn create_collection(&self, e: &CollectionEdit) -> Result<Collection, String> {
        self.post("/library/collections", e)
    }

    pub fn edit_collection(&self, id: &str, e: &CollectionEdit) -> Result<Collection, String> {
        self.put(&format!("/library/collections/{}", segment(id)), e)
    }

    pub fn delete_collection(&self, id: &str) -> Result<(), String> {
        Self::done(self.transport.send(
            "DELETE",
            &format!("/library/collections/{}", segment(id)),
            &self.token,
            None,
        )?)
    }

    /// Releases every part of collection `id` (CLD-062).
    pub fn release_collection(&self, id: &str) -> Result<Collection, String> {
        self.post(
            &format!("/library/collections/{}/release", segment(id)),
            &(),
        )
    }

    /// The user-defined properties of the library's parts, as a parts package (CLD-067).
    pub fn library_properties(&self) -> Result<String, String> {
        let (status, body) =
            self.transport
                .send("GET", "/library/properties", &self.token, None)?;
        if status != 200 {
            return Self::answer((status, body));
        }
        String::from_utf8(body).map_err(|e| format!("The server's answer is not understood: {e}"))
    }

    /// Adds the property definitions of parts package `package` to the library; one of a name
    /// it has stays as it is.
    pub fn add_library_properties(&self, package: &str) -> Result<(), String> {
        Self::done(self.transport.send(
            "POST",
            "/library/properties",
            &self.token,
            Some(package.as_bytes().to_vec()),
        )?)
    }

    pub fn library_settings(&self) -> Result<LibrarySettings, String> {
        self.get("/library/settings")
    }

    pub fn set_library_settings(&self, v: &LibrarySettings) -> Result<LibrarySettings, String> {
        self.put("/library/settings", v)
    }

    pub fn saved_filters(&self) -> Result<Vec<SavedFilter>, String> {
        self.get("/library/filters")
    }

    pub fn save_filter(&self, f: &SavedFilter) -> Result<(), String> {
        let b = serde_json::to_vec(f).map_err(|e| e.to_string())?;
        Self::done(
            self.transport
                .send("PUT", "/library/filters", &self.token, Some(b))?,
        )
    }

    /// What the caller may use of the catalog portal (CLD-041).
    pub fn portal_access(&self) -> Result<PortalAccess, String> {
        self.get("/catalog/access")
    }

    /// Sets member `account`'s portal access (Admin; CLD-041).
    pub fn set_portal_access(
        &self,
        account: &str,
        a: &PortalAccess,
    ) -> Result<PortalAccess, String> {
        self.put(&format!("/accounts/{}/portal", segment(account)), a)
    }

    /// What the catalog's filters offer (CLD-042).
    pub fn catalog_filters(&self) -> Result<CatalogFilters, String> {
        self.get("/catalog/filters")
    }

    /// The manufacturers' selection aids and configurators (CLD-043).
    pub fn catalog_selectors(&self) -> Result<Vec<Selector>, String> {
        self.get("/catalog/selectors")
    }

    /// The parts selection aid `id` leads to with `answers` (CLD-043).
    pub fn narrow_catalog(&self, id: &str, answers: &Answers) -> Result<Narrowed, String> {
        self.post(&format!("/catalog/selectors/{}", segment(id)), answers)
    }

    /// Searches the catalog (CLD-042).
    pub fn search_catalog(&self, q: &CatalogSearch) -> Result<CatalogPage, String> {
        self.post("/catalog/search", q)
    }

    /// A catalog part's detail (CLD-044).
    pub fn catalog_part(&self, id: &str) -> Result<CatalogPart, String> {
        self.get(&format!("/catalog/parts/{}", segment(id)))
    }

    /// A catalog part's parts package into `to` (CLD-046).
    pub fn catalog_package(&self, id: &str, to: &Path) -> Result<(), String> {
        let url = format!("/catalog/parts/{}/package", segment(id));
        Self::done(self.transport.download(&url, &self.token, to)?)
    }

    /// A catalog part's logic macro into `to` (CLD-047).
    pub fn catalog_macro(&self, id: &str, to: &Path) -> Result<(), String> {
        let url = format!("/catalog/parts/{}/macro", segment(id));
        Self::done(self.transport.download(&url, &self.token, to)?)
    }

    /// A catalog part's DXF drawing into `to` (CLD-048).
    pub fn catalog_dxf(&self, id: &str, to: &Path) -> Result<(), String> {
        let url = format!("/catalog/parts/{}/dxf", segment(id));
        Self::done(self.transport.download(&url, &self.token, to)?)
    }

    /// The caller's download list (CLD-045).
    pub fn download_list(&self) -> Result<Vec<CatalogPart>, String> {
        self.get("/catalog/download-list")
    }

    /// Replaces the caller's download list (CLD-045).
    pub fn set_download_list(&self, ids: &[String]) -> Result<(), String> {
        let b = serde_json::to_vec(ids).map_err(|e| e.to_string())?;
        Self::done(
            self.transport
                .send("PUT", "/catalog/download-list", &self.token, Some(b))?,
        )
    }

    // The job server (ADR-0199).

    /// Registers worker `w` (again: updates it); the worker as the server knows it.
    pub fn register_worker(
        &self,
        w: &seized_core::cloud::WorkerRegistration,
    ) -> Result<seized_core::cloud::WorkerInfo, String> {
        self.post("/jobs/workers", w)
    }

    /// The registered workers.
    pub fn workers(&self) -> Result<Vec<seized_core::cloud::WorkerInfo>, String> {
        self.get("/jobs/workers")
    }

    /// The next job for worker `id`, if it has a free slot and one is queued for it.
    pub fn take_job(&self, id: &str) -> Result<Option<seized_core::cloud::JobOrder>, String> {
        self.post(&format!("/jobs/workers/{id}/take"), &())
    }

    /// Reports job `job` that worker `worker` ran as finished.
    pub fn finish_job(
        &self,
        worker: &str,
        job: &str,
        f: &seized_core::cloud::JobFinished,
    ) -> Result<seized_core::cloud::JobInfo, String> {
        self.post(&format!("/jobs/workers/{worker}/finish/{job}"), f)
    }

    /// Queues a job of definition `j.definition`.
    pub fn submit_job(
        &self,
        j: &seized_core::cloud::NewJob,
    ) -> Result<seized_core::cloud::JobInfo, String> {
        self.post("/jobs", j)
    }

    /// The job list, newest first.
    pub fn jobs(&self) -> Result<Vec<seized_core::cloud::JobInfo>, String> {
        self.get("/jobs")
    }

    /// Job `id`.
    pub fn job(&self, id: &str) -> Result<seized_core::cloud::JobInfo, String> {
        self.get(&format!("/jobs/{id}"))
    }

    /// Requests a job of `definition` with `body` (ECS-044): `params`, the JSON under the
    /// definition's alias, a `callback`.
    pub fn request_job(
        &self,
        definition: &str,
        body: &serde_json::Value,
    ) -> Result<seized_core::cloud::JobInfo, String> {
        self.post(&format!("/jobs/request/{definition}"), body)
    }

    /// Moves queued job `id` to the head of the queue (ECS-044).
    pub fn prioritise_job(&self, id: &str) -> Result<seized_core::cloud::JobInfo, String> {
        self.post(&format!("/jobs/{id}?to=highestPriority"), &())
    }

    /// Removes job `id` unless it is running (ECS-044).
    pub fn remove_job(&self, id: &str) -> Result<(), String> {
        Self::done(
            self.transport
                .send("DELETE", &format!("/jobs/{id}"), &self.token, None)?,
        )
    }

    /// The files job `id` offers for download (ECS-047).
    pub fn job_downloads(&self, id: &str) -> Result<Vec<seized_core::cloud::Download>, String> {
        self.get(&format!("/jobs/{id}/downloads"))
    }

    /// Stops running job `id` at its next safe point; it is queued again (ECC-041).
    pub fn stop_job(&self, id: &str) -> Result<seized_core::cloud::JobInfo, String> {
        self.post(&format!("/jobs/{id}/stop"), &())
    }

    /// Ends job `id`: a queued one at once, a running one at its next safe point (ECC-044).
    pub fn cancel_job(&self, id: &str) -> Result<seized_core::cloud::JobInfo, String> {
        self.post(&format!("/jobs/{id}/cancel"), &())
    }

    /// Keeps the free text `note` with job `id` (ECC-044).
    pub fn set_job_note(
        &self,
        id: &str,
        note: &str,
    ) -> Result<seized_core::cloud::JobInfo, String> {
        let b = serde_json::to_vec(note).map_err(|e| e.to_string())?;
        Self::answer(self.transport.send(
            "PUT",
            &format!("/jobs/{id}/note"),
            &self.token,
            Some(b),
        )?)
    }

    /// The job server's settings as its views show them (ECC-044: how long jobs are kept).
    pub fn job_settings(&self) -> Result<seized_core::cloud::JobServerSettings, String> {
        self.get("/jobs/settings")
    }

    /// The jobs worker `worker` is to stop (ECC-041).
    pub fn job_stops(&self, worker: &str) -> Result<Vec<String>, String> {
        self.get(&format!("/jobs/workers/{worker}/stops"))
    }

    /// The job server's log, newest first (ECC-045).
    pub fn job_log(&self) -> Result<Vec<seized_core::cloud::LogLine>, String> {
        self.get("/jobs/log")
    }

    /// Every worker's definitions with their consistency (ECC-043).
    pub fn job_definitions(&self) -> Result<Vec<seized_core::cloud::DefinitionState>, String> {
        self.get("/jobs/definitions")
    }

    /// Moves queued job `id`: `highestPriority`, `nextHighest` or `lowest` (ECC-044).
    pub fn move_job(&self, id: &str, to: &str) -> Result<seized_core::cloud::JobInfo, String> {
        self.post(&format!("/jobs/{id}?to={to}"), &())
    }

    /// Reports running job `job`'s progress for worker `worker` (ECU-086).
    pub fn job_progress(
        &self,
        worker: &str,
        job: &str,
        p: &seized_core::cloud::JobProgress,
    ) -> Result<(), String> {
        let b = serde_json::to_vec(p).map_err(|e| e.to_string())?;
        Self::done(self.transport.send(
            "POST",
            &format!("/jobs/workers/{worker}/progress/{job}"),
            &self.token,
            Some(b),
        )?)
    }

    /// Sends feedback about catalog part `id` (CLD-049).
    pub fn send_feedback(&self, id: &str, f: &Feedback) -> Result<(), String> {
        let b = serde_json::to_vec(f).map_err(|e| e.to_string())?;
        Self::done(self.transport.send(
            "POST",
            &format!("/catalog/parts/{}/feedback", segment(id)),
            &self.token,
            Some(b),
        )?)
    }

    /// Requests a part the catalog lacks (CLD-050).
    pub fn request_part(&self, r: &PartRequest) -> Result<PartRequestRow, String> {
        self.post("/catalog/requests", r)
    }

    /// The organization's part requests (CLD-050).
    pub fn part_requests(&self) -> Result<Vec<PartRequestRow>, String> {
        self.get("/catalog/requests")
    }

    /// Publishes the viewer form in `file` as the next version of data-management project
    /// `item`'s viewer project (CLD-074).
    pub fn publish_viewer(
        &self,
        item: &str,
        file: &Path,
    ) -> Result<seized_core::viewer::ViewerProject, String> {
        let url = format!("/viewer/items/{}/versions", segment(item));
        Self::answer(self.transport.upload("PUT", &url, &self.token, file)?)
    }

    /// The machine documentations the caller sees (CLD-051).
    pub fn documentations(&self) -> Result<seized_core::documentation::Documentations, String> {
        self.get("/documentations")
    }

    /// Adds stored project `item` to machine documentation `id` (CLD-059).
    pub fn add_to_documentation(&self, id: &str, item: &str) -> Result<(), String> {
        let url = format!("/documentations/{}/projects", segment(id));
        self.post::<_, serde_json::Value>(&url, &serde_json::json!({ "item": item }))
            .map(drop)
    }

    /// The generator libraries the organization shares, as far as the caller may use them
    /// (BLD-001).
    pub fn generator_libraries(&self) -> Result<Vec<SharedLibrary>, String> {
        self.get("/generator/libraries")
    }

    /// Shares the packed generator library in `package`, replacing the one of its name.
    pub fn share_generator_library(&self, package: &Path) -> Result<SharedLibrary, String> {
        let answer = self
            .transport
            .upload("PUT", "/generator/libraries", &self.token, package)?;
        Self::answer(answer)
    }

    /// Shared generator library `id` with its files, into `to`.
    pub fn generator_library(&self, id: &str, to: &Path) -> Result<(), String> {
        let url = format!("/generator/libraries/{}/package", segment(id));
        Self::done(self.transport.download(&url, &self.token, to)?)
    }

    /// The viewer projects the caller sees (CLD-071).
    pub fn viewer_projects(&self) -> Result<Vec<seized_core::viewer::ViewerProject>, String> {
        self.get("/viewer/projects")
    }

    /// Version `number` of viewer project `id`'s form, into `to` (CLD-074).
    pub fn viewer_form(&self, id: &str, number: i64, to: &Path) -> Result<(), String> {
        let url = format!("/viewer/projects/{}/versions/{number}/form", segment(id));
        Self::done(self.transport.download(&url, &self.token, to)?)
    }

    /// Searches viewer project `id`'s pages (CLD-072), the current version unless `version`.
    pub fn viewer_search(
        &self,
        id: &str,
        text: &str,
        version: Option<i64>,
    ) -> Result<Vec<seized_core::viewer::Hit>, String> {
        let mut url = format!(
            "/viewer/projects/{}/search?q={}",
            segment(id),
            segment(text)
        );
        if let Some(v) = version {
            url.push_str(&format!("&version={v}"));
        }
        self.get(&url)
    }

    /// Deletes version `number` of viewer project `id` (CLD-076).
    pub fn delete_viewer_version(
        &self,
        id: &str,
        number: i64,
    ) -> Result<seized_core::viewer::ViewerProject, String> {
        Self::answer(self.transport.send(
            "DELETE",
            &format!("/viewer/projects/{}/versions/{number}", segment(id)),
            &self.token,
            None,
        )?)
    }

    /// Deletes viewer project `id`; its archive stays in data management (CLD-076).
    pub fn delete_viewer_project(&self, id: &str) -> Result<(), String> {
        Self::done(self.transport.send(
            "DELETE",
            &format!("/viewer/projects/{}", segment(id)),
            &self.token,
            None,
        )?)
    }

    /// The organization's viewer tier (CLD-070).
    pub fn viewer_tier(&self) -> Result<seized_core::viewer::Tier, String> {
        self.get("/viewer/tier")
    }

    fn version_path(id: &str, number: i64) -> String {
        format!("/viewer/projects/{}/versions/{number}", segment(id))
    }

    fn post_done<B: Serialize>(&self, path: &str, body: &B) -> Result<(), String> {
        let b = serde_json::to_vec(body).map_err(|e| e.to_string())?;
        Self::done(self.transport.send("POST", path, &self.token, Some(b))?)
    }

    fn delete(&self, path: &str) -> Result<(), String> {
        Self::done(self.transport.send("DELETE", path, &self.token, None)?)
    }

    /// The markups of version `number` of viewer project `id` the caller sees (CLD-078,
    /// CLD-081).
    pub fn markups(&self, id: &str, number: i64) -> Result<markup::Markups, String> {
        self.get(&format!("{}/markups", Self::version_path(id, number)))
    }

    /// A new red-lining in Draft (CLD-078).
    pub fn create_redlining(
        &self,
        id: &str,
        number: i64,
        r: &markup::NewRedlining,
    ) -> Result<markup::Redlining, String> {
        self.post(&format!("{}/redlinings", Self::version_path(id, number)), r)
    }

    /// Changes a red-lining's contents; its creator, in Draft (CLD-078).
    pub fn edit_redlining(
        &self,
        id: &str,
        number: i64,
        markup: &str,
        e: &markup::RedliningEdit,
    ) -> Result<markup::Redlining, String> {
        self.put(
            &format!(
                "{}/redlinings/{}",
                Self::version_path(id, number),
                segment(markup)
            ),
            e,
        )
    }

    /// Sets a red-lining's status with a comment (CLD-079).
    pub fn set_redlining_status(
        &self,
        id: &str,
        number: i64,
        markup: &str,
        change: &markup::StatusChange,
    ) -> Result<markup::Redlining, String> {
        self.post(
            &format!(
                "{}/redlinings/{}/status",
                Self::version_path(id, number),
                segment(markup)
            ),
            change,
        )
    }

    /// Marks a red-lining read or unread for the caller (CLD-078).
    pub fn mark_redlining(
        &self,
        id: &str,
        number: i64,
        markup: &str,
        read: bool,
    ) -> Result<(), String> {
        self.post_done(
            &format!(
                "{}/redlinings/{}/read",
                Self::version_path(id, number),
                segment(markup)
            ),
            &serde_json::json!({ "read": read }),
        )
    }

    /// Marks every red-lining of a version read (CLD-078).
    pub fn mark_all_read(&self, id: &str, number: i64) -> Result<(), String> {
        self.post_done(
            &format!("{}/read", Self::version_path(id, number)),
            &serde_json::json!({}),
        )
    }

    /// Deletes a red-lining; its creator, in Draft (CLD-078).
    pub fn delete_redlining(&self, id: &str, number: i64, markup: &str) -> Result<(), String> {
        self.delete(&format!(
            "{}/redlinings/{}",
            Self::version_path(id, number),
            segment(markup)
        ))
    }

    /// A new green-lining (CLD-081).
    pub fn create_greenlining(
        &self,
        id: &str,
        number: i64,
        g: &markup::NewGreenlining,
    ) -> Result<markup::Greenlining, String> {
        self.post(
            &format!("{}/greenlinings", Self::version_path(id, number)),
            g,
        )
    }

    /// Changes a green-lining (CLD-081).
    pub fn edit_greenlining(
        &self,
        id: &str,
        number: i64,
        markup: &str,
        e: &markup::GreenliningEdit,
    ) -> Result<markup::Greenlining, String> {
        self.put(
            &format!(
                "{}/greenlinings/{}",
                Self::version_path(id, number),
                segment(markup)
            ),
            e,
        )
    }

    /// Deletes a green-lining; its creator (CLD-081).
    pub fn delete_greenlining(&self, id: &str, number: i64, markup: &str) -> Result<(), String> {
        self.delete(&format!(
            "{}/greenlinings/{}",
            Self::version_path(id, number),
            segment(markup)
        ))
    }

    /// Deletes all red-linings and/or green-linings of a version; administrators (CLD-078,
    /// CLD-081). Answers how many went.
    pub fn delete_markups(
        &self,
        id: &str,
        number: i64,
        what: markup::DeleteAll,
    ) -> Result<usize, String> {
        self.post(
            &format!("{}/delete-markups", Self::version_path(id, number)),
            &what,
        )
    }

    /// A viewer project's notification routing (CLD-080).
    pub fn notifiers(&self, id: &str) -> Result<markup::Notifiers, String> {
        self.get(&format!("/viewer/projects/{}/notifiers", segment(id)))
    }

    /// Adds a member or team as a notification target (CLD-080).
    pub fn add_notifier(&self, id: &str, target: &Subject) -> Result<markup::Notifiers, String> {
        self.post(
            &format!("/viewer/projects/{}/notifiers", segment(id)),
            target,
        )
    }

    /// Removes a notification target (CLD-080).
    pub fn remove_notifier(&self, id: &str, target: &Subject) -> Result<markup::Notifiers, String> {
        self.post(
            &format!("/viewer/projects/{}/notifiers/remove", segment(id)),
            target,
        )
    }

    /// Blocks the project's notifications for the caller (CLD-080).
    pub fn block_notifications(&self, id: &str) -> Result<markup::Notifiers, String> {
        self.post(
            &format!("/viewer/projects/{}/block", segment(id)),
            &serde_json::json!({}),
        )
    }

    /// Unblocks member `account`; the project's owner or an administrator (CLD-080).
    pub fn unblock_notifications(
        &self,
        id: &str,
        account: &str,
    ) -> Result<markup::Notifiers, String> {
        self.post(
            &format!(
                "/viewer/projects/{}/unblock/{}",
                segment(id),
                segment(account)
            ),
            &serde_json::json!({}),
        )
    }

    /// The organization's markup text templates (CLD-080).
    pub fn markup_templates(&self) -> Result<Vec<markup::Template>, String> {
        self.get("/viewer/templates")
    }

    pub fn create_markup_template(
        &self,
        t: &markup::TemplateText,
    ) -> Result<markup::Template, String> {
        self.post("/viewer/templates", t)
    }

    pub fn edit_markup_template(
        &self,
        id: &str,
        t: &markup::TemplateText,
    ) -> Result<markup::Template, String> {
        self.put(&format!("/viewer/templates/{}", segment(id)), t)
    }

    pub fn delete_markup_template(&self, id: &str) -> Result<(), String> {
        self.delete(&format!("/viewer/templates/{}", segment(id)))
    }

    /// The caller's markup defaults (CLD-080, CLD-081).
    pub fn markup_settings(&self) -> Result<markup::Settings, String> {
        self.get("/viewer/settings")
    }

    pub fn set_markup_settings(&self, s: &markup::Settings) -> Result<markup::Settings, String> {
        self.put("/viewer/settings", s)
    }

    /// The organization's mails waiting for the operator; administrators (ADR-0152).
    pub fn outbox(&self) -> Result<Vec<markup::OutboxMail>, String> {
        self.get("/mails")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_request_names_this_version() {
        // SYS-012: answered before it reaches the network.
        let agent = super::Http::config("https://acme.example")
            .unwrap()
            .middleware(
                |request: ureq::http::Request<ureq::SendBody>,
                 _: ureq::middleware::MiddlewareNext| {
                    let version = request.headers()[super::VERSION_HEADER].to_str().unwrap();
                    let body = ureq::Body::builder().data(version);
                    Ok(ureq::http::Response::new(body))
                },
            )
            .build()
            .new_agent();
        let mut answer = agent.get("https://acme.example/api/v1/me").call().unwrap();
        assert_eq!(
            answer.body_mut().read_to_string().unwrap(),
            seized_core::APP_VERSION
        );
    }

    #[test]
    fn plain_http_is_insecure_except_on_loopback() {
        assert!(super::insecure("http://cloud.example.com"));
        assert!(!super::insecure("http://127.0.0.1:8650"));
        assert!(!super::insecure("http://localhost/"));
        assert!(!super::insecure("https://cloud.example.com"));
        assert!(!super::insecure("http://[::1]:8650/"));
        assert!(super::loopback("http://127.0.0.2:1") && !super::loopback("https://example.com"));
    }
}
