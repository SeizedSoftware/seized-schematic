//! The production client's administration on the server (T12.13, ADR-0213; spec BLD-050,
//! BLD-051): per organization, the access code (stored hashed, initially 0000) guarding the
//! administration, and the production settings. Every administrative request carries the
//! code and needs the Designer role or higher; users read only the help URL.

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud_access::Role;
use seized_core::prod_admin::{self as pa, Admin, Help, ProductionSettings, SettingsChange};

use crate::accounts::{clear_attempts, count_attempt};
use crate::orders::may_work;
use crate::{ApiError, AppState, Caller, forbidden, hash, internal, now, with};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS production_settings (
    organization TEXT PRIMARY KEY REFERENCES organizations(id),
    access_hash TEXT NOT NULL, body TEXT NOT NULL);
";

fn bad(what: impl Into<String>) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, what.into())
}

/// The organization's access hash and settings, the initial ones when none were stored.
fn load(c: &Connection, organization: &str) -> Result<(String, ProductionSettings), ApiError> {
    let row: Option<(String, String)> = c
        .query_row(
            "SELECT access_hash, body FROM production_settings WHERE organization = ?1",
            params![organization],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(internal)?;
    match row {
        Some((h, body)) => Ok((h, serde_json::from_str(&body).map_err(internal)?)),
        None => Ok((hash(pa::INITIAL_ACCESS_CODE), ProductionSettings::default())),
    }
}

fn store(
    c: &Connection,
    organization: &str,
    access: &str,
    s: &ProductionSettings,
) -> Result<(), ApiError> {
    c.execute(
        "INSERT INTO production_settings (organization, access_hash, body) VALUES (?1, ?2, ?3)
         ON CONFLICT(organization) DO UPDATE SET access_hash = ?2, body = ?3",
        params![
            organization,
            access,
            serde_json::to_string(s).map_err(internal)?
        ],
    )
    .map_err(internal)?;
    Ok(())
}

/// The organization's production settings (the initial ones when none were stored).
pub(crate) fn settings_of(
    c: &Connection,
    organization: &str,
) -> Result<ProductionSettings, ApiError> {
    load(c, organization).map(|(_, s)| s)
}

/// The administration's gate (BLD-050, BLD-051): the Designer role or higher and the
/// organization's access code. The stored access hash and settings.
fn admit(
    c: &Connection,
    who: &Caller,
    code: &str,
) -> Result<(String, ProductionSettings), ApiError> {
    if who.role < Role::Designer {
        return Err(forbidden("open the production administration"));
    }
    let (access, settings) = load(c, &who.organization)?;
    // Four digits are soon tried through.
    let tries = format!("access-code:{}:{}", who.organization, who.account.id);
    count_attempt(c, &tries)?;
    if hash(code) != access {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "The access code is wrong".into(),
        ));
    }
    clear_attempts(c, &tries)?;
    Ok((access, settings))
}

/// The settings as answered: the mail password never leaves the server.
fn shown(mut s: ProductionSettings) -> ProductionSettings {
    s.mail.password = String::new();
    s
}

/// `POST /production/unlock`: whether the caller may open the administration.
pub(crate) async fn unlock(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(a): axum::Json<Admin<()>>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        admit(c, &who, &a.code)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /production/settings/read`: the settings (BLD-050).
pub(crate) async fn read(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(a): axum::Json<Admin<()>>,
) -> Result<axum::Json<ProductionSettings>, ApiError> {
    with(s, h, move |c, who| {
        let (_, settings) = admit(c, &who, &a.code)?;
        Ok(axum::Json(shown(settings)))
    })
    .await
}

/// `PUT /production/settings`: new settings and, if given, a new access code (BLD-050); an
/// empty mail password keeps the stored one for the same mail server.
pub(crate) async fn write(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(a): axum::Json<Admin<SettingsChange>>,
) -> Result<axum::Json<ProductionSettings>, ApiError> {
    with(s, h, move |c, who| {
        let (access, old) = admit(c, &who, &a.code)?;
        let mut settings = a.request.settings;
        settings.check().map_err(bad)?;
        // BLD-038: what may be edited changes only while nobody works.
        if old.workflow.edits_differently(&settings.workflow)
            && let Some(o) = crate::orders::summaries(c, &who)?
                .iter()
                .find(|o| o.in_use_by.is_some())
        {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!(
                    "Editing elements changes only while nobody works; {} is in use",
                    o.name
                ),
            ));
        }
        // Another server never gets the stored password: who may change the settings may not
        // read it, and would otherwise have it sent to a server of their own.
        let same = settings.mail.address == old.mail.address && settings.mail.port == old.mail.port;
        if settings.mail.password.is_empty() && same {
            settings.mail.password = old.mail.password;
        }
        let access = match &a.request.new_access_code {
            Some(code) => {
                pa::check_access_code(code).map_err(bad)?;
                hash(code)
            }
            None => access,
        };
        store(c, &who.organization, &access, &settings)?;
        Ok(axum::Json(shown(settings)))
    })
    .await
}

/// `POST /production/cleanup`: removes the orders the clean-up settings name (BLD-050); the
/// ids removed.
pub(crate) async fn cleanup(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(a): axum::Json<Admin<()>>,
) -> Result<axum::Json<Vec<String>>, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        let (_, settings) = admit(c, &who, &a.code)?;
        let orders = crate::orders::summaries(c, &who)?;
        let gone = pa::cleanup(&settings.cleanup, &orders, now());
        for id in &gone {
            c.execute(
                "DELETE FROM orders WHERE id = ?1 AND organization = ?2",
                params![id, who.organization],
            )
            .map_err(internal)?;
        }
        crate::orders::drop_models(c, &dir, &who)?;
        Ok(axum::Json(gone))
    })
    .await
}

/// `GET /production/help`: the help URL, for every signed-in user.
pub(crate) async fn help(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Help>, ApiError> {
    with(s, h, |c, who| {
        may_work(&who)?;
        let (_, settings) = load(c, &who.organization)?;
        Ok(axum::Json(Help {
            help_url: settings.help_url,
        }))
    })
    .await
}

/// `POST /production/sign_in`: signs in at a workplace (BLD-048), with its PIN when PIN
/// protection is on; the workplace and its devices, without the PIN.
pub(crate) async fn sign_in(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(r): axum::Json<seized_core::prod_devices::SignIn>,
) -> Result<axum::Json<seized_core::prod_devices::SignedIn>, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        let (_, settings) = load(c, &who.organization)?;
        let tries = format!("workplace:{}:{}", who.organization, who.account.id);
        count_attempt(c, &tries)?;
        let w = settings
            .workplaces
            .sign_in(r.id, &r.pin)
            .map_err(|e| ApiError(StatusCode::FORBIDDEN, e))?;
        clear_attempts(c, &tries)?;
        Ok(axum::Json(w.into()))
    })
    .await
}

/// `GET /production/workflow`: the workflow switches and schemes, for every signed-in user
/// (BLD-045, BLD-046).
pub(crate) async fn workflow(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<seized_core::prod_schemes::WorkflowView>, ApiError> {
    with(s, h, |c, who| {
        may_work(&who)?;
        let (_, settings) = load(c, &who.organization)?;
        Ok(axum::Json(seized_core::prod_schemes::WorkflowView {
            workflow: settings.workflow,
            schemes: settings.schemes,
            tags: if settings.tags_enabled {
                settings.tags
            } else {
                Vec::new()
            },
            workplaces: settings.workplaces.enabled,
            parts_url: settings.parts_url,
        }))
    })
    .await
}
