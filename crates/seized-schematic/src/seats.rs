//! Which modules this start of the program may use (T14.32, ADR-0307; spec SYS-018, SYS-022 to
//! SYS-025): everything, unless the installation has a module policy, a seat server or a
//! borrowed seat. A help for organizations that share what they have, no protection: the
//! program is open source.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use seized_cloud::seats::{Client, Error, Kept, Seat, State};
use seized_core::features;
use seized_core::seats::{Caller, Choice, Confirmation, FORMAT, Lent, PROTOCOL, Policy, Refusal};

use crate::state::AppState;

/// The company's seat server, for workstations that name none themselves.
pub const SERVER_SETTING: &str = "company.seats.server";
/// The module policy's file, beside the program or in the configuration folder.
const POLICY_FILE: &str = "modules.toml";
/// How often the seat is looked at.
const RHYTHM: Duration = Duration::from_secs(1);

/// Commands that work without a seat: to get one, to find out why there is none, and to leave
/// without losing work.
const ALWAYS: [&str; 9] = [
    "app.backstage",
    "app.exit",
    "config.save",
    "project.close",
    "project.close_all",
    "tools.messages",
    "tools.network",
    "tools.seats",
    "view.system_messages",
];

/// What the command line says about seats (AUTO-009).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Start {
    /// `/Variant`: the bundle, by name.
    pub bundle: Option<String>,
    /// `/License`: the module policy's file.
    pub policy: Option<PathBuf>,
    /// `/User` with `/Password`: an account of the seat server's own.
    pub account: Option<(String, String)>,
    /// `/ReturnLicense`
    pub give_back: bool,
    /// `/RequestOfflineLicense`: where to write the request file.
    pub request: Option<PathBuf>,
    /// `/OfflineLicense`: the confirmation file.
    pub confirmation: Option<PathBuf>,
    /// Nobody is asked anything: `/NoLicenseDialog`, or there is no window.
    pub silent: bool,
}

/// Where the right to use modules comes from.
pub enum Source {
    /// Nobody limits it (SYS-017).
    Everything,
    Policy(PathBuf),
    Loan(Box<Lent>),
    Server(Seat),
    /// A seat is needed and there is none, with the reason.
    Nothing(String),
}

/// The modules of this start.
pub struct Seats {
    pub source: Source,
    /// The modules that may be used; none for all.
    allowed: Option<BTreeSet<String>>,
    /// Why nothing goes on at the moment.
    lost: Option<String>,
    /// The password of the seat server's account, for this run only.
    pub password: Option<String>,
    looked: Instant,
    /// Until when Shift opens the seat window at the start (SYS-023).
    pub greeting: Option<Instant>,
    pub tool: Option<Box<crate::seats_ui::SeatTool>>,
}

impl Default for Seats {
    fn default() -> Self {
        Seats {
            source: Source::Everything,
            allowed: None,
            lost: None,
            password: None,
            looked: Instant::now(),
            greeting: None,
            tool: None,
        }
    }
}

impl Seats {
    fn set(&mut self, source: Source, allowed: Option<BTreeSet<String>>) {
        self.lost = match &source {
            Source::Nothing(why) => Some(why.clone()),
            _ => None,
        };
        self.source = source;
        self.allowed = allowed;
    }

    /// Why the program cannot be used now.
    pub fn lost(&self) -> Option<&str> {
        self.lost.as_deref()
    }
}

/// Whether the session is shown on another computer: a seat borrowed in it would stay here
/// (SYS-025).
pub fn is_remote_session() -> bool {
    let set = |name: &str| std::env::var_os(name).is_some();
    std::env::var("SESSIONNAME").is_ok_and(|s| s.to_uppercase().starts_with("RDP-"))
        || set("XRDP_SESSION")
}

/// The bundles offered at `server`, or at `standby` while it stands in, and the server that
/// answered.
pub fn choices(server: &str, standby: &str, who: &Caller) -> Result<(String, Vec<Choice>), Error> {
    let at = |s: &str| -> Result<(String, Vec<Choice>), Error> {
        let c = Client::new(s)?;
        c.choices(who).map(|all| (server.to_string(), all))
    };
    at(server).or_else(|e| {
        if e.unreachable && !standby.is_empty() {
            at(standby).map_err(|_| e)
        } else {
            Err(e)
        }
    })
}

/// Reads the confirmation file `path` for the request this computer made.
pub fn confirmation(path: &Path, kept: &Kept, now: i64) -> Result<Lent, String> {
    let wrong = |e: &str| format!("{}: {e}", path.display());
    let text = std::fs::read_to_string(path).map_err(|e| wrong(&e.to_string()))?;
    let c: Confirmation = serde_json::from_str(&text)
        .map_err(|_| wrong("this is no confirmation file of a seat server"))?;
    if c.seat_confirmation > FORMAT {
        return Err(wrong(
            "a newer version of the program is needed for this file",
        ));
    }
    if kept.request.as_ref().is_none_or(|r| r.number != c.number) {
        return Err(wrong(
            "the file does not belong to the last request of this computer",
        ));
    }
    if c.loan.loan.until <= now {
        return Err(wrong("the period of the borrowed seat is over"));
    }
    Ok(c.loan)
}

impl AppState {
    /// What this computer keeps of its seat server. The company names one for everybody.
    pub fn kept_seats(&self) -> Result<Kept, String> {
        let mut kept = Kept::load(&self.config.root)?;
        if kept.server.is_empty() {
            kept.server = self.settings.text(SERVER_SETTING).trim().to_string();
        }
        Ok(kept)
    }

    /// Who asks the seat server: the operating system's account, or the one the seat server
    /// keeps itself.
    pub fn seat_caller(&self, account: &str) -> Caller {
        let own = !account.is_empty();
        Caller {
            protocol: PROTOCOL,
            version: seized_core::APP_VERSION.into(),
            user: if own {
                account.to_string()
            } else {
                self.env
                    .identity()
                    .map_or_else(|_| self.env.user(), |i| i.name)
            },
            computer: self.env.host(),
            password: self.seats.password.clone().filter(|_| own),
        }
    }

    /// Finds out which modules this start may use, and takes a seat where that needs one.
    pub fn begin_seats(&mut self, start: &Start) {
        let kept = match self.prepare_seats(start) {
            Ok(k) => k,
            Err(e) => {
                self.report_error(e.clone());
                self.seats.set(Source::Nothing(e), None);
                self.after_seats(start.silent);
                return;
            }
        };
        let now = self.env.now();
        let mut over = None;
        if let Some(l) = &kept.loan {
            if now < l.loan.until {
                let modules = l.loan.modules.clone();
                self.seats
                    .set(Source::Loan(Box::new(l.clone())), Some(modules));
                self.after_seats(start.silent);
                return;
            }
            over = Some(self.over(l));
        }
        if !kept.server.is_empty() {
            self.seat_at_start(start, kept);
        } else if let Some(why) = over {
            self.seats.set(Source::Nothing(why), None);
        } else {
            match self.policy(start.policy.as_deref()) {
                Ok(None) => self.seats.set(Source::Everything, None),
                Ok(Some((file, p))) => {
                    self.seats.set(Source::Policy(file), Some(p.modules()));
                }
                Err(e) => {
                    self.report_error(e.clone());
                    self.seats.set(Source::Nothing(e), None);
                }
            }
            if start.bundle.is_some() {
                self.report_error(
                    "Command line: /Variant needs a seat server, which gives out bundles",
                );
            }
        }
        self.after_seats(start.silent);
    }

    fn over(&self, l: &Lent) -> String {
        let until = self.shown_time(l.loan.until);
        format!("{} {until}", self.i18n.tr("The borrowed seat ended:"))
    }

    pub fn shown_time(&self, secs: i64) -> String {
        self.display_format().date_time.date_time(secs)
    }

    /// What the command line wants done before a seat is taken.
    fn prepare_seats(&mut self, start: &Start) -> Result<Kept, String> {
        let mut kept = self.kept_seats()?;
        if let Some((user, password)) = &start.account {
            kept.account = user.clone();
            self.seats.password = Some(password.clone());
        }
        if let Some(file) = &start.confirmation {
            kept.loan = Some(confirmation(file, &kept, self.env.now())?);
            kept.request = None;
            kept.save(&self.config.root)?;
        }
        if start.give_back
            && let Some(l) = kept.loan.take()
        {
            Client::new(&l.server)?
                .give_back(&l.loan.id)
                .or_else(|e| match e.why {
                    // It is back already, or its period is over.
                    Some(Refusal::NoSeat) => Ok(()),
                    _ => Err(e),
                })?;
            kept.save(&self.config.root)?;
        }
        if let Some(file) = &start.request {
            self.write_seat_request(&mut kept, 30, file)?;
        }
        Ok(kept)
    }

    /// Writes a request file for `days` to `file`: for a new loan, or for more days of the one
    /// there is.
    pub fn write_seat_request(
        &self,
        kept: &mut Kept,
        days: u32,
        file: &Path,
    ) -> Result<(), String> {
        let who = self.seat_caller(&kept.account);
        let r = seized_core::seats::RequestFile {
            seat_request: FORMAT,
            number: crate::mcp_tokens::random_token(),
            user: who.user,
            computer: who.computer,
            days,
            extend: kept
                .loan
                .as_ref()
                .filter(|l| self.env.now() < l.loan.until)
                .map(|l| l.loan.id.clone())
                .unwrap_or_default(),
        };
        let text = serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?;
        std::fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        kept.request = Some(r);
        kept.save(&self.config.root)
    }

    /// The module policy: of file `given`, beside the program, or in the configuration folder.
    fn policy(&self, given: Option<&Path>) -> Result<Option<(PathBuf, Policy)>, String> {
        let beside = crate::prefs_ui::install_dir().join(POLICY_FILE);
        let kept = self.config.root.join(POLICY_FILE);
        let file = match given {
            Some(f) => f.to_path_buf(),
            None => match [beside, kept].into_iter().find(|f| f.is_file()) {
                Some(f) => f,
                None => return Ok(None),
            },
        };
        let wrong = |e: String| format!("{}: {e}", file.display());
        let text = std::fs::read_to_string(&file).map_err(|e| wrong(e.to_string()))?;
        let p = Policy::parse(&text).map_err(wrong)?;
        Ok(Some((file, p)))
    }

    /// Takes a seat at the start: the bundle the command line names, the one always used, the
    /// only one there is, or the one the user chooses in the seat window.
    fn seat_at_start(&mut self, start: &Start, kept: Kept) {
        let who = self.seat_caller(&kept.account);
        let known = if start.bundle.is_none() && (kept.always || start.silent) {
            Ok(Some(
                kept.bundle.unwrap_or(seized_core::seats::DEFAULT_BUNDLE),
            ))
        } else {
            choices(&kept.server, &kept.standby, &who).and_then(|(_, all)| match &start.bundle {
                Some(name) => all
                    .iter()
                    .find(|c| c.name.eq_ignore_ascii_case(name))
                    .map(|c| Some(c.id))
                    .ok_or_else(|| {
                        let what = self.i18n.tr("The seat server offers no bundle");
                        format!("{what} '{name}'").into()
                    }),
                None => match &all[..] {
                    [] => Err(Error {
                        why: Some(Refusal::NotPermitted),
                        text: Refusal::NotPermitted.text().into(),
                        unreachable: false,
                    }),
                    [one] => Ok(Some(one.id)),
                    _ => Ok(None),
                },
            })
        };
        match known {
            Ok(Some(bundle)) => {
                let always = kept.always;
                if let Err(e) = self.take_seat(kept, bundle, always) {
                    self.no_seat(&e);
                }
            }
            Ok(None) => self.seats.set(
                Source::Nothing("Choose the bundle to start with".into()),
                None,
            ),
            Err(e) => self.no_seat(&e.text),
        }
    }

    fn no_seat(&mut self, why: &str) {
        self.log_message(
            seized_store::system_log::modules::APPLICATION,
            5,
            seized_store::system_log::Severity::Warning,
            why,
            None,
        );
        self.seats.set(Source::Nothing(why.to_string()), None);
    }

    /// Starts with bundle `bundle` at the server `kept` names, and keeps the choice.
    pub fn take_seat(&mut self, mut kept: Kept, bundle: u32, always: bool) -> Result<(), String> {
        let who = self.seat_caller(&kept.account);
        let seat = Seat::start(&kept.server, &kept.standby, who, bundle)?;
        (kept.bundle, kept.always) = (Some(bundle), always);
        self.hold_seat(kept, seat)
    }

    /// Goes on with `seat`, which was taken as `kept` says.
    pub fn hold_seat(&mut self, mut kept: Kept, seat: Seat) -> Result<(), String> {
        let (_, standby) = seat.servers();
        if !standby.is_empty() {
            kept.standby = standby;
        }
        let modules = seat.choice().modules;
        self.seats.set(Source::Server(seat), Some(modules));
        kept.save(&self.config.root)
    }

    /// What follows from the modules there are now.
    pub fn after_seats(&mut self, silent: bool) {
        if self.seats.lost.is_some() && !silent && self.seats.tool.is_none() {
            self.open_seat_tool();
        }
        // The interface's language is a module too; English belongs to the base.
        if let Some(m) = features::language(self.i18n.lang())
            && self.permits(m)
            && let Err(e) = self.need_module(m)
        {
            self.report_error(e);
            if let Some(a) = &mut self.seats.allowed {
                a.remove(m);
            }
        }
        self.apply_settings();
    }

    /// Whether module `key` may be used. What needs a seat that is lost for the moment is still
    /// shown.
    pub fn permits(&self, key: &str) -> bool {
        self.seats.allowed.as_ref().is_none_or(|a| a.contains(key))
    }

    /// Whether every module that command `id` needs may be used.
    pub fn permits_command(&self, id: &str) -> bool {
        self.seats.allowed.is_none() || features::needed(id).all(|m| self.permits(m))
    }

    /// Makes sure that module `key` may be used now: with a seat server it is occupied the
    /// first time (SYS-022).
    pub fn need_module(&mut self, key: &str) -> Result<(), String> {
        if let Some(why) = &self.seats.lost {
            return Err(self.i18n.tr(why).to_string());
        }
        let label = features::module(key).map_or(key, |m| m.label);
        if !self.permits(key) {
            return Err(format!(
                "{} {}",
                self.i18n.tr("Not among the modules available to you:"),
                self.i18n.tr(label)
            ));
        }
        match &self.seats.source {
            Source::Server(seat) => seat
                .occupy(key)
                .map_err(|e| format!("{}: {}", self.i18n.tr(label), self.i18n.tr(&e.text))),
            _ => Ok(()),
        }
    }

    /// Makes sure that command `id` may run now.
    pub fn need_command(&mut self, id: &str) -> Result<(), String> {
        if self.seats.allowed.is_none() && self.seats.lost.is_none()
            || ALWAYS.contains(&id)
            || id.starts_with("help.")
        {
            return Ok(());
        }
        if let Some(why) = &self.seats.lost {
            return Err(self.i18n.tr(why).to_string());
        }
        features::needed(id).try_for_each(|m| self.need_module(m))
    }

    /// Looks at the seat every now and then; whether that goes on.
    pub fn poll_seats(&mut self) -> bool {
        if matches!(
            self.seats.source,
            Source::Everything | Source::Policy(_) | Source::Nothing(_)
        ) {
            return false;
        }
        if self.seats.looked.elapsed() < RHYTHM {
            return true;
        }
        self.seats.looked = Instant::now();
        let before = self.seats.lost.take();
        match &self.seats.source {
            Source::Server(seat) => {
                if let State::Lost(why) = seat.state() {
                    self.seats.lost = Some(why);
                } else {
                    self.seats.allowed = Some(seat.choice().modules);
                }
            }
            Source::Loan(l) if l.loan.until <= self.env.now() => {
                let why = self.over(l);
                self.seats.set(Source::Nothing(why), None);
            }
            _ => {}
        }
        if self.seats.lost != before {
            let text = match &self.seats.lost {
                Some(why) => why.clone(),
                None => "The seat is back".into(),
            };
            self.log_message(
                seized_store::system_log::modules::APPLICATION,
                5,
                seized_store::system_log::Severity::Warning,
                &text,
                None,
            );
            if self.seats.lost.is_some() && self.seats.tool.is_none() {
                self.open_seat_tool();
            }
        }
        true
    }

    /// Ends the connection to the seat server; the seat is free for others (SYS-023).
    pub fn disconnect_seats(&mut self) -> Result<(), String> {
        let mut kept = Kept::load(&self.config.root)?;
        if let Some(l) = &kept.loan
            && self.env.now() < l.loan.until
        {
            return Err("Return the borrowed seat first".into());
        }
        kept = Kept {
            account: kept.account,
            ..Default::default()
        };
        kept.save(&self.config.root)?;
        // Given back before the next one is taken.
        self.seats.set(Source::Everything, None);
        self.begin_seats(&Start::default());
        Ok(())
    }

    /// Goes on with loan `l`; the seat it came from is free.
    pub fn use_loan(&mut self, mut kept: Kept, l: Lent) -> Result<(), String> {
        kept.loan = Some(l.clone());
        kept.request = None;
        kept.save(&self.config.root)?;
        let modules = l.loan.modules.clone();
        self.seats.set(Source::Loan(Box::new(l)), Some(modules));
        self.after_seats(false);
        Ok(())
    }
}
