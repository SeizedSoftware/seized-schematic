//! Signing in to the online services from the program (CLD-003, CLD-011; ADR-0322): through
//! the browser, which knows every kind of account, or here with an e-mail address and
//! password, or with an access token.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use eframe::egui;
use seized_cloud::Client;
use seized_core::cloud_accounts::{Device, Session, SignedIn, Step};

use crate::cloud_ui::Connection;
use crate::i18n::I18n;
use crate::state::AppState;

/// How often a program asks whether the person has answered in the browser.
const ASK: Duration = Duration::from_secs(2);

/// What the server calls this program: the name of the computer tells its sign-ins apart.
fn program_name() -> String {
    match std::env::var(if cfg!(windows) {
        "COMPUTERNAME"
    } else {
        "HOSTNAME"
    }) {
        Ok(c) if !c.trim().is_empty() => format!("{} ({})", seized_core::APP_NAME, c.trim())
            .chars()
            .filter(|c| !c.is_control())
            .take(100)
            .collect(),
        _ => seized_core::APP_NAME.to_string(),
    }
}

/// How far a sign-in is.
#[derive(Default)]
enum Stage {
    #[default]
    Start,
    /// The person answers in the browser, where the code is typed.
    Browser {
        device: Device,
        answer: Receiver<Result<SignedIn, String>>,
        /// Gone, the thread asking stops.
        _waiting: Arc<()>,
    },
    /// The second factor is missing; the client carries the begun sign-in.
    Code(Connection),
    Choose(Connection, Box<Session>),
}

/// The sign-in as it is entered.
#[derive(Default)]
pub struct SignIn {
    pub url: String,
    email: String,
    password: String,
    token: String,
    code: String,
    stage: Stage,
    pub error: Option<String>,
}

/// What the person asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ask {
    Browser,
    OpenBrowser,
    Password,
    Token,
    Code,
    Organization(String),
    Back,
}

impl SignIn {
    /// A sign-in at the server used last.
    pub fn at(url: &str) -> SignIn {
        SignIn {
            url: url.to_string(),
            ..SignIn::default()
        }
    }

    fn connection(&self, token: &str) -> Connection {
        Connection {
            url: self.url.trim().trim_end_matches('/').to_string(),
            token: token.trim().to_string(),
        }
    }

    /// Goes on with `session` of connection `c`: the connection once it is ready.
    fn reached(&mut self, c: Connection, session: Session) -> Result<Option<Connection>, String> {
        self.stage = Stage::Start;
        match session.step {
            Step::Ready => return Ok(Some(c)),
            Step::Code => self.stage = Stage::Code(c),
            Step::Choose => self.stage = Stage::Choose(c, Box::new(session)),
            step => return Err(seized_cloud::browser_step(step).unwrap_or_default().into()),
        }
        Ok(None)
    }

    fn signed_in(&mut self, s: SignedIn) -> Result<Option<Connection>, String> {
        let secret = s.secret.ok_or("The server sent no sign-in")?;
        let c = self.connection(&secret);
        self.reached(c, s.session)
    }

    fn client(&self, state: &AppState, token: &str) -> Result<Client, String> {
        if self.url.trim().is_empty() {
            return Err("Enter the server".into());
        }
        Ok(state.client_at(&self.connection(token)))
    }

    fn run(&mut self, state: &AppState, ask: Ask) -> Result<Option<Connection>, String> {
        match ask {
            Ask::Back => {
                self.stage = Stage::Start;
                Ok(None)
            }
            Ask::Token => {
                let c = self.connection(&self.token);
                if c.token.is_empty() {
                    return Err("Enter a token".into());
                }
                // Only one the server knows is kept.
                self.client(state, &c.token)?.me().map(|_| Some(c))
            }
            Ask::Password => {
                let client = self.client(state, "")?;
                let signed = client.sign_in(&self.email, &self.password, &program_name());
                self.password.clear();
                self.signed_in(signed?)
            }
            Ask::Code => {
                let Stage::Code(c) = &self.stage else {
                    return Ok(None);
                };
                let c = c.clone();
                let code = std::mem::take(&mut self.code);
                let session = state.client_at(&c).sign_in_code(&code)?;
                self.reached(c, session)
            }
            Ask::Organization(id) => {
                let Stage::Choose(c, _) = &self.stage else {
                    return Ok(None);
                };
                let c = c.clone();
                let session = state.client_at(&c).choose_organization(&id)?;
                self.reached(c, session)
            }
            Ask::Browser => {
                let client = self.client(state, "")?;
                let device = client.start_device(&program_name())?;
                let (tx, answer) = channel();
                let asked = device.clone();
                let waiting = Arc::new(());
                let wanted = Arc::downgrade(&waiting);
                std::thread::spawn(move || {
                    // Ends with an answer, and with an error when the code has run out.
                    while wanted.strong_count() > 0 {
                        match client.poll_device(&asked) {
                            Ok(None) => std::thread::sleep(ASK),
                            Ok(Some(s)) => return drop(tx.send(Ok(s))),
                            Err(e) => return drop(tx.send(Err(e))),
                        }
                    }
                });
                self.stage = Stage::Browser {
                    device,
                    answer,
                    _waiting: waiting,
                };
                self.open_browser(state)?;
                Ok(None)
            }
            Ask::OpenBrowser => self.open_browser(state).map(|()| None),
        }
    }

    fn open_browser(&self, state: &AppState) -> Result<(), String> {
        let Stage::Browser { device, .. } = &self.stage else {
            return Ok(());
        };
        let settings = seized_cloud::network::Settings::load(&state.config.root)?;
        let single = if settings.single_sign_on {
            "/single"
        } else {
            ""
        };
        state.open_sign_in_page(&settings.browser, &format!("{}{single}", device.url))
    }

    /// Takes the browser's answer when there is one.
    fn poll(&mut self) -> Result<Option<Connection>, String> {
        let Stage::Browser { answer, .. } = &self.stage else {
            return Ok(None);
        };
        match answer.try_recv() {
            Err(TryRecvError::Empty) => Ok(None),
            Ok(Ok(s)) => self.signed_in(s),
            Ok(Err(e)) => {
                self.stage = Stage::Start;
                Err(e)
            }
            Err(TryRecvError::Disconnected) => {
                self.stage = Stage::Start;
                Err("The sign-in ended".into())
            }
        }
    }

    /// Draws the sign-in; the connection once somebody is signed in.
    pub fn ui(&mut self, state: &AppState, ui: &mut egui::Ui, i: &I18n) -> Option<Connection> {
        let mut ask = None;
        let entered = |ui: &egui::Ui, r: &egui::Response| {
            r.lost_focus() && ui.input(|k| k.key_pressed(egui::Key::Enter))
        };
        match &self.stage {
            Stage::Start => {
                ui.horizontal_wrapped(|ui| {
                    let l = ui.label(i.tr("Server"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.url)
                            .hint_text("https://cloud.example.com")
                            .desired_width(300.0),
                    )
                    .labelled_by(l.id);
                });
                if seized_cloud::insecure(&self.url) {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        i.tr("The sign-in would travel unencrypted: use an https:// server"),
                    );
                }
                if ui.button(i.tr("Sign in in the browser")).clicked() {
                    ask = Some(Ask::Browser);
                }
                egui::CollapsingHeader::new(i.tr("With e-mail address and password")).show(
                    ui,
                    |ui| {
                        egui::Grid::new("cloud_password").show(ui, |ui| {
                            let l = ui.label(i.tr("E-mail address"));
                            let e = egui::TextEdit::singleline(&mut self.email);
                            ui.add(e.desired_width(260.0)).labelled_by(l.id);
                            ui.end_row();
                            let l = ui.label(i.tr("Password"));
                            let p = egui::TextEdit::singleline(&mut self.password).password(true);
                            let r = ui.add(p.desired_width(260.0)).labelled_by(l.id);
                            if entered(ui, &r) {
                                ask = Some(Ask::Password);
                            }
                            ui.end_row();
                        });
                        if ui.button(i.tr("Sign in")).clicked() {
                            ask = Some(Ask::Password);
                        }
                    },
                );
                egui::CollapsingHeader::new(i.tr("With an access token")).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let l = ui.label(i.tr("Access token"));
                        let t = egui::TextEdit::singleline(&mut self.token).password(true);
                        let r = ui.add(t).labelled_by(l.id);
                        if ui.button(i.tr("Connect")).clicked() || entered(ui, &r) {
                            ask = Some(Ask::Token);
                        }
                    });
                });
            }
            Stage::Browser { device, .. } => {
                ui.label(i.tr("Type this code on the page that has opened in the browser:"));
                ui.heading(egui::RichText::new(&device.code).monospace());
                ui.horizontal_wrapped(|ui| {
                    ui.spinner();
                    if ui.button(i.tr("Open the page again")).clicked() {
                        ask = Some(Ask::OpenBrowser);
                    }
                    if ui.button(i.tr("Cancel")).clicked() {
                        ask = Some(Ask::Back);
                    }
                });
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            }
            Stage::Code(_) => {
                ui.label(i.tr("Enter the code of the authenticator app, or a recovery code."));
                ui.horizontal(|ui| {
                    let l = ui.label(i.tr("Code"));
                    let r = ui.text_edit_singleline(&mut self.code).labelled_by(l.id);
                    if ui.button(i.tr("Sign in")).clicked() || entered(ui, &r) {
                        ask = Some(Ask::Code);
                    }
                    if ui.button(i.tr("Cancel")).clicked() {
                        ask = Some(Ask::Back);
                    }
                });
            }
            Stage::Choose(_, session) => {
                ui.label(i.tr("Select organization"));
                let member = session.identity.iter().flat_map(|p| &p.organizations);
                // The program works in company organizations.
                for m in member.filter(|m| {
                    m.deleted.is_none()
                        && m.kind == seized_core::cloud_accounts::OrganizationKind::Company
                }) {
                    if ui.button(&m.name).clicked() {
                        ask = Some(Ask::Organization(m.organization.clone()));
                    }
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    ask = Some(Ask::Back);
                }
            }
        }
        let done = match ask {
            Some(ask) => {
                self.error = None;
                self.run(state, ask)
            }
            None => self.poll(),
        };
        let done = done.unwrap_or_else(|e| {
            self.error = Some(e);
            None
        });
        let error = self.error.as_deref().map(|e| i.tr(e).to_string());
        crate::backstage::show_error(ui, &error);
        done
    }
}
