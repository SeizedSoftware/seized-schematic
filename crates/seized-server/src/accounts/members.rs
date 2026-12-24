//! The members of an organization (CLD-017 … CLD-021, CLD-025): inviting, roles, removing and
//! handing over.

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud_accounts::{
    Assign, Ids, Invitation, InvitationState, Invite, Invited, Member, NoticeKind,
    OrganizationKind, Product, Roles, Source, addresses, check_roles,
};

use super::identity::{forbidden, language};
use super::{change, mail, notices, organizations, proved_session, roles_of, session, teams};
use crate::storage::{bad, not_found};
use crate::{ApiError, AppState, Caller, hash, internal, now, secret, with};

/// How long an invitation holds.
const INVITATION: i64 = 14 * 86_400;
/// Addresses invited in one step.
const MOST_INVITED: usize = 200;

impl Caller {
    /// Refuses whoever may not manage the members (CLD-017).
    pub(crate) fn must_manage(&self) -> Result<(), ApiError> {
        if self.manages {
            Ok(())
        } else {
            Err(forbidden("Only those who manage the users may do this"))
        }
    }
}

/// The confirmed address of `identity`: a linked account's address is only what its provider
/// says, so invitations do not go by it.
fn confirmed(c: &Connection, identity: &str) -> Result<Option<String>, ApiError> {
    c.query_row(
        "SELECT email FROM native_accounts WHERE identity = ?1",
        params![identity],
        |r| r.get(0),
    )
    .optional()
    .map_err(internal)
}

/// The member row waiting for `identity` in `org`: one it had before, or one with its
/// confirmed address nobody took up. With whether it is an open invitation.
fn waiting(c: &Connection, org: &str, identity: &str) -> Result<Option<(String, bool)>, ApiError> {
    c.query_row(
        "SELECT a.id, coalesce(a.state = 'invited' AND i.expires >= ?4, 0)
         FROM accounts a LEFT JOIN invitations i ON i.account = a.id
         WHERE a.organization = ?1
           AND (a.identity = ?2 OR (a.identity IS NULL AND a.email = ?3 COLLATE NOCASE))
         ORDER BY a.identity IS NULL LIMIT 1",
        params![org, identity, confirmed(c, identity)?, now()],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(internal)
}

/// Whether `identity` has an open invitation to `org`.
pub(crate) fn invited(c: &Connection, org: &str, identity: &str) -> Result<bool, ApiError> {
    Ok(waiting(c, org, identity)?.is_some_and(|(_, open)| open))
}

/// Makes `identity` a member of `org`: the member's id. Someone new gets the default template.
pub(crate) fn join(c: &Connection, org: &str, identity: &str) -> Result<String, ApiError> {
    let (email, name): (String, String) = c
        .query_row(
            "SELECT email, name FROM identities WHERE id = ?1",
            params![identity],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(internal)?;
    let joined: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM accounts
             WHERE organization = ?1 AND identity = ?2 AND state = 'joined'",
            params![org, identity],
            |r| r.get(0),
        )
        .map_err(internal)?;
    if joined > 0 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "You are in this organization already".into(),
        ));
    }
    match waiting(c, org, identity)? {
        Some((account, open)) => {
            if !open {
                teams::give_default(c, org, &account)?;
            }
            take_up(c, &account, identity)?;
            Ok(account)
        }
        None => {
            // The row of somebody else who has, or had, this address is not theirs to take.
            let other: i64 = c
                .query_row(
                    "SELECT COUNT(*) FROM accounts
                     WHERE organization = ?1 AND email = ?2 COLLATE NOCASE",
                    params![org, email],
                    |r| r.get(0),
                )
                .map_err(internal)?;
            if other > 0 {
                return Err(forbidden(
                    "Confirm your address first: create an account with a password in your settings",
                ));
            }
            let account = add(c, org, &email, &name, "joined")?;
            take_up(c, &account, identity)?;
            Ok(account)
        }
    }
}

/// Member row `account` is `identity`'s from now on, and nobody's tokens act for them.
pub(crate) fn take_up(c: &Connection, account: &str, identity: &str) -> Result<(), ApiError> {
    c.execute(
        "UPDATE accounts SET identity = ?2, state = 'joined', since = ?3,
             name = (SELECT name FROM identities WHERE id = ?2) WHERE id = ?1",
        params![account, identity, now()],
    )
    .map_err(internal)?;
    c.execute(
        "DELETE FROM invitations WHERE account = ?1",
        params![account],
    )
    .map_err(internal)?;
    c.execute("DELETE FROM tokens WHERE account = ?1", params![account])
        .map(drop)
        .map_err(internal)
}

/// Adds a member row in `state` with the default template's roles; its id. One that left
/// comes back under its old id, so that what it made is its own again.
pub(crate) fn add(
    c: &Connection,
    org: &str,
    email: &str,
    name: &str,
    state: &str,
) -> Result<String, ApiError> {
    let old: Option<(String, String)> = c
        .query_row(
            "SELECT id, state FROM accounts WHERE organization = ?1 AND email = ?2 COLLATE NOCASE",
            params![org, email],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(internal)?;
    let id = match old {
        Some((id, was)) if was == "left" => {
            c.execute(
                "UPDATE accounts SET state = ?2, since = ?3 WHERE id = ?1",
                params![id, state, now()],
            )
            .map_err(internal)?;
            id
        }
        Some(_) => {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("{email} is already a member"),
            ));
        }
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            c.execute(
                "INSERT INTO accounts (id, organization, email, name, state, since)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, org, email, name, state, now()],
            )
            .map_err(internal)?;
            id
        }
    };
    teams::give_default(c, org, &id)?;
    Ok(id)
}

/// Takes member `account` out of its organization with every access it had. The row stays:
/// what the member made keeps its author.
pub(crate) fn remove(c: &Connection, account: &str) -> Result<(), ApiError> {
    for sql in [
        "DELETE FROM sessions WHERE account = ?1",
        "DELETE FROM tokens WHERE account = ?1",
        "DELETE FROM invitations WHERE account = ?1",
        "DELETE FROM account_roles WHERE account = ?1",
        "DELETE FROM team_members WHERE account = ?1",
        "DELETE FROM grants WHERE account = ?1",
        "DELETE FROM doc_shares WHERE account = ?1",
        "DELETE FROM viewer_notifiers WHERE account = ?1",
        "DELETE FROM viewer_blocked WHERE account = ?1",
        "DELETE FROM notices WHERE account = ?1",
        "UPDATE accounts SET state = 'left', since = NULL, directory = NULL WHERE id = ?1",
    ] {
        c.execute(sql, params![account]).map_err(internal)?;
    }
    crate::assistant::delete_where(c, "account", account)
}

/// The invitations for confirmed address `email`.
pub(crate) fn invitations_for(c: &Connection, email: &str) -> Result<Vec<Invitation>, ApiError> {
    let mut q = c
        .prepare(
            "SELECT a.id, o.id, o.name FROM invitations i JOIN accounts a ON a.id = i.account
             JOIN organizations o ON o.id = a.organization
             WHERE a.email = ?1 COLLATE NOCASE AND a.state = 'invited' AND i.expires >= ?2
               AND o.deleted IS NULL ORDER BY o.name",
        )
        .map_err(internal)?;
    q.query_map(params![email, now()], |r| {
        Ok(Invitation {
            id: r.get(0)?,
            organization: r.get(1)?,
            organization_name: r.get(2)?,
        })
    })
    .map_err(internal)?
    .collect::<Result<_, _>>()
    .map_err(internal)
}

/// An invitation by its id, for the address it went to, or by the secret of its link, for
/// whoever got the mail.
#[derive(serde::Deserialize)]
pub(crate) enum Which {
    Id(String),
    Secret(String),
}

/// `POST /identity/invitations/accept` (CLD-009, CLD-020).
pub(crate) async fn accept(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Which>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let s = session(c, &h)?;
        let gone = || not_found("This invitation has ended: ask for a new one");
        let account = match n {
            Which::Id(id) => {
                let email = confirmed(c, &s.identity)?.ok_or_else(gone)?;
                invitations_for(c, &email)?
                    .into_iter()
                    .find(|i| i.id == id)
                    .map(|i| i.id)
                    .ok_or_else(gone)?
            }
            Which::Secret(secret) => c
                .query_row(
                    "SELECT i.account FROM invitations i JOIN accounts a ON a.id = i.account
                     JOIN organizations o ON o.id = a.organization
                     WHERE i.hash = ?1 AND i.expires >= ?2 AND o.deleted IS NULL",
                    params![hash(&secret), now()],
                    |r| r.get(0),
                )
                .optional()
                .map_err(internal)?
                .ok_or_else(gone)?,
        };
        let twice: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM accounts WHERE identity = ?1 AND state = 'joined'
                 AND organization = (SELECT organization FROM accounts WHERE id = ?2)",
                params![s.identity, account],
                |r| r.get(0),
            )
            .map_err(internal)?;
        if twice > 0 {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "You are in this organization already".into(),
            ));
        }
        take_up(c, &account, &s.identity)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Invitations one address gets a day, from every organization together, and one organization
/// sends: whoever may make organizations must not mail strangers with them.
const TO_ONE: i64 = 10;
const FROM_COMPANY: i64 = 5000;
const FROM_FREE: i64 = 50;

/// Sends member row `account` a new invitation.
fn send_invitation(
    c: &Connection,
    url: &str,
    org: &str,
    account: &str,
    email: &str,
    language: &str,
) -> Result<(), ApiError> {
    let most = match organizations::kind(c, org)? {
        OrganizationKind::Company => FROM_COMPANY,
        OrganizationKind::Free => FROM_FREE,
    };
    super::limit(c, &format!("invitations:{org}"), most, super::DAY)?;
    super::limit(c, &format!("invited:{email}"), TO_ONE, super::DAY)?;
    let secret = secret();
    let organization = organizations::name_of(c, org)?;
    let id = mail::send(
        c,
        email,
        language,
        &mail::Text::Invitation {
            organization: &organization,
            link: &format!("{url}/account/#invitation={secret}"),
        },
    )?;
    let t = now();
    c.execute(
        "INSERT INTO invitations (account, hash, created, expires, mail)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (account) DO UPDATE SET hash = ?2, created = ?3, expires = ?4, mail = ?5",
        params![account, hash(&secret), t, t + INVITATION, id],
    )
    .map(drop)
    .map_err(internal)
}

/// The language the caller reads: their mails to others are in it too.
pub(crate) fn language_of(c: &Connection, who: &Caller) -> Result<String, ApiError> {
    let identity: Option<String> = c
        .query_row(
            "SELECT identity FROM accounts WHERE id = ?1",
            params![who.account.id],
            |r| r.get(0),
        )
        .map_err(internal)?;
    match identity {
        Some(i) => language(c, &i),
        None => Ok(String::new()),
    }
}

/// Invites `emails` to the caller's organization; those who are members already are named.
pub(crate) fn invite_all(
    c: &Connection,
    who: &Caller,
    url: &str,
    emails: &[(String, String)],
) -> Result<Invited, ApiError> {
    if emails.len() > MOST_INVITED {
        return Err(bad(format!("At most {MOST_INVITED} addresses at once")));
    }
    let language = language_of(c, who)?;
    let mut out = Invited::default();
    for (email, name) in emails {
        let there: Option<(String, String)> = c
            .query_row(
                "SELECT id, state FROM accounts
                 WHERE organization = ?1 AND email = ?2 COLLATE NOCASE",
                params![who.organization, email],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(internal)?;
        let account = match there {
            Some((_, state)) if state == "joined" => {
                out.members.push(email.clone());
                continue;
            }
            Some((id, state)) if state == "invited" => id,
            _ => add(c, &who.organization, email, name, "invited")?,
        };
        send_invitation(c, url, &who.organization, &account, email, &language)?;
        out.invited.push(email.clone());
    }
    Ok(out)
}

/// `POST /members/invite` (CLD-020): all addresses or, when one is not valid, none.
pub(crate) async fn invite(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Invite>,
) -> Result<axum::Json<Invited>, ApiError> {
    let url = s.url.clone();
    change(&s, move |c| {
        let who = super::caller(c, &h)?;
        who.must_manage()?;
        let (good, wrong) = addresses(&n.addresses);
        if !wrong.is_empty() {
            return Err(bad(format!("No e-mail address: {}", wrong.join(", "))));
        }
        let named: Vec<(String, String)> = good.into_iter().map(|e| (e.clone(), e)).collect();
        invite_all(c, &who, &url, &named).map(axum::Json)
    })
    .await
}

/// The e-mail and state of member `id` of the caller's organization.
fn found(c: &Connection, who: &Caller, id: &str) -> Result<(String, String, Source), ApiError> {
    c.query_row(
        "SELECT email, state, directory IS NOT NULL FROM accounts
         WHERE id = ?1 AND organization = ?2 AND state <> 'left'",
        params![id, who.organization],
        |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                if r.get(2)? {
                    Source::Directory
                } else {
                    Source::Here
                },
            ))
        },
    )
    .optional()
    .map_err(internal)?
    .ok_or_else(|| not_found("No such member"))
}

/// `POST /members/{id}/invite` (CLD-020): the invitation again, with a new link.
pub(crate) async fn invite_again(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    let url = s.url.clone();
    change(&s, move |c| {
        let who = super::caller(c, &h)?;
        who.must_manage()?;
        let (email, state, _) = found(c, &who, &id)?;
        if state != "invited" {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("{email} has joined already"),
            ));
        }
        send_invitation(
            c,
            &url,
            &who.organization,
            &id,
            &email,
            &language_of(c, &who)?,
        )?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `GET /members` (CLD-017): everyone, with how far their invitation is.
pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<Member>>, ApiError> {
    with(s, h, |c, who| {
        who.must_manage()?;
        let main: Option<String> = c
            .query_row(
                "SELECT main_admin FROM organizations WHERE id = ?1",
                params![who.organization],
                |r| r.get(0),
            )
            .map_err(internal)?;
        let mut q = c
            .prepare(
                "SELECT a.id, a.email, a.name, a.state, a.since, a.directory IS NOT NULL,
                        i.expires, i.mail
                 FROM accounts a LEFT JOIN invitations i ON i.account = a.id
                 WHERE a.organization = ?1 AND a.state <> 'left' ORDER BY a.name, a.email",
            )
            .map_err(internal)?;
        let rows = q
            .query_map(params![who.organization], |r| {
                let id: String = r.get(0)?;
                let member = Member {
                    main_administrator: main.as_ref() == Some(&id),
                    id,
                    email: r.get(1)?,
                    name: r.get(2)?,
                    state: InvitationState::Joined,
                    since: r.get(4)?,
                    source: if r.get(5)? {
                        Source::Directory
                    } else {
                        Source::Here
                    },
                    roles: Roles::new(),
                    teams: Vec::new(),
                };
                Ok((
                    member,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<i64>>(6)?,
                    r.get::<_, Option<i64>>(7)?,
                ))
            })
            .map_err(internal)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(internal)?;
        let mut teams = c
            .prepare("SELECT team FROM team_members WHERE account = ?1 ORDER BY team")
            .map_err(internal)?;
        let mut out = Vec::new();
        for (mut m, state, expires, letter) in rows {
            m.roles = roles_of(c, &m.id)?;
            m.teams = teams
                .query_map(params![m.id], |r| r.get(0))
                .map_err(internal)?
                .collect::<Result<_, _>>()
                .map_err(internal)?;
            if state == "invited" {
                m.state = if expires.is_none_or(|e| e < now()) {
                    InvitationState::Expired
                } else if letter.map(|l| mail::waits(c, l)).transpose()? == Some(true) {
                    InvitationState::NotSent
                } else {
                    InvitationState::Open
                };
            }
            out.push(m);
        }
        Ok(axum::Json(out))
    })
    .await
}

/// `DELETE /members/{id}` (CLD-020).
pub(crate) async fn delete(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let who = super::caller(c, &h)?;
        who.must_manage()?;
        let (_, _, source) = found(c, &who, &id)?;
        if source == Source::Directory {
            return Err(forbidden(
                "This member comes from the directory and is deleted there",
            ));
        }
        if is_main(c, &who.organization, &id)? {
            return Err(forbidden(
                "The main administrator stays until the role is handed over",
            ));
        }
        remove(c, &id)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

pub(crate) fn is_main(c: &Connection, org: &str, account: &str) -> Result<bool, ApiError> {
    c.query_row(
        "SELECT coalesce(main_admin = ?2, 0) FROM organizations WHERE id = ?1",
        params![org, account],
        |r| r.get(0),
    )
    .map_err(internal)
}

/// `POST /members/roles` (CLD-019): the same roles for one or many members, all or nothing.
pub(crate) async fn assign(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Assign>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let who = super::caller(c, &h)?;
        who.must_manage()?;
        let given: Roles = n
            .roles
            .iter()
            .filter_map(|(p, r)| r.map(|r| (*p, r)))
            .collect();
        check_roles(&given).map_err(bad)?;
        let organization = organizations::name_of(c, &who.organization)?;
        for m in &n.members {
            found(c, &who, m)?;
            super::give_roles(c, m, &given, "")?;
            for p in n.roles.iter().filter(|(_, r)| r.is_none()).map(|(p, _)| p) {
                unassign(c, m, *p)?;
            }
            notices::tell(c, m, NoticeKind::RolesChanged, &organization)?;
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Takes the role in `product` from member `account`.
pub(crate) fn unassign(c: &Connection, account: &str, product: Product) -> Result<(), ApiError> {
    c.execute(
        "DELETE FROM account_roles WHERE account = ?1 AND product = ?2",
        params![account, product.key()],
    )
    .map(drop)
    .map_err(internal)
}

/// `PUT /members/{id}/teams` (CLD-023): the teams the member is in, from the member's side.
pub(crate) async fn put_teams(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(n): axum::Json<Ids>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let who = super::caller(c, &h)?;
        who.must_manage()?;
        found(c, &who, &id)?;
        for team in teams::all(c, &who.organization)? {
            let (is, shall) = (team.members.contains(&id), n.ids.contains(&team.id));
            if is != shall {
                teams::must_here(&team)?;
                teams::set_member(c, &team, &id, shall)?;
            }
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /members/{id}/hand-over` (CLD-025): the member is the main administrator from now
/// on. The one before keeps the "Manage" role, which others may take away.
pub(crate) async fn hand_over(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        proved_session(c, &h)?;
        let who = super::caller(c, &h)?;
        if !who.main_administrator {
            return Err(forbidden("Only the main administrator hands over the role"));
        }
        let (email, state, _) = found(c, &who, &id)?;
        let identity: Option<String> = c
            .query_row(
                "SELECT identity FROM accounts WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .map_err(internal)?;
        let (true, Some(identity)) = (state == "joined", identity) else {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("{email} has not signed in yet"),
            ));
        };
        c.execute(
            "UPDATE organizations SET main_admin = ?2 WHERE id = ?1",
            params![who.organization, id],
        )
        .map_err(internal)?;
        let manage = Roles::from([(
            Product::UserManagement,
            seized_core::cloud_accounts::ProductRole::Manage,
        )]);
        super::give_roles(c, &who.account.id, &manage, "")?;
        let organization = organizations::name_of(c, &who.organization)?;
        notices::tell(c, &id, NoticeKind::MainAdministrator, &organization)?;
        mail::send(
            c,
            &email,
            &language(c, &identity)?,
            &mail::Text::MainAdministrator(&organization),
        )?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}
