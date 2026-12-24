//! The mails about accounts (T14.30): put into the outbox the operator relays (ADR-0152),
//! without an organization, so that no administrator reads another person's code or link, and
//! removed from it when they are sent.

use rusqlite::{Connection, OptionalExtension, params};
use seized_core::markup::Status;

use crate::{ApiError, internal};

/// The organization of mails that belong to a person.
pub(crate) const PERSONAL: &str = "";

/// What a mail says.
pub(crate) enum Text<'a> {
    /// The six digits confirming an address (CLD-002).
    Code(&'a str),
    /// An invitation with its link (CLD-020).
    Invitation {
        organization: &'a str,
        link: &'a str,
    },
    /// Two factors were switched on or off (CLD-011).
    TwoFactor(bool),
    PasswordChanged,
    /// The address was replaced by this one: told to the old one.
    EmailChanged(&'a str),
    /// A token ends soon (CLD-012).
    TokenEnds {
        name: &'a str,
        date: &'a str,
    },
    /// The recipient is the main administrator now (CLD-025), or of a new organization (CLD-016).
    MainAdministrator(&'a str),
    /// A project or file is shared with somebody outside the organization (CLD-037).
    Linked {
        person: &'a str,
        item: &'a str,
        link: &'a str,
        until: Option<&'a str>,
    },
    /// A project or file is shared with somebody invited just now (CLD-029).
    Shared {
        person: &'a str,
        item: &'a str,
        link: &'a str,
        until: Option<&'a str>,
    },
    /// A project has a new version in the viewer (CLD-074).
    NewVersion {
        person: &'a str,
        project: &'a str,
        number: i64,
        link: &'a str,
    },
    /// Somebody outside sends a copy of a machine documentation (CLD-056).
    Documentation {
        person: &'a str,
        name: &'a str,
        message: &'a str,
        link: &'a str,
    },
    /// A red-lining came to `status` (CLD-079, CLD-080).
    Redlining {
        person: &'a str,
        project: &'a str,
        description: &'a str,
        status: Status,
        comment: &'a str,
        link: &'a str,
    },
    /// Somebody joined with the serial and customer number (CLD-020).
    Joined {
        person: &'a str,
        organization: &'a str,
    },
}

/// `text` for HTML content and attribute values.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Address `link` to click on, escaped.
fn anchor(link: &str) -> String {
    format!("<a href=\"{0}\">{0}</a>", escape(link))
}

impl Text<'_> {
    /// The subject and the paragraphs, escaped.
    fn render(&self, german: bool) -> (String, Vec<String>) {
        let e = escape;
        match (self, german) {
            (Text::Code(code), false) => (
                "Your confirmation code".into(),
                vec![
                    format!("Your confirmation code is <b>{code}</b>. It holds for 15 minutes."),
                    "If you did not ask for it, somebody typed your address by mistake: do nothing, and give the code to nobody.".into(),
                ],
            ),
            (Text::Code(code), true) => (
                "Ihr Bestätigungscode".into(),
                vec![
                    format!("Ihr Bestätigungscode ist <b>{code}</b>. Er gilt 15 Minuten."),
                    "Wenn Sie ihn nicht angefordert haben, hat jemand Ihre Adresse versehentlich eingegeben: Tun Sie nichts, und geben Sie den Code niemandem.".into(),
                ],
            ),
            (Text::Invitation { organization, link }, false) => (
                format!("Invitation to {organization}"),
                vec![
                    format!("You are invited to work in the organization {} on Seized Schematic's online services.", e(organization)),
                    anchor(link),
                    "The link holds for 14 days and is for you only.".into(),
                ],
            ),
            (Text::Invitation { organization, link }, true) => (
                format!("Einladung zu {organization}"),
                vec![
                    format!("Sie sind eingeladen, in der Organisation {} mit den Online-Diensten von Seized Schematic zu arbeiten.", e(organization)),
                    anchor(link),
                    "Der Link gilt 14 Tage und ist nur für Sie.".into(),
                ],
            ),
            (Text::TwoFactor(true), false) => (
                "Two-factor sign-in is on".into(),
                vec!["Signing in now needs your password and a code of your authenticator app. If this was not you, change your password.".into()],
            ),
            (Text::TwoFactor(true), true) => (
                "Zwei-Faktor-Anmeldung ist eingeschaltet".into(),
                vec!["Die Anmeldung braucht jetzt Ihr Kennwort und einen Code Ihrer Authentifizierungs-App. Wenn Sie das nicht waren, ändern Sie Ihr Kennwort.".into()],
            ),
            (Text::TwoFactor(false), false) => (
                "Two-factor sign-in is off".into(),
                vec!["Signing in now needs your password only. If this was not you, change your password.".into()],
            ),
            (Text::TwoFactor(false), true) => (
                "Zwei-Faktor-Anmeldung ist ausgeschaltet".into(),
                vec!["Die Anmeldung braucht jetzt nur noch Ihr Kennwort. Wenn Sie das nicht waren, ändern Sie Ihr Kennwort.".into()],
            ),
            (Text::PasswordChanged, false) => (
                "Your password was changed".into(),
                vec!["Your password was changed, and every other sign-in was ended. If this was not you, set a new one with \"Forgot password\".".into()],
            ),
            (Text::PasswordChanged, true) => (
                "Ihr Kennwort wurde geändert".into(),
                vec!["Ihr Kennwort wurde geändert, und alle anderen Anmeldungen wurden beendet. Wenn Sie das nicht waren, setzen Sie mit „Kennwort vergessen“ ein neues.".into()],
            ),
            (Text::EmailChanged(new), false) => (
                "Your address was changed".into(),
                vec![format!("Your account now uses the address {}. If this was not you, write to the server's operator.", e(new))],
            ),
            (Text::EmailChanged(new), true) => (
                "Ihre Adresse wurde geändert".into(),
                vec![format!("Ihr Konto verwendet jetzt die Adresse {}. Wenn Sie das nicht waren, schreiben Sie dem Betreiber des Servers.", e(new))],
            ),
            (Text::TokenEnds { name, date }, false) => (
                "An access token ends soon".into(),
                vec![format!("Your access token {} ends on {date}. Create a new one in your settings if something still uses it.", e(name))],
            ),
            (Text::TokenEnds { name, date }, true) => (
                "Ein Zugriffstoken läuft bald ab".into(),
                vec![format!("Ihr Zugriffstoken {} endet am {date}. Erstellen Sie in Ihren Einstellungen einen neuen, wenn er noch gebraucht wird.", e(name))],
            ),
            (Text::MainAdministrator(org), false) => (
                format!("You are the main administrator of {org}"),
                vec![format!("You manage the members, roles and settings of the organization {}.", e(org))],
            ),
            (Text::MainAdministrator(org), true) => (
                format!("Sie sind Hauptadministrator von {org}"),
                vec![format!("Sie verwalten Mitglieder, Rollen und Einstellungen der Organisation {}.", e(org))],
            ),
            (Text::Linked { person, item, link, until }, false) => (
                format!("{person} shares {item} with you"),
                vec![
                    format!("{} shares {} with you.", e(person), e(item)),
                    anchor(link),
                    match until {
                        Some(day) => format!("The link holds until {day}. Whoever has it can open this: do not pass it on."),
                        None => "Whoever has the link can open this: do not pass it on.".into(),
                    },
                ],
            ),
            (Text::Linked { person, item, link, until }, true) => (
                format!("{person} teilt {item} mit Ihnen"),
                vec![
                    format!("{} teilt {} mit Ihnen.", e(person), e(item)),
                    anchor(link),
                    match until {
                        Some(day) => format!("Der Link gilt bis {day}. Wer ihn hat, kann dies öffnen: Geben Sie ihn nicht weiter."),
                        None => "Wer den Link hat, kann dies öffnen: Geben Sie ihn nicht weiter.".into(),
                    },
                ],
            ),
            (Text::Shared { person, item, link, until }, false) => {
                let mut text = vec![
                    format!("{} shares {} with you. Accept the invitation to the organization first; it comes in a mail of its own.", e(person), e(item)),
                    anchor(link),
                ];
                text.extend(until.map(|day| format!("You have access until {day}.")));
                (format!("{person} shares {item} with you"), text)
            }
            (Text::Shared { person, item, link, until }, true) => {
                let mut text = vec![
                    format!("{} teilt {} mit Ihnen. Nehmen Sie zuerst die Einladung in die Organisation an; sie kommt in einer eigenen Mail.", e(person), e(item)),
                    anchor(link),
                ];
                text.extend(until.map(|day| format!("Sie haben Zugriff bis {day}.")));
                (format!("{person} teilt {item} mit Ihnen"), text)
            }
            (Text::Documentation { person, name, message, link }, german) => {
                let mut text = vec![if german {
                    format!("{} sendet Ihnen eine Kopie der Maschinendokumentation {}. Sie wartet 30 Tage in Ihrem Eingang. Zum Übernehmen brauchen Sie ein Konto und die Rolle Designer oder Admin in einer Organisation.", e(person), e(name))
                } else {
                    format!("{} sends you a copy of the machine documentation {}. It waits in your inbox for 30 days. To import it you need an account and the role Designer or Admin in an organization.", e(person), e(name))
                }];
                if !message.is_empty() {
                    text.push(e(message));
                }
                text.push(anchor(link));
                (if german { format!("{person} sendet Ihnen {name}") } else { format!("{person} sends you {name}") }, text)
            }
            (Text::NewVersion { person, project, number, link }, false) => (
                format!("Version {number} of {project}"),
                vec![
                    format!("{} published version {number} of {} in the web viewer.", e(person), e(project)),
                    anchor(link),
                ],
            ),
            (Text::NewVersion { person, project, number, link }, true) => (
                format!("Version {number} von {project}"),
                vec![
                    format!("{} hat Version {number} von {} im Web-Viewer veröffentlicht.", e(person), e(project)),
                    anchor(link),
                ],
            ),
            (Text::Redlining { person, project, description, status, comment, link }, _) => {
                let label = match (status, german) {
                    (Status::Draft, true) => "Entwurf",
                    (Status::Review, true) => "Prüfung",
                    (Status::Approved, true) => "Genehmigt",
                    (Status::Done, true) => "Erledigt",
                    (Status::Rejected, true) => "Abgelehnt",
                    (s, false) => s.label(),
                };
                // Its subject is one line, whatever was written.
                let title: String = description.lines().next().unwrap_or("").chars().take(80).collect();
                let (subject, first) = if german {
                    (
                        format!("Red-Lining „{title}“: {label}"),
                        format!("{} hat das Red-Lining „{}“ in {} auf „{label}“ gesetzt.", e(person), e(description), e(project)),
                    )
                } else {
                    (
                        format!("Red-lining \"{title}\": {label}"),
                        format!("{} set the red-lining \"{}\" in {} to {label}.", e(person), e(description), e(project)),
                    )
                };
                let mut text = vec![first];
                if !comment.is_empty() {
                    text.push(e(comment));
                }
                text.push(anchor(link));
                (subject, text)
            }
            (Text::Joined { person, organization }, false) => (
                format!("New member in {organization}"),
                vec![format!("{} joined {} with its serial and customer number.", e(person), e(organization))],
            ),
            (Text::Joined { person, organization }, true) => (
                format!("Neues Mitglied in {organization}"),
                vec![format!("{} ist {} mit Serien- und Kundennummer beigetreten.", e(person), e(organization))],
            ),
        }
    }
}

impl Text<'_> {
    /// The subject and the HTML in `language`.
    pub(crate) fn compose(&self, language: &str) -> (String, String) {
        let (subject, paragraphs) = self.render(language == "de");
        let body = paragraphs.iter().map(|p| format!("<p>{p}</p>")).collect();
        // A name with a line break must not add a header to the mail.
        (subject.replace(['\r', '\n'], " "), body)
    }
}

/// The mails that may wait: anybody can ask for a code, and must not fill the disk with them.
const MOST: i64 = 10_000;

/// Queues `text` to `to` in `language`; the mail's number in the outbox.
pub(crate) fn send(
    c: &Connection,
    to: &str,
    language: &str,
    text: &Text<'_>,
) -> Result<i64, ApiError> {
    // A linked account may come without an address.
    if to.is_empty() {
        return Ok(0);
    }
    let waiting: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM mail_outbox WHERE sent = 0 AND organization = ?1",
            params![PERSONAL],
            |r| r.get(0),
        )
        .map_err(internal)?;
    if waiting >= MOST {
        return Err(super::busy());
    }
    let (subject, body) = text.compose(language);
    crate::markups::queue_mail(c, PERSONAL, "", to, &subject, &body).map_err(internal)?;
    let id = c.last_insert_rowid();
    if matches!(text, Text::Code(_)) {
        c.execute(
            "UPDATE mail_outbox SET kind = 'code' WHERE id = ?1",
            params![id],
        )
        .map_err(internal)?;
    }
    Ok(id)
}

/// Whether mail `id` still waits for the relay, or was given up.
pub(crate) fn waits(c: &Connection, id: i64) -> Result<bool, ApiError> {
    c.query_row(
        "SELECT 1 FROM mail_outbox WHERE id = ?1 AND sent <> 1",
        params![id],
        |_| Ok(()),
    )
    .optional()
    .map(|r| r.is_some())
    .map_err(internal)
}

/// Removes the mails with codes that have run out, and after a month those given up.
pub(crate) fn forget_late(c: &Connection) -> Result<(), String> {
    c.execute(
        "DELETE FROM mail_outbox WHERE organization = ?1 AND
             ((sent = 0 AND kind = 'code' AND created < ?2) OR (sent = 2 AND created < ?3))",
        params![
            PERSONAL,
            crate::now() - super::identity::CODE,
            crate::now() - 30 * super::DAY
        ],
    )
    .map(drop)
    .map_err(|e| e.to_string())
}

/// Removes the sent mails of persons: they hold codes and links.
pub(crate) fn forget_sent(c: &Connection) -> Result<(), String> {
    c.execute(
        "DELETE FROM mail_outbox WHERE sent = 1 AND organization = ?1",
        params![PERSONAL],
    )
    .map(drop)
    .map_err(|e| e.to_string())
}
