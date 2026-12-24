//! Sharing with people who are not here yet, or never will be (CLD-029, CLD-037): invitations
//! into the organization while sharing, the links of external recipients, and the mails about
//! both and about new versions (CLD-074).

use axum::extract::{Path as UrlPath, State};
use axum::http::HeaderMap;
use axum::response::Response;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::{Item, LinkedItem, ShareInvitation, Shares};
use seized_core::cloud_access::{Op, Permission, Role, effective, external_allows, may_reshare};
use seized_core::cloud_accounts::{OrganizationKind, Product, Roles, addresses};

use super::{
    bad, blob, checked, external_of, item_row, not_found, own_period, permission_text, send_blob,
    send_shown, shares_of, shown_as,
};
use crate::accounts::{self, mail, members, organizations};
use crate::{ApiError, AppState, Caller, forbidden, hash, internal, now};

/// Mails about links one address gets a day from every organization together, and one
/// organization sends: whoever may make organizations must not mail strangers with them.
const TO_ONE: i64 = 20;
const FROM_COMPANY: i64 = 5000;
const FROM_FREE: i64 = 50;

/// The end of a period, as a mail says it.
fn day(until: Option<i64>) -> Option<String> {
    until.map(seized_core::mail::rfc2822)
}

/// Mails external recipient `email` their link to `item`.
pub(super) fn mail_link(
    c: &Connection,
    who: &Caller,
    item: &str,
    email: &str,
    link: &str,
    until: Option<i64>,
) -> Result<(), ApiError> {
    count_mail_out(c, who, email)?;
    mail::send(
        c,
        email,
        &members::language_of(c, who)?,
        &mail::Text::Linked {
            person: &who.account.name,
            item,
            link,
            until: day(until).as_deref(),
        },
    )
    .map(drop)
}

/// Counts a mail to `email`, who is no member; refused when there were too many.
pub(crate) fn count_mail_out(c: &Connection, who: &Caller, email: &str) -> Result<(), ApiError> {
    let most = match organizations::kind(c, &who.organization)? {
        OrganizationKind::Company => FROM_COMPANY,
        OrganizationKind::Free => FROM_FREE,
    };
    accounts::limit(
        c,
        &format!("links:{}", who.organization),
        most,
        accounts::DAY,
    )?;
    accounts::limit(c, &format!("linked:{email}"), TO_ONE, accounts::DAY)
}

/// Mails everybody `item` is shared with, and its owner, that version `number` of `project` is
/// in the viewer (CLD-074); not whoever published it.
pub(crate) fn mail_version(
    c: &Connection,
    who: &Caller,
    item: &Item,
    project: &str,
    number: i64,
    url: &str,
) -> Result<(), ApiError> {
    let to: Vec<(String, Option<String>)> = c
        .prepare(
            "SELECT DISTINCT a.email, a.identity FROM accounts a
             WHERE a.state = 'joined' AND a.id <> ?3 AND (a.id = ?2 OR a.id IN (
                 SELECT account FROM grants WHERE item = ?1 AND (until IS NULL OR until >= ?4)
                 UNION SELECT m.account FROM grants g JOIN team_members m ON m.team = g.team
                 WHERE g.item = ?1 AND (g.until IS NULL OR g.until >= ?4)))
             ORDER BY a.email",
        )
        .and_then(|mut q| {
            q.query_map(params![item.id, item.owner, who.account.id, now()], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<Result<_, _>>()
        })
        .map_err(internal)?;
    let link = format!("{url}/viewer/");
    for (email, identity) in to {
        // Each in their own language: they are members here.
        let language = match identity {
            Some(i) => accounts::identity::language(c, &i)?,
            None => String::new(),
        };
        let text = mail::Text::NewVersion {
            person: &who.account.name,
            project,
            number,
            link: &link,
        };
        mail::send(c, &email, &language, &text)?;
    }
    Ok(())
}

/// The data-management role somebody invited for `permission` needs (CLD-029).
fn role_for(permission: Permission) -> Role {
    match permission {
        Permission::Edit => Role::Designer,
        Permission::Limited => Role::User,
        Permission::View => Role::Guest,
    }
}

/// `POST /items/{id}/invite` (CLD-029): an administrator shares with somebody who is no member
/// yet. They get the organization's invitation and a mail about what is shared.
pub(crate) async fn invite(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(n): axum::Json<ShareInvitation>,
) -> Result<axum::Json<Shares>, ApiError> {
    let url = s.url.clone();
    accounts::change(&s, move |c| {
        let who = accounts::caller(c, &h)?;
        let (item, reach) = checked(c, &who, &id, Op::Share)?;
        who.must_manage()?;
        let mine = effective(who.role, &reach, now()).unwrap_or(Permission::View);
        if !may_reshare(mine, own_period(&reach, now()), n.permission, n.until) {
            return Err(forbidden(
                "grant more than your own permission or beyond your own period",
            ));
        }
        let (good, _) = addresses(&n.email);
        let [email] = good.as_slice() else {
            return Err(bad(format!("{:?} is no e-mail address", n.email)));
        };
        let invited = members::invite_all(c, &who, &url, &[(email.clone(), email.clone())])?;
        if invited.invited.is_empty() {
            return Err(bad(format!("{email} is a member: choose them in the list")));
        }
        let account: String = c
            .query_row(
                "SELECT id FROM accounts WHERE organization = ?1 AND email = ?2 COLLATE NOCASE",
                params![who.organization, email],
                |r| r.get(0),
            )
            .map_err(internal)?;
        let needed = role_for(n.permission);
        let has = accounts::roles_of(c, &account)?
            .get(&Product::DataManagement)
            .map(|r| r.access());
        if has.is_none_or(|r| r < needed) {
            let roles = Roles::from([(Product::DataManagement, needed.into())]);
            accounts::give_roles(c, &account, &roles, "")?;
        }
        c.execute(
            "DELETE FROM grants WHERE item = ?1 AND account = ?2",
            params![id, account],
        )
        .map_err(internal)?;
        c.execute(
            "INSERT INTO grants (item, account, permission, until) VALUES (?1, ?2, ?3, ?4)",
            params![id, account, permission_text(n.permission), n.until],
        )
        .map_err(internal)?;
        mail::send(
            c,
            email,
            &members::language_of(c, &who)?,
            &mail::Text::Shared {
                person: &who.account.name,
                item: &item.name,
                link: &format!("{url}/data/"),
                until: day(n.until).as_deref(),
            },
        )?;
        shares_of(c, &id).map(axum::Json)
    })
    .await
}

/// What the link whose secret `headers` carry opens. It ends with its period, and with the
/// organization.
fn linked(c: &Connection, headers: &HeaderMap) -> Result<(Item, LinkedItem), ApiError> {
    let missing = || not_found("No such link");
    let secret = accounts::secret_of(headers).ok_or_else(missing)?;
    let (item, access, until, organization): (String, String, Option<i64>, String) = c
        .query_row(
            "SELECT l.item, l.access, l.until, o.name FROM links l
             JOIN items i ON i.id = l.item JOIN organizations o ON o.id = i.organization
             WHERE l.hash = ?1 AND o.deleted IS NULL",
            params![hash(&secret)],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(internal)?
        .ok_or_else(missing)?;
    if until.is_some_and(|u| u < now()) {
        return Err(ApiError(
            axum::http::StatusCode::GONE,
            "The link has expired".into(),
        ));
    }
    let item = item_row(c, &item)?.ok_or_else(missing)?.item;
    let shown = LinkedItem {
        name: item.name.clone(),
        kind: item.kind,
        size: item.size,
        modified: item.modified,
        access: external_of(&access),
        until,
        organization,
    };
    Ok((item, shown))
}

/// `GET /link`: the details of what a link opens (CLD-029).
pub(crate) async fn shown_link(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<LinkedItem>, ApiError> {
    accounts::db(&s, move |c| linked(c, &h).map(|(_, l)| axum::Json(l))).await
}

/// `GET /link/content`: the project or file, for a recipient who may download it.
pub(crate) async fn link_content(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    accounts::db(&s, move |c| {
        let (item, link) = linked(c, &h)?;
        if !external_allows(link.access, Op::Download) {
            return Err(forbidden("download this"));
        }
        let f = std::fs::File::open(blob(&dir, &item.sha256)).map_err(internal)?;
        Ok(send_blob(f, item.size, &item.name, false))
    })
    .await
}

/// `GET /link/view`: a file to look at, for every recipient.
pub(crate) async fn view_link(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    accounts::db(&s, move |c| {
        let (item, _) = linked(c, &h)?;
        let kind = shown_as(&item)?;
        let f = std::fs::File::open(blob(&dir, &item.sha256)).map_err(internal)?;
        Ok(send_shown(f, item.size, &item.name, kind))
    })
    .await
}
