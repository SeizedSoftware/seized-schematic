//! The pages for the browser as they are served (ADR-0303).

mod people;

use people::Server;
use seized_server::{Answer, Exposed, InProcess, Options};

fn get(s: &InProcess, path: &str) -> Answer {
    s.browse("GET", path, &[], Vec::new()).unwrap()
}

fn header<'a>(a: &'a Answer, name: &str) -> &'a str {
    a.headers
        .iter()
        .find(|(k, _)| k == name)
        .map_or("", |(_, v)| v)
}

#[test]
fn every_page_runs_the_servers_scripts_only() {
    let s = Server::open();
    for path in [
        "/account/",
        "/assistant/",
        "/downloads",
        "/jobs/admin",
        "/viewer/",
    ] {
        let page = get(&s.server, path);
        assert_eq!(page.status, 200, "{path}");
        let policy = header(&page, "content-security-policy");
        assert!(policy.contains("script-src 'self';"), "{path}: {policy}");
        assert!(policy.contains("frame-ancestors 'none'"), "{path}");
        assert_eq!(header(&page, "referrer-policy"), "no-referrer");
        // All it names is served, as what it is.
        let html = String::from_utf8(page.body).unwrap();
        for part in html.split(" src=\"").skip(1) {
            let name = part.split('"').next().unwrap();
            let at = if name.starts_with('/') {
                name.to_string()
            } else {
                format!("{path}{name}")
            };
            let script = get(&s.server, &at);
            assert_eq!(script.status, 200, "{at}");
            let kind = header(&script, "content-type");
            assert!(kind.starts_with("text/javascript"), "{at}: {kind}");
        }
    }
    for (path, to) in [("/", "/account/"), ("/viewer", "/viewer/")] {
        let a = get(&s.server, path);
        assert_eq!((a.status, header(&a, "location")), (308, to));
    }
    let products = String::from_utf8(get(&s.server, "/web/products.js").body).unwrap();
    assert!(products.contains(r#""key":"Worker","label":"Job worker""#));
}

#[test]
fn a_server_for_jobs_only_still_lets_people_sign_in() {
    let tmp = tempfile::tempdir().unwrap();
    let options = Options {
        exposed: Exposed::parse("create,status").unwrap(),
        ..Options::default()
    };
    let s = InProcess::with(tmp.path(), options).unwrap();
    for (path, status) in [
        ("/account/", 200),
        ("/web/shell.js", 200),
        ("/viewer/", 403),
    ] {
        assert_eq!(get(&s, path).status, status, "{path}");
    }
}
