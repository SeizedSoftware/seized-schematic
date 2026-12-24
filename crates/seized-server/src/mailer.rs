//! Mail through the mail server of the production settings (BLD-050, ADR-0296).

use std::time::Duration;

use lettre::SmtpTransport;
use lettre::Transport as _;
use lettre::address::{Address, Envelope};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use seized_core::mail::Mail;
use seized_core::prod_admin::MailServer;

/// How long the mail server may take for a step of the conversation.
const PATIENCE: Duration = Duration::from_secs(15);

fn address(text: &str) -> Result<Address, String> {
    text.trim()
        .parse()
        .map_err(|e| format!("{text} is no mail address: {e}"))
}

/// Sends `mail` through `server`; done once the server has taken it for every recipient.
pub(crate) fn send(server: &MailServer, mail: &Mail) -> Result<(), String> {
    let host = server.address.trim();
    let tls =
        || TlsParameters::new(host.to_string()).map_err(|e| format!("The mail server {host}: {e}"));
    let tls = match server.encryption.as_str() {
        "tls" => Tls::Wrapper(tls()?),
        "starttls" => Tls::Required(tls()?),
        _ if !server.password.is_empty() => {
            return Err(
                "The mail server's password is not sent without encryption: choose starttls or tls"
                    .into(),
            );
        }
        _ => Tls::None,
    };
    let to = mail
        .to
        .iter()
        .chain(&mail.cc)
        .chain(&mail.bcc)
        .map(|t| address(t))
        .collect::<Result<_, _>>()?;
    let envelope = Envelope::new(Some(address(&mail.from)?), to).map_err(|e| e.to_string())?;
    let now = seized_core::mail::rfc2822(crate::now());
    let text = mail.mime(&now, &format!("seized-{}", uuid::Uuid::new_v4()))?;
    // Nothing is encrypted behind the administrator's back: `Tls::None` only where they said so.
    let mut transport = SmtpTransport::builder_dangerous(host)
        .port(server.port)
        .tls(tls)
        .timeout(Some(PATIENCE));
    if !server.password.is_empty() {
        transport = transport.credentials(Credentials::new(
            server.sender.clone(),
            server.password.clone(),
        ));
    }
    transport
        .build()
        .send_raw(&envelope, text.as_bytes())
        .map(|_| ())
        .map_err(|e| format!("The mail server {host} did not take the mail: {e}"))
}
