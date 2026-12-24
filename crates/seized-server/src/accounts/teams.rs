//! Teams and role templates (CLD-023, CLD-024).

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud_accounts::{
    Ids, RoleTemplate, RoleTemplateEdit, Roles, Source, TeamEdit, TeamInfo, check_roles,
    short_name, widest,
};

use super::identity::forbidden;
use super::{change, members, organizations};
use crate::storage::{bad, not_found};
use crate::{ApiError, AppState, Caller, internal, with};

/// `account_roles.via` of a role the member's teams give.
const TEAM: &str = "team";

/// The organization's teams, by name.
pub(crate) fn all(c: &Connection, org: &str) -> Result<Vec<TeamInfo>, ApiError> {
    let mut q = c
        .prepare(
            "SELECT id, name, short, description, template, directory IS NOT NULL FROM teams
             WHERE organization = ?1 ORDER BY name, id",
        )
        .map_err(internal)?;
    let teams = q
        .query_map(params![org], |r| {
            Ok(TeamInfo {
                id: r.get(0)?,
                name: r.get(1)?,
                short: r.get(2)?,
                description: r.get(3)?,
                template: r.get(4)?,
                source: if r.get(5)? {
                    Source::Directory
                } else {
                    Source::Here
                },
                members: Vec::new(),
            })
        })
        .map_err(internal)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(internal)?;
    let mut m = c
        .prepare("SELECT account FROM team_members WHERE team = ?1 ORDER BY account")
        .map_err(internal)?;
    teams
        .into_iter()
        .map(|mut t| {
            t.members = m
                .query_map(params![t.id], |r| r.get(0))
                .map_err(internal)?
                .collect::<Result<_, _>>()
                .map_err(internal)?;
            Ok(t)
        })
        .collect()
}

fn team(c: &Connection, who: &Caller, id: &str) -> Result<TeamInfo, ApiError> {
    all(c, &who.organization)?
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| not_found("No such team"))
}

pub(crate) fn must_here(t: &TeamInfo) -> Result<(), ApiError> {
    if t.source == Source::Here {
        Ok(())
    } else {
        Err(forbidden(format!(
            "{} comes from the directory and is changed there",
            t.name
        )))
    }
}

fn templates(c: &Connection, org: &str) -> Result<Vec<RoleTemplate>, ApiError> {
    let mut q = c
        .prepare(
            "SELECT id, name, standard, roles FROM role_templates WHERE organization = ?1
             ORDER BY name",
        )
        .map_err(internal)?;
    let rows = q
        .query_map(params![org], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, String>(3)?))
        })
        .map_err(internal)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(internal)?;
    rows.into_iter()
        .map(|(id, name, default, roles)| {
            Ok(RoleTemplate {
                id,
                name,
                default,
                roles: serde_json::from_str(&roles).map_err(internal)?,
            })
        })
        .collect()
}

fn template_roles(c: &Connection, org: &str, id: Option<&str>) -> Result<Roles, ApiError> {
    let Some(id) = id else {
        return Ok(Roles::new());
    };
    templates(c, org)?
        .into_iter()
        .find(|t| t.id == id)
        .map(|t| t.roles)
        .ok_or_else(|| not_found("No such role template"))
}

/// Gives new member `account` the default template's roles (CLD-024).
pub(crate) fn give_default(c: &Connection, org: &str, account: &str) -> Result<(), ApiError> {
    if let Some(t) = templates(c, org)?.into_iter().find(|t| t.default) {
        super::give_roles(c, account, &t.roles, &t.id)?;
    }
    Ok(())
}

/// Sets member `account`'s roles in the products of `changed`, those of a template that came,
/// went or changed: the widest its teams give now, replacing what was given by hand
/// (CLD-019); where no team gives one any more, the default template's or none (CLD-023).
/// Other products keep what they have.
fn settle(c: &Connection, org: &str, account: &str, changed: &Roles) -> Result<(), ApiError> {
    if changed.is_empty() {
        return Ok(());
    }
    let templates = templates(c, org)?;
    let mine: Vec<String> = c
        .prepare(
            "SELECT t.template FROM teams t JOIN team_members m ON m.team = t.id
             WHERE m.account = ?1 AND t.template IS NOT NULL",
        )
        .and_then(|mut q| {
            q.query_map(params![account], |r| r.get(0))?
                .collect::<Result<_, _>>()
        })
        .map_err(internal)?;
    let from_teams = widest(
        templates
            .iter()
            .filter(|t| mine.contains(&t.id))
            .map(|t| &t.roles),
    );
    let default = templates.iter().find(|t| t.default);
    for p in changed.keys() {
        if let Some(r) = from_teams.get(p) {
            super::give_roles(c, account, &Roles::from([(*p, *r)]), TEAM)?;
            continue;
        }
        let via: Option<String> = c
            .query_row(
                "SELECT via FROM account_roles WHERE account = ?1 AND product = ?2",
                params![account, p.key()],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?;
        if via.as_deref() != Some(TEAM) {
            continue;
        }
        match default.and_then(|t| t.roles.get(p).map(|r| (t, *r))) {
            Some((t, r)) => super::give_roles(c, account, &Roles::from([(*p, r)]), &t.id)?,
            None => members::unassign(c, account, *p)?,
        }
    }
    Ok(())
}

/// Takes `account` into `team` or out of it, with the roles that brings or takes.
pub(crate) fn set_member(
    c: &Connection,
    team: &TeamInfo,
    account: &str,
    is: bool,
) -> Result<(), ApiError> {
    let org: String = c
        .query_row(
            "SELECT organization FROM teams WHERE id = ?1",
            params![team.id],
            |r| r.get(0),
        )
        .map_err(internal)?;
    c.execute(
        if is {
            "INSERT OR IGNORE INTO team_members (team, account) VALUES (?1, ?2)"
        } else {
            "DELETE FROM team_members WHERE team = ?1 AND account = ?2"
        },
        params![team.id, account],
    )
    .map_err(internal)?;
    let changed = template_roles(c, &org, team.template.as_deref())?;
    settle(c, &org, account, &changed)
}

fn check_team(c: &Connection, who: &Caller, n: &TeamEdit) -> Result<(String, String), ApiError> {
    let name = n.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(bad("A team's name has 1 to 100 characters"));
    }
    if n.description.chars().count() > 1000 || n.short.chars().count() > 20 {
        return Err(bad("The short name or the description is too long"));
    }
    template_roles(c, &who.organization, n.template.as_deref())?;
    let short = match n.short.trim() {
        "" => short_name(&name),
        s => s.to_string(),
    };
    Ok((name, short))
}

/// `GET /organization/teams` (CLD-017, CLD-023).
pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<TeamInfo>>, ApiError> {
    with(s, h, |c, who| {
        who.must_manage()?;
        all(c, &who.organization).map(axum::Json)
    })
    .await
}

/// Makes a team; its id.
pub(crate) fn insert(
    c: &Connection,
    who: &Caller,
    n: &TeamEdit,
    directory: Option<&str>,
) -> Result<String, ApiError> {
    organizations::must_company(c, &who.organization, "teams")?;
    let (name, short) = check_team(c, who, n)?;
    let id = uuid::Uuid::new_v4().to_string();
    c.execute(
        "INSERT INTO teams (id, organization, name, short, description, template, directory)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            id,
            who.organization,
            name,
            short,
            n.description,
            n.template,
            directory
        ],
    )
    .map_err(internal)?;
    Ok(id)
}

/// `POST /organization/teams`.
pub(crate) async fn create(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<TeamEdit>,
) -> Result<(StatusCode, axum::Json<TeamInfo>), ApiError> {
    change(&s, move |c| {
        let who = super::caller(c, &h)?;
        who.must_manage()?;
        let id = insert(c, &who, &n, None)?;
        Ok((StatusCode::CREATED, axum::Json(team(c, &who, &id)?)))
    })
    .await
}

/// `PUT /organization/teams/{id}`: a new template gives its roles to every member at once. Of
/// a team from the directory only the template changes.
pub(crate) async fn edit(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(n): axum::Json<TeamEdit>,
) -> Result<axum::Json<TeamInfo>, ApiError> {
    change(&s, move |c| {
        let who = super::caller(c, &h)?;
        who.must_manage()?;
        let old = team(c, &who, &id)?;
        let (name, short) = check_team(c, &who, &n)?;
        if (&name, &short, &n.description) != (&old.name, &old.short, &old.description) {
            must_here(&old)?;
        }
        c.execute(
            "UPDATE teams SET name = ?2, short = ?3, description = ?4, template = ?5
             WHERE id = ?1",
            params![id, name, short, n.description, n.template],
        )
        .map_err(internal)?;
        if n.template != old.template {
            let changed = widest([
                &template_roles(c, &who.organization, old.template.as_deref())?,
                &template_roles(c, &who.organization, n.template.as_deref())?,
            ]);
            for m in &old.members {
                settle(c, &who.organization, m, &changed)?;
            }
        }
        team(c, &who, &id).map(axum::Json)
    })
    .await
}

/// Deletes `team` with what was shared with it; its members lose the roles it gave.
pub(crate) fn drop_team(c: &Connection, team: &TeamInfo) -> Result<(), ApiError> {
    for m in &team.members {
        set_member(c, team, m, false)?;
    }
    for sql in [
        "DELETE FROM grants WHERE team = ?1",
        "DELETE FROM viewer_notifiers WHERE team = ?1",
        "DELETE FROM teams WHERE id = ?1",
    ] {
        c.execute(sql, params![team.id]).map_err(internal)?;
    }
    Ok(())
}

/// `DELETE /organization/teams/{id}`.
pub(crate) async fn delete(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let who = super::caller(c, &h)?;
        who.must_manage()?;
        let t = team(c, &who, &id)?;
        must_here(&t)?;
        drop_team(c, &t)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `PUT /organization/teams/{id}/members`, from the team's side.
pub(crate) async fn put_members(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(n): axum::Json<Ids>,
) -> Result<axum::Json<TeamInfo>, ApiError> {
    change(&s, move |c| {
        let who = super::caller(c, &h)?;
        who.must_manage()?;
        let t = team(c, &who, &id)?;
        must_here(&t)?;
        for m in n.ids.iter().filter(|m| !t.members.contains(m)) {
            let there: i64 = c
                .query_row(
                    "SELECT COUNT(*) FROM accounts
                     WHERE id = ?1 AND organization = ?2 AND state <> 'left'",
                    params![m, who.organization],
                    |r| r.get(0),
                )
                .map_err(internal)?;
            if there == 0 {
                return Err(bad(format!("{m} is no member")));
            }
            set_member(c, &t, m, true)?;
        }
        for m in t.members.iter().filter(|m| !n.ids.contains(m)) {
            set_member(c, &t, m, false)?;
        }
        team(c, &who, &id).map(axum::Json)
    })
    .await
}

/// `GET /organization/role-templates` (CLD-024).
pub(crate) async fn list_templates(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<RoleTemplate>>, ApiError> {
    with(s, h, |c, who| {
        who.must_manage()?;
        templates(c, &who.organization).map(axum::Json)
    })
    .await
}

fn check_template(n: &RoleTemplateEdit) -> Result<String, ApiError> {
    check_roles(&n.roles).map_err(bad)?;
    let name = n.name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(bad("A template's name has 1 to 100 characters"));
    }
    Ok(name.to_string())
}

/// Writes template `id`; as the default it takes that from the one before.
fn store(
    c: &Connection,
    org: &str,
    id: &str,
    name: &str,
    n: &RoleTemplateEdit,
) -> Result<(), ApiError> {
    if n.default {
        c.execute(
            "UPDATE role_templates SET standard = 0 WHERE organization = ?1",
            params![org],
        )
        .map_err(internal)?;
    }
    let roles = serde_json::to_string(&n.roles).map_err(internal)?;
    c.execute(
        "INSERT INTO role_templates (id, organization, name, standard, roles)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (id) DO UPDATE SET name = ?3, standard = ?4, roles = ?5",
        params![id, org, name, n.default, roles],
    )
    .map(drop)
    .map_err(|e| match e.sqlite_error_code() {
        Some(rusqlite::ErrorCode::ConstraintViolation) => ApiError(
            StatusCode::CONFLICT,
            format!("There is a role template {name}"),
        ),
        _ => internal(e),
    })
}

/// `POST /organization/role-templates`.
pub(crate) async fn create_template(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<RoleTemplateEdit>,
) -> Result<(StatusCode, axum::Json<RoleTemplate>), ApiError> {
    change(&s, move |c| {
        let who = super::caller(c, &h)?;
        who.must_manage()?;
        let name = check_template(&n)?;
        let id = uuid::Uuid::new_v4().to_string();
        store(c, &who.organization, &id, &name, &n)?;
        Ok((
            StatusCode::CREATED,
            axum::Json(RoleTemplate {
                id,
                name,
                default: n.default,
                roles: n.roles,
            }),
        ))
    })
    .await
}

/// The members in a team with template `id`.
fn users(c: &Connection, id: &str) -> Result<Vec<String>, ApiError> {
    c.prepare(
        "SELECT DISTINCT m.account FROM team_members m JOIN teams t ON t.id = m.team
         WHERE t.template = ?1",
    )
    .and_then(|mut q| {
        q.query_map(params![id], |r| r.get(0))?
            .collect::<Result<_, _>>()
    })
    .map_err(internal)
}

/// `PUT /organization/role-templates/{id}`: the members of its teams get the new roles; who
/// got it as the default for new members keeps what they have (CLD-024).
pub(crate) async fn edit_template(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(n): axum::Json<RoleTemplateEdit>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let who = super::caller(c, &h)?;
        who.must_manage()?;
        let org = &who.organization;
        let old = template_roles(c, org, Some(&id))?;
        let name = check_template(&n)?;
        store(c, org, &id, &name, &n)?;
        if old != n.roles {
            let changed = widest([&old, &n.roles]);
            for m in users(c, &id)? {
                settle(c, org, &m, &changed)?;
            }
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `DELETE /organization/role-templates/{id}`: the roles that came with it go.
pub(crate) async fn delete_template(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let who = super::caller(c, &h)?;
        who.must_manage()?;
        let org = &who.organization;
        let old = template_roles(c, org, Some(&id))?;
        let members = users(c, &id)?;
        c.execute(
            "UPDATE teams SET template = NULL WHERE template = ?1",
            params![id],
        )
        .map_err(internal)?;
        c.execute("DELETE FROM role_templates WHERE id = ?1", params![id])
            .map_err(internal)?;
        c.execute("DELETE FROM account_roles WHERE via = ?1", params![id])
            .map_err(internal)?;
        for m in members {
            settle(c, org, &m, &old)?;
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_are_stored_as_their_names() {
        let roles = Roles::from([(
            seized_core::cloud_accounts::Product::Library,
            seized_core::cloud_accounts::ProductRole::Designer,
        )]);
        assert_eq!(
            serde_json::to_string(&roles).unwrap(),
            r#"{"Library":"Designer"}"#
        );
    }
}
