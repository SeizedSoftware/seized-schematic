//! Check mode and monitoring of production orders (T12.17, ADR-0213; spec BLD-041,
//! BLD-049): the quality check of installed connections, the processing time from the work's
//! activity, and the administrator's monitoring overview with order progress.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::prod_order::{Order, OrderSummary, WorkState, WorkStep};

/// A change a user made on an order: who, when and in which step (BLD-049).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    pub account: String,
    pub at: i64,
    pub step: Option<WorkStep>,
    /// How many items it changed.
    #[serde(default)]
    pub items: usize,
}

/// Whether there is something to check (BLD-041): a connection is installed.
pub fn may_check(o: &Order) -> bool {
    o.data
        .connections
        .iter()
        .any(|w| w.state != WorkState::Open && w.state != WorkState::Partial)
}

/// Switches order `o` into check mode (BLD-041): only once a connection is installed; the
/// installed connections become "to be checked".
pub fn enter_check_mode(o: &mut Order) -> Result<(), String> {
    if !may_check(o) {
        return Err("Check mode needs an installed connection".into());
    }
    o.check_mode = true;
    for w in &mut o.data.connections {
        if w.state == WorkState::Done {
            w.state = WorkState::ToBeChecked;
        }
    }
    Ok(())
}

/// Leaves check mode; the connections keep what the check found.
pub fn leave_check_mode(o: &mut Order) {
    o.check_mode = false;
}

/// A click on a connection in the check (BLD-041 AC): to be checked becomes checked, checked
/// becomes "correction required", and that to be checked again. Only installed connections
/// are checked.
pub fn check_click(o: &mut Order, account: &str, index: usize) -> Result<WorkState, String> {
    if !o.check_mode {
        return Err("The order is not in check mode".into());
    }
    crate::prod_work::locked_by_other(
        o,
        account,
        crate::prod_work::ItemRef {
            step: WorkStep::Connections,
            index,
        },
    )?;
    let w = o
        .data
        .connections
        .get_mut(index)
        .ok_or_else(|| format!("The order has no connection {index}"))?;
    w.state = match w.state {
        WorkState::ToBeChecked | WorkState::Done => WorkState::Checked,
        WorkState::Checked => WorkState::Faulty,
        WorkState::Faulty => WorkState::ToBeChecked,
        _ => return Err("Only installed connections are checked".into()),
    };
    Ok(w.state)
}

/// The connections the check lists (BLD-041): installed ones; partially or not installed
/// ones are hidden.
pub fn check_rows(o: &Order) -> Vec<usize> {
    (0..o.data.connections.len())
        .filter(|k| {
            matches!(
                o.data.connections[*k].state,
                WorkState::Done | WorkState::ToBeChecked | WorkState::Checked | WorkState::Faulty
            )
        })
        .collect()
}

/// The enclosures whose connections are all checked (BLD-041: marked in the chooser).
pub fn checked_enclosures(o: &Order) -> Vec<String> {
    let mut by: BTreeMap<&str, bool> = BTreeMap::new();
    for w in &o.data.connections {
        for e in [w.from_enclosure.as_str(), w.to_enclosure.as_str()] {
            if !e.is_empty() {
                let ok = by.entry(e).or_insert(true);
                *ok &= matches!(w.state, WorkState::Checked | WorkState::Faulty);
            }
        }
    }
    by.into_iter()
        .filter(|(_, ok)| *ok)
        .map(|(e, _)| e.to_string())
        .collect()
}

/// The shortest and longest gap between changes that count as work (BLD-049).
pub const MIN_GAP: i64 = 5;
pub const MAX_GAP: i64 = 10 * 60;

/// The processing time of changes at `times` (seconds; BLD-049 AC): the gaps between
/// consecutive changes, the last change the end, gaps under 5 s or over 10 minutes ignored.
pub fn processing_time(times: &[i64]) -> i64 {
    let mut t: Vec<i64> = times.to_vec();
    t.sort_unstable();
    t.windows(2)
        .map(|w| w[1] - w[0])
        .filter(|gap| (MIN_GAP..=MAX_GAP).contains(gap))
        .sum()
}

/// An order's progress (BLD-049): done and all, by step, and in check mode the checked ones.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub rails: (usize, usize),
    pub components: (usize, usize),
    pub connections: (usize, usize),
    /// Connections checked (right or wrong) of those to check.
    pub checked: (usize, usize),
    /// Seconds of processing time.
    pub processing: i64,
}

impl Progress {
    /// Everything done of everything, as a share.
    pub fn overall(&self) -> f64 {
        let (d, a) = [self.rails, self.components, self.connections]
            .iter()
            .fold((0, 0), |(d, a), (x, y)| (d + x, a + y));
        if a == 0 { 0.0 } else { d as f64 / a as f64 }
    }
}

fn done(s: WorkState) -> bool {
    !matches!(
        s,
        WorkState::Open | WorkState::Partial | WorkState::MustUninstall
    )
}

/// The progress of order `o`, at enclosure `enclosure` if one is given.
pub fn progress(o: &Order, enclosure: Option<&str>) -> Progress {
    let here = |e: &str| enclosure.is_none_or(|x| x == e);
    let count =
        |states: Vec<WorkState>| (states.iter().filter(|s| done(**s)).count(), states.len());
    let wires: Vec<WorkState> = o
        .data
        .connections
        .iter()
        .filter(|w| here(&w.from_enclosure) || here(&w.to_enclosure))
        .map(|w| w.state)
        .collect();
    let checkable: Vec<&WorkState> = wires
        .iter()
        .filter(|s| {
            matches!(
                s,
                WorkState::ToBeChecked | WorkState::Checked | WorkState::Faulty
            )
        })
        .collect();
    Progress {
        rails: count(
            o.data
                .rails
                .iter()
                .filter(|r| here(&r.enclosure))
                .map(|r| r.state)
                .collect(),
        ),
        components: count(
            o.data
                .components
                .iter()
                .filter(|c| here(&c.enclosure))
                .map(|c| c.state)
                .collect(),
        ),
        connections: count(wires.clone()),
        checked: (
            checkable
                .iter()
                .filter(|s| matches!(s, WorkState::Checked | WorkState::Faulty))
                .count(),
            checkable.len(),
        ),
        processing: processing_time(&o.activity.iter().map(|a| a.at).collect::<Vec<_>>()),
    }
}

/// A comment in the monitoring: the order it is on and the comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentComment {
    pub order: String,
    pub order_name: String,
    pub comment: crate::prod_notes::Comment,
}

/// What happened in a time range (BLD-049): orders edited, items and connections changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub orders: usize,
    pub items: usize,
    pub connections: usize,
}

/// The monitoring dashboard (BLD-049).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Monitoring {
    pub recent_orders: Vec<OrderSummary>,
    pub recent_comments: Vec<RecentComment>,
    pub counts: Counts,
}

/// How many recent orders and comments the dashboard lists.
pub const RECENT: usize = 10;

/// The monitoring of `orders` at `now` for the range `from..=to` (seconds), as `account` sees
/// it.
pub fn monitoring(orders: &[Order], now: i64, from: i64, to: i64, account: &str) -> Monitoring {
    let mut recent: Vec<&Order> = orders.iter().collect();
    recent.sort_by_key(|o| std::cmp::Reverse(o.edited));
    let mut comments: Vec<RecentComment> = orders
        .iter()
        .flat_map(|o| {
            o.comments.iter().map(|c| RecentComment {
                order: o.id.clone(),
                order_name: o.name.clone(),
                comment: c.clone(),
            })
        })
        .collect();
    comments.sort_by_key(|c| std::cmp::Reverse(c.comment.at));
    comments.truncate(RECENT);
    let in_range = |t: i64| (from..=to).contains(&t);
    let mut counts = Counts::default();
    for o in orders {
        let acts: Vec<&Activity> = o.activity.iter().filter(|a| in_range(a.at)).collect();
        if !acts.is_empty() {
            counts.orders += 1;
        }
        for a in acts {
            match a.step {
                Some(WorkStep::Connections) => counts.connections += a.items,
                _ => counts.items += a.items,
            }
        }
    }
    Monitoring {
        recent_orders: recent
            .into_iter()
            .take(RECENT)
            .map(|o| o.summary(now, account))
            .collect(),
        recent_comments: comments,
        counts,
    }
}

/// An order's status report (BLD-049): one CSV row per item with its step, label and state.
pub fn status_csv(o: &Order) -> String {
    let field = |s: &str| {
        if s.contains([',', '"', '\n']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    };
    let mut out = String::from("Step,Item,Enclosure,State\n");
    let mut row = |step: &str, item: &str, enclosure: &str, state: WorkState| {
        out.push_str(&format!(
            "{},{},{},{}\n",
            field(step),
            field(item),
            field(enclosure),
            field(&format!("{state:?}"))
        ));
    };
    for r in &o.data.rails {
        row("rails_and_ducts", &r.designation, &r.enclosure, r.state);
    }
    for c in &o.data.components {
        row("components", &c.device_tag, &c.enclosure, c.state);
    }
    for w in &o.data.connections {
        row(
            "connections",
            &format!("{} - {}", w.from, w.to),
            &w.from_enclosure,
            w.state,
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prod_order::{OrderData, from_rows, template};

    fn order() -> Order {
        Order {
            id: "o".into(),
            name: "Cabinet 1".into(),
            workplaces: Vec::new(),
            created: 0,
            edited: 0,
            in_use_by: None,
            check_mode: false,
            data: from_rows(&template()).unwrap_or_else(|_| OrderData::default()),
            modification_mode: false,
            modifications: Vec::new(),
            steps: BTreeMap::new(),
            locks: BTreeMap::new(),
            groups: Default::default(),
            history: Vec::new(),
            instructions: Vec::new(),
            comments: Vec::new(),
            tags: BTreeMap::new(),
            activity: Vec::new(),
            people: BTreeMap::new(),
        }
    }

    #[test]
    fn two_clicks_mark_a_connection_correction_required() {
        // BLD-041 AC.
        let mut o = order();
        assert!(enter_check_mode(&mut o).is_err(), "nothing installed");
        o.data.connections[0].state = WorkState::Done;
        enter_check_mode(&mut o).unwrap();
        assert_eq!(o.data.connections[0].state, WorkState::ToBeChecked);
        assert_eq!(check_click(&mut o, "ann", 0).unwrap(), WorkState::Checked);
        assert_eq!(check_click(&mut o, "ann", 0).unwrap(), WorkState::Faulty);
        assert_eq!(check_rows(&o), [0]);
        assert_eq!(
            checked_enclosures(&o),
            Vec::<String>::new(),
            "the row has no enclosures"
        );
        o.data.connections[0].from_enclosure = "+A1".into();
        assert_eq!(checked_enclosures(&o), ["+A1"]);
        leave_check_mode(&mut o);
        assert!(check_click(&mut o, "ann", 0).is_err());
    }

    #[test]
    fn two_changes_five_minutes_apart_are_five_minutes() {
        // BLD-049 AC.
        assert_eq!(processing_time(&[1000, 1300]), 300);
        assert_eq!(processing_time(&[1000]), 0);
        // Under 5 s and over 10 minutes are ignored.
        assert_eq!(processing_time(&[0, 3, 303, 2000]), 300);
    }

    #[test]
    fn monitoring_counts_progress_and_reports() {
        let mut o = order();
        o.data.rails[0].state = WorkState::Done;
        o.activity = vec![
            Activity {
                account: "ann".into(),
                at: 100,
                step: Some(WorkStep::RailsAndDucts),
                items: 1,
            },
            Activity {
                account: "ann".into(),
                at: 160,
                step: Some(WorkStep::Connections),
                items: 1,
            },
        ];
        let p = progress(&o, None);
        assert_eq!(p.rails, (1, 2));
        assert_eq!(p.processing, 60);
        assert!(p.overall() > 0.0 && p.overall() < 1.0);
        let m = monitoring(&[o.clone()], 200, 0, 150, "ann");
        assert_eq!(
            m.counts,
            Counts {
                orders: 1,
                items: 1,
                connections: 0
            }
        );
        assert_eq!(m.recent_orders[0].name, "Cabinet 1");
        let csv = status_csv(&o);
        assert!(
            csv.starts_with("Step,Item,Enclosure,State\nrails_and_ducts,R1,+CAB,Done\n"),
            "{csv}"
        );
    }
}
