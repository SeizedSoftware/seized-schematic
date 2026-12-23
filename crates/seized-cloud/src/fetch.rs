//! Reading the release list and its files (T14.5, ADR-0228; spec UI-002): plain requests that
//! carry nothing about the user, the computer or the running version. Only a list on the
//! company's own server gets that server's token.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use seized_core::releases::{File, List};
use sha2::{Digest, Sha256};

/// The largest release list read.
const MAX_LIST: u64 = 4 << 20;

/// The access a request to a company's own server needs: its address and the member's token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Access {
    pub server: String,
    pub token: String,
}

impl Access {
    /// The token, when `url` lies on the server: the same scheme, host and port.
    fn token_for(&self, url: &str) -> Option<&str> {
        let server = self.server.trim().trim_end_matches('/');
        let rest = url.strip_prefix(server)?;
        (!server.is_empty() && rest.starts_with('/')).then_some(self.token.trim())
    }
}

/// What answers a request: the network, or the server's in-process transport and prepared
/// answers in tests, since the CI runner refuses loopback connections (ADR-0194).
pub trait Source: Send + Sync {
    /// The content at `url`, asked for with `token`.
    fn get(&self, url: &str, token: Option<&str>) -> Result<Box<dyn Read>, String>;
}

/// The network.
pub struct Network;

type Config = ureq::config::ConfigBuilder<ureq::typestate::AgentScope>;

/// How `url` is asked for: over https, or from this computer.
fn config(url: &str) -> Result<Config, String> {
    let local = crate::loopback(url);
    if !url.starts_with("https://") && !(url.starts_with("http://") && local) {
        return Err(format!("{url}: only https addresses are read"));
    }
    let config = ureq::Agent::config_builder()
        // The library's own name would do as well: this says who asks, not who the user is.
        .user_agent("seized-schematic")
        .https_only(!local)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)));
    Ok(if local { config.proxy(None) } else { config })
}

fn call(
    config: Config,
    url: &str,
    token: Option<&str>,
) -> Result<ureq::http::Response<ureq::Body>, String> {
    let mut request = config.build().new_agent().get(url);
    if let Some(token) = token {
        request = request.header("Authorization", &format!("Bearer {token}"));
    }
    request.call().map_err(|e| format!("{url}: {e}"))
}

impl Source for Network {
    fn get(&self, url: &str, token: Option<&str>) -> Result<Box<dyn Read>, String> {
        let response = call(config(url)?, url, token)?;
        Ok(Box::new(response.into_body().into_reader()))
    }
}

/// The release list at `url`.
pub fn list(source: &dyn Source, url: &str, access: Option<&Access>) -> Result<List, String> {
    let mut bytes = Vec::new();
    source
        .get(url, access.and_then(|a| a.token_for(url)))?
        .take(MAX_LIST + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{url}: {e}"))?;
    if bytes.len() as u64 > MAX_LIST {
        return Err(format!("{url}: too large for a release list"));
    }
    List::parse(&bytes)
}

/// Downloads `file` of the list at `url` into `folder`, telling `progress` the bytes so far;
/// `progress` answers whether to go on. The file appears under its name only once its size and
/// checksum are the list's.
pub fn download(
    source: &dyn Source,
    url: &str,
    file: &File,
    folder: &Path,
    access: Option<&Access>,
    mut progress: impl FnMut(u64) -> bool,
) -> Result<PathBuf, String> {
    let address = file.address(url);
    let content = source.get(&address, access.and_then(|a| a.token_for(&address)))?;
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let target = folder.join(&file.name);
    let part = folder.join(format!("{}.part", file.name));
    let result = (|| {
        let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        // One byte more than expected is enough to know that it is another file.
        let mut body = content.take(file.size + 1);
        let (mut hash, mut size, mut buffer) = (Sha256::new(), 0, vec![0; 1 << 16]);
        loop {
            let n = body
                .read(&mut buffer)
                .map_err(|e| format!("The download broke off: {e}"))?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
            out.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
            size += n as u64;
            if !progress(size) {
                return Err("The download was cancelled".to_string());
            }
        }
        let hash: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if size != file.size || hash != file.sha256 {
            return Err("The file is not the one the release list describes".to_string());
        }
        // Closed before it is renamed, which Windows needs.
        drop(out);
        std::fs::rename(&part, &target).map_err(|e| e.to_string())
    })();
    match result {
        Ok(()) => Ok(target),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(format!("{}: {e}", file.name))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Answers every request with these bytes.
    struct Prepared(Vec<u8>);

    impl Source for Prepared {
        fn get(&self, _url: &str, _token: Option<&str>) -> Result<Box<dyn Read>, String> {
            Ok(Box::new(std::io::Cursor::new(self.0.clone())))
        }
    }

    const LIST: &str = "https://acme.example/releases.json";

    fn file(content: &[u8]) -> File {
        File {
            name: "setup.exe".into(),
            url: "setup.exe".into(),
            size: content.len() as u64,
            sha256: Sha256::digest(content)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            ..File::default()
        }
    }

    /// The headers of a request to `url`, answered before it reaches the network.
    fn headers(url: &str, token: Option<&str>) -> Vec<(String, String)> {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        let config = config(url).unwrap().middleware(
            move |request: ureq::http::Request<ureq::SendBody>,
                  _: ureq::middleware::MiddlewareNext| {
                for (name, value) in request.headers() {
                    let value = value.to_str().unwrap().to_string();
                    seen.lock().unwrap().push((name.to_string(), value));
                }
                Ok(ureq::http::Response::new(ureq::Body::builder().data("")))
            },
        );
        call(config, url, token).unwrap();
        let asked = asked.lock().unwrap();
        asked.clone()
    }

    #[test]
    fn the_check_sends_nothing_about_the_user_or_the_version() {
        assert_eq!(headers(LIST, None), []);
        let bearer = ("authorization".to_string(), "Bearer secret".to_string());
        assert_eq!(headers(LIST, Some("secret")), [bearer]);
        // What the library adds itself.
        let config = config(LIST).unwrap().build();
        assert!(
            matches!(config.user_agent(), ureq::config::AutoHeaderValue::Provided(v) if v.as_str() == "seized-schematic")
        );
    }

    #[test]
    fn the_token_goes_to_its_own_server_only() {
        let a = Access {
            server: "https://acme.example/".into(),
            token: " t ".into(),
        };
        assert_eq!(a.token_for("https://acme.example/api/x"), Some("t"));
        for other in [
            "https://acme.example.evil.example/x",
            "https://acme.example:8443/x",
            "http://acme.example/x",
        ] {
            assert_eq!(a.token_for(other), None, "{other}");
        }
    }

    #[test]
    fn plain_http_is_read_from_this_computer_only() {
        let e = list(&Network, "http://acme.example/releases.json", None).unwrap_err();
        assert!(e.contains("https"), "{e}");
        assert!(list(&Network, "file:///etc/passwd", None).is_err());
    }

    #[test]
    fn a_download_appears_only_with_the_right_checksum() {
        let tmp = tempfile::tempdir().unwrap();
        let run = |sent: &[u8], expected: &[u8]| {
            let source = Prepared(sent.to_vec());
            download(&source, LIST, &file(expected), tmp.path(), None, |_| true)
        };
        for (sent, what) in [(&b"evil"[..], "changed"), (b"good, and more", "longer")] {
            let e = run(sent, b"good").unwrap_err();
            assert!(e.contains("release list describes"), "{what}: {e}");
        }
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
        let path = run(b"good", b"good").unwrap();
        assert_eq!(std::fs::read(path).unwrap(), b"good");
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_cancelled_download_leaves_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let content = vec![1; 200_000];
        let wanted = file(&content);
        let source = Prepared(content);
        let e = download(&source, LIST, &wanted, tmp.path(), None, |_| false).unwrap_err();
        assert!(e.contains("cancelled"), "{e}");
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
    }
}
