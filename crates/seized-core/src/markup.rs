//! Markups in the web viewer (T9.15, ADR-0147; spec CLD-078 … CLD-082): red-linings with their
//! status workflow and notifications, green-linings, who sees and deletes what, and the 3D
//! area's navigation cube. Plain rules; the server stores, the viewer draws.

use serde::{Deserialize, Serialize};

use crate::cloud_access::{Permission, Role};

/// What a markup element is (CLD-078, CLD-081).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    Sketch,
    Line,
    Rectangle,
    Polygon,
    Text,
    Attachment,
    /// A green-lining check mark, its size set by dragging.
    Check,
}

/// One drawn element on a page, in the page's SVG millimetres (y down, as the published SVG
/// has it; ADR-0147).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub shape: Shape,
    /// The page, by its place in the version's form.
    pub page: usize,
    pub points: Vec<(f64, f64)>,
    /// A text's words, an attachment's name.
    #[serde(default)]
    pub text: String,
}

/// A red-lining's status (CLD-079).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Status {
    Draft,
    Review,
    Approved,
    Done,
    Rejected,
}

impl Status {
    pub const ALL: [Status; 5] = [
        Status::Draft,
        Status::Review,
        Status::Approved,
        Status::Done,
        Status::Rejected,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Status::Draft => "Draft",
            Status::Review => "Review",
            Status::Approved => "Approved",
            Status::Done => "Done",
            Status::Rejected => "Rejected",
        }
    }
}

/// A line of a red-lining's history (CLD-078).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub at: i64,
    /// The account; empty once that member has left.
    pub by: String,
    pub status: Status,
    #[serde(default)]
    pub comment: String,
}

/// A red-lining comment (CLD-078).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Redlining {
    pub id: String,
    pub creator: String,
    pub description: String,
    pub status: Status,
    pub elements: Vec<Element>,
    pub history: Vec<Event>,
    /// Who has read it.
    #[serde(default)]
    pub read_by: Vec<String>,
    /// The member it is assigned to: mailed when it enters Review (CLD-080).
    #[serde(default)]
    pub assignee: Option<String>,
    /// Extra recipients when it enters Review (CLD-080).
    #[serde(default)]
    pub notify: Vec<String>,
}

/// A green-lining progress mark (CLD-081).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Greenlining {
    pub id: String,
    pub creator: String,
    pub created: i64,
    pub editor: String,
    pub modified: i64,
    /// Private: its creator and administrators only.
    pub private: bool,
    pub elements: Vec<Element>,
}

/// Who looks: their account, role, and permission on the project (none for an administrator
/// without a grant).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Viewer<'a> {
    pub account: &'a str,
    pub role: Role,
    pub permission: Option<Permission>,
}

impl Viewer<'_> {
    /// Guests and View holders see their own markups only (CLD-071, CLD-078).
    fn own_only(&self) -> bool {
        self.role == Role::Guest || self.permission == Some(Permission::View)
    }
}

/// Whether `v` sees red-lining `r` (CLD-078; CLD-071 AC: a Guest with View sees only own).
pub fn sees_redlining(v: &Viewer<'_>, r: &Redlining) -> bool {
    r.creator == v.account || !v.own_only()
}

/// Whether `v` sees green-lining `g` (CLD-081 AC: a private one only by its creator and
/// administrators; and as red-linings for Guests and View holders).
pub fn sees_greenlining(v: &Viewer<'_>, g: &Greenlining) -> bool {
    if g.creator == v.account {
        return true;
    }
    if g.private {
        return v.role == Role::Admin;
    }
    !v.own_only()
}

/// Whether `v` may delete red-lining `r` on its own (CLD-078 AC: only its creator, only in
/// Draft). Deleting all is the administrator's, by [`may_delete_all`].
pub fn may_delete_redlining(v: &Viewer<'_>, r: &Redlining) -> bool {
    r.creator == v.account && r.status == Status::Draft
}

/// Whether `v` may delete green-lining `g` (CLD-081): its creator.
pub fn may_delete_greenlining(v: &Viewer<'_>, g: &Greenlining) -> bool {
    g.creator == v.account
}

/// Whether `v` may delete every markup of a version (CLD-078, CLD-081): administrators.
pub fn may_delete_all(v: &Viewer<'_>) -> bool {
    v.role == Role::Admin
}

/// Whether `v` may edit red-lining `r`'s elements and description: its creator, in Draft.
pub fn may_edit(v: &Viewer<'_>, r: &Redlining) -> bool {
    r.creator == v.account && r.status == Status::Draft
}

/// A mail a status change sends (CLD-079, CLD-080).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mail {
    pub to: String,
    pub subject: String,
}

/// The mails setting `r` to `to` sends (CLD-079, CLD-080): entering Review mails the project's
/// owner, the project's notifiers (`notifiers`, blocked members already left out), the
/// red-lining's own recipients and its assignee; Rejected mails its creator. Each member once,
/// never the one who changed it.
pub fn mails(r: &Redlining, to: Status, by: &str, owner: &str, notifiers: &[String]) -> Vec<Mail> {
    let mut recipients: Vec<&str> = match to {
        Status::Review => std::iter::once(owner)
            .chain(notifiers.iter().map(String::as_str))
            .chain(r.notify.iter().map(String::as_str))
            .chain(r.assignee.as_deref())
            .collect(),
        Status::Rejected => vec![r.creator.as_str()],
        _ => Vec::new(),
    };
    recipients.retain(|a| !a.is_empty() && *a != by);
    let mut seen = Vec::new();
    recipients.retain(|a| {
        let new = !seen.contains(a);
        seen.push(*a);
        new
    });
    recipients
        .into_iter()
        .map(|a| Mail {
            to: a.to_string(),
            subject: format!("Red-lining \"{}\" is {}", r.description, to.label()),
        })
        .collect()
}

/// The largest team that may be a notification target (CLD-080).
pub const MAX_TEAM_TARGET: usize = 100;

/// Whether a team of `members` may be a notification target (CLD-080 AC: 101 may not).
pub fn team_may_be_notified(members: usize) -> bool {
    members <= MAX_TEAM_TARGET
}

/// Whether `v` may set red-lining `r`'s status (CLD-079): anyone who sees it; Guests and View
/// holders only their own, which is all they see.
pub fn may_set_status(v: &Viewer<'_>, r: &Redlining) -> bool {
    sees_redlining(v, r)
}

/// Whether `v` may change green-lining `g` (CLD-081: it has a last editor): its creator, or
/// anyone who sees a public one and may see others' markups.
pub fn may_edit_greenlining(v: &Viewer<'_>, g: &Greenlining) -> bool {
    g.creator == v.account || (!g.private && !v.own_only())
}

/// Whether a member of `role` may block project notifications for themselves (CLD-080:
/// Admin, Designer and User).
pub fn may_block(role: Role) -> bool {
    role != Role::Guest
}

/// Whether a caller may unblock a member (CLD-080): the project's owner or an administrator;
/// nobody else, the blocked member included.
pub fn may_unblock(role: Role, owner: bool) -> bool {
    owner || role == Role::Admin
}

/// The most elements a markup holds, points an element holds, and characters a text holds:
/// bounds that keep one request from filling the server.
pub const MAX_ELEMENTS: usize = 500;
pub const MAX_POINTS: usize = 5000;
pub const MAX_TEXT: usize = 4000;

/// What is wrong with a markup's elements and description, if anything.
pub fn problems(description: &str, elements: &[Element]) -> Option<String> {
    if description.chars().count() > MAX_TEXT {
        return Some(format!("A description holds at most {MAX_TEXT} characters"));
    }
    if elements.len() > MAX_ELEMENTS {
        return Some(format!("A markup holds at most {MAX_ELEMENTS} elements"));
    }
    for e in elements {
        if e.points.len() > MAX_POINTS {
            return Some(format!("An element holds at most {MAX_POINTS} points"));
        }
        if e.points
            .iter()
            .any(|(x, y)| !x.is_finite() || !y.is_finite())
        {
            return Some("An element's points must be numbers".into());
        }
        if e.text.chars().count() > MAX_TEXT {
            return Some(format!("A text holds at most {MAX_TEXT} characters"));
        }
        let least = match e.shape {
            Shape::Text | Shape::Attachment | Shape::Check => 1,
            Shape::Polygon => 3,
            _ => 2,
        };
        if e.points.len() < least {
            return Some(format!("A {:?} needs at least {least} points", e.shape));
        }
    }
    None
}

/// A new red-lining (CLD-078): it starts in Draft.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewRedlining {
    pub description: String,
    pub elements: Vec<Element>,
    #[serde(default)]
    pub assignee: Option<String>,
    #[serde(default)]
    pub notify: Vec<String>,
}

/// A change to a red-lining's contents; what is absent stays.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RedliningEdit {
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub elements: Option<Vec<Element>>,
    /// `Some(None)` clears the assignee.
    #[serde(default)]
    pub assignee: Option<Option<String>>,
    #[serde(default)]
    pub notify: Option<Vec<String>>,
}

/// A status change with its optional comment (CLD-079).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatusChange {
    pub status: Status,
    #[serde(default)]
    pub comment: String,
}

/// A new green-lining (CLD-081); its visibility from the creator's default unless given.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewGreenlining {
    #[serde(default)]
    pub private: Option<bool>,
    pub elements: Vec<Element>,
}

/// A change to a green-lining; what is absent stays.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GreenliningEdit {
    #[serde(default)]
    pub private: Option<bool>,
    #[serde(default)]
    pub elements: Option<Vec<Element>>,
}

/// A version's markups as the caller sees them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Markups {
    pub redlinings: Vec<Redlining>,
    pub greenlinings: Vec<Greenlining>,
}

/// Which markups "delete all" removes (CLD-078, CLD-081).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteAll {
    pub redlinings: bool,
    pub greenlinings: bool,
}

/// A project's notification routing (CLD-080): targets and the members who blocked themselves.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notifiers {
    pub accounts: Vec<String>,
    pub teams: Vec<String>,
    pub blocked: Vec<String>,
}

/// What a text template fills (CLD-080).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TemplateKind {
    Description,
    Comment,
}

/// An organization-wide text template (CLD-080).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Template {
    pub id: String,
    pub kind: TemplateKind,
    pub text: String,
}

/// A new or changed template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateText {
    pub kind: TemplateKind,
    pub text: String,
}

/// The pen chosen when a tool is clicked without one (CLD-080, CLD-081).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pen {
    #[default]
    None,
    Red,
    Green,
}

/// A member's personal markup defaults (CLD-080, CLD-081).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub pen: Pen,
    /// Description and status-comment templates offered.
    #[serde(default)]
    pub templates: bool,
    #[serde(default)]
    pub description_template: Option<String>,
    #[serde(default)]
    pub comment_template: Option<String>,
    /// New green-linings are private.
    #[serde(default)]
    pub green_private: bool,
}

impl Settings {
    /// The pen a tool click uses (CLD-080: red when none is chosen and the default is none).
    pub fn pen_for_tool(&self, chosen: Pen) -> Pen {
        match (chosen, self.pen) {
            (Pen::None, Pen::None) => Pen::Red,
            (Pen::None, p) => p,
            (p, _) => p,
        }
    }
}

/// A mail waiting in the server's outbox for the operator to relay (ADR-0152).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutboxMail {
    pub id: i64,
    /// The recipient's address.
    pub to: String,
    pub subject: String,
    pub created: i64,
    /// The sender; empty for the server's own mails, which the relay sends from its address.
    #[serde(default)]
    pub from: String,
    /// The HTML body (job mails, T11.57); empty for the subject-only notifications.
    #[serde(default)]
    pub body: String,
    /// Attachments held in the outbox (a mailed comment's files, BLD-033).
    #[serde(default)]
    pub attachments: Vec<crate::mail::MailFile>,
}

/// What a click on the navigation cube names (CLD-082): a face, an edge or a corner, by the
/// signs of the axes it lies on (0 where it is centred).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CubeTarget {
    pub x: i8,
    pub y: i8,
    pub z: i8,
}

/// The kind of view a cube target gives (CLD-082).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewKind {
    /// A face: looking straight along one axis.
    Orthogonal,
    /// An edge: between two faces.
    Edge,
    /// A corner: the isometric view.
    Isometric,
}

/// The direction the camera looks from for cube target `t`, normalised, and the kind of view
/// (CLD-082 AC: a corner gives an isometric view).
pub fn cube_view(t: CubeTarget) -> Option<([f64; 3], ViewKind)> {
    let v = [
        f64::from(t.x.signum()),
        f64::from(t.y.signum()),
        f64::from(t.z.signum()),
    ];
    let n = v.iter().filter(|c| **c != 0.0).count();
    let kind = match n {
        1 => ViewKind::Orthogonal,
        2 => ViewKind::Edge,
        3 => ViewKind::Isometric,
        _ => return None,
    };
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    Some(([v[0] / len, v[1] / len, v[2] / len], kind))
}

/// The 26 cube targets with their views, for the viewer to draw (CLD-082).
pub fn cube() -> Vec<(CubeTarget, [f64; 3], ViewKind)> {
    let mut out = Vec::new();
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                let t = CubeTarget { x, y, z };
                if let Some((dir, kind)) = cube_view(t) {
                    out.push((t, dir, kind));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn red(creator: &str, status: Status) -> Redlining {
        Redlining {
            id: "r".into(),
            creator: creator.into(),
            description: "Wrong cable".into(),
            status,
            elements: Vec::new(),
            history: Vec::new(),
            read_by: Vec::new(),
            assignee: None,
            notify: Vec::new(),
        }
    }

    fn green(creator: &str, private: bool) -> Greenlining {
        Greenlining {
            id: "g".into(),
            creator: creator.into(),
            created: 0,
            editor: creator.into(),
            modified: 0,
            private,
            elements: Vec::new(),
        }
    }

    fn viewer(account: &str, role: Role, permission: Option<Permission>) -> Viewer<'_> {
        Viewer {
            account,
            role,
            permission,
        }
    }

    #[test]
    fn who_sees_and_deletes_markups() {
        let ada = viewer("ada", Role::Designer, Some(Permission::Edit));
        let bob = viewer("bob", Role::Designer, Some(Permission::Edit));
        let guest = viewer("gus", Role::Guest, Some(Permission::View));
        let draft = red("ada", Status::Draft);
        // CLD-078 AC: a non-creator cannot delete a Draft red-lining.
        assert!(may_delete_redlining(&ada, &draft));
        assert!(!may_delete_redlining(&bob, &draft));
        assert!(!may_delete_redlining(&ada, &red("ada", Status::Review)));
        // CLD-071 AC: a Guest with View sees only own markups.
        assert!(sees_redlining(&bob, &draft));
        assert!(!sees_redlining(&guest, &draft));
        assert!(sees_redlining(&guest, &red("gus", Status::Draft)));
        // CLD-081 AC: a private green-lining is invisible to another Designer.
        let private = green("ada", true);
        assert!(!sees_greenlining(&bob, &private));
        assert!(sees_greenlining(&ada, &private));
        assert!(sees_greenlining(
            &viewer("root", Role::Admin, None),
            &private
        ));
        assert!(sees_greenlining(&bob, &green("ada", false)));
        assert!(may_delete_all(&viewer("root", Role::Admin, None)) && !may_delete_all(&ada));
        assert!(may_edit_greenlining(&bob, &green("ada", false)));
        assert!(!may_edit_greenlining(&bob, &private));
        assert!(!may_edit_greenlining(&guest, &green("ada", false)));
        assert!(may_set_status(&guest, &red("gus", Status::Draft)));
        assert!(!may_set_status(&guest, &draft));
    }

    #[test]
    fn blocking_defaults_and_bounds() {
        assert!(may_block(Role::User) && !may_block(Role::Guest));
        assert!(may_unblock(Role::Designer, true) && may_unblock(Role::Admin, false));
        assert!(!may_unblock(Role::Designer, false));
        let s = Settings::default();
        assert_eq!(s.pen_for_tool(Pen::None), Pen::Red);
        assert_eq!(s.pen_for_tool(Pen::Green), Pen::Green);
        let green = Settings {
            pen: Pen::Green,
            ..Settings::default()
        };
        assert_eq!(green.pen_for_tool(Pen::None), Pen::Green);
        let line = |points: Vec<(f64, f64)>| Element {
            shape: Shape::Line,
            page: 0,
            points,
            text: String::new(),
        };
        assert!(problems("ok", &[line(vec![(0.0, 0.0), (1.0, 1.0)])]).is_none());
        assert!(problems("ok", &[line(vec![(0.0, 0.0)])]).is_some());
        assert!(problems("ok", &[line(vec![(0.0, f64::NAN), (1.0, 1.0)])]).is_some());
        assert!(problems(&"x".repeat(MAX_TEXT + 1), &[]).is_some());
    }

    #[test]
    fn status_changes_mail_the_right_members_once() {
        let mut r = red("ada", Status::Draft);
        r.assignee = Some("carl".into());
        r.notify = vec!["dora".into(), "owner".into()];
        // CLD-079 AC: rejecting sends one mail to the creator.
        let rejected = mails(&r, Status::Rejected, "owner", "owner", &[]);
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0].to, "ada");
        // Review: owner, notifiers, own recipients and assignee, each once, not the changer.
        let review = mails(
            &r,
            Status::Review,
            "ada",
            "owner",
            &["erin".into(), "dora".into()],
        );
        let to: Vec<&str> = review.iter().map(|m| m.to.as_str()).collect();
        assert_eq!(to, vec!["owner", "erin", "dora", "carl"]);
        assert!(mails(&r, Status::Done, "ada", "owner", &[]).is_empty());
        // CLD-080 AC: a team of 101 members cannot be a notification target.
        assert!(team_may_be_notified(100) && !team_may_be_notified(101));
    }

    #[test]
    fn a_cube_corner_gives_an_isometric_view() {
        // CLD-082 AC.
        let (dir, kind) = cube_view(CubeTarget { x: 1, y: -1, z: 1 }).unwrap();
        assert_eq!(kind, ViewKind::Isometric);
        let third = 1.0 / 3f64.sqrt();
        assert!((dir[0] - third).abs() < 1e-12 && (dir[1] + third).abs() < 1e-12);
        assert_eq!(
            cube_view(CubeTarget { x: 0, y: 0, z: 1 }).unwrap().1,
            ViewKind::Orthogonal
        );
        assert_eq!(
            cube_view(CubeTarget { x: 1, y: 1, z: 0 }).unwrap().1,
            ViewKind::Edge
        );
        assert!(cube_view(CubeTarget { x: 0, y: 0, z: 0 }).is_none());
        // 6 faces, 12 edges, 8 corners.
        assert_eq!(cube().len(), 26);
    }
}
