//! Signing in with the account of another provider through OpenID Connect (ADR-0302; spec
//! CLD-003 … CLD-005): the authorization code flow with PKCE, state and nonce. The operator
//! registers the providers; what one says about a person counts only after its signature,
//! issuer, audience, time and nonce were checked.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::API;
use seized_core::cloud_accounts::{Ask, GoTo, Profile, ProviderKind, Purpose, valid_email};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::identity::{adopt, begin, expected, forbidden, new_identity};
use super::{change, cookie, db, members, proved_session, session, session_cookie, slowly};
use crate::storage::{bad, not_found};
use crate::{ApiError, AppState, Shared, hash, internal, now, secret};

/// A request to a provider.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    pub url: String,
    /// The fields of a form to post; a GET without.
    pub form: Option<Vec<(String, String)>>,
    /// The `Authorization` header.
    pub authorization: Option<String>,
    /// A document to post, to an AI service (ADR-0323), with the headers it wants.
    pub json: Option<serde_json::Value>,
    pub headers: Vec<(&'static str, String)>,
}

/// How the server reaches providers: the status and the body. Tests answer it themselves.
pub type Web = Arc<dyn Fn(&Request) -> Result<(u16, Vec<u8>), String> + Send + Sync>;

/// The largest answer read from a provider.
const LARGEST: u64 = 4 << 20;

/// [`Web`] over the network. It follows no redirects: a provider's addresses are its own.
pub(crate) fn network() -> Web {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    Arc::new(move |r| {
        if let Some(document) = &r.json {
            return post(&agent, r, document);
        }
        let answer = match &r.form {
            None => {
                let mut q = agent.get(&r.url).header("Accept", "application/json");
                if let Some(a) = &r.authorization {
                    q = q.header("Authorization", a);
                }
                q.call()
            }
            Some(form) => {
                let mut q = agent.post(&r.url).header("Accept", "application/json");
                if let Some(a) = &r.authorization {
                    q = q.header("Authorization", a);
                }
                q.send_form(form.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            }
        };
        read(answer)
    })
}

/// How long an AI service may think.
const THINKING: std::time::Duration = std::time::Duration::from_secs(600);

fn post(
    agent: &ureq::Agent,
    r: &Request,
    document: &serde_json::Value,
) -> Result<(u16, Vec<u8>), String> {
    let mut q = agent.post(&r.url);
    for (name, value) in &r.headers {
        q = q.header(*name, value);
    }
    read(
        q.config()
            .timeout_global(Some(THINKING))
            .build()
            .send_json(document),
    )
}

fn read(
    answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<(u16, Vec<u8>), String> {
    let mut answer = answer.map_err(|e| e.to_string())?;
    let status = answer.status().as_u16();
    let body = answer
        .body_mut()
        .with_config()
        .limit(LARGEST)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    Ok((status, body))
}

/// A provider as the operator registered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    /// Its name in addresses: letters, digits and dashes.
    pub key: String,
    pub name: String,
    pub kind: ProviderKind,
    pub issuer: String,
    pub client: String,
    pub secret: String,
    /// The address the directory is read at; empty for none.
    pub directory: String,
}

/// Where Microsoft's directory is read.
const GRAPH: &str = "https://graph.microsoft.com/v1.0";
/// Google's issuer.
const GOOGLE: &str = "https://accounts.google.com";
/// The issuer for work and school accounts of any Entra ID tenant.
const ENTRA: &str = "https://login.microsoftonline.com/organizations/v2.0";
/// The tenant of private Microsoft accounts, which are in no directory.
const PRIVATE: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";

/// Registers provider `r` in data directory `dir`, or changes it (`seized-server provider`).
pub fn register_provider(dir: &Path, r: &Registration) -> Result<(), String> {
    let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if r.key.is_empty() || !r.key.chars().all(ok) {
        return Err("A provider's key has lower-case letters, digits and dashes".into());
    }
    if r.client.is_empty() || r.secret.is_empty() {
        return Err("The client id and the client secret are needed".into());
    }
    let issuer = match (r.issuer.as_str(), r.kind) {
        ("", ProviderKind::Google) => GOOGLE,
        ("", ProviderKind::Entra) => ENTRA,
        ("", ProviderKind::OpenId) => return Err("The issuer's address is needed".into()),
        (i, _) => i,
    };
    let directory = match (r.directory.as_str(), r.kind) {
        ("", ProviderKind::Entra) => GRAPH,
        (d, _) => d,
    };
    for url in [issuer, directory].into_iter().filter(|u| !u.is_empty()) {
        // A provider on this machine is for trying out.
        let local = ["http://localhost", "http://127.0.0.1"].iter().any(|l| {
            url.strip_prefix(l)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/']))
        });
        if !url.starts_with("https://") && !local {
            return Err(format!("{url} is no https address"));
        }
    }
    let c = crate::open(dir)?;
    c.execute(
        "INSERT INTO providers (key, name, kind, issuer, client, secret, directory)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (key) DO UPDATE SET name = ?2, kind = ?3, issuer = ?4, client = ?5,
             secret = ?6, directory = ?7",
        params![
            r.key,
            r.name,
            r.kind.key(),
            issuer.trim_end_matches('/'),
            r.client,
            r.secret,
            directory.trim_end_matches('/')
        ],
    )
    .map(drop)
    .map_err(|e| e.to_string())
}

/// Removes provider `key` with the accounts linked through it.
pub fn remove_provider(dir: &Path, key: &str) -> Result<(), String> {
    let c = crate::open(dir)?;
    let tx = c.unchecked_transaction().map_err(|e| e.to_string())?;
    let run = |sql: &str| tx.execute(sql, params![key]).map_err(|e| e.to_string());
    run("DELETE FROM sessions WHERE provider = ?1")?;
    run("DELETE FROM external_accounts WHERE provider = ?1")?;
    if run("DELETE FROM providers WHERE key = ?1")? == 0 {
        return Err(format!("There is no provider {key}"));
    }
    tx.commit().map_err(|e| e.to_string())
}

pub(crate) fn provider(c: &Connection, key: &str) -> Result<Registration, ApiError> {
    c.query_row(
        "SELECT key, name, kind, issuer, client, secret, directory FROM providers WHERE key = ?1",
        params![key],
        |r| {
            Ok(Registration {
                key: r.get(0)?,
                name: r.get(1)?,
                kind: ProviderKind::from_key(&r.get::<_, String>(2)?)
                    .unwrap_or(ProviderKind::OpenId),
                issuer: r.get(3)?,
                client: r.get(4)?,
                secret: r.get(5)?,
                directory: r.get(6)?,
            })
        },
    )
    .optional()
    .map_err(internal)?
    .ok_or_else(|| not_found("There is no such provider"))
}

/// What a provider says of itself at `/.well-known/openid-configuration`.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Discovery {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
    #[serde(default)]
    token_endpoint_auth_methods_supported: Vec<String>,
}

/// The discoveries and keys fetched, by address, with when.
pub(crate) type Known = Mutex<BTreeMap<String, (i64, Vec<u8>)>>;

/// How long they are taken as they are.
const FRESH: i64 = 3600;
/// How soon keys are fetched again for a signature by one that is not among them.
const AGAIN: i64 = 60;

/// `url`'s JSON, no older than `age` seconds.
fn fetched(s: &Shared, url: &str, age: i64) -> Result<Vec<u8>, String> {
    let known = || s.known.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((at, body)) = known().get(url)
        && at + age > now()
    {
        return Ok(body.clone());
    }
    let (status, body) = (s.web)(&Request {
        url: url.to_string(),
        ..Request::default()
    })?;
    if status != 200 {
        return Err(format!("{url} answered {status}"));
    }
    known().insert(url.to_string(), (now(), body.clone()));
    Ok(body)
}

fn discover(s: &Shared, p: &Registration) -> Result<Discovery, String> {
    let url = format!("{}/.well-known/openid-configuration", p.issuer);
    let d: Discovery = serde_json::from_slice(&fetched(s, &url, FRESH)?)
        .map_err(|e| format!("{url} is not understood: {e}"))?;
    // Entra ID answers for many tenants with a template, filled from the token's tenant.
    let many = p.kind == ProviderKind::Entra && d.issuer.contains("{tenantid}");
    if d.issuer.trim_end_matches('/') != p.issuer && !many {
        return Err(format!("{} says it is {}", p.issuer, d.issuer));
    }
    Ok(d)
}

/// The claims read from an ID token. Those the check needs have no default: a token without
/// them, or with another type, is refused.
#[derive(Debug, Clone, Deserialize)]
struct Claims {
    iss: String,
    aud: Audience,
    sub: String,
    nonce: String,
    #[serde(default)]
    azp: Option<String>,
    #[serde(default)]
    auth_time: Option<i64>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    email_verified: Option<bool>,
    #[serde(default)]
    preferred_username: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    given_name: Option<String>,
    #[serde(default)]
    family_name: Option<String>,
    /// Entra ID: the tenant and the user's id in it.
    #[serde(default)]
    tid: Option<String>,
    #[serde(default)]
    oid: Option<String>,
    /// Google: the Workspace domain.
    #[serde(default)]
    hd: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Many(Vec<String>),
}

/// A person as a provider vouches for them.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Person {
    /// The account's id at the provider, which never changes and is never given again.
    subject: String,
    /// The directory it is in; empty for none.
    tenant: String,
    email: String,
    /// The provider checked that the address is theirs.
    verified: bool,
    name: String,
    profile: Profile,
    auth_time: Option<i64>,
}

/// Checks ID token `token` of provider `p` (OpenID Connect Core, 3.1.3.7).
fn check(
    s: &Shared,
    p: &Registration,
    d: &Discovery,
    token: &str,
    nonce: &str,
) -> Result<Person, String> {
    use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::Jwk};
    let head = decode_header(token).map_err(|e| e.to_string())?;
    // Signatures by the provider's private key only: never `none`, never a shared secret.
    if ![Algorithm::RS256, Algorithm::PS256, Algorithm::ES256].contains(&head.alg) {
        return Err(format!("{:?} signatures are not taken", head.alg));
    }
    // Entra ID says beside each key whose it is: most sign for every tenant, some for one.
    // Without this check a tenant with a key of its own could sign for the others.
    #[derive(Clone, Deserialize)]
    struct Key {
        #[serde(default)]
        kid: Option<String>,
        #[serde(default)]
        issuer: Option<String>,
        #[serde(flatten)]
        rest: serde_json::Map<String, serde_json::Value>,
    }
    #[derive(Deserialize)]
    struct Keys {
        keys: Vec<Key>,
    }
    let find = |age: i64| -> Result<Option<Key>, String> {
        let Keys { mut keys } = serde_json::from_slice(&fetched(s, &d.jwks_uri, age)?)
            .map_err(|e| format!("The provider's keys are not understood: {e}"))?;
        Ok(match &head.kid {
            Some(kid) => keys.into_iter().find(|k| k.kid.as_ref() == Some(kid)),
            // Only a provider with a single key may leave its name out.
            None if keys.len() == 1 => keys.pop(),
            None => None,
        })
    };
    // Providers change their keys: an unknown one is looked for afresh.
    let published = match find(FRESH)? {
        Some(k) => k,
        None => find(AGAIN)?.ok_or("The answer is signed with an unknown key")?,
    };
    let key: Jwk = serde_json::from_value(serde_json::Value::Object(published.rest))
        .map_err(|e| format!("The provider's keys are not understood: {e}"))?;
    let key = DecodingKey::from_jwk(&key).map_err(|e| e.to_string())?;
    let mut v = Validation::new(head.alg);
    v.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    v.set_audience(&[&p.client]);
    v.validate_nbf = true;
    // The issuer is compared below: Entra ID's depends on the tenant.
    let c: Claims = decode(token, &key, &v).map_err(|e| e.to_string())?.claims;
    let named = |issuer: &str| match (p.kind, &c.tid) {
        (ProviderKind::Entra, Some(tid)) => issuer.replace("{tenantid}", tid),
        _ => issuer.to_string(),
    };
    let issuer = named(&d.issuer);
    if c.iss != issuer {
        return Err(format!("The answer comes from {}, not {issuer}", c.iss));
    }
    if published.issuer.is_some_and(|i| named(&i) != issuer) {
        return Err("The answer is signed with another organization's key".into());
    }
    let others = matches!(&c.aud, Audience::Many(a) if a.len() > 1);
    if (others && c.azp.is_none()) || c.azp.as_ref().is_some_and(|a| *a != p.client) {
        return Err("The answer is for another program".into());
    }
    if !matches!(&c.aud, Audience::One(a) if *a == p.client)
        && !matches!(&c.aud, Audience::Many(a) if a.contains(&p.client))
    {
        return Err("The answer is for another program".into());
    }
    if !super::two_factor::same(&c.nonce, nonce) {
        return Err("The answer belongs to another sign-in".into());
    }
    let (subject, tenant) = match p.kind {
        ProviderKind::Entra => {
            let (Some(tid), Some(oid)) = (&c.tid, &c.oid) else {
                return Err("The answer names no tenant and user".into());
            };
            if tid == PRIVATE {
                return Err("Use a work or school account".into());
            }
            (format!("{tid}/{oid}"), tid.clone())
        }
        ProviderKind::Google => {
            let hd = c.hd.clone().ok_or("Use an account of a Google Workspace")?;
            (c.sub.clone(), hd)
        }
        ProviderKind::OpenId => (c.sub.clone(), String::new()),
    };
    let email = [&c.email, &c.preferred_username]
        .into_iter()
        .flatten()
        .find(|e| valid_email(e))
        .cloned()
        .unwrap_or_default();
    Ok(Person {
        // A tenant's administrator writes any address into it, so Entra ID's is never proof.
        verified: p.kind != ProviderKind::Entra
            && c.email_verified == Some(true)
            && c.email.as_ref() == Some(&email),
        name: c
            .name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| email.clone()),
        profile: Profile {
            first_name: c.given_name.unwrap_or_default(),
            last_name: c.family_name.unwrap_or_default(),
            ..Profile::default()
        },
        subject,
        tenant,
        email,
        auth_time: c.auth_time,
    })
}

/// `text` for a query value or a fragment.
pub(crate) fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// `url` with `fields` in its query.
pub(crate) fn with_query(url: &str, fields: &[(&str, &str)]) -> String {
    let mut out = url.to_string();
    for (k, v) in fields {
        out.push(if out.contains('?') { '&' } else { '?' });
        out.push_str(&format!("{k}={}", encode(v)));
    }
    out
}

/// Where a provider sends people back to, below the server's own address.
pub(crate) fn callback_url(s: &Shared) -> String {
    format!("{}{API}/identity/external/callback", s.url)
}

/// `max_age` when somebody proves who they are: a provider given one has to say when they
/// signed in. Not 0, which some providers also make the lifetime of the answer.
const PROVED: &str = "300";

/// Ways to a provider one client sets out on in an hour, and all that may be under way.
const CLIENT: i64 = 300;
const MOST: i64 = 20_000;

/// The cookie that ties the way back to the browser that set out.
const FLOW: &str = "seized-flow";
/// How long somebody takes at the provider.
const LASTS: i64 = 600;

fn flow_cookie(s: &Shared, state: &str, seconds: i64) -> HeaderValue {
    // Lax, not Strict: the browser comes back from the provider's site with it.
    super::kept(s, FLOW, state, "Lax", seconds)
}

fn purpose_key(p: Purpose) -> &'static str {
    match p {
        Purpose::SignIn => "sign-in",
        Purpose::Link => "link",
        Purpose::Prove => "prove",
        Purpose::Users => "users",
        Purpose::Groups => "groups",
    }
}

fn purpose_of(s: &str) -> Purpose {
    match s {
        "link" => Purpose::Link,
        "prove" => Purpose::Prove,
        "users" => Purpose::Users,
        "groups" => Purpose::Groups,
        _ => Purpose::SignIn,
    }
}

/// `POST /identity/external`: the provider's address to go to for `n.purpose`.
pub(crate) async fn ask(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Ask>,
) -> Result<Response, ApiError> {
    let key = n.provider.clone();
    let purpose = n.purpose;
    let (p, session) = db(&s, move |c| {
        super::limit_client(c, &h, "external", CLIENT)?;
        let under_way: i64 = c
            .query_row("SELECT COUNT(*) FROM external_flows", [], |r| r.get(0))
            .map_err(internal)?;
        if under_way >= MOST {
            c.execute(
                "DELETE FROM external_flows WHERE expires < ?1",
                params![now()],
            )
            .map_err(internal)?;
            return Err(super::busy());
        }
        let session = match purpose {
            Purpose::SignIn => None,
            Purpose::Link => Some(proved_session(c, &h)?.hash),
            _ => Some(session(c, &h)?.hash),
        };
        Ok((provider(c, &key)?, session))
    })
    .await?;
    if matches!(purpose, Purpose::Users | Purpose::Groups) && p.kind != ProviderKind::Entra {
        return Err(bad(format!("{} has no directory to read", p.name)));
    }
    let (shared, q) = (s.clone(), p.clone());
    let d = slowly(&s.turns.providers, move || discover(&shared, &q))
        .await?
        .map_err(|e| unreachable(&p, &e))?;
    let (state, nonce, verifier) = (secret(), secret(), secret());
    let challenge =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
    let scope = match purpose {
        Purpose::Users => "openid profile email User.ReadBasic.All",
        Purpose::Groups => "openid profile email User.ReadBasic.All GroupMember.Read.All",
        _ => "openid profile email",
    };
    let back = callback_url(&s);
    let mut fields = vec![
        ("client_id", p.client.as_str()),
        ("response_type", "code"),
        ("redirect_uri", back.as_str()),
        ("scope", scope),
        ("state", state.as_str()),
        ("nonce", nonce.as_str()),
        ("code_challenge", challenge.as_str()),
        ("code_challenge_method", "S256"),
    ];
    match purpose {
        Purpose::Prove => fields.extend([("prompt", "login"), ("max_age", PROVED)]),
        Purpose::Users | Purpose::Groups => {}
        // Whoever wants it so is signed in with the account the browser knows (SYS-016).
        Purpose::SignIn if n.single => {}
        Purpose::SignIn | Purpose::Link => fields.push(("prompt", "select_account")),
    }
    let url = with_query(&d.authorization_endpoint, &fields);
    let kept = state.clone();
    db(&s, move |c| {
        let t = now();
        c.execute(
            "INSERT INTO external_flows (state, provider, nonce, verifier, purpose, session,
                 invitation, created, expires) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                hash(&kept),
                p.key,
                nonce,
                verifier,
                purpose_key(purpose),
                session,
                n.invitation.as_deref().map(hash),
                t,
                t + LASTS
            ],
        )
        .map(drop)
        .map_err(internal)
    })
    .await?;
    Ok((
        [(header::SET_COOKIE, flow_cookie(&s, &state, LASTS))],
        axum::Json(GoTo { url }),
    )
        .into_response())
}

fn unreachable(p: &Registration, e: &str) -> ApiError {
    ApiError(
        StatusCode::BAD_GATEWAY,
        format!("{} cannot be asked: {e}", p.name),
    )
}

/// What comes back from the provider.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct Back {
    #[serde(default)]
    state: String,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
    /// Entra ID, after a tenant's administrator agreed for everyone (CLD-004).
    #[serde(default)]
    admin_consent: Option<String>,
}

/// A sign-in at a provider that was under way.
struct Flow {
    provider: Registration,
    nonce: String,
    verifier: String,
    purpose: Purpose,
    session: Option<String>,
    invitation: Option<String>,
    created: i64,
}

/// The answer of the token endpoint.
#[derive(Deserialize)]
struct Tokens {
    id_token: String,
    #[serde(default)]
    access_token: String,
    #[serde(default)]
    expires_in: i64,
}

/// Trades `code` for the tokens and checks the ID token.
fn exchange(s: &Shared, f: &Flow, code: &str) -> Result<(Person, Tokens), String> {
    let p = &f.provider;
    let d = discover(s, p)?;
    let mut form = vec![
        ("grant_type".to_string(), "authorization_code".to_string()),
        ("code".into(), code.into()),
        ("redirect_uri".into(), callback_url(s)),
        ("code_verifier".into(), f.verifier.clone()),
    ];
    let mut authorization = None;
    if d.token_endpoint_auth_methods_supported
        .iter()
        .any(|m| m == "client_secret_post")
    {
        form.push(("client_id".into(), p.client.clone()));
        form.push(("client_secret".into(), p.secret.clone()));
    } else {
        let both = format!("{}:{}", encode(&p.client), encode(&p.secret));
        authorization = Some(format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(both)
        ));
    }
    let (status, body) = (s.web)(&Request {
        url: d.token_endpoint.clone(),
        form: Some(form),
        authorization,
        ..Request::default()
    })?;
    if status != 200 {
        return Err(format!("the code was refused ({status})"));
    }
    let t: Tokens = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let person = check(s, p, &d, &t.id_token, &f.nonce)?;
    Ok((person, t))
}

/// `GET /identity/external/callback`: back from the provider. The browser goes on to the
/// account page, which shows what came of it.
pub(crate) async fn callback(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(b): Query<Back>,
) -> Response {
    let (to, sign_in) = match finish(&s, &h, b).await {
        Ok((page, sign_in)) => (format!("/account/#{page}"), sign_in),
        Err(e) => (format!("/account/#error={}", encode(&e.1)), None),
    };
    let mut answer = (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response();
    let headers = answer.headers_mut();
    headers.append(header::SET_COOKIE, flow_cookie(&s, "", 0));
    if let Some(cookie) = sign_in {
        headers.append(header::SET_COOKIE, cookie);
    }
    answer
}

async fn finish(
    s: &AppState,
    h: &HeaderMap,
    b: Back,
) -> Result<(&'static str, Option<HeaderValue>), ApiError> {
    if b.admin_consent.is_some() && b.code.is_none() && b.error.is_none() {
        // Nothing is taken from this answer: anybody can type it. Reading the directory
        // needs the administrator's own sign-in all the same.
        return Ok(("consent", None));
    }
    let ended = || forbidden("This sign-in has ended: start again");
    if b.state.is_empty() || cookie(h, FLOW).as_deref() != Some(b.state.as_str()) {
        return Err(ended());
    }
    let state = hash(&b.state);
    let f = change(s, move |c| {
        let (key, nonce, verifier, purpose, session, invitation, created) = c
            .query_row(
                "DELETE FROM external_flows WHERE state = ?1 AND expires >= ?2
                 RETURNING provider, nonce, verifier, purpose, session, invitation, created",
                params![state, now()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get::<_, String>(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .optional()
            .map_err(internal)?
            .ok_or_else(ended)?;
        Ok(Flow {
            provider: provider(c, &key)?,
            nonce,
            verifier,
            purpose: purpose_of(&purpose),
            session,
            invitation,
            created,
        })
    })
    .await?;
    if let Some(e) = b.error {
        // CLD-004, CLD-005: somebody the directory does not let in, or a blocked program.
        let why = b.error_description.unwrap_or(e);
        return Err(forbidden(format!(
            "{} refused the sign-in: {}",
            f.provider.name,
            why.lines().next().unwrap_or_default()
        )));
    }
    let code = b.code.ok_or_else(|| bad("The provider sent no code"))?;
    let shared = s.clone();
    let (f, got) = slowly(&s.turns.providers, move || {
        let got = exchange(&shared, &f, &code);
        (f, got)
    })
    .await?;
    let (person, tokens) = got.map_err(|e| {
        ApiError(
            StatusCode::BAD_GATEWAY,
            format!("{}'s answer is not taken: {e}", f.provider.name),
        )
    })?;
    let open = s.open;
    let (page, secret) = change(s, move |c| arrive(c, &f, &person, &tokens, open)).await?;
    Ok((
        page,
        secret.map(|x| session_cookie(s, &x, super::identity::BROWSER)),
    ))
}

fn owner(c: &Connection, provider: &str, subject: &str) -> Result<Option<String>, ApiError> {
    c.query_row(
        "SELECT identity FROM external_accounts WHERE provider = ?1 AND subject = ?2",
        params![provider, subject],
        |r| r.get(0),
    )
    .optional()
    .map_err(internal)
}

fn link(c: &Connection, identity: &str, key: &str, p: &Person) -> Result<(), ApiError> {
    let label = if p.email.is_empty() {
        &p.name
    } else {
        &p.email
    };
    c.execute(
        "INSERT INTO external_accounts (id, identity, provider, subject, label)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            uuid::Uuid::new_v4().to_string(),
            identity,
            key,
            p.subject,
            label
        ],
    )
    .map_err(internal)?;
    // The member an administrator added from the directory is this person.
    let waiting: Vec<String> = c
        .prepare(
            "SELECT a.id FROM accounts a JOIN organizations o ON o.id = a.organization
             WHERE o.directory = ?1 AND a.directory = ?2 AND a.identity IS NULL
               AND a.state <> 'left' AND NOT EXISTS
                   (SELECT 1 FROM accounts b WHERE b.organization = a.organization
                    AND b.identity = ?3 AND b.state = 'joined')",
        )
        .and_then(|mut q| {
            q.query_map(params![key, p.subject, identity], |r| r.get(0))?
                .collect::<Result<_, _>>()
        })
        .map_err(internal)?;
    for account in waiting {
        members::take_up(c, &account, identity)?;
    }
    Ok(())
}

/// Does what the flow was for, with who came back: the page to show and, after a sign-in,
/// its secret.
fn arrive(
    c: &Connection,
    f: &Flow,
    p: &Person,
    tokens: &Tokens,
    open: bool,
) -> Result<(&'static str, Option<String>), ApiError> {
    let key = &f.provider.key;
    let owner = owner(c, key, &p.subject)?;
    if f.purpose == Purpose::SignIn {
        let identity = match owner {
            Some(i) => i,
            None => {
                if !open && !awaited(c, f, p)? {
                    return Err(forbidden(
                        "Only invited people can sign in here: ask your administrator for an invitation",
                    ));
                }
                let identity = new_identity(c, &p.email, &p.name, &p.profile, p.verified)?;
                link(c, &identity, key, p)?;
                if p.verified {
                    adopt(c, &identity, &p.email)?;
                }
                identity
            }
        };
        let secret = begin(c, &identity, key, &p.tenant, None, false)?;
        return Ok(("home", Some(secret)));
    }
    // The person must still be signed in where they set out.
    let session: Option<(String, String)> = c
        .query_row(
            "SELECT hash, identity FROM sessions
             WHERE hash = ?1 AND code_needed = 0 AND expires >= ?2",
            params![f.session, now()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(internal)?;
    let (session, identity) = session.ok_or_else(super::unauthorized)?;
    if f.purpose == Purpose::Link {
        if owner.is_some() {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("This {} account is linked already", f.provider.name),
            ));
        }
        link(c, &identity, key, p)?;
        return Ok(("sign-in", None));
    }
    if owner.as_ref() != Some(&identity) {
        return Err(forbidden(format!(
            "This is not the {} account linked to you",
            f.provider.name
        )));
    }
    if f.purpose == Purpose::Prove {
        match p.auth_time {
            Some(t) if t + 60 >= f.created => {}
            Some(_) => {
                return Err(forbidden(format!(
                    "{} did not ask you to sign in again",
                    f.provider.name
                )));
            }
            // Google does not say and cannot be made to ask again. Choosing the account has to
            // do there, for those who have no password to type.
            None if f.provider.kind == ProviderKind::Google => {
                if super::credentials::native_email(c, &identity)?.is_some() {
                    return Err(forbidden("Confirm with your password"));
                }
            }
            None => {
                return Err(forbidden(format!(
                    "{} did not say when you signed in: its operator has to add auth_time to the answer",
                    f.provider.name
                )));
            }
        }
        c.execute(
            "UPDATE sessions SET proved = ?2 WHERE hash = ?1",
            params![session, now()],
        )
        .map_err(internal)?;
        return Ok(("sign-in", None));
    }
    c.execute(
        "UPDATE sessions SET directory = ?2, directory_tenant = ?3, directory_token = ?4,
             directory_expires = ?5 WHERE hash = ?1",
        params![
            session,
            key,
            p.tenant,
            tokens.access_token,
            now() + tokens.expires_in.clamp(0, 3600)
        ],
    )
    .map_err(internal)?;
    Ok(("users/directory", None))
}

/// Whether somebody invited or added this person: by the link they came with, by an address
/// the provider checked, or from the directory.
fn awaited(c: &Connection, f: &Flow, p: &Person) -> Result<bool, ApiError> {
    if p.verified && expected(c, &p.email)? {
        return Ok(true);
    }
    c.query_row(
        "SELECT (SELECT COUNT(*) FROM invitations WHERE hash = ?1 AND expires >= ?2)
              + (SELECT COUNT(*) FROM accounts a JOIN organizations o ON o.id = a.organization
                 WHERE o.directory = ?3 AND a.directory = ?4 AND a.identity IS NULL
                   AND a.state <> 'left' AND o.deleted IS NULL)",
        params![f.invitation, now(), f.provider.key, p.subject],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .map_err(internal)
}
