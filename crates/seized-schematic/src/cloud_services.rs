//! The online services in the program (ADR-0322; spec UI-026, NEWS-031, CLD-007): what the
//! signed-in member may use as a generated ribbon tab, and the dashboard that a button at the
//! right of the command bar opens.

use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use eframe::egui;
use seized_cloud::Client;
use seized_core::action::{ActionDef, ActionError, ActionRegistry, Param};
use seized_core::assistant::Availability;
use seized_core::cloud::Me;
use seized_core::cloud_accounts::{Notice, NoticeKind, Product, ProductRole, Session, Tile};
use seized_core::ribbon::{Command, Entry, Group, Item, Tab};

use crate::app::SeizedSchematicApp;
use crate::cloud_sign_in::SignIn;
use crate::cloud_ui::{Connection, load_connection, save_connection};
use crate::state::AppState;

/// The id of the generated tab.
pub const SERVICES_TAB: &str = "services";
/// Opens one service; only the generated tab and the dashboard name it.
pub const OPEN: &str = "data.online_service";

/// Who is signed in and what they may use.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub me: Me,
    pub tiles: Vec<Tile>,
    pub notices: Vec<Notice>,
    /// None when the connection is a token instead of a sign-in.
    pub session: Option<Session>,
    /// CLD-041: the portal has something for this member.
    pub portal: bool,
    /// CLD-008: the member can use the assistant, or set it up.
    pub assistant: bool,
}

impl Info {
    fn ask(client: &Client) -> Result<Info, String> {
        Ok(Info {
            me: client.me()?,
            tiles: client.tiles()?,
            notices: client.notices()?,
            session: client.session().ok(),
            portal: client.portal_access().is_ok_and(|a| a.portal),
            // A server from before the assistant knows nothing of it.
            assistant: client.assistant().is_ok_and(|a| match a.availability {
                Availability::Ready => true,
                Availability::NoKey => a.manages,
                Availability::CompanyOnly | Availability::NotOffered => false,
            }),
        })
    }

    /// The member's role in service `p`.
    pub fn role(&self, p: Product) -> Option<ProductRole> {
        self.tiles.iter().find(|t| t.product == p).map(|t| t.role)
    }

    fn unread(&self) -> usize {
        self.notices.iter().filter(|n| !n.read).count()
    }
}

/// The online services as the program knows them.
#[derive(Default)]
pub struct Services {
    pub info: Option<Info>,
    asking: Option<Receiver<Result<Info, String>>>,
    error: Option<String>,
    pub dashboard: bool,
    sign_in: Option<SignIn>,
}

/// The command of the program that shows service `p`; none for one that has a page only, or
/// nothing at all.
fn command_of(p: Product) -> Option<&'static str> {
    match p {
        Product::DataManagement | Product::Library => Some("data.cloud"),
        Product::Portal | Product::PartRequests => Some("parts.catalog"),
        Product::Typicals => Some("tools.project_generator"),
        _ => None,
    }
}

/// The services among `tiles` that can be opened.
fn offered(tiles: &[Tile]) -> impl Iterator<Item = &Tile> {
    tiles
        .iter()
        .filter(|t| t.page.is_some() || command_of(t.product).is_some())
}

/// Forgets the connection kept in `config` and ends its sign-in at the server, as far as that
/// can be reached.
pub fn forget_connection(config: &Path, client: Option<&Client>) {
    if let Some(client) = client.cloned() {
        // Nobody waits for a server that does not answer.
        std::thread::spawn(move || client.sign_out());
    }
    let _ = std::fs::remove_file(crate::cloud_ui::connection_file(config));
}

impl AppState {
    /// A client for the server of connection `c`.
    pub(crate) fn client_at(&self, c: &Connection) -> Client {
        match &self.cloud_transport {
            Some(t) => Client::with(t.clone(), &c.token),
            None => Client::new(&c.url, &c.token),
        }
    }

    /// Asks the server in the background what the kept connection opens; nothing without one.
    pub fn check_services(&mut self) {
        let Some(c) = load_connection(&self.config.root) else {
            self.services.info = None;
            self.portal_allowed = None;
            return;
        };
        let client = self.client_at(&c);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            // Nobody waits any more when the program has ended.
            let _ = tx.send(Info::ask(&client));
        });
        self.services.asking = Some(rx);
    }

    /// Takes the server's answer; whether it is still awaited.
    pub(crate) fn poll_services(&mut self) -> bool {
        let Some(rx) = &self.services.asking else {
            return false;
        };
        let answer = match rx.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(a) => a,
            Err(TryRecvError::Disconnected) => Err("The server's answer was lost".into()),
        };
        self.services.asking = None;
        match answer {
            Ok(info) => {
                self.portal_allowed = Some(info.portal);
                self.services.info = Some(info);
                self.services.error = None;
            }
            // Out of reach is no message at the start (SYS-017): the dashboard says it.
            Err(e) => {
                self.portal_allowed = None;
                self.services.info = None;
                self.services.error = Some(e);
            }
        }
        false
    }

    /// Keeps connection `c` somebody signed in with and asks what it opens.
    pub(crate) fn cloud_signed_in(&mut self, c: &Connection) -> Result<(), String> {
        save_connection(&self.config.root, c)?;
        self.check_services();
        self.cloud_connection_changed();
        Ok(())
    }

    /// Signs out of the server and forgets the connection.
    pub fn cloud_sign_out(&mut self) {
        let kept = load_connection(&self.config.root);
        let client = kept.map(|c| self.client_at(&c));
        forget_connection(&self.config.root, client.as_ref());
        self.services = Services {
            dashboard: self.services.dashboard,
            ..Services::default()
        };
        self.assistant = Default::default();
        self.portal_allowed = None;
        if let Some(d) = &mut self.cloud_dialog {
            *d = crate::cloud_ui::CloudDialog::default();
        }
        self.cloud_connection_changed();
    }

    /// Opens web page `url` of the server in program `browser`, or the default one.
    pub(crate) fn open_sign_in_page(&self, browser: &str, url: &str) -> Result<(), String> {
        // The address comes from the server: nothing but a web page is opened.
        if !url.starts_with("https://") && !url.starts_with("http://") {
            return Err(format!("{url} is no web page"));
        }
        (self.open_page)(browser.trim(), url)
    }

    /// The generated tab with a button for each service (UI-026); none when nobody is signed
    /// in or nothing can be opened.
    pub(crate) fn services_tab(&self) -> Option<Tab> {
        let info = self.services.info.as_ref()?;
        let items: Vec<Item> = offered(&info.tiles)
            .map(|t| {
                let mut e = Entry::new(OPEN);
                e.command = Command::with(OPEN, &[("service", t.product.key())]);
                e.label = Some(t.product.label().into());
                Item::Button(e)
            })
            .collect();
        (!items.is_empty()).then(|| Tab {
            id: SERVICES_TAB.into(),
            title: "Online services".into(),
            context: false,
            hidden: false,
            groups: vec![
                Group {
                    id: "services.open".into(),
                    title: info.me.organization_name.clone(),
                    items,
                },
                Group {
                    id: "services.dashboard".into(),
                    title: "Cloud dashboard".into(),
                    items: vec![Item::Button(Entry::new("data.dashboard"))],
                },
            ],
        })
    }

    fn open_service(&mut self, key: &str) -> Result<(), String> {
        let product = Product::from_key(key).ok_or_else(|| format!("{key} is no service"))?;
        let info = self.services.info.as_ref().ok_or("Sign in first")?;
        let tile = offered(&info.tiles)
            .find(|t| t.product == product)
            .ok_or("Your roles do not include this service")?;
        match (command_of(product), &tile.page) {
            (Some(id), _) => self
                .run_action(None, id, &mut seized_core::action::ActionContext::new())
                .map(drop)
                .map_err(|e| e.to_string()),
            (None, Some(page)) => {
                let c = load_connection(&self.config.root).ok_or("Sign in first")?;
                let url = format!("{}{page}", c.url.trim_end_matches('/'));
                self.open_sign_in_page("", &url)
            }
            (None, None) => Ok(()),
        }
    }
}

/// What notice `n` says.
fn notice_text(n: &Notice, i: &crate::i18n::I18n) -> String {
    let text = match n.kind {
        NoticeKind::Published => i.tr("{} is published"),
        NoticeKind::OlderVersion => i.tr("{} is ready for the older version"),
        NoticeKind::Joined => i.tr("{} joined the organization"),
        NoticeKind::RolesChanged => i.tr("Your roles in {} changed"),
        NoticeKind::MainAdministrator => i.tr("You are the main administrator of {}"),
    };
    text.replace("{}", &n.subject)
}

impl SeizedSchematicApp {
    /// The button at the right of the command bar while a connection is kept (NEWS-031).
    pub(crate) fn dashboard_button(&mut self, ui: &mut egui::Ui) {
        let services = &self.state.services;
        if services.info.is_none() && services.error.is_none() {
            return;
        }
        let i = self.state.i18n.clone();
        let unread = services.info.as_ref().map_or(0, Info::unread);
        let name = match unread {
            0 => i.tr("Cloud dashboard").to_string(),
            n => format!("{} ({n})", i.tr("Cloud dashboard")),
        };
        let size = (ui.text_style_height(&egui::TextStyle::Button) * 1.35).round();
        let colour = ui.visuals().strong_text_color();
        let button = match crate::icons::image(ui.ctx(), "data.dashboard", size, colour) {
            Some(img) if unread == 0 => egui::Button::image(img),
            Some(img) => egui::Button::image_and_text(img, unread.to_string()),
            None => egui::Button::new(&name),
        };
        let r = ui.add(button).on_hover_text(&name);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        if r.clicked() {
            self.state.services.dashboard = !self.state.services.dashboard;
        }
    }

    /// The dashboard: the sign-in, or the member with the same commands as the ribbon tab and
    /// what is new.
    pub(crate) fn dashboard(&mut self, ctx: &egui::Context) {
        if self.state.poll_services() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if !self.state.services.dashboard {
            return;
        }
        let i = self.state.i18n.clone();
        let mut open = true;
        let (mut out, mut again, mut read) = (false, false, false);
        egui::Window::new(i.tr("Cloud dashboard"))
            .id(egui::Id::unique("cloud_dashboard"))
            // Below the ribbon, whose tab of the services it would cover.
            .default_pos((24.0, 160.0))
            .open(&mut open)
            .default_width(420.0)
            .show(ctx, |ui| {
                let Some(info) = self.state.services.info.clone() else {
                    if self.state.services.asking.is_some() {
                        ui.spinner();
                        return;
                    }
                    let mut form = self.state.services.sign_in.take().unwrap_or_else(|| {
                        let kept = load_connection(&self.state.config.root);
                        let mut form = SignIn::at(&kept.map(|c| c.url).unwrap_or_default());
                        form.error = self.state.services.error.clone();
                        form
                    });
                    match form.ui(&self.state, ui, &i) {
                        Some(c) => {
                            if let Err(e) = self.state.cloud_signed_in(&c) {
                                self.state.report_error(e);
                            }
                        }
                        None => self.state.services.sign_in = Some(form),
                    }
                    return;
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!(
                        "{} · {}",
                        info.me.account.name, info.me.organization_name
                    ));
                    again = ui.button(i.tr("Refresh")).clicked();
                    out = ui.button(i.tr("Sign out")).clicked();
                    crate::assistant_ui::button(&mut self.state, ui);
                });
                ui.separator();
                match self.state.services_tab() {
                    Some(tab) => self.group_strip(ui, &tab.groups[..1]),
                    None => {
                        ui.label(i.tr("Your roles include no service yet: ask your administrator"));
                    }
                }
                crate::improvement::choice(&mut self.state, ui);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.strong(i.tr("Notifications"));
                    read = info.unread() > 0 && ui.small_button(i.tr("Mark all read")).clicked();
                });
                if info.notices.is_empty() {
                    ui.weak(i.tr("Nothing new"));
                }
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .show(ui, |ui| {
                        for n in &info.notices {
                            let text = notice_text(n, &i);
                            if n.read {
                                ui.label(text);
                            } else {
                                ui.strong(text);
                            }
                        }
                    });
            });
        self.state.services.dashboard = open;
        if out {
            self.state.cloud_sign_out();
        }
        if read && let Some(c) = load_connection(&self.state.config.root) {
            if let Err(e) = self.state.client_at(&c).read_notices() {
                self.state.report_error(e);
            }
            again = true;
        }
        if again {
            self.state.check_services();
        }
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "data.dashboard",
            "Cloud dashboard…",
            "Sign in to the online services, open those of the organization and see what is new",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.services.dashboard = true;
            if s.services.info.is_some() {
                s.check_services();
            }
            Ok::<(), ActionError>(())
        },
    );
    const PARAMS: &[Param] = &[Param::required("service", "The service")];
    r.register(
        ActionDef::new(
            OPEN,
            "Open online service",
            "Open a service of the organization in the program or in the browser",
        )
        .params(PARAMS)
        .channels(crate::actions::NOT_ON_RIBBON)
        .ui_only(),
        |s: &mut AppState, c| {
            let service = c.get("service").unwrap_or_default().to_string();
            s.open_service(&service).map_err(ActionError::Failed)
        },
    );
}
