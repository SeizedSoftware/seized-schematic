//! The data-management permission model of the online services (T9.8, ADR-0146; spec CLD-028,
//! CLD-029): roles, share grants and the operations they allow, as plain functions the server
//! enforces and the client uses to show only what a user may do.
//!
//! A user's access to an object is the intersection of what their role allows (CLD-028) and
//! what reaches them on the object: ownership, a grant to them or to one of their teams, or,
//! for organization administrators, the right to see every project.

use serde::{Deserialize, Serialize};

/// A data-management role (CLD-028), weakest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Role {
    Guest,
    User,
    Designer,
    Admin,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Guest, Role::User, Role::Designer, Role::Admin];

    pub fn label(self) -> &'static str {
        match self {
            Role::Guest => "Guest",
            Role::User => "User",
            Role::Designer => "Designer",
            Role::Admin => "Admin",
        }
    }

    pub fn from_label(s: &str) -> Option<Role> {
        Role::ALL
            .into_iter()
            .find(|r| r.label().eq_ignore_ascii_case(s.trim()))
    }
}

/// A grant to an internal user or team (CLD-029), weakest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Permission {
    View,
    Limited,
    Edit,
}

impl Permission {
    /// The strongest permission `role` supports (CLD-029: Edit needs Designer, Limited needs
    /// User, View is for everyone).
    pub fn ceiling(role: Role) -> Permission {
        match role {
            Role::Guest => Permission::View,
            Role::User => Permission::Limited,
            Role::Designer | Role::Admin => Permission::Edit,
        }
    }

    /// `self` as `role` can hold it: the next lower permission when it exceeds the role.
    pub fn capped(self, role: Role) -> Permission {
        self.min(Permission::ceiling(role))
    }
}

/// A grant to an external recipient (CLD-029): they never become members.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum External {
    View,
    Download,
}

/// An operation on a project, folder or file (CLD-028, CLD-029).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Op {
    /// Project or file details, folder details.
    ViewDetails,
    /// The name of the folder holding a project.
    ViewFolderName,
    /// The "shared with" panel.
    ViewSharedWith,
    /// View (not download) project documents and images, view a file.
    ViewContent,
    /// Open a published project in the web viewer.
    OpenInViewer,
    /// Download or open locally a project, download documents, images and files.
    Download,
    Upload,
    Delete,
    Move,
    Publish,
    GenerateOlderVersion,
    /// Share with users, teams and external recipients, and set periods.
    Share,
    /// Create, rename, delete, move and update folders.
    ManageFolders,
}

impl Op {
    pub const ALL: [Op; 13] = [
        Op::ViewDetails,
        Op::ViewFolderName,
        Op::ViewSharedWith,
        Op::ViewContent,
        Op::OpenInViewer,
        Op::Download,
        Op::Upload,
        Op::Delete,
        Op::Move,
        Op::Publish,
        Op::GenerateOlderVersion,
        Op::Share,
        Op::ManageFolders,
    ];
}

/// Whether role `role` may ever do `op` (CLD-028's matrix).
pub fn role_allows(role: Role, op: Op) -> bool {
    match op {
        Op::ViewDetails | Op::OpenInViewer => true,
        Op::ViewFolderName | Op::ViewSharedWith | Op::ViewContent => role >= Role::User,
        Op::Download
        | Op::Upload
        | Op::Delete
        | Op::Move
        | Op::Publish
        | Op::GenerateOlderVersion
        | Op::Share
        | Op::ManageFolders => role >= Role::Designer,
    }
}

/// Whether permission `p` on an object allows `op` (CLD-029).
pub fn permission_allows(p: Permission, op: Op) -> bool {
    match p {
        Permission::Edit => true,
        Permission::Limited => matches!(
            op,
            Op::ViewDetails
                | Op::ViewFolderName
                | Op::ViewSharedWith
                | Op::ViewContent
                | Op::OpenInViewer
        ),
        Permission::View => matches!(op, Op::ViewDetails | Op::OpenInViewer),
    }
}

/// Whether external grant `e` allows `op` (CLD-029).
pub fn external_allows(e: External, op: Op) -> bool {
    match e {
        External::Download => matches!(
            op,
            Op::ViewDetails | Op::ViewContent | Op::OpenInViewer | Op::Download
        ),
        External::View => matches!(op, Op::ViewDetails | Op::ViewContent | Op::OpenInViewer),
    }
}

/// A grant reaching a user (CLD-029): directly or through a team, until a time (seconds since
/// 1970) when it has an end date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reaching {
    pub permission: Permission,
    pub until: Option<i64>,
}

/// What reaches a member on an object.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reach {
    /// The member created the object.
    pub owner: bool,
    /// Grants to the member and to their teams.
    pub grants: Vec<Reaching>,
}

/// The permission `role` holds on an object at time `now` through `reach` (CLD-029): the owner
/// holds Edit; of the grants still running the highest wins (so a weaker team grant never
/// reduces a direct one); all capped by the role. None when nothing reaches the member.
pub fn effective(role: Role, reach: &Reach, now: i64) -> Option<Permission> {
    let granted = reach
        .grants
        .iter()
        .filter(|g| g.until.is_none_or(|u| now <= u))
        .map(|g| g.permission);
    let owned = reach.owner.then_some(Permission::Edit);
    granted.chain(owned).max().map(|p| p.capped(role))
}

/// Whether a member with `role` may do `op` on an object reached by `reach` (CLD-028: the
/// intersection of role and grant). Organization administrators see every project (and its
/// details) without a grant.
pub fn allowed(role: Role, reach: &Reach, op: Op, now: i64) -> bool {
    if !role_allows(role, op) {
        return false;
    }
    match effective(role, reach, now) {
        Some(p) => permission_allows(p, op),
        None => role == Role::Admin && op == Op::ViewDetails,
    }
}

/// Whether a member holding `mine` (until `my_until`) may grant `wanted` until `until`
/// (CLD-029 chain sharing): only with Edit, and within their own period.
pub fn may_reshare(
    mine: Permission,
    my_until: Option<i64>,
    wanted: Permission,
    until: Option<i64>,
) -> bool {
    if mine != Permission::Edit || wanted > mine {
        return false;
    }
    match (my_until, until) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(m), Some(u)) => u <= m,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grant(p: Permission) -> Reaching {
        Reaching {
            permission: p,
            until: None,
        }
    }

    #[test]
    fn a_guest_cannot_see_shared_with_and_a_user_cannot_change_it() {
        // CLD-028 AC.
        let reach = Reach {
            owner: false,
            grants: vec![grant(Permission::Edit)],
        };
        assert!(!allowed(Role::Guest, &reach, Op::ViewSharedWith, 0));
        assert!(allowed(Role::User, &reach, Op::ViewSharedWith, 0));
        assert!(!allowed(Role::User, &reach, Op::Share, 0));
        assert!(allowed(Role::Designer, &reach, Op::Share, 0));
    }

    #[test]
    fn a_weaker_team_grant_does_not_reduce_a_direct_edit() {
        // CLD-029 AC: View via team, Edit directly: Edit.
        let reach = Reach {
            owner: false,
            grants: vec![grant(Permission::Edit), grant(Permission::View)],
        };
        assert_eq!(effective(Role::Designer, &reach, 0), Some(Permission::Edit));
        // The role caps it: a User holds Limited, a Guest View.
        assert_eq!(effective(Role::User, &reach, 0), Some(Permission::Limited));
        assert_eq!(effective(Role::Guest, &reach, 0), Some(Permission::View));
    }

    #[test]
    fn periods_owners_admins_and_chain_sharing() {
        let expired = Reach {
            owner: false,
            grants: vec![Reaching {
                permission: Permission::Edit,
                until: Some(100),
            }],
        };
        assert!(allowed(Role::Designer, &expired, Op::Download, 100));
        assert!(!allowed(Role::Designer, &expired, Op::Download, 101));
        let owned = Reach {
            owner: true,
            grants: Vec::new(),
        };
        assert!(allowed(Role::Designer, &owned, Op::Delete, 0));
        // An administrator sees every project's details, not its content.
        let nothing = Reach::default();
        assert!(allowed(Role::Admin, &nothing, Op::ViewDetails, 0));
        assert!(!allowed(Role::Admin, &nothing, Op::Download, 0));
        assert!(!allowed(Role::Designer, &nothing, Op::ViewDetails, 0));
        // Re-sharing stays inside the grantee's own permission and period.
        assert!(may_reshare(
            Permission::Edit,
            Some(50),
            Permission::View,
            Some(40)
        ));
        assert!(!may_reshare(
            Permission::Edit,
            Some(50),
            Permission::View,
            Some(60)
        ));
        assert!(!may_reshare(
            Permission::Edit,
            Some(50),
            Permission::View,
            None
        ));
        assert!(!may_reshare(
            Permission::Limited,
            None,
            Permission::View,
            None
        ));
        assert!(external_allows(External::Download, Op::Download));
        assert!(!external_allows(External::View, Op::Download));
    }
}
