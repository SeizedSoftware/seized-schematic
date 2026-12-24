//! An organization's directory (CLD-004, CLD-021): Microsoft Entra ID read through Microsoft
//! Graph, always with the permission of the administrator who is asking. The server has no
//! access of its own, so naming another company's tenant opens nothing.

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud_accounts::{
    DirectoryAnswer, DirectoryEntry, DirectoryGroups, DirectoryUsers, GoTo, Invited, ProviderKind,
    Purpose, Source, TeamEdit, valid_email,
};
use serde::Deserialize;

use super::identity::forbidden;
use super::openid::{self, Registration, Request, encode, with_query};
use super::{Session, change, db, members, organizations, session, slowly, teams};
use crate::storage::bad;
use crate::{ApiError, AppState, Caller, Shared, internal, now};

/// The entries a search shows.
const SHOWN: &str = "25";
/// The users read of one group.
const MOST: usize = 5000;

/// What reads the directory, from the caller's sign-in.
#[derive(Clone)]
struct Access {
    provider: Registration,
    tenant: String,
    token: String,
}

/// Why the directory could not be read.
enum Failed {
    /// Not permitted (yet), or the permission has run out.
    Permission,
    /// There is no such entry any more.
    Gone,
    Other(String),
}

impl Failed {
    fn error(self) -> ApiError {
        match self {
            Failed::Permission => forbidden("Reading the directory is not permitted"),
            Failed::Gone => crate::storage::not_found("The directory has no such entry"),
            Failed::Other(e) => ApiError(
                StatusCode::BAD_GATEWAY,
                format!("The directory cannot be read: {e}"),
            ),
        }
    }
}

/// Makes the directory `s` is signed in from the organization's (CLD-022 a), or checks that it
/// is.
pub(crate) fn connected(c: &Connection, who: &Caller, s: &Session) -> Result<(), ApiError> {
    if s.provider.is_empty()
        || s.tenant.is_empty()
        || openid::provider(c, &s.provider)?.kind != ProviderKind::Entra
    {
        return Err(forbidden(
            "Sign in with your work or school account to choose this",
        ));
    }
    connect(c, &who.organization, &s.provider, &s.tenant)
}

fn connect(c: &Connection, org: &str, provider: &str, tenant: &str) -> Result<(), ApiError> {
    let (p, t) = organizations::directory(c, org)?;
    if p.is_empty() {
        c.execute(
            "UPDATE organizations SET directory = ?2, tenant = ?3 WHERE id = ?1",
            params![org, provider, tenant],
        )
        .map_err(internal)?;
        return Ok(());
    }
    if (p.as_str(), t.as_str()) == (provider, tenant) {
        Ok(())
    } else {
        Err(forbidden(
            "This organization is connected to another directory",
        ))
    }
}

/// The caller, who must manage the members, with their access to the directory.
fn access(c: &Connection, h: &HeaderMap) -> Result<(Caller, Option<Access>), ApiError> {
    let who = super::caller(c, h)?;
    who.must_manage()?;
    let s = session(c, h)?;
    let row: Option<(String, String, String)> = c
        .query_row(
            "SELECT directory, directory_tenant, directory_token FROM sessions
             WHERE hash = ?1 AND directory <> '' AND directory_expires > ?2",
            params![s.hash, now()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(internal)?;
    let access = match row {
        None => None,
        Some((key, tenant, token)) => Some(Access {
            provider: openid::provider(c, &key)?,
            tenant,
            token,
        }),
    };
    Ok((who, access))
}

/// The provider to ask for permission: the organization's, else the only one with a
/// directory.
fn asked(c: &Connection, who: &Caller) -> Result<String, ApiError> {
    let (p, _) = organizations::directory(c, &who.organization)?;
    if !p.is_empty() {
        return Ok(p);
    }
    c.query_row(
        "SELECT key FROM providers WHERE kind = 'entra' ORDER BY key LIMIT 1",
        [],
        |r| r.get(0),
    )
    .optional()
    .map_err(internal)?
    .ok_or_else(|| {
        crate::storage::not_found("The operator of this server has set up no directory provider")
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphUser {
    id: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    mail: Option<String>,
    #[serde(default)]
    user_principal_name: Option<String>,
}

impl From<GraphUser> for DirectoryEntry {
    fn from(u: GraphUser) -> DirectoryEntry {
        let email = [u.mail, u.user_principal_name]
            .into_iter()
            .flatten()
            .find(|e| valid_email(e))
            .unwrap_or_default();
        DirectoryEntry {
            name: u
                .display_name
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| email.clone()),
            id: u.id,
            email,
        }
    }
}

#[derive(Deserialize)]
struct Page<T> {
    value: Vec<T>,
    #[serde(rename = "@odata.nextLink", default)]
    next: Option<String>,
}

const FIELDS: &str = "id,displayName,mail,userPrincipalName";

impl Access {
    fn read<T: serde::de::DeserializeOwned>(&self, s: &Shared, url: &str) -> Result<T, Failed> {
        let (status, body) = (s.web)(&Request {
            url: url.to_string(),
            form: None,
            authorization: Some(format!("Bearer {}", self.token)),
        })
        .map_err(Failed::Other)?;
        match status {
            200 => serde_json::from_slice(&body).map_err(|e| Failed::Other(e.to_string())),
            401 | 403 => Err(Failed::Permission),
            404 => Err(Failed::Gone),
            n => Err(Failed::Other(format!("it answered {n}"))),
        }
    }

    fn url(&self, path: &str, fields: &[(&str, &str)]) -> String {
        with_query(&format!("{}/{path}", self.provider.directory), fields)
    }

    fn users(&self, s: &Shared, text: &str) -> Result<Vec<DirectoryEntry>, Failed> {
        let t = text.replace('\'', "''");
        let filter = format!(
            "startswith(displayName,'{t}') or startswith(mail,'{t}') or startswith(surname,'{t}')"
        );
        let url = self.url(
            "users",
            &[("$filter", &filter), ("$select", FIELDS), ("$top", SHOWN)],
        );
        self.read::<Page<GraphUser>>(s, &url)
            .map(|p| p.value.into_iter().map(DirectoryEntry::from).collect())
    }

    fn groups(&self, s: &Shared, text: &str) -> Result<Vec<DirectoryEntry>, Failed> {
        let filter = format!("startswith(displayName,'{}')", text.replace('\'', "''"));
        let url = self.url(
            "groups",
            &[
                ("$filter", &filter),
                ("$select", "id,displayName"),
                ("$top", SHOWN),
            ],
        );
        Ok(self
            .read::<Page<GraphUser>>(s, &url)?
            .value
            .into_iter()
            .map(|g| DirectoryEntry {
                name: g.display_name.unwrap_or_default(),
                id: g.id,
                email: String::new(),
            })
            .collect())
    }

    fn user(&self, s: &Shared, id: &str) -> Result<DirectoryEntry, Failed> {
        let url = self.url(&format!("users/{}", encode(id)), &[("$select", FIELDS)]);
        self.read::<GraphUser>(s, &url).map(DirectoryEntry::from)
    }

    fn group(&self, s: &Shared, id: &str) -> Result<DirectoryEntry, Failed> {
        let url = self.url(
            &format!("groups/{}", encode(id)),
            &[("$select", "id,displayName")],
        );
        self.read::<GraphUser>(s, &url).map(DirectoryEntry::from)
    }

    /// The users in group `id` and in the groups in it.
    fn users_in(&self, s: &Shared, id: &str) -> Result<Vec<DirectoryEntry>, Failed> {
        let mut url = Some(self.url(
            &format!(
                "groups/{}/transitiveMembers/microsoft.graph.user",
                encode(id)
            ),
            &[("$select", FIELDS), ("$top", "999")],
        ));
        let mut out = Vec::new();
        while let Some(u) = url {
            let page: Page<GraphUser> = self.read(s, &u)?;
            out.extend(page.value.into_iter().map(DirectoryEntry::from));
            if out.len() > MOST {
                return Err(Failed::Other(format!("a group has more than {MOST} users")));
            }
            // The token goes to the directory only, wherever the next page is said to be.
            let own = format!("{}/", self.provider.directory);
            url = page.next.filter(|n| n.starts_with(&own));
        }
        Ok(out)
    }

    /// The id as the members keep it: the same user signing in has it as their subject.
    fn key(&self, id: &str) -> String {
        format!("{}/{id}", self.tenant)
    }
}

/// What is searched for.
#[derive(Deserialize)]
pub(crate) struct Search {
    q: String,
}

async fn search(
    s: AppState,
    h: HeaderMap,
    q: String,
    purpose: Purpose,
) -> Result<axum::Json<DirectoryAnswer>, ApiError> {
    let q = q.trim().to_string();
    if q.is_empty() || q.chars().count() > 100 {
        return Err(bad("Type the start of a name"));
    }
    let (provider, access) = db(&s, move |c| {
        let (who, access) = access(c, &h)?;
        Ok((asked(c, &who)?, access))
    })
    .await?;
    let ask = DirectoryAnswer::Permission { provider, purpose };
    let Some(access) = access else {
        return Ok(axum::Json(ask));
    };
    let shared = s.clone();
    let found = slowly(&s, move || {
        if purpose == Purpose::Groups {
            access.groups(&shared, &q)
        } else {
            access.users(&shared, &q)
        }
    })
    .await?;
    Ok(axum::Json(match found {
        Ok(f) => DirectoryAnswer::Found(f),
        Err(Failed::Permission) => ask,
        Err(e) => return Err(e.error()),
    }))
}

/// `GET /organization/directory/users?q=`: users whose name or address starts so, or the
/// permission it needs (CLD-021).
pub(crate) async fn users(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(q): Query<Search>,
) -> Result<axum::Json<DirectoryAnswer>, ApiError> {
    search(s, h, q.q, Purpose::Users).await
}

/// `GET /organization/directory/groups?q=`.
pub(crate) async fn groups(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(q): Query<Search>,
) -> Result<axum::Json<DirectoryAnswer>, ApiError> {
    search(s, h, q.q, Purpose::Groups).await
}

/// The access to the directory for a change, else what is missing.
async fn must_access(s: &AppState, h: &HeaderMap) -> Result<Access, ApiError> {
    let h = h.clone();
    db(s, move |c| access(c, &h))
        .await?
        .1
        .ok_or_else(|| Failed::Permission.error())
}

/// Marks member `account` as user `key` of the directory.
fn mark(c: &Connection, account: &str, key: &str) -> Result<(), ApiError> {
    c.execute(
        "UPDATE accounts SET directory = ?2 WHERE id = ?1",
        params![account, key],
    )
    .map(drop)
    .map_err(internal)
}

/// `POST /organization/directory/users` (CLD-021): these users are members at once.
pub(crate) async fn add_users(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<DirectoryUsers>,
) -> Result<StatusCode, ApiError> {
    let a = must_access(&s, &h).await?;
    let (shared, b) = (s.clone(), a.clone());
    // Read again here: names and addresses are the directory's word, not the page's.
    let users = slowly(&s, move || {
        n.users
            .iter()
            .map(|id| b.user(&shared, id))
            .collect::<Result<Vec<_>, _>>()
    })
    .await?
    .map_err(Failed::error)?;
    change(&s, move |c| {
        let (who, _) = access(c, &h)?;
        connect(c, &who.organization, &a.provider.key, &a.tenant)?;
        for u in users {
            if u.email.is_empty() {
                return Err(bad(format!("{} has no address in the directory", u.name)));
            }
            let key = a.key(&u.id);
            let account = members::add(c, &who.organization, &u.email, &u.name, "joined")?;
            mark(c, &account, &key)?;
            // Somebody who signed in with this account before is in right away.
            let identity: Option<String> = c
                .query_row(
                    "SELECT identity FROM external_accounts WHERE provider = ?1 AND subject = ?2",
                    params![a.provider.key, key],
                    |r| r.get(0),
                )
                .optional()
                .map_err(internal)?;
            c.execute(
                "UPDATE accounts SET identity = ?2 WHERE id = ?1",
                params![account, identity],
            )
            .map_err(internal)?;
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /organization/directory/groups` (CLD-021): invites the users of the groups; with
/// `team` each group is a team too, which follows the directory.
pub(crate) async fn invite_groups(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<DirectoryGroups>,
) -> Result<axum::Json<Invited>, ApiError> {
    let a = must_access(&s, &h).await?;
    let (shared, b) = (s.clone(), a.clone());
    let ids: Vec<String> = n.groups.iter().map(|g| g.id.clone()).collect();
    let groups = slowly(&s, move || {
        ids.iter()
            .map(|id| Ok((b.group(&shared, id)?, b.users_in(&shared, id)?)))
            .collect::<Result<Vec<_>, Failed>>()
    })
    .await?
    .map_err(Failed::error)?;
    let url = s.url.clone();
    change(&s, move |c| {
        let (who, _) = access(c, &h)?;
        connect(c, &who.organization, &a.provider.key, &a.tenant)?;
        let mut people: Vec<&DirectoryEntry> = Vec::new();
        for u in groups.iter().flat_map(|(_, users)| users) {
            if !u.email.is_empty() && !people.iter().any(|p| p.id == u.id) {
                people.push(u);
            }
        }
        let named: Vec<(String, String)> = people
            .iter()
            .map(|u| (u.email.clone(), u.name.clone()))
            .collect();
        let done = members::invite_all(c, &who, &url, &named)?;
        let account = |u: &DirectoryEntry| -> Result<Option<String>, ApiError> {
            c.query_row(
                "SELECT id FROM accounts
                 WHERE organization = ?1 AND email = ?2 COLLATE NOCASE AND state <> 'left'",
                params![who.organization, u.email],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)
        };
        for u in people.iter().filter(|u| done.invited.contains(&u.email)) {
            if let Some(id) = account(u)? {
                mark(c, &id, &a.key(&u.id))?;
            }
        }
        if n.team {
            for (group, users) in &groups {
                let edit = TeamEdit {
                    name: group.name.clone(),
                    ..TeamEdit::default()
                };
                let id = teams::insert(c, &who, &edit, Some(&group.id))?;
                let team = teams::all(c, &who.organization)?
                    .into_iter()
                    .find(|t| t.id == id)
                    .ok_or_else(|| internal("The team is gone"))?;
                for u in users.iter().filter(|u| !u.email.is_empty()) {
                    if let Some(m) = account(u)? {
                        teams::set_member(c, &team, &m, true)?;
                    }
                }
            }
        }
        Ok(axum::Json(done))
    })
    .await
}

/// `POST /organization/directory/refresh`: members and teams from the directory as they are
/// there now; who was deleted there is no member any more (CLD-004, CLD-020).
pub(crate) async fn refresh(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let a = must_access(&s, &h).await?;
    let (h2, tenant) = (h.clone(), a.tenant.clone());
    let (people, groups) = db(&s, move |c| {
        let (who, _) = access(c, &h2)?;
        if organizations::directory(c, &who.organization)?.1 != tenant {
            return Err(forbidden(
                "This organization is connected to another directory",
            ));
        }
        let read = |sql: &str| -> Result<Vec<(String, String)>, ApiError> {
            c.prepare(sql)
                .and_then(|mut q| {
                    q.query_map(params![who.organization], |r| Ok((r.get(0)?, r.get(1)?)))?
                        .collect::<Result<_, _>>()
                })
                .map_err(internal)
        };
        Ok((
            read(
                "SELECT id, directory FROM accounts
                 WHERE organization = ?1 AND directory IS NOT NULL AND state <> 'left'",
            )?,
            read(
                "SELECT id, directory FROM teams
                 WHERE organization = ?1 AND directory IS NOT NULL",
            )?,
        ))
    })
    .await?;
    let (shared, b) = (s.clone(), a.clone());
    /// `None` for what the directory no longer has.
    fn kept<T>(r: Result<T, Failed>) -> Result<Option<T>, Failed> {
        match r {
            Ok(v) => Ok(Some(v)),
            Err(Failed::Gone) => Ok(None),
            Err(e) => Err(e),
        }
    }
    let (people, groups) = slowly(&s, move || {
        let mut now_people = Vec::new();
        for (account, key) in people {
            let id = key.rsplit('/').next().unwrap_or_default();
            now_people.push((account, kept(b.user(&shared, id))?));
        }
        let mut now_groups = Vec::new();
        for (team, id) in groups {
            let there = kept(b.group(&shared, &id))?;
            let users = kept(b.users_in(&shared, &id))?.unwrap_or_default();
            now_groups.push((team, there.map(|g| (g, users))));
        }
        Ok::<_, Failed>((now_people, now_groups))
    })
    .await?
    .map_err(Failed::error)?;
    change(&s, move |c| {
        let (who, _) = access(c, &h)?;
        for (account, user) in people {
            match user {
                Some(u) => {
                    c.execute(
                        "UPDATE OR IGNORE accounts SET name = ?2,
                             email = CASE WHEN ?3 = '' THEN email ELSE ?3 END WHERE id = ?1",
                        params![account, u.name, u.email],
                    )
                    .map_err(internal)?;
                }
                // The main administrator stays until somebody else is.
                None if members::is_main(c, &who.organization, &account)? => {}
                None => members::remove(c, &account)?,
            }
        }
        let teams = teams::all(c, &who.organization)?;
        for (id, group) in groups {
            let Some(team) = teams
                .iter()
                .find(|t| t.id == id && t.source == Source::Directory)
            else {
                continue;
            };
            let Some((group, users)) = group else {
                teams::drop_team(c, team)?;
                continue;
            };
            c.execute(
                "UPDATE teams SET name = ?2 WHERE id = ?1",
                params![id, group.name],
            )
            .map_err(internal)?;
            let shall: Vec<String> = users.iter().map(|u| a.key(&u.id)).collect();
            let people: Vec<(String, Option<String>, String)> = c
                .prepare(
                    "SELECT id, directory, email FROM accounts
                     WHERE organization = ?1 AND state <> 'left'",
                )
                .and_then(|mut q| {
                    q.query_map(params![who.organization], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })?
                    .collect::<Result<_, _>>()
                })
                .map_err(internal)?;
            for (account, key, email) in people {
                let is = team.members.contains(&account);
                let should = match key {
                    Some(k) => shall.contains(&k),
                    None => users.iter().any(|u| u.email.eq_ignore_ascii_case(&email)),
                };
                if is != should {
                    teams::set_member(c, team, &account, should)?;
                }
            }
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// The tenant whose administrator is to agree.
#[derive(Deserialize)]
pub(crate) struct Tenant {
    tenant: String,
}

/// `GET /organization/directory/consent?tenant=` (CLD-004, route a): the address where a
/// tenant's administrator agrees for all of its users.
pub(crate) async fn consent(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(t): Query<Tenant>,
) -> Result<axum::Json<GoTo>, ApiError> {
    let tenant = t.tenant.trim().to_string();
    if tenant.is_empty()
        || !tenant
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
    {
        return Err(bad("Type the tenant's id or domain"));
    }
    let back = openid::callback_url(&s);
    db(&s, move |c| {
        let who = super::caller(c, &h)?;
        who.must_manage()?;
        let p = openid::provider(c, &asked(c, &who)?)?;
        let host: String = p.issuer.split('/').take(3).collect::<Vec<_>>().join("/");
        Ok(axum::Json(GoTo {
            url: with_query(
                &format!("{host}/{tenant}/v2.0/adminconsent"),
                &[
                    ("client_id", &p.client),
                    ("scope", "User.ReadBasic.All GroupMember.Read.All"),
                    ("redirect_uri", &back),
                ],
            ),
        }))
    })
    .await
}
