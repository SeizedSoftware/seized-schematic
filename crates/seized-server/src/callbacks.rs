//! Where the callbacks of finished jobs go (ECS-046, ADR-0294): only to the origins the
//! operator names, as the request names the URL and may come from anyone.

use std::sync::Arc;
use std::time::Duration;

use axum::http::Uri;

/// Scheme, host and port of a URL: what the operator allows callbacks to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    https: bool,
    host: String,
    port: u16,
}

impl Origin {
    /// The origin `text` names, as the operator writes it: `https://erp.example.com`, with a
    /// port unless it is the scheme's own. A path is refused, as it would not limit anything.
    pub fn parse(text: &str) -> Result<Origin, String> {
        let wrong = || {
            format!("{text} is no address for callbacks: give http(s)://HOST[:PORT] without a path")
        };
        let uri: Uri = text.parse().map_err(|_| wrong())?;
        let bare = uri.path() == "/"
            && uri.query().is_none()
            && !uri.authority().is_some_and(|a| a.as_str().contains('@'));
        Origin::of(&uri).filter(|_| bare).ok_or_else(wrong)
    }

    fn of(uri: &Uri) -> Option<Origin> {
        let https = match uri.scheme_str()? {
            "http" => false,
            "https" => true,
            _ => return None,
        };
        let authority = uri.authority()?;
        let host = authority.host();
        // What follows the host is a port or nothing: no port that does not read.
        let after = authority.as_str().rsplit('@').next()?.strip_prefix(host)?;
        let port = match after.strip_prefix(':') {
            Some(p) => p.parse().ok()?,
            None if after.is_empty() && https => 443,
            None if after.is_empty() => 80,
            None => return None,
        };
        (!host.is_empty()).then(|| Origin {
            https,
            host: host.to_ascii_lowercase(),
            port,
        })
    }

    /// The origin of the callback URL `href`; none when it is no http(s) URL. It is read by the
    /// parser the request is made with, so both see the same host.
    pub(crate) fn of_href(href: &str) -> Option<Origin> {
        Origin::of(&href.parse().ok()?)
    }
}

/// What delivers a callback: the URL and the JSON body. The answer is ignored (ECS-046).
pub type Callback = Arc<dyn Fn(&str, Vec<u8>) + Send + Sync>;

/// How long a receiver may take: its thread is held that long.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Callbacks POSTed over the network, each from a thread of its own so a slow receiver
/// holds up nothing. Redirects are not followed: they lead past the operator's origins.
pub(crate) fn http_callback() -> Callback {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(TIMEOUT))
        .build()
        .into();
    Arc::new(move |href: &str, body: Vec<u8>| {
        let (agent, href) = (agent.clone(), href.to_string());
        std::thread::spawn(move || {
            let _ = agent
                .post(&href)
                .header("Content-Type", "application/json")
                .send(&body[..]);
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_origin_is_scheme_host_and_port() {
        let allowed = Origin::parse("https://erp.example.com").unwrap();
        for same in [
            "https://erp.example.com/done?job=1",
            "https://ERP.example.com:443/",
            "https://user:pw@erp.example.com/done",
        ] {
            assert_eq!(Origin::of_href(same).as_ref(), Some(&allowed), "{same}");
        }
        for other in [
            "http://erp.example.com/",
            "https://erp.example.com:8443/",
            "https://erp.example.com.evil.example/",
            "https://erp.example.com@evil.example/",
            "https://erp.example.com:443@evil.example/",
            "https://evil.example/https://erp.example.com",
            "https://evil.example#@erp.example.com",
            "https://evil.example\\@erp.example.com",
            "https://erp.example.com:99999/",
            "ftp://erp.example.com/",
            "erp.example.com",
            "/done",
            "",
        ] {
            assert_ne!(Origin::of_href(other).as_ref(), Some(&allowed), "{other}");
        }
        assert_eq!(
            Origin::parse("http://[::1]:8080").unwrap(),
            Origin::of_href("http://[::1]:8080/x").unwrap()
        );
    }

    #[test]
    fn the_operator_gives_an_address_without_a_path() {
        for wrong in [
            "erp.example.com",
            "ftp://erp.example.com",
            "https://erp.example.com/hooks",
            "https://erp.example.com?x=1",
            "https://user@erp.example.com",
            "https://erp.example.com:99999",
            "*",
        ] {
            assert!(Origin::parse(wrong).is_err(), "{wrong}");
        }
        assert!(Origin::parse("https://erp.example.com/").is_ok());
    }
}
