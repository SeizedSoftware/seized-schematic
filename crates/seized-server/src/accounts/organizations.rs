//! Organizations (CLD-001, CLD-016, CLD-022): the free ones people make themselves and the
//! company organizations the operator provides, from their start to their end.

use std::path::Path;

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud_access::Role;
use seized_core::cloud_accounts::{
    Membership, Named, NoticeKind, OrganizationKind, Policy, Product, ProductRole, Roles, Tile,
    roles_from, tiles,
};

use super::identity::{forbidden, language};
use super::{change, kind_of, mail, members, notices, proved_session, roles_of, session};
use crate::storage::{bad, not_found};
use crate::{ApiError, AppState, hash, internal, now, with};

/// How long a deleted organization can be restored (CLD-016).
const RESTORE: i64 = 30 * 86_400;

/// The organizations of `identity`, by name: those it is in, and the deleted ones it can
/// restore.
pub(crate) fn memberships(c: &Connection, identity: &str) -> Result<Vec<Membership>, ApiError> {
    let mut q = c
        .prepare(
            "SELECT o.id, o.name, o.kind, a.id, o.main_admin, o.deleted,
                    coalesce((SELECT email FROM accounts WHERE id = o.main_admin), ''),
                    coalesce((SELECT SUM(size) FROM items WHERE organization = o.id), 0)
                    + coalesce((SELECT SUM(size) FROM parts_databases WHERE organization = o.id), 0)
                    + coalesce((SELECT SUM(size) FROM config_models WHERE organization = o.id), 0)
             FROM accounts a JOIN organizations o ON o.id = a.organization
             WHERE a.identity = ?1 AND a.state = 'joined'
               AND (o.deleted IS NULL OR (o.main_admin = a.id AND o.deleted >= ?2))
             ORDER BY o.name, o.id",
        )
        .map_err(internal)?;
    let rows = q
        .query_map(params![identity, now() - RESTORE], |r| {
            let account: String = r.get(3)?;
            let main: Option<String> = r.get(4)?;
            Ok(Membership {
                organization: r.get(0)?,
                name: r.get(1)?,
                kind: kind_of(&r.get::<_, String>(2)?),
                main_administrator: main.as_ref() == Some(&account),
                manages: false,
                account,
                deleted: r.get(5)?,
                administrator_email: r.get(6)?,
                storage: r.get::<_, i64>(7)?.try_into().unwrap_or(0),
                roles: Roles::new(),
            })
        })
        .map_err(internal)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(internal)?;
    rows.into_iter()
        .map(|mut m| {
            m.roles = roles_of(c, &m.account)?;
            m.manages = m.main_administrator || m.roles.contains_key(&Product::UserManagement);
            Ok(m)
        })
        .collect()
}

pub(crate) fn policy(c: &Connection, org: &str) -> Result<Policy, ApiError> {
    let text: String = c
        .query_row(
            "SELECT policy FROM organizations WHERE id = ?1",
            params![org],
            |r| r.get(0),
        )
        .map_err(internal)?;
    // A policy that cannot be read must not open what it closed.
    serde_json::from_str(&text).map_err(internal)
}

/// The directory `org` is connected to: the provider's key and the tenant, empty for none.
pub(crate) fn directory(c: &Connection, org: &str) -> Result<(String, String), ApiError> {
    c.query_row(
        "SELECT directory, tenant FROM organizations WHERE id = ?1",
        params![org],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .map_err(internal)
}

pub(crate) fn name_of(c: &Connection, org: &str) -> Result<String, ApiError> {
    c.query_row(
        "SELECT name FROM organizations WHERE id = ?1",
        params![org],
        |r| r.get(0),
    )
    .map_err(internal)
}

fn check_name(name: &str) -> Result<&str, ApiError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err(bad("An organization's name has 1 to 100 characters"));
    }
    Ok(name)
}

fn person(c: &Connection, identity: &str) -> Result<(String, String), ApiError> {
    c.query_row(
        "SELECT email, name FROM identities WHERE id = ?1",
        params![identity],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .map_err(internal)
}

/// Makes `identity` the first member and main administrator of `org`, with every role.
fn take_over(c: &Connection, org: &str, identity: &str) -> Result<String, ApiError> {
    let account = members::join(c, org, identity)?;
    let mut roles = roles_from(Role::Admin);
    if kind(c, org)? == OrganizationKind::Free {
        roles.remove(&Product::Worker);
    }
    super::give_roles(c, &account, &roles, "")?;
    c.execute(
        "UPDATE organizations SET main_admin = ?2 WHERE id = ?1",
        params![org, account],
    )
    .map_err(internal)?;
    let (email, _) = person(c, identity)?;
    mail::send(
        c,
        &email,
        &language(c, identity)?,
        &mail::Text::MainAdministrator(&name_of(c, org)?),
    )?;
    Ok(account)
}

/// Free organizations one person may have at a time.
const MOST_FREE: i64 = 10;

/// Makes free organization `name` for `identity`: the account it has there (CLD-016). Only on
/// a server open to everyone (`open`).
pub(crate) fn create_free(
    c: &Connection,
    identity: &str,
    name: &str,
    open: bool,
) -> Result<String, ApiError> {
    if !open {
        return Err(forbidden(
            "On this server the operator creates the organizations",
        ));
    }
    let name = check_name(name)?;
    let have: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM organizations o JOIN accounts a ON a.id = o.main_admin
             WHERE a.identity = ?1 AND o.kind = 'free'",
            params![identity],
            |r| r.get(0),
        )
        .map_err(internal)?;
    if have >= MOST_FREE {
        return Err(forbidden(format!(
            "One person can have {MOST_FREE} organizations"
        )));
    }
    let id = uuid::Uuid::new_v4().to_string();
    c.execute(
        "INSERT INTO organizations (id, name, kind) VALUES (?1, ?2, 'free')",
        params![id, name],
    )
    .map_err(internal)?;
    take_over(c, &id, identity)
}

/// Joins the company organization with these numbers (CLD-001, CLD-002): the first one to
/// come activates it as its main administrator, later ones need the policy that lets them.
pub(crate) fn join_company(
    c: &Connection,
    identity: &str,
    serial: &str,
    customer: &str,
) -> Result<String, ApiError> {
    let (org, name, main): (String, String, Option<String>) = c
        .query_row(
            "SELECT id, name, main_admin FROM organizations
             WHERE customer = ?1 AND serial = ?2 AND deleted IS NULL",
            params![customer.trim(), hash(&serial.trim().to_uppercase())],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(internal)?
        .ok_or_else(|| {
            forbidden("There is no organization with this serial and customer number")
        })?;
    let Some(main) = main else {
        return take_over(c, &org, identity);
    };
    let invited = members::invited(c, &org, identity)?;
    if !policy(c, &org)?.auto_join && !invited {
        return Err(forbidden(format!(
            "{name} takes members by invitation: ask its main administrator"
        )));
    }
    if !invited {
        may_come(c, &org, &name, identity)?;
    }
    let account = members::join(c, &org, identity)?;
    let (_, person) = person(c, identity)?;
    notices::tell(c, &main, NoticeKind::Joined, &person)?;
    let (email, administrator): (String, Option<String>) = c
        .query_row(
            "SELECT email, identity FROM accounts WHERE id = ?1",
            params![main],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(internal)?;
    let language = match administrator {
        Some(i) => language(c, &i)?,
        None => String::new(),
    };
    mail::send(
        c,
        &email,
        &language,
        &mail::Text::Joined {
            person: &person,
            organization: &name,
        },
    )?;
    Ok(account)
}

/// Refuses who may not join `org` with its numbers alone: somebody who was in it before, and
/// somebody whose address nobody confirmed. Their own directory writes any address into it,
/// and the members would take them for that person; the organization's own directory may.
fn may_come(c: &Connection, org: &str, name: &str, identity: &str) -> Result<(), ApiError> {
    let before: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM accounts
             WHERE organization = ?1 AND identity = ?2 AND state = 'left'",
            params![org, identity],
            |r| r.get(0),
        )
        .map_err(internal)?;
    if before > 0 {
        return Err(forbidden(format!(
            "{name} takes members by invitation: ask its main administrator"
        )));
    }
    let known: bool = c
        .query_row(
            "SELECT i.confirmed OR EXISTS
                 (SELECT 1 FROM external_accounts e JOIN organizations o
                  ON o.directory = e.provider AND o.tenant <> ''
                  WHERE o.id = ?2 AND e.identity = i.id
                    AND substr(e.subject, 1, length(o.tenant) + 1) = o.tenant || '/')
             FROM identities i WHERE i.id = ?1",
            params![identity, org],
            |r| r.get(0),
        )
        .map_err(internal)?;
    if known {
        Ok(())
    } else {
        Err(forbidden(
            "Confirm your address first: create an account with a password in your settings",
        ))
    }
}

/// `POST /organizations` (CLD-016): a free organization of one's own.
pub(crate) async fn create(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Named>,
) -> Result<StatusCode, ApiError> {
    let open = s.open;
    change(&s, move |c| {
        let s = session(c, &h)?;
        create_free(c, &s.identity, &n.name, open)?;
        Ok(StatusCode::CREATED)
    })
    .await
}

/// `POST /organizations/join`: a company organization by its numbers, for someone who
/// registered before (CLD-001).
pub(crate) async fn join(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Numbers>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let s = session(c, &h)?;
        join_company(c, &s.identity, &n.serial, &n.customer)?;
        Ok(StatusCode::CREATED)
    })
    .await
}

/// The numbers of a company organization.
#[derive(serde::Deserialize)]
pub(crate) struct Numbers {
    serial: String,
    customer: String,
}

/// The membership of organization `org` the signed-in person has.
fn own(c: &Connection, identity: &str, org: &str) -> Result<Membership, ApiError> {
    memberships(c, identity)?
        .into_iter()
        .find(|m| m.organization == org)
        .ok_or_else(|| not_found("You are not in this organization"))
}

/// [`own`], refused unless it is a free organization this person is the main administrator of
/// (CLD-001's matrix).
fn own_free(c: &Connection, identity: &str, org: &str) -> Result<Membership, ApiError> {
    let m = own(c, identity, org)?;
    if m.kind == OrganizationKind::Company {
        return Err(forbidden(
            "Only the operator renames, deletes and restores a company organization",
        ));
    }
    if !m.main_administrator {
        return Err(forbidden("Only the main administrator may do this"));
    }
    Ok(m)
}

/// `POST /organizations/{id}/rename`.
pub(crate) async fn rename(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(n): axum::Json<Named>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let s = session(c, &h)?;
        own_free(c, &s.identity, &id)?;
        c.execute(
            "UPDATE organizations SET name = ?2 WHERE id = ?1",
            params![id, check_name(&n.name)?],
        )
        .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /organizations/{id}/leave`: anyone but the main administrator; ends the sign-ins in
/// that organization.
pub(crate) async fn leave(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let s = session(c, &h)?;
        let m = own(c, &s.identity, &id)?;
        if m.main_administrator {
            return Err(forbidden("Hand over the main administrator first"));
        }
        members::remove(c, &m.account)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

fn mark_deleted(c: &Connection, org: &str) -> Result<(), ApiError> {
    c.execute(
        "UPDATE organizations SET deleted = ?2 WHERE id = ?1",
        params![org, now()],
    )
    .map_err(internal)?;
    c.execute(
        "DELETE FROM sessions WHERE account IN (SELECT id FROM accounts WHERE organization = ?1)",
        params![org],
    )
    .map(drop)
    .map_err(internal)
}

/// `DELETE /organizations/{id}`: signs every member out; it can be restored for 30 days.
pub(crate) async fn delete(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let s = proved_session(c, &h)?;
        own_free(c, &s.identity, &id)?;
        mark_deleted(c, &id)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /organizations/{id}/restore`.
pub(crate) async fn restore(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let s = session(c, &h)?;
        // One deleted longer ago is not among them.
        own_free(c, &s.identity, &id)?;
        c.execute(
            "UPDATE organizations SET deleted = NULL WHERE id = ?1",
            params![id],
        )
        .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `GET /organization/tiles`: what the dashboard shows (CLD-007).
pub(crate) async fn dashboard(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<Tile>>, ApiError> {
    with(s, h, |c, who| {
        let mut roles = roles_of(c, &who.account.id)?;
        if who.main_administrator {
            roles.insert(Product::UserManagement, ProductRole::Manage);
        }
        let kind = kind(c, &who.organization)?;
        Ok(axum::Json(tiles(&roles, kind)))
    })
    .await
}

pub(crate) fn kind(c: &Connection, org: &str) -> Result<OrganizationKind, ApiError> {
    c.query_row(
        "SELECT kind FROM organizations WHERE id = ?1",
        params![org],
        |r| r.get::<_, String>(0),
    )
    .map(|k| kind_of(&k))
    .map_err(internal)
}

/// Refuses what only company organizations have.
pub(crate) fn must_company(c: &Connection, org: &str, what: &str) -> Result<(), ApiError> {
    if kind(c, org)? == OrganizationKind::Company {
        Ok(())
    } else {
        Err(forbidden(format!("Only company organizations have {what}")))
    }
}

/// `GET /organization/policy` (CLD-022).
pub(crate) async fn get_policy(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Policy>, ApiError> {
    with(s, h, |c, who| {
        who.must_manage()?;
        policy(c, &who.organization).map(axum::Json)
    })
    .await
}

/// `PUT /organization/policy` (CLD-022). Directory accounts only: by the main administrator,
/// signed in with one, whose directory becomes the organization's when it has none. Another
/// administrator could shut them out with it.
pub(crate) async fn put_policy(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Policy>,
) -> Result<axum::Json<Policy>, ApiError> {
    change(&s, move |c| {
        let who = super::caller(c, &h)?;
        who.must_manage()?;
        if n.directory && !policy(c, &who.organization)?.directory {
            if !who.main_administrator {
                return Err(forbidden("Only the main administrator may do this"));
            }
            let s = session(c, &h)?;
            super::directory::connected(c, &who, &s)?;
        }
        c.execute(
            "UPDATE organizations SET policy = ?2 WHERE id = ?1",
            params![
                who.organization,
                serde_json::to_string(&n).map_err(internal)?
            ],
        )
        .map_err(internal)?;
        Ok(axum::Json(n))
    })
    .await
}

/// Removes the organizations deleted longer than [`RESTORE`] before `t`, with everything that
/// is theirs.
pub(crate) fn purge(c: &Connection, dir: &Path, t: i64) -> Result<(), ApiError> {
    let gone: Vec<String> = c
        .prepare("SELECT id FROM organizations WHERE deleted < ?1")
        .and_then(|mut q| {
            q.query_map(params![t - RESTORE], |r| r.get(0))?
                .collect::<Result<_, _>>()
        })
        .map_err(internal)?;
    for org in gone {
        purge_one(c, dir, &org)?;
    }
    Ok(())
}

fn purge_one(c: &Connection, dir: &Path, org: &str) -> Result<(), ApiError> {
    let names = |sql: &str| -> Result<Vec<String>, ApiError> {
        c.prepare(sql)
            .and_then(|mut q| q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>())
            .map_err(internal)
    };
    let files = |c: &Connection| -> Result<Vec<String>, ApiError> {
        c.prepare(
            "SELECT sha256 FROM items UNION SELECT sha256 FROM parts_databases
             UNION SELECT sha256 FROM config_models
             UNION SELECT sha256 FROM generator_libraries UNION SELECT sha256 FROM order_models
             UNION SELECT sha256 FROM scheme_files UNION SELECT sha256 FROM viewer_versions
             UNION SELECT sha256 FROM viewer_attachments
             UNION SELECT sha256 FROM doc_versions UNION SELECT sha256 FROM doc_sent_files
             UNION SELECT json_extract(draft, '$.document') FROM library_elements
                 WHERE json_extract(draft, '$.document') IS NOT NULL
             UNION SELECT json_extract(released, '$.document') FROM library_elements
                 WHERE json_extract(released, '$.document') IS NOT NULL",
        )
        .and_then(|mut q| q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>())
        .map_err(internal)
    };
    let before = files(c)?;
    let tx = c.unchecked_transaction().map_err(internal)?;
    tx.execute_batch("PRAGMA defer_foreign_keys = ON;")
        .map_err(internal)?;
    // Every table with an organization, whichever service it belongs to, so that a new one is
    // not forgotten here; then whatever referred to what went, until nothing does.
    for table in names(
        "SELECT m.name FROM sqlite_master m JOIN pragma_table_info(m.name) i
         WHERE m.type = 'table' AND i.name = 'organization'",
    )? {
        tx.execute(
            &format!("DELETE FROM \"{table}\" WHERE organization = ?1"),
            params![org],
        )
        .map_err(internal)?;
    }
    tx.execute("DELETE FROM organizations WHERE id = ?1", params![org])
        .map_err(internal)?;
    loop {
        let broken: Vec<(String, i64)> = tx
            .prepare("SELECT DISTINCT \"table\", rowid FROM pragma_foreign_key_check")
            .and_then(|mut q| {
                q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<Result<_, _>>()
            })
            .map_err(internal)?;
        if broken.is_empty() {
            break;
        }
        for (table, row) in broken {
            tx.execute(
                &format!("DELETE FROM \"{table}\" WHERE rowid = ?1"),
                params![row],
            )
            .map_err(internal)?;
        }
    }
    tx.commit().map_err(internal)?;
    for sha in before {
        crate::storage::collect(c, dir, &sha)?;
    }
    Ok(())
}

/// The company organization called `name`, for the operator's commands.
pub(crate) fn company(c: &Connection, name: &str) -> Result<String, String> {
    c.query_row(
        "SELECT id FROM organizations WHERE name = ?1 AND kind = 'company'",
        params![name],
        |r| r.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())?
    .ok_or_else(|| format!("There is no company organization {name}"))
}

/// What the operator does with company organizations (CLD-001, CLD-016).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompanyCommand {
    /// Provides one for customer number `customer`, or gives it a new serial number.
    Provide {
        customer: String,
    },
    Rename(String),
    /// Makes the member with this address its main administrator, for when the one before is
    /// gone.
    HandOver(String),
    /// Forgets its directory and lets every account in again.
    Disconnect,
    /// Takes the customer number from it and deletes it as a free organization, which its main
    /// administrator can restore.
    Delete,
}

/// Runs `command` on company organization `name` of data directory `dir`; the answer names
/// the serial number of a provided one, shown this once.
pub fn company_command(dir: &Path, name: &str, command: &CompanyCommand) -> Result<String, String> {
    let c = crate::open(dir)?;
    let tx = c.unchecked_transaction().map_err(|e| e.to_string())?;
    let said = match command {
        CompanyCommand::Provide { customer } => {
            let customer = customer.trim();
            if customer.is_empty() {
                return Err("A customer number is needed".into());
            }
            let id = match company(&tx, name) {
                Ok(id) => id,
                Err(_) => {
                    let id = uuid::Uuid::new_v4().to_string();
                    let name = check_name(name).map_err(|e| e.1)?;
                    tx.execute(
                        "INSERT INTO organizations (id, name, kind) VALUES (?1, ?2, 'company')",
                        params![id, name],
                    )
                    .map_err(|e| e.to_string())?;
                    id
                }
            };
            let other: Option<String> = tx
                .query_row(
                    "SELECT name FROM organizations WHERE customer = ?1 AND id <> ?2",
                    params![customer, id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some(other) = other {
                return Err(format!("{other} has customer number {customer}"));
            }
            let random = uuid::Uuid::new_v4().simple().to_string().to_uppercase();
            let serial = [&random[..8], &random[8..16], &random[16..24], &random[24..]].join("-");
            tx.execute(
                "UPDATE organizations SET customer = ?2, serial = ?3 WHERE id = ?1",
                params![id, customer, hash(&serial)],
            )
            .map_err(|e| e.to_string())?;
            format!("Serial number of {name} (shown once): {serial}")
        }
        CompanyCommand::Rename(to) => {
            let id = company(&tx, name)?;
            let to = check_name(to).map_err(|e| e.1)?;
            if company(&tx, to).is_ok() {
                return Err(format!("There is a company organization {to}"));
            }
            tx.execute(
                "UPDATE organizations SET name = ?2 WHERE id = ?1",
                params![id, to],
            )
            .map_err(|e| e.to_string())?;
            format!("{name} is called {to}")
        }
        CompanyCommand::HandOver(email) => {
            let id = company(&tx, name)?;
            let n = tx
                .execute(
                    "UPDATE organizations SET main_admin =
                         (SELECT id FROM accounts WHERE organization = ?1
                          AND email = ?2 COLLATE NOCASE AND state = 'joined')
                     WHERE id = ?1 AND EXISTS
                         (SELECT 1 FROM accounts WHERE organization = ?1
                          AND email = ?2 COLLATE NOCASE AND state = 'joined')",
                    params![id, email.trim()],
                )
                .map_err(|e| e.to_string())?;
            if n == 0 {
                return Err(format!("{email} is no member of {name}"));
            }
            format!("{email} is the main administrator of {name}")
        }
        CompanyCommand::Disconnect => {
            let id = company(&tx, name)?;
            let policy = Policy {
                directory: false,
                ..policy(&tx, &id).map_err(|e| e.1)?
            };
            let policy = serde_json::to_string(&policy).map_err(|e| e.to_string())?;
            tx.execute(
                "UPDATE organizations SET policy = ?2, directory = '', tenant = '' WHERE id = ?1",
                params![id, policy],
            )
            .map_err(|e| e.to_string())?;
            // Its members and teams are managed here from now on.
            for table in ["accounts", "teams"] {
                tx.execute(
                    &format!("UPDATE {table} SET directory = NULL WHERE organization = ?1"),
                    params![id],
                )
                .map_err(|e| e.to_string())?;
            }
            format!("{name} is connected to no directory")
        }
        CompanyCommand::Delete => {
            let id = company(&tx, name)?;
            tx.execute(
                "UPDATE organizations SET kind = 'free', customer = NULL, serial = NULL
                 WHERE id = ?1",
                params![id],
            )
            .map_err(|e| e.to_string())?;
            mark_deleted(&tx, &id).map_err(|e| e.1)?;
            format!("{name} is deleted; its main administrator can restore it for 30 days")
        }
    };
    tx.commit().map_err(|e| e.to_string())?;
    Ok(said)
}
