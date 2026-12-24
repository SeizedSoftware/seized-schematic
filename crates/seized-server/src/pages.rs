//! The pages for the browser (ADR-0147, ADR-0199, ADR-0228, ADR-0303), compiled in: files of
//! `web/` without any dependency, served with a policy under which only they run as scripts.

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::response::Response;
use axum::routing::get;
use seized_core::assistant::PROMPTS;
use seized_core::cloud_access::{Op, Permission, Reach, Reaching, Role, allowed, role_allows};
use seized_core::cloud_accounts::Product;

use crate::AppState;

const HTML: &str = "text/html; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";

/// The files, by address.
const FILES: [(&str, &str, &str); 52] = [
    ("/account/", HTML, include_str!("../web/account.html")),
    ("/assistant/", HTML, include_str!("../web/assistant.html")),
    ("/data/", HTML, include_str!("../web/data.html")),
    ("/data/parts/", HTML, include_str!("../web/parts.html")),
    ("/data/schemes/", HTML, include_str!("../web/schemes.html")),
    ("/library/", HTML, include_str!("../web/library.html")),
    ("/generator/", HTML, include_str!("../web/generator.html")),
    ("/web/generator.js", JS, include_str!("../web/generator.js")),
    (
        "/documentation/",
        HTML,
        include_str!("../web/documentation.html"),
    ),
    ("/catalog/", HTML, include_str!("../web/catalog.html")),
    ("/shared/", HTML, include_str!("../web/shared.html")),
    ("/downloads", HTML, include_str!("../web/downloads.html")),
    ("/jobs/admin", HTML, include_str!("../web/jobs.html")),
    ("/viewer/", HTML, include_str!("../web/viewer.html")),
    ("/web/shell.css", CSS, include_str!("../web/shell.css")),
    ("/web/pages.css", CSS, include_str!("../web/pages.css")),
    ("/web/shell.js", JS, include_str!("../web/shell.js")),
    ("/web/de.js", JS, include_str!("../web/de.js")),
    ("/web/account.js", JS, include_str!("../web/account.js")),
    ("/web/assistant.js", JS, include_str!("../web/assistant.js")),
    ("/web/data.js", JS, include_str!("../web/data.js")),
    (
        "/web/data-pages.js",
        JS,
        include_str!("../web/data-pages.js"),
    ),
    ("/web/fields.js", JS, include_str!("../web/fields.js")),
    (
        "/web/documentation.js",
        JS,
        include_str!("../web/documentation.js"),
    ),
    ("/web/sticker.js", JS, include_str!("../web/sticker.js")),
    ("/web/library.js", JS, include_str!("../web/library.js")),
    ("/web/catalog.js", JS, include_str!("../web/catalog.js")),
    ("/web/parts.js", JS, include_str!("../web/parts.js")),
    ("/web/schemes.js", JS, include_str!("../web/schemes.js")),
    ("/web/share.js", JS, include_str!("../web/share.js")),
    ("/web/shared.js", JS, include_str!("../web/shared.js")),
    ("/web/downloads.js", JS, include_str!("../web/downloads.js")),
    ("/web/jobs.js", JS, include_str!("../web/jobs.js")),
    ("/viewer/viewer.css", CSS, include_str!("../web/viewer.css")),
    ("/viewer/viewer.js", JS, include_str!("../web/viewer.js")),
    ("/viewer/markup.js", JS, include_str!("../web/markup.js")),
    // Below /viewer/, because a service worker answers only for what lies beside it.
    ("/viewer/sw.js", JS, include_str!("../web/sw.js")),
    (
        "/viewer/model3d.js",
        JS,
        include_str!("../../seized-io/web/model3d.js"),
    ),
    (
        "/viewer/manifest.json",
        "application/manifest+json",
        include_str!("../web/manifest.json"),
    ),
    (
        "/viewer/icon.svg",
        "image/svg+xml",
        include_str!("../../../packaging/icons/seized-schematic.svg"),
    ),
    // Without the slash, relative links would lead beside the pages.
    ("/account", "/account/", ""),
    ("/assistant", "/assistant/", ""),
    ("/data", "/data/", ""),
    ("/data/parts", "/data/parts/", ""),
    ("/data/schemes", "/data/schemes/", ""),
    ("/library", "/library/", ""),
    ("/generator", "/generator/", ""),
    ("/documentation", "/documentation/", ""),
    ("/catalog", "/catalog/", ""),
    ("/shared", "/shared/", ""),
    ("/viewer", "/viewer/", ""),
    ("/", "/account/", ""),
];

/// What the pages may do: run the server's scripts and ask the server, nothing else. A frame
/// shows a file the page itself has read (a PDF). What
/// people wrote or published can so never run, whatever it holds. The published drawings have
/// styles of their own, so that styles stay open.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
     img-src 'self' data: blob:; connect-src 'self'; frame-src blob:; manifest-src 'self'; worker-src 'self'; \
     form-action 'self'; base-uri 'none'; frame-ancestors 'none'";

fn answer(kind: &'static str, body: impl Into<Body>) -> Response {
    let mut r = Response::new(body.into());
    let headers: [(HeaderName, &str); 5] = [
        (header::CONTENT_TYPE, kind),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::CONTENT_SECURITY_POLICY, POLICY),
        // An invitation's secret is in the address until the page has read it.
        (header::REFERRER_POLICY, "no-referrer"),
        // After an upgrade the pages and their scripts belong together.
        (header::CACHE_CONTROL, "no-cache"),
    ];
    for (name, value) in headers {
        r.headers_mut()
            .insert(name, HeaderValue::from_static(value));
    }
    r
}

fn redirect(to: &'static str) -> Response {
    let mut r = Response::new(Body::empty());
    *r.status_mut() = StatusCode::PERMANENT_REDIRECT;
    r.headers_mut()
        .insert(header::LOCATION, HeaderValue::from_static(to));
    r
}

/// The products and the roles each has, for the pages.
fn products() -> String {
    let list: Vec<serde_json::Value> = Product::ALL
        .iter()
        .map(|p| {
            let roles: Vec<&str> = p.roles().iter().map(|r| r.label()).collect();
            serde_json::json!({"key": p.key(), "label": p.label(), "roles": roles,
                "company": p.company_only()})
        })
        .collect();
    format!(
        "\"use strict\";\nconst PRODUCTS = {};\n",
        serde_json::Value::from(list)
    )
}

/// The ready-made prompts of the assistant that need no desktop program.
fn prompts() -> String {
    let list: Vec<_> = PROMPTS.iter().filter(|p| !p.program).collect();
    format!(
        "\"use strict\";\nconst PROMPTS = {};\n",
        serde_json::json!(list)
    )
}

/// What each role and permission allows (CLD-028, CLD-029), for the pages of data management:
/// they offer what the server will do, by its own rules.
fn access() -> String {
    let names = |may: &dyn Fn(Op) -> bool| -> Vec<Op> {
        Op::ALL.into_iter().filter(|op| may(*op)).collect()
    };
    let mut by_role = serde_json::Map::new();
    let mut by_permission = serde_json::Map::new();
    for role in Role::ALL {
        by_role.insert(
            role.label().into(),
            serde_json::json!(names(&|op| role_allows(role, op))),
        );
        let mut each = serde_json::Map::new();
        for permission in [
            None,
            Some(Permission::View),
            Some(Permission::Limited),
            Some(Permission::Edit),
        ] {
            let reach = Reach {
                owner: false,
                grants: permission
                    .map(|permission| Reaching {
                        permission,
                        until: None,
                    })
                    .into_iter()
                    .collect(),
            };
            each.insert(
                permission.map_or("None".into(), |p| format!("{p:?}")),
                serde_json::json!(names(&|op| allowed(role, &reach, op, 0))),
            );
        }
        by_permission.insert(role.label().into(), each.into());
    }
    format!(
        "\"use strict\";\nconst ACCESS_BY_ROLE = {};\nconst ACCESS_BY_PERMISSION = {};\n",
        serde_json::Value::from(by_role),
        serde_json::Value::from(by_permission)
    )
}

/// Whether `path` belongs to signing in or the assistant, which every server offers (ADR-0301), whatever else
/// it exposes.
fn of_accounts(path: &str) -> bool {
    path == "/"
        || ["/account", "/assistant", "/web/"]
            .iter()
            .any(|p| path.starts_with(p))
}

/// The pages for signing in, or the others.
pub(crate) fn routes(accounts: bool) -> Router<AppState> {
    let mut router = Router::new();
    if accounts {
        router = router
            .route("/web/products.js", get(|| async { answer(JS, products()) }))
            .route("/web/access.js", get(|| async { answer(JS, access()) }))
            .route("/web/prompts.js", get(|| async { answer(JS, prompts()) }));
    }
    for (path, kind, body) in FILES {
        if of_accounts(path) != accounts {
            continue;
        }
        router = router.route(
            path,
            get(move || async move {
                if kind.starts_with('/') {
                    redirect(kind)
                } else {
                    answer(kind, body)
                }
            }),
        );
    }
    router
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use regex::Regex;
    use seized_core::cloud_accounts::{Product, ProductRole};

    use super::{FILES, HTML, JS, PROMPTS};

    const DE: &str = include_str!("../web/de.js");

    /// The text of a JavaScript string literal.
    fn unquoted(s: &str) -> String {
        s.replace("\\\"", "\"").replace("\\\\", "\\")
    }

    fn all(pattern: &str, text: &str) -> BTreeSet<String> {
        Regex::new(pattern)
            .unwrap()
            .captures_iter(text)
            .map(|c| unquoted(&c[1]))
            .collect()
    }

    fn known() -> BTreeSet<String> {
        all(r#"(?m)^  "((?:[^"\\]|\\.)+)": "#, DE)
    }

    /// The texts of the pages, each marked with `T`, `L` or `t9n` where it stands.
    fn shown() -> BTreeSet<String> {
        let scripts: String = FILES
            .iter()
            .filter(|(p, kind, _)| *kind == JS && !p.ends_with("/de.js"))
            .map(|(_, _, body)| *body)
            .collect();
        let mut texts = all(r#"\b(?:T|L|t9n)\(\s*"((?:[^"\\]|\\.)+)""#, &scripts);
        // `cond ? "a" : "b"` inside a call names two.
        for c in Regex::new(r#"\bT\([^()]*\? "([^"]+)"\s*: "([^"]+)""#)
            .unwrap()
            .captures_iter(&scripts)
        {
            texts.extend([c[1].to_string(), c[2].to_string()]);
        }
        texts.extend(Product::ALL.iter().map(|p| p.label().to_string()));
        for p in PROMPTS.iter().filter(|p| !p.program) {
            texts.extend([p.area, p.title, p.text].map(String::from));
        }
        texts.extend(ProductRole::ALL.iter().map(|r| r.label().to_string()));
        texts
    }

    /// The messages the account pages can get: what the accounts answer with.
    fn messages() -> BTreeSet<String> {
        let sources = [
            include_str!("accounts.rs"),
            include_str!("accounts/credentials.rs"),
            include_str!("accounts/devices.rs"),
            include_str!("accounts/directory.rs"),
            include_str!("accounts/identity.rs"),
            include_str!("accounts/members.rs"),
            include_str!("accounts/notices.rs"),
            include_str!("accounts/openid.rs"),
            include_str!("accounts/organizations.rs"),
            include_str!("accounts/teams.rs"),
            include_str!("accounts/tokens.rs"),
            include_str!("accounts/two_factor.rs"),
            include_str!("assistant.rs"),
            include_str!("catalog.rs"),
            include_str!("catalog/more.rs"),
            include_str!("documentation.rs"),
            include_str!("documentation/codes.rs"),
            include_str!("documentation/copies.rs"),
            include_str!("documentation/files.rs"),
            include_str!("documentation/projects.rs"),
            include_str!("documentation/sending.rs"),
            include_str!("generator.rs"),
            include_str!("library.rs"),
            include_str!("library/editing.rs"),
            include_str!("library/import.rs"),
            include_str!("program.rs"),
            include_str!("parts.rs"),
            include_str!("parts/sheet.rs"),
            include_str!("revisions.rs"),
            include_str!("schemes.rs"),
            include_str!("storage.rs"),
            include_str!("storage/sharing.rs"),
            include_str!("storage/unpack.rs"),
            include_str!("viewer.rs"),
            include_str!("markups.rs"),
            include_str!("markups/attachments.rs"),
        ];
        let call = r#"(?s)\b(?:bad|forbidden|not_found|refused|busy|Failed|Busy|Err|ok_or_else|ok_or|StatusCode::[A-Z_]+,)\s*\(?\s*(?:\|\|\s*)?(?:not_found|bad|forbidden)?\(?\s*(?:format!\(\s*)?"((?:[^"\\]|\\.)+)""#;
        sources
            .iter()
            .flat_map(|s| {
                let code = s.split("#[cfg(test)]").next().unwrap_or(s);
                // A long text goes on in the next line.
                let code = Regex::new(r"\\\n\s*").unwrap().replace_all(code, "");
                all(call, &code)
            })
            .map(|m| {
                let holes = Regex::new(r"\{[^}]*\}").unwrap();
                holes.replace_all(&m, "{}").into_owned()
            })
            .collect()
    }

    /// Said to the operator at the command line, never to a page.
    const OPERATOR: [&str; 9] = [
        "A customer number is needed",
        "A provider's key has lower-case letters, digits and dashes",
        "The client id and the client secret are needed",
        "The issuer's address is needed",
        "There is a company organization {}",
        "There is no company organization {}",
        "There is no provider {}",
        "{} has customer number {}",
        "{} is no https address",
    ];

    #[test]
    fn every_text_of_the_pages_is_there_in_german() {
        let known = known();
        let used: BTreeSet<_> = shown().union(&messages()).cloned().collect();
        let missing: Vec<_> = used
            .iter()
            .filter(|t| !known.contains(*t) && !OPERATOR.contains(&t.as_str()))
            .collect();
        let double = Regex::new(r#"(?m)^  "((?:[^"\\]|\\.)+)": "#)
            .unwrap()
            .captures_iter(DE)
            .count()
            - known.len();
        assert_eq!(double, 0, "texts that are twice in web/de.js");
        assert!(missing.is_empty(), "missing in web/de.js: {missing:#?}");
    }

    #[test]
    fn no_page_has_a_script_or_style_in_itself() {
        // The policy would keep a script from running, and a style goes past the dark look.
        let inline =
            Regex::new(r"(?i)<script(?: [^>]*)?>[^<]|<style|\son[a-z]+=|\sstyle=").unwrap();
        for (path, kind, body) in FILES {
            assert!(kind != HTML || !inline.is_match(body), "{path}");
        }
    }

    #[test]
    fn the_viewer_keeps_everything_it_consists_of() {
        let page = include_str!("../web/viewer.html");
        let worker = include_str!("../web/sw.js");
        for part in all(r##"(?:src|href)="([^"#]+)""##, page) {
            let path = if part.starts_with('/') {
                part
            } else {
                format!("/viewer/{part}")
            };
            if path == "/account/" {
                continue;
            }
            // Written by the server itself, from its rules.
            let made = path == "/web/access.js";
            assert!(made || FILES.iter().any(|(p, ..)| *p == path), "{path}");
            assert!(worker.contains(&format!("\"{path}\"")), "{path}");
        }
    }
}
