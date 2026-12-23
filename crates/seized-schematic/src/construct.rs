//! Change length, fillet and chamfer in the editor (T2.17, GED-015): picking the element or
//! corner, the rubber band, and the input box's numbers.

use seized_core::command::Change;
use seized_core::graphics;
use seized_core::object::ObjectId;
use seized_geom::{Corner, Point, Shape};

use crate::state::AppState;
use crate::tools::Tool;

/// A corner's new geometry: elements that change (or, without an id, a new element in the
/// format of the first that changes) and elements that go.
#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::pt;

    #[test]
    fn handles_lie_where_the_extended_line_meets_others() {
        let line = Shape::Line {
            a: pt(0.0, 0.0),
            b: pt(10.0, 0.0),
        };
        let wall = Shape::Line {
            a: pt(30.0, -5.0),
            b: pt(30.0, 5.0),
        };
        let hs = handles(&line, &[wall]);
        assert_eq!(hs.len(), 1);
        assert!(hs[0].approx_eq(pt(30.0, 0.0)));
    }
}

#[derive(Debug, Default, PartialEq)]
struct Rounded {
    shapes: Vec<(Option<ObjectId>, Shape)>,
    removed: Vec<ObjectId>,
}

fn how(fillet: bool, size: f64) -> Corner {
    if fillet {
        Corner::Fillet(size)
    } else {
        Corner::Chamfer(size)
    }
}

/// Where `shape` (a line or arc), extended beyond `end`, meets `others` (GED-015: the
/// intersection handles of change length): the line far beyond its ends, the arc as its
/// whole circle.
fn handles(shape: &Shape, others: &[Shape]) -> Vec<Point> {
    let extended = match shape {
        Shape::Line { a, b } => {
            let len = a.distance(*b).max(1e-9);
            let d = (*b - *a) * (1e5 / len);
            Shape::Line {
                a: *a - d,
                b: *b + d,
            }
        }
        Shape::Arc(s) => Shape::Circle {
            center: s.center,
            radius: s.radius,
        },
        _ => return Vec::new(),
    };
    others
        .iter()
        .flat_map(|o| extended.intersections(o))
        .collect()
}

impl AppState {
    /// The intersection handles of the element whose length changes (GED-015).
    fn length_handles(&self, page: ObjectId, id: ObjectId) -> Vec<Point> {
        let items = self.graphics_of(page);
        let Some((_, shape)) = items.iter().find(|(i, _)| *i == id) else {
            return Vec::new();
        };
        let others: Vec<Shape> = items
            .iter()
            .filter(|(i, _)| *i != id)
            .map(|(_, s)| s.clone())
            .collect();
        handles(shape, &others)
    }

    /// The graphical elements of `page` (no texts), with their geometry.
    fn graphics_of(&self, page: ObjectId) -> Vec<(ObjectId, Shape)> {
        self.page_content(page)
            .map(|c| {
                c.items
                    .iter()
                    .filter(|it| it.text.is_none())
                    .map(|it| (it.id, it.shape.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The corner at `at` made `how`: a corner of one polyline, polygon or rectangle, or
    /// else where two lines or open polylines end together.
    fn rounded(&self, page: ObjectId, at: Point, tol: f64, how: Corner) -> Option<Rounded> {
        let items = self.graphics_of(page);
        let dist = |p: Point| p.distance(at);
        if let Some((id, shape, k)) = items
            .iter()
            .filter_map(|(id, s)| Some((*id, s, seized_geom::corner_at(s, at, tol)?)))
            .min_by(|a, b| dist(a.1.vertices()[a.2]).total_cmp(&dist(b.1.vertices()[b.2])))
        {
            return Some(Rounded {
                shapes: vec![(Some(id), seized_geom::round_corner(shape, k, how)?)],
                removed: Vec::new(),
            });
        }
        // Open ends near the corner, nearest first.
        let mut ends: Vec<(f64, ObjectId, &Shape, Point)> = items
            .iter()
            .filter_map(|(id, s)| {
                let (a, b) = match s {
                    Shape::Line { a, b } => (*a, *b),
                    Shape::Polyline {
                        points,
                        closed: false,
                        ..
                    } => (*points.first()?, *points.last()?),
                    _ => return None,
                };
                let e = if dist(a) <= dist(b) { a } else { b };
                (dist(e) <= tol).then_some((dist(e), *id, s, e))
            })
            .collect();
        ends.sort_by(|x, y| x.0.total_cmp(&y.0));
        let [(_, id1, s1, corner), (_, id2, s2, _), ..] = ends[..] else {
            return None;
        };
        let parts = seized_geom::join_corner(s1, s2, corner, tol, how)?;
        Some(match parts.as_slice() {
            [first, second, between] => Rounded {
                shapes: vec![
                    (Some(id1), first.clone()),
                    (Some(id2), second.clone()),
                    (None, between.clone()),
                ],
                removed: Vec::new(),
            },
            [joined] => Rounded {
                shapes: vec![(Some(id1), joined.clone())],
                removed: vec![id2],
            },
            _ => return None,
        })
    }

    /// Makes the corner at `at` `how`, as one undoable step.
    fn round_at(&mut self, page: ObjectId, at: Point, tol: f64, how: Corner) -> Result<(), String> {
        let r = self.rounded(page, at, tol, how);
        // GED-015: a chamfer works on single elements inside a group, a fillet does not.
        if matches!(how, Corner::Fillet(_))
            && r.as_ref().is_some_and(|r| {
                r.shapes
                    .iter()
                    .filter_map(|(id, _)| *id)
                    .chain(r.removed.iter().copied())
                    .any(|id| self.locked_in_group(id))
            })
        {
            self.status = self.i18n.tr(crate::element_edit::GROUPED).to_string();
            return Ok(());
        }
        let Some(r) = r else {
            self.status = self
                .i18n
                .tr("This corner cannot take that size")
                .to_string();
            return Ok(());
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let first = r
            .shapes
            .iter()
            .find_map(|(id, _)| *id)
            .and_then(|id| doc.get(id))
            .cloned()
            .ok_or("the element no longer exists")?;
        let mut changes: Vec<Change> = r
            .shapes
            .into_iter()
            .map(|(id, shape)| match id {
                Some(id) => graphics::set_shape(id, shape),
                None => graphics::copy_element(&first, page, shape).1,
            })
            .collect();
        changes.extend(r.removed.into_iter().map(Change::Remove));
        let label = self.i18n.tr(match how {
            Corner::Fillet(_) => "Fillet",
            Corner::Chamfer(_) => "Chamfer",
        });
        self.commit_on_page(page, label.to_string(), changes)
    }

    /// A click of change length, fillet or chamfer (GED-015).
    pub(crate) fn construct_pick(
        &mut self,
        page: ObjectId,
        p: Point,
        tol: f64,
    ) -> Result<(), String> {
        match self.tools.active.clone() {
            Tool::ChangeLength { target: None } => {
                let picked = self.graphics_of(page).into_iter().find_map(|(id, s)| {
                    (s.nearest(p).0 <= tol)
                        .then(|| seized_geom::nearer_end(&s, p).map(|e| (id, e)))
                        .flatten()
                });
                match picked {
                    Some((id, _)) if self.locked_in_group(id) => {
                        self.status = self.i18n.tr(crate::element_edit::GROUPED).to_string();
                    }
                    Some(t) => self.tools.active = Tool::ChangeLength { target: Some(t) },
                    None => self.status = self.i18n.tr("Pick a line or an arc").to_string(),
                }
                Ok(())
            }
            Tool::ChangeLength {
                target: Some((id, end)),
            } => {
                // A click near an intersection handle lands on it, snap on or off.
                let p = self
                    .length_handles(page, id)
                    .into_iter()
                    .filter(|h| h.distance(p) <= tol)
                    .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
                    .unwrap_or(p);
                let new = self
                    .graphics_of(page)
                    .into_iter()
                    .find(|(i, _)| *i == id)
                    .and_then(|(_, s)| seized_geom::change_length(&s, end, p));
                self.tools.active = Tool::ChangeLength { target: None };
                match new {
                    Some(s) => {
                        let label = self.i18n.tr("Change length").to_string();
                        self.commit_on_page(page, label, vec![graphics::set_shape(id, s)])
                    }
                    None => Ok(()),
                }
            }
            Tool::Round {
                fillet,
                size,
                corner: None,
            } => {
                // Any size tells whether there is a corner to pick here.
                if self.rounded(page, p, tol, how(fillet, 1e-3)).is_none() {
                    self.status = self.i18n.tr("Pick a corner").to_string();
                    return Ok(());
                }
                match size {
                    Some(s) => self.round_at(page, p, tol, how(fillet, s)),
                    None => {
                        self.tools.active = Tool::Round {
                            fillet,
                            size,
                            corner: Some(p),
                        };
                        Ok(())
                    }
                }
            }
            Tool::Round {
                fillet,
                corner: Some(c),
                ..
            } => self.set_round_size(page, c, c.distance(p), fillet),
            _ => Ok(()),
        }
    }

    /// The size of fillet or chamfer becomes `size`, for the corner picked and the next.
    fn set_round_size(
        &mut self,
        page: ObjectId,
        corner: Point,
        size: f64,
        fillet: bool,
    ) -> Result<(), String> {
        self.tools.active = Tool::Round {
            fillet,
            size: Some(size),
            corner: None,
        };
        let tol = self.canvas.tolerance_mm();
        self.round_at(page, corner, tol, how(fillet, size))
    }

    /// A number in the input box (GED-015): the difference in length (positive extends),
    /// or the radius or chamfer width. `None` when the command takes no number.
    pub(crate) fn construct_number(
        &mut self,
        page: ObjectId,
        v: f64,
    ) -> Option<Result<(), String>> {
        Some(match self.tools.active.clone() {
            Tool::ChangeLength {
                target: Some((id, end)),
            } => {
                let new = self
                    .graphics_of(page)
                    .into_iter()
                    .find(|(i, _)| *i == id)
                    .and_then(|(_, s)| seized_geom::lengthen(&s, end, v));
                self.tools.active = Tool::ChangeLength { target: None };
                match new {
                    Some(s) => {
                        let label = self.i18n.tr("Change length").to_string();
                        self.commit_on_page(page, label, vec![graphics::set_shape(id, s)])
                    }
                    None => Err("the length would be zero or less".into()),
                }
            }
            Tool::Round {
                fillet,
                corner: Some(c),
                ..
            } if v > 0.0 => self.set_round_size(page, c, v, fillet),
            Tool::Round {
                fillet,
                corner: None,
                ..
            } if v > 0.0 => {
                self.tools.active = Tool::Round {
                    fillet,
                    size: Some(v),
                    corner: None,
                };
                Ok(())
            }
            _ => return None,
        })
    }

    /// The rubber band of change length, fillet or chamfer with the cursor at `cursor`.
    pub fn construct_preview(&self, page: ObjectId, cursor: Point) -> Option<Vec<Shape>> {
        match &self.tools.active {
            Tool::ChangeLength {
                target: Some((id, end)),
            } => {
                let (_, s) = self.graphics_of(page).into_iter().find(|(i, _)| i == id)?;
                let mut v: Vec<Shape> = seized_geom::change_length(&s, *end, cursor)
                    .into_iter()
                    .collect();
                // The intersection handles, a small circle each.
                let r = self.canvas.tolerance_mm() / 2.0;
                v.extend(
                    self.length_handles(page, *id)
                        .into_iter()
                        .map(|center| Shape::Circle { center, radius: r }),
                );
                Some(v)
            }
            Tool::Round {
                fillet,
                corner: Some(c),
                ..
            } => {
                let tol = self.canvas.tolerance_mm();
                let r = self.rounded(page, *c, tol, how(*fillet, c.distance(cursor)))?;
                Some(r.shapes.into_iter().map(|(_, s)| s).collect())
            }
            _ => None,
        }
    }
}
