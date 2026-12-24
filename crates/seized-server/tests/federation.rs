//! Signing in with other providers' accounts (T14.30, ADR-0302): CLD-004, CLD-005, CLD-010,
//! CLD-021 and CLD-022 against a provider in the test, which signs its answers and keeps to
//! the protocol: it checks the client, the way back and the PKCE verifier as a real one does.
//! The weekly check signs in at a provider somebody else wrote.

mod people;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as BASE64;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use people::{Browser, PASSWORD, Server, id, now};
use ring::signature::KeyPair;
use seized_core::cloud_accounts::ProviderKind;
use seized_server::{InProcess, Options, Registration, WebRequest, register_provider};
use serde_json::{Value, json};
use sha2::Digest;

const TENANT: &str = "11111111-aaaa-bbbb-cccc-222222222222";
const CLIENT: &str = "client-1";
const SECRET: &str = "client secret/1";
const URL: &str = "https://cloud.example.com";

/// A change to the claims before they are signed.
type Forge = fn(&mut Value);

/// A sign-in at the provider that is under way.
struct Pending {
    user: String,
    nonce: String,
    challenge: String,
    scope: String,
}

/// What the provider knows and what its administrator set.
struct State {
    key: EncodingKey,
    jwks: Value,
    codes: BTreeMap<String, Pending>,
    /// Entra ID: only assigned users sign in (CLD-004); `None` for everyone.
    assigned: Option<Vec<String>>,
    /// Google: the program is blocked in the Workspace (CLD-005).
    blocked: bool,
    /// The scopes the tenant's administrator lets users grant.
    grants: Vec<&'static str>,
    forge: Option<Forge>,
    /// The directory: users by id with name and address, groups with their users.
    users: BTreeMap<String, (String, String)>,
    groups: BTreeMap<String, (String, Vec<String>)>,
}

#[derive(Clone)]
struct Provider {
    kind: ProviderKind,
    issuer: String,
    state: Arc<Mutex<State>>,
}

fn new_key(kid: &str) -> (EncodingKey, Value) {
    let algorithm = &ring::signature::ECDSA_P256_SHA256_FIXED_SIGNING;
    let random = ring::rand::SystemRandom::new();
    let pkcs8 = ring::signature::EcdsaKeyPair::generate_pkcs8(algorithm, &random).unwrap();
    let pair =
        ring::signature::EcdsaKeyPair::from_pkcs8(algorithm, pkcs8.as_ref(), &random).unwrap();
    let point = pair.public_key().as_ref();
    let jwks = json!({"keys": [{
        "kty": "EC", "crv": "P-256", "alg": "ES256", "use": "sig", "kid": kid,
        "x": BASE64.encode(&point[1..33]), "y": BASE64.encode(&point[33..65]),
    }]});
    (EncodingKey::from_ec_der(pkcs8.as_ref()), jwks)
}

/// The fields of a query or form.
fn fields(text: &str) -> BTreeMap<String, String> {
    serde_urlencoded::from_str(text).unwrap()
}

impl Provider {
    fn new(kind: ProviderKind) -> Provider {
        let (key, jwks) = new_key("k1");
        let people = [
            ("ada", "Ada Byron", "ada@plant.example.com"),
            ("ben", "Ben Bolt", "ben@plant.example.com"),
            ("cleo", "Cleo Cole", "cleo@plant.example.com"),
        ];
        Provider {
            kind,
            issuer: match kind {
                ProviderKind::Entra => "https://login.example.com/organizations/v2.0".into(),
                _ => "https://id.example.com".into(),
            },
            state: Arc::new(Mutex::new(State {
                key,
                jwks,
                codes: BTreeMap::new(),
                assigned: None,
                blocked: false,
                grants: vec!["User.ReadBasic.All"],
                forge: None,
                users: people
                    .iter()
                    .map(|(i, n, e)| ((*i).into(), ((*n).into(), (*e).into())))
                    .collect(),
                groups: BTreeMap::from([(
                    "g1".into(),
                    ("Electrical".into(), vec!["ben".into(), "cleo".into()]),
                )]),
            })),
        }
    }

    fn set(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.state.lock().unwrap());
    }

    /// A server that knows this provider as `corp`.
    fn server(&self, open: bool) -> Server {
        let tmp = tempfile::tempdir().unwrap();
        register_provider(
            tmp.path(),
            &Registration {
                key: "corp".into(),
                name: "Corp".into(),
                kind: self.kind,
                issuer: self.issuer.clone(),
                client: CLIENT.into(),
                secret: SECRET.into(),
                directory: match self.kind {
                    ProviderKind::Entra => "https://graph.example.com/v1.0".into(),
                    _ => String::new(),
                },
            },
        )
        .unwrap();
        let options = Options {
            open,
            url: URL.into(),
            ..Options::default()
        };
        let web = self.clone();
        let server =
            InProcess::with_web(tmp.path(), options, Arc::new(move |r| Ok(web.answer(r)))).unwrap();
        Server {
            tmp,
            server: Arc::new(server),
        }
    }

    /// The person `user` at the provider's page `url`: what it sends the browser back with.
    fn authorize(&self, url: &str, user: &str) -> String {
        let (page, query) = url.split_once('?').unwrap();
        assert_eq!(page, "https://login.example.com/authorize");
        let q = fields(query);
        assert_eq!(q["client_id"], CLIENT);
        assert_eq!(q["response_type"], "code");
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(
            q["redirect_uri"],
            format!(
                "{URL}{}/identity/external/callback",
                seized_core::cloud::API
            )
        );
        let mut s = self.state.lock().unwrap();
        let refused = |error: &str, text: &str| {
            format!(
                "state={}&error={error}&error_description={text}",
                q["state"]
            )
        };
        if s.assigned
            .as_ref()
            .is_some_and(|a| !a.iter().any(|x| x == user))
        {
            return refused("access_denied", "AADSTS50105%3A+The+user+is+not+assigned");
        }
        if s.blocked {
            return refused("admin_policy_enforced", "Access+blocked");
        }
        let code = format!("code-{}", s.codes.len());
        s.codes.insert(
            code.clone(),
            Pending {
                user: user.into(),
                nonce: q["nonce"].clone(),
                challenge: q["code_challenge"].clone(),
                scope: q["scope"].clone(),
            },
        );
        format!("state={}&code={code}", q["state"])
    }

    fn token(&self, form: &BTreeMap<String, String>, authorization: Option<&str>) -> (u16, Value) {
        let mut s = self.state.lock().unwrap();
        let basic =
            base64::engine::general_purpose::STANDARD.encode("client-1:client%20secret%2F1");
        assert_eq!(authorization, Some(format!("Basic {basic}").as_str()));
        let Some(p) = s.codes.remove(&form["code"]) else {
            return (400, json!({"error": "invalid_grant"}));
        };
        let challenge = BASE64.encode(sha2::Sha256::digest(&form["code_verifier"]));
        assert_eq!(challenge, p.challenge, "the verifier fits the challenge");
        let (name, email) = s.users[&p.user].clone();
        let mut claims = json!({
            "iss": self.issuer.replace("organizations", TENANT), "aud": CLIENT,
            "sub": format!("sub-{}", p.user), "nonce": p.nonce,
            "iat": now(), "exp": now() + 600, "auth_time": now(),
            "name": name, "email": email, "email_verified": true,
        });
        match self.kind {
            ProviderKind::Entra => {
                claims["tid"] = json!(TENANT);
                claims["oid"] = json!(p.user);
            }
            ProviderKind::Google => claims["hd"] = json!("plant.example.com"),
            ProviderKind::OpenId => {}
        }
        if let Some(forge) = s.forge {
            forge(&mut claims);
        }
        let mut header = Header::new(Algorithm::ES256);
        header.kid = Some(s.jwks["keys"][0]["kid"].as_str().unwrap().into());
        let granted: Vec<&str> = p
            .scope
            .split(' ')
            .filter(|x| s.grants.contains(x))
            .collect();
        (
            200,
            json!({
                "id_token": jsonwebtoken::encode(&header, &claims, &s.key).unwrap(),
                "access_token": format!("graph {}", granted.join(" ")), "expires_in": 3600,
            }),
        )
    }

    fn graph(&self, path: &str, authorization: Option<&str>) -> (u16, Value) {
        let s = self.state.lock().unwrap();
        let may = |scope: &str| authorization.is_some_and(|a| a.contains(scope));
        let (path, query) = path.split_once('?').unwrap();
        let start = fields(query)
            .get("$filter")
            .map(|f| people::between(f, "displayName,'", "'").to_string());
        let user = |i: &String| {
            let (name, mail) = &s.users[i];
            json!({"id": i, "displayName": name, "mail": mail, "userPrincipalName": mail})
        };
        let refused = (
            403,
            json!({"error": {"code": "Authorization_RequestDenied"}}),
        );
        let mut parts = path.split('/');
        match (parts.next().unwrap(), parts.next(), parts.next()) {
            ("users", ..) if !may("User.ReadBasic.All") => refused,
            ("groups", ..) if !may("GroupMember.Read.All") => refused,
            ("users", None, _) => {
                let start = start.unwrap();
                let found: Vec<Value> = s
                    .users
                    .iter()
                    .filter(|(_, (n, _))| n.starts_with(&start))
                    .map(|(i, _)| user(i))
                    .collect();
                (200, json!({"value": found}))
            }
            ("users", Some(i), _) if s.users.contains_key(i) => (200, user(&i.to_string())),
            ("groups", None, _) => {
                let start = start.unwrap();
                let found: Vec<Value> = s
                    .groups
                    .iter()
                    .filter(|(_, (n, _))| n.starts_with(&start))
                    .map(|(i, (n, _))| json!({"id": i, "displayName": n}))
                    .collect();
                (200, json!({"value": found}))
            }
            ("groups", Some(g), None) if s.groups.contains_key(g) => {
                (200, json!({"id": g, "displayName": s.groups[g].0}))
            }
            ("groups", Some(g), Some("transitiveMembers")) if s.groups.contains_key(g) => {
                // Two pages, as a large group has.
                let of = &s.groups[g].1;
                let second = query.contains("page=2");
                let page: Vec<Value> = of.iter().skip(usize::from(second)).map(user).collect();
                let page = if second {
                    page
                } else {
                    page.into_iter().take(1).collect()
                };
                let mut answer = json!({"value": page});
                if !second && of.len() > 1 {
                    answer["@odata.nextLink"] =
                        json!(format!("https://graph.example.com/v1.0/{path}?page=2"));
                }
                (200, answer)
            }
            _ => (404, json!({"error": {"code": "Request_ResourceNotFound"}})),
        }
    }

    fn answer(&self, r: &WebRequest) -> (u16, Vec<u8>) {
        let authorization = r.authorization.as_deref();
        let (status, body) =
            if let Some(path) = r.url.strip_prefix("https://graph.example.com/v1.0/") {
                self.graph(path, authorization)
            } else if r.url == format!("{}/.well-known/openid-configuration", self.issuer) {
                let issuer = self.issuer.replace("organizations", "{tenantid}");
                (
                    200,
                    json!({
                        "issuer": issuer,
                        "authorization_endpoint": "https://login.example.com/authorize",
                        "token_endpoint": "https://login.example.com/token",
                        "jwks_uri": "https://login.example.com/keys",
                    }),
                )
            } else if r.url == "https://login.example.com/keys" {
                (200, self.state.lock().unwrap().jwks.clone())
            } else if r.url == "https://login.example.com/token" {
                let form = r.form.clone().unwrap().into_iter().collect();
                self.token(&form, authorization)
            } else {
                panic!("the server asks {}", r.url)
            };
        (status, body.to_string().into_bytes())
    }

    /// `b` goes to the provider for `purpose`, signs in there as `user` and comes back: the
    /// page it lands on.
    fn go(&self, b: &Browser, user: &str, purpose: &str) -> String {
        self.go_with(b, user, json!({"provider": "corp", "purpose": purpose}))
    }

    fn go_with(&self, b: &Browser, user: &str, ask: Value) -> String {
        let url = b.ok("POST", "/identity/external", ask)["url"]
            .as_str()
            .unwrap()
            .to_string();
        back(b, &self.authorize(&url, user))
    }
}

/// The browser `b` back from the provider with `query`: the page it lands on.
fn back(b: &Browser, query: &str) -> String {
    let path = format!(
        "{}/identity/external/callback?{query}",
        seized_core::cloud::API
    );
    let a = b.send("GET", &path, &[], Vec::new());
    assert_eq!(a.status, 303);
    let (_, to) = a.headers.iter().find(|(k, _)| k == "location").unwrap();
    to.strip_prefix("/account/#").unwrap().to_string()
}

/// A company organization on `s` whose administrator `boss@example.com` has a password.
fn plant(s: &Server) -> Browser {
    s.company_of("Plant", "boss@example.com")
}

#[test]
fn only_assigned_users_sign_in_when_the_directory_says_so() {
    // CLD-004 AC.
    let p = Provider::new(ProviderKind::Entra);
    let s = p.server(true);
    p.set(|s| s.assigned = Some(vec!["ben".into()]));
    let ada = s.browser();
    let page = p.go(&ada, "ada", "SignIn");
    assert!(
        page.starts_with("error=Corp%20refused%20the%20sign-in"),
        "{page}"
    );
    ada.refused(401, "GET", "/identity", Value::Null);
    p.set(|s| s.assigned = Some(vec!["ada".into(), "ben".into()]));
    assert_eq!(p.go(&ada, "ada", "SignIn"), "home");
    let me = ada.identity()["identity"].clone();
    assert_eq!(
        (&me["name"], &me["native"]),
        (&json!("Ada Byron"), &json!(false))
    );
    // The same account is the same person the next time.
    let again = s.browser();
    p.go(&again, "ada", "SignIn");
    assert_eq!(again.identity()["identity"]["id"], me["id"]);
}

#[test]
fn a_blocked_program_leaves_the_native_account() {
    // CLD-005 AC, CLD-010 (linking).
    let p = Provider::new(ProviderKind::Google);
    let s = p.server(true);
    p.go(&s.browser(), "ada", "SignIn");
    let ben = s.person("ben@example.com", json!({"Free": {"name": "Garage"}}));
    ben.prove();
    assert_eq!(p.go(&ben, "ben", "Link"), "sign-in");
    let b = s.browser();
    assert_eq!(p.go(&b, "ben", "SignIn"), "home");
    assert_eq!(
        b.identity()["identity"]["id"],
        ben.identity()["identity"]["id"]
    );
    p.set(|s| s.blocked = true);
    let ada = s.browser();
    assert!(p.go(&ada, "ada", "SignIn").starts_with("error="));
    ada.refused(401, "GET", "/identity", Value::Null);
    let b = s.browser();
    assert!(p.go(&b, "ben", "SignIn").starts_with("error="));
    assert_eq!(b.sign_in("ben@example.com")["step"], "Ready");
}

#[test]
fn a_private_account_is_no_workspace_account() {
    let p = Provider::new(ProviderKind::Google);
    let s = p.server(true);
    p.set(|s| {
        s.forge = Some(|c| {
            c.as_object_mut().unwrap().remove("hd");
        });
    });
    let page = p.go(&s.browser(), "ada", "SignIn");
    assert!(page.contains("Google%20Workspace"), "{page}");
}

#[test]
fn answers_that_were_tampered_with_are_refused() {
    let p = Provider::new(ProviderKind::Entra);
    let s = p.server(true);
    let forgeries: [(&str, Forge); 8] = [
        ("comes from https://evil", |c| {
            c["iss"] = json!("https://evil.example.com")
        }),
        ("comes from https://login", |c| c["tid"] = json!("33333333")),
        ("InvalidAudience", |c| c["aud"] = json!("client-2")),
        ("for another program", |c| {
            c["aud"] = json!([CLIENT, "client-2"])
        }),
        ("for another program", |c| c["azp"] = json!("client-2")),
        ("belongs to another sign-in", |c| {
            c["nonce"] = json!("other")
        }),
        ("ExpiredSignature", |c| c["exp"] = json!(now() - 3600)),
        ("work or school account", |c| {
            let private = "9188040d-6c67-4c5b-b112-36a304b66dad";
            c["tid"] = json!(private);
            c["iss"] = json!(format!("https://login.example.com/{private}/v2.0"));
        }),
    ];
    for (why, forge) in forgeries {
        p.set(|s| s.forge = Some(forge));
        let b = s.browser();
        let page = p.go(&b, "ada", "SignIn");
        let page = page
            .replace("%20", " ")
            .replace("%3A", ":")
            .replace("%2F", "/");
        assert!(
            page.starts_with("error=") && page.contains(why),
            "{why}: {page}"
        );
        b.refused(401, "GET", "/identity", Value::Null);
    }
    p.set(|s| s.forge = None);
    // A key the provider does not publish.
    p.set(|s| s.key = new_key("k1").0);
    assert!(p.go(&s.browser(), "ada", "SignIn").starts_with("error="));
    // A new one it does publish.
    let (key, jwks) = new_key("k2");
    p.set(|s| (s.key, s.jwks) = (key, jwks));
    assert_eq!(p.go(&p.server(true).browser(), "ada", "SignIn"), "home");
}

#[test]
fn only_the_browser_that_set_out_comes_back_and_only_once() {
    let p = Provider::new(ProviderKind::Entra);
    let s = p.server(true);
    let ask = json!({"provider": "corp", "purpose": "SignIn"});
    let evil = s.browser();
    let url = evil.ok("POST", "/identity/external", ask)["url"]
        .as_str()
        .unwrap()
        .to_string();
    let query = p.authorize(&url, "ada");
    // Sent to somebody else, the link signs them in to nothing.
    let victim = s.browser();
    assert!(back(&victim, &query).starts_with("error="));
    victim.refused(401, "GET", "/identity", Value::Null);
    let cookies = evil.cookies.lock().unwrap().clone();
    assert_eq!(back(&evil, &query), "home");
    *evil.cookies.lock().unwrap() = cookies;
    assert!(back(&evil, &query).starts_with("error="), "a second time");
    assert!(back(&victim, "code=x").starts_with("error="));
    assert_eq!(back(&victim, "admin_consent=True&tenant=x"), "consent");
}

#[test]
fn a_directorys_word_is_no_proof_of_an_address() {
    // A tenant's administrator can write any address into it; the invitation waits for
    // somebody who confirmed the address.
    let p = Provider::new(ProviderKind::Entra);
    let s = p.server(false);
    let boss = plant(&s);
    boss.ok(
        "POST",
        "/members/invite",
        json!({"addresses": "ada@plant.example.com"}),
    );
    let ada = s.browser();
    let page = p.go(&ada, "ada", "SignIn");
    assert!(page.contains("Only%20invited%20people"), "{page}");
    // With the link of the mail it is her.
    let secret = s.invitation("ada@plant.example.com");
    let ask = json!({"provider": "corp", "purpose": "SignIn", "invitation": secret});
    assert_eq!(p.go_with(&ada, "ada", ask), "home");
    assert!(
        ada.identity()["identity"]["invitations"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    ada.ok(
        "POST",
        "/identity/invitations/accept",
        json!({"Secret": secret}),
    );
    assert_eq!(ada.organizations()[0]["name"], "Plant");
}

#[test]
fn the_browsers_account_is_taken_without_asking_when_wanted() {
    // SYS-016: the option for single sign-on.
    let p = Provider::new(ProviderKind::OpenId);
    let s = p.server(true);
    let asks = |single: bool, purpose: &str| {
        let ask = json!({"provider": "corp", "purpose": purpose, "single": single});
        let answer = s.browser().ok("POST", "/identity/external", ask);
        answer["url"]
            .as_str()
            .unwrap()
            .contains("prompt=select_account")
    };
    assert!(asks(false, "SignIn"));
    assert!(!asks(true, "SignIn"));
}

#[test]
fn a_linked_account_confirms_changes_and_can_be_the_only_one() {
    // CLD-010: a native account beside it, unlinking, deleting the native account.
    let p = Provider::new(ProviderKind::Entra);
    let s = p.server(true);
    let ada = s.browser();
    p.go(&ada, "ada", "SignIn");
    ada.refused(
        403,
        "POST",
        "/identity/native",
        json!({"ticket": "x", "password": PASSWORD}),
    );
    // Somebody else's account proves nothing.
    assert!(p.go(&ada, "ben", "Prove").starts_with("error="));
    p.set(|s| s.forge = Some(|c| c["auth_time"] = json!(now() - 4000)));
    assert!(
        p.go(&ada, "ada", "Prove").starts_with("error="),
        "signed in long ago"
    );
    p.set(|s| s.forge = None);
    let linked = id(&ada.identity()["identity"]["external"][0]);
    assert_eq!(p.go(&ada, "ada", "Prove"), "sign-in");
    let why = ada.refused(
        403,
        "DELETE",
        &format!("/identity/external/{linked}"),
        Value::Null,
    );
    assert!(why.contains("password first"), "{why}");
    let ticket = ada.confirm(&s, "ada@example.com");
    ada.ok(
        "POST",
        "/identity/native",
        json!({"ticket": ticket, "password": PASSWORD}),
    );
    let native = s.browser();
    native.sign_in("ada@example.com");
    native.prove();
    let why = native.refused(403, "DELETE", "/identity/native", Value::Null);
    assert!(why.contains("linked account"), "{why}");
    ada.ok("DELETE", "/identity/native", Value::Null);
    native.refused(401, "GET", "/identity", Value::Null);
    let i = ada.identity()["identity"].clone();
    assert_eq!(
        (&i["native"], i["external"].as_array().unwrap().len()),
        (&json!(false), 1)
    );
    // An account belongs to one person.
    let ben = s.person("ben@example.com", json!({"Free": {"name": "Garage"}}));
    ben.prove();
    assert!(p.go(&ben, "ada", "Link").contains("linked%20already"));
}

#[test]
fn the_directory_is_read_with_the_administrators_permission() {
    // CLD-021 AC and CLD-004's marker.
    let p = Provider::new(ProviderKind::Entra);
    let s = p.server(false);
    let boss = plant(&s);
    let search = |what: &str, q: &str| boss.get(&format!("/organization/directory/{what}?q={q}"));
    let asked = json!({"Permission": {"provider": "corp", "purpose": "Groups"}});
    assert_eq!(search("groups", "Ele"), asked);
    boss.prove();
    p.go(&boss, "ada", "Link");
    assert_eq!(p.go(&boss, "ada", "Users"), "users/directory");
    // Users may be read now, groups not yet: the prompt shows.
    assert_eq!(search("groups", "Ele"), asked);
    let found = search("users", "Be");
    assert_eq!(found["Found"][0]["email"], "ben@plant.example.com");
    // Added, Ben is a member at once, marked, and gets in with his account.
    boss.ok(
        "POST",
        "/organization/directory/users",
        json!({"users": ["ben"]}),
    );
    let m = boss.member("ben@plant.example.com");
    assert_eq!(
        (&m["state"], &m["source"]),
        (&json!("Joined"), &json!("Directory"))
    );
    boss.refused(403, "DELETE", &format!("/members/{}", id(&m)), Value::Null);
    let ben = s.browser();
    assert_eq!(p.go(&ben, "ben", "SignIn"), "home");
    assert_eq!(ben.identity()["step"], "Ready");
    // The tenant's administrator grants the groups.
    p.set(|s| s.grants.push("GroupMember.Read.All"));
    p.go(&boss, "ada", "Groups");
    let found = search("groups", "Ele");
    assert_eq!(
        found["Found"],
        json!([{"id": "g1", "name": "Electrical", "email": ""}])
    );
    let i = boss.ok(
        "POST",
        "/organization/directory/groups",
        json!({"groups": found["Found"], "team": true}),
    );
    assert_eq!(i["invited"], json!(["cleo@plant.example.com"]));
    assert_eq!(i["members"], json!(["ben@plant.example.com"]));
    let cleo = s.browser();
    assert_eq!(p.go(&cleo, "cleo", "SignIn"), "home");
    let team = boss.get("/organization/teams")[0].clone();
    assert_eq!(
        (&team["name"], &team["source"]),
        (&json!("Electrical"), &json!("Directory"))
    );
    assert_eq!(team["members"].as_array().unwrap().len(), 2);
    let path = format!("/organization/teams/{}", id(&team));
    boss.refused(403, "DELETE", &path, Value::Null);
    boss.refused(403, "PUT", &format!("{path}/members"), json!({"ids": []}));
    // Changed and deleted in the directory: here too, after a refresh.
    p.set(|s| {
        s.users.remove("cleo");
        s.users.get_mut("ben").unwrap().0 = "Ben Bold".into();
        s.groups.get_mut("g1").unwrap().1 = vec!["ben".into()];
    });
    boss.ok("POST", "/organization/directory/refresh", Value::Null);
    assert_eq!(boss.member("ben@plant.example.com")["name"], "Ben Bold");
    let list = boss.get("/members");
    assert!(!list.to_string().contains("cleo"), "{list}");
    assert_eq!(
        boss.get("/organization/teams")[0]["members"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    p.set(|s| s.groups.clear());
    boss.ok("POST", "/organization/directory/refresh", Value::Null);
    assert_eq!(boss.get("/organization/teams"), json!([]));
    // The address where a tenant's administrator agrees for everyone.
    let to = boss.get(&format!("/organization/directory/consent?tenant={TENANT}"));
    let to = to["url"].as_str().unwrap();
    assert!(to.starts_with(&format!(
        "https://login.example.com/{TENANT}/v2.0/adminconsent?"
    )));
    boss.refused(
        400,
        "GET",
        "/organization/directory/consent?tenant=a/b",
        Value::Null,
    );
}

#[test]
fn an_organization_can_take_its_directorys_accounts_only() {
    // CLD-022 (a).
    let p = Provider::new(ProviderKind::Entra);
    let s = p.server(false);
    let boss = plant(&s);
    boss.prove();
    p.go(&boss, "ada", "Link");
    let policy = json!({"directory": true, "two_factor": false, "auto_join": false});
    boss.refused(403, "PUT", "/organization/policy", policy.clone());
    let work = s.browser();
    p.go(&work, "ada", "SignIn");
    work.ok("PUT", "/organization/policy", policy);
    assert_eq!(work.identity()["step"], "Ready");
    // Signed in with the password, the organization stays shut.
    assert_eq!(boss.identity()["step"], "Directory");
    let why = boss.refused(403, "GET", "/members", Value::Null);
    assert!(why.contains("directory's accounts only"), "{why}");
}

#[test]
fn a_verified_address_finds_the_member_who_waits_for_it() {
    // An own OpenID Connect provider that checked the address.
    let p = Provider::new(ProviderKind::OpenId);
    let s = p.server(false);
    let boss = plant(&s);
    boss.ok(
        "POST",
        "/members/invite",
        json!({"addresses": "ada@plant.example.com"}),
    );
    p.set(|s| s.forge = Some(|c| c["email_verified"] = json!(false)));
    assert!(p.go(&s.browser(), "ada", "SignIn").starts_with("error="));
    p.set(|s| s.forge = None);
    let ada = s.browser();
    assert_eq!(p.go(&ada, "ada", "SignIn"), "home");
}

#[test]
fn a_key_counts_for_its_own_issuer() {
    let p = Provider::new(ProviderKind::Entra);
    let try_with = |issuer: &str| {
        p.set(|s| s.jwks["keys"][0]["issuer"] = json!(issuer));
        p.go(&p.server(true).browser(), "ada", "SignIn")
    };
    let page = try_with("https://login.example.com/33333333/v2.0");
    assert!(page.contains("another%20organization"), "{page}");
    assert_eq!(
        try_with("https://login.example.com/{tenantid}/v2.0"),
        "home"
    );
}

#[test]
fn a_proof_needs_a_fresh_sign_in_at_the_provider() {
    // Without `auth_time` the provider's own old sign-in would do, at any unlocked browser.
    let silent: fn(&mut Value) = |c| {
        c.as_object_mut().unwrap().remove("auth_time");
    };
    for kind in [ProviderKind::Entra, ProviderKind::OpenId] {
        let p = Provider::new(kind);
        let s = p.server(true);
        let ada = s.browser();
        p.go(&ada, "ada", "SignIn");
        p.set(|s| s.forge = Some(silent));
        let page = p.go(&ada, "ada", "Prove");
        assert!(page.contains("did%20not%20say%20when"), "{kind:?}: {page}");
    }
}

#[test]
fn a_directorys_word_makes_nobody_a_colleague() {
    // Eve's own tenant calls her by the address of Ben, who left the plant.
    let p = Provider::new(ProviderKind::Entra);
    let s = p.server(true);
    let serial = s.company("Plant", "4711");
    let start = json!({"Company": {"serial": serial, "customer": "4711"}});
    let boss = s.person("boss@example.com", start);
    boss.ok(
        "PUT",
        "/organization/policy",
        json!({"two_factor": false, "directory": false, "auto_join": true}),
    );
    s.member(&boss, "ben@plant.example.com");
    let member = id(&boss.member("ben@plant.example.com"));
    boss.ok("DELETE", &format!("/members/{member}"), Value::Null);
    let eve = s.browser();
    p.go(&eve, "ben", "SignIn");
    let numbers = json!({"serial": serial, "customer": "4711"});
    let why = eve.refused(403, "POST", "/organizations/join", numbers.clone());
    assert!(why.contains("Confirm your address"), "{why}");
    // Nor under an address nobody here had.
    let cleo = s.browser();
    p.go(&cleo, "cleo", "SignIn");
    let why = cleo.refused(403, "POST", "/organizations/join", numbers);
    assert!(why.contains("Confirm your address"), "{why}");
}

#[test]
fn providers_are_registered_with_care() {
    let tmp = tempfile::tempdir().unwrap();
    let good = Registration {
        key: "own".into(),
        name: "Own".into(),
        kind: ProviderKind::OpenId,
        issuer: "https://id.example.com".into(),
        client: "c".into(),
        secret: "s".into(),
        directory: String::new(),
    };
    register_provider(tmp.path(), &good).unwrap();
    let with = |issuer: &str| Registration {
        issuer: issuer.into(),
        ..good.clone()
    };
    register_provider(tmp.path(), &with("http://localhost:9000")).unwrap();
    for issuer in ["", "http://id.example.com", "http://localhost.example.com"] {
        assert!(
            register_provider(tmp.path(), &with(issuer)).is_err(),
            "{issuer}"
        );
    }
    seized_server::remove_provider(tmp.path(), "own").unwrap();
    assert!(seized_server::remove_provider(tmp.path(), "own").is_err());
}
