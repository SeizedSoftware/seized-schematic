//! Making dimensions in the editor (T2.19; spec GED-062..065): the picks of each kind, the
//! rubber band, and midpoints with Ctrl.

use seized_core::object::ObjectId;
use seized_geom::{Chain, Dim, DimKind, Point, Shape, pt};

use crate::state::AppState;
use crate::tools::Tool;

/// A dimension being made.
#[derive(Debug, Clone, PartialEq)]
pub struct DimTool {
    pub kind: DimKind,
    pub chain: Chain,
    /// Points picked so far (the vertex and start of an angular dimension; the centre of a
    /// radius dimension).
    pub points: Vec<Point>,
    /// Radius dimensions: the radius of the circle or arc picked.
    pub radius: f64,
    /// Chains: the dimension made so far, growing by each further point (GED-063).
    pub made: Option<(ObjectId, Dim)>,
    /// Ctrl: the first of two points whose middle is measured (GED-065).
    pub mid: Option<Point>,
}

impl DimTool {
    pub fn new(kind: DimKind, chain: Chain) -> Self {
        DimTool {
            kind,
            chain,
            points: Vec::new(),
            radius: 0.0,
            made: None,
            mid: None,
        }
    }

    /// English name for the status bar.
    pub fn label(&self) -> &'static str {
        match (self.kind, self.chain) {
            (_, Chain::Continued) => "Continued dimension",
            (_, Chain::Incremental) => "Incremental dimension",
            (_, Chain::Baseline) => "Baseline dimension",
            (DimKind::Linear, _) => "Linear dimension",
            (DimKind::Aligned, _) => "Aligned dimension",
            (DimKind::Angular, _) => "Angular dimension",
            (DimKind::Radius, _) => "Radius dimension",
        }
    }

    pub fn prompt(&self) -> &'static str {
        if self.mid.is_some() {
            return "Pick the second point; their middle is measured";
        }
        if self.made.is_some() {
            return "Pick the next point";
        }
        match (self.kind, self.points.len()) {
            (DimKind::Radius, 0) => "Pick a circle or an arc",
            (DimKind::Radius, _) => "Pick the end of the dimension line",
            (DimKind::Angular, 0) => "Pick the vertex of the angle",
            (DimKind::Angular, 1) => "Pick the start of the angle",
            (DimKind::Angular, _) => "Pick the end of the angle, counter-clockwise",
            (_, 0) => "Pick the start point; Ctrl picks the middle of two points",
            (_, 1) => "Pick the end point; Ctrl picks the middle of two points",
            _ => "Pick where the dimension line goes",
        }
    }

    pub fn in_progress(&self) -> bool {
        !self.points.is_empty() || self.made.is_some() || self.mid.is_some()
    }

    /// The dimension the picks so far and `cursor` make, if they make one.
    pub fn dim_at(&self, cursor: Point) -> Option<Dim> {
        if let Some((_, d)) = &self.made {
            let mut d = d.clone();
            d.points.push(cursor);
            return Some(d);
        }
        let base = |points: Vec<Point>, angle, offset, radius| Dim {
            kind: self.kind,
            chain: self.chain,
            points,
            angle,
            offset,
            radius,
            value_at: None,
        };
        match (self.kind, &self.points[..]) {
            (DimKind::Radius, [c]) => Some(base(vec![*c, cursor], 0.0, 0.0, self.radius)),
            (DimKind::Angular, [v, s]) => {
                Some(base(vec![*v, *s, cursor], 0.0, v.distance(*s), 0.0))
            }
            (DimKind::Linear | DimKind::Aligned, [a, b]) => {
                let angle = match self.kind {
                    DimKind::Aligned => (*b - *a).angle(),
                    // Linear: horizontal when the cursor lies above or below the points
                    // rather than beside them, else vertical.
                    _ => {
                        let outside = |v: f64, lo: f64, hi: f64| {
                            (lo.min(hi) - v).max(v - lo.max(hi)).max(0.0)
                        };
                        let dx = outside(cursor.x, a.x, b.x);
                        let dy = outside(cursor.y, a.y, b.y);
                        if dy >= dx { 0.0 } else { 90.0 }
                    }
                };
                let u = Point::ORIGIN.polar(1.0, angle);
                let n = pt(-u.y, u.x);
                Some(base(vec![*a, *b], angle, (cursor - *a).dot(n), 0.0))
            }
            _ => None,
        }
    }

    /// The auxiliary line to `cursor` from the first of two points whose middle is measured
    /// (GED-065): drawn in a colour of its own, so that it is not taken for the dimension.
    pub fn middle_line(&self, cursor: Point) -> Option<Shape> {
        self.mid.map(|a| Shape::Line { a, b: cursor })
    }

    /// The rubber band with the cursor at `cursor`.
    pub fn preview(&self, cursor: Point) -> Vec<Shape> {
        if let Some(d) = self.dim_at(cursor) {
            return vec![Shape::Dimension(d)];
        }
        match self.points[..] {
            [a] => vec![Shape::Line { a, b: cursor }],
            [v, s, ..] => vec![Shape::Line { a: v, b: s }],
            _ => Vec::new(),
        }
    }
}

impl AppState {
    /// A click of a dimension command (GED-062..065).
    pub(crate) fn dimension_pick(
        &mut self,
        page: ObjectId,
        p: Point,
        tol: f64,
        ctrl: bool,
    ) -> Result<(), String> {
        let Tool::Dimension(mut t) = self.tools.active.clone() else {
            return Ok(());
        };
        // GED-065: with Ctrl two picks, and their middle is the point (not for radius).
        let p = if ctrl && t.kind != DimKind::Radius {
            match t.mid.take() {
                None => {
                    t.mid = Some(p);
                    self.tools.active = Tool::Dimension(t);
                    return Ok(());
                }
                Some(first) => first.mid(p),
            }
        } else {
            t.mid = None;
            p
        };
        if let Some((id, mut d)) = t.made.take() {
            d.points.push(p);
            let change = seized_core::graphics::set_shape(id, Shape::Dimension(d.clone()));
            t.made = Some((id, d));
            self.tools.active = Tool::Dimension(t);
            let label = self.i18n.tr("Dimension").to_string();
            return self.commit_on_page(page, label, vec![change]);
        }
        if t.kind == DimKind::Radius && t.points.is_empty() {
            // The circle or arc under the click.
            let hit = self.page_content(page).and_then(|c| {
                c.items.iter().rev().find_map(|it| match &it.shape {
                    Shape::Circle { center, radius } if it.shape.nearest(p).0 <= tol => {
                        Some((*center, *radius))
                    }
                    Shape::Arc(s) if it.shape.nearest(p).0 <= tol => Some((s.center, s.radius)),
                    _ => None,
                })
            });
            match hit {
                Some((c, r)) => {
                    t.points = vec![c];
                    t.radius = r;
                }
                None => self.status = self.i18n.tr("Pick a circle or an arc").to_string(),
            }
            self.tools.active = Tool::Dimension(t);
            return Ok(());
        }
        let needed = match t.kind {
            DimKind::Radius => 1,
            _ => 2,
        };
        if t.points.len() < needed {
            if t.points.last().is_none_or(|last| !last.approx_eq(p)) {
                t.points.push(p);
            }
            self.tools.active = Tool::Dimension(t);
            return Ok(());
        }
        let Some(dim) = t.dim_at(p) else {
            return Ok(());
        };
        let (id, mut change) =
            seized_core::dimension::new_dimension(page, dim.clone(), &self.settings);
        // GED-065: in a model view the true length counts, not the one on paper.
        if let seized_core::command::Change::Insert(o) = &mut change
            && let Some(s) = self.session()
            && let Some(n) = seized_core::model_view::scale_at(&s.doc, page, &dim.points)
        {
            let factor = seized_core::dimension::VALUE_FACTOR_KEY;
            o.props
                .insert_raw(factor, 0, seized_core::value::Value::Dec(n));
        }
        // HDOC-072: nailboards and cable drawings have a look of their own for these.
        if let seized_core::command::Change::Insert(o) = &mut change
            && let Some(s) = self.session()
            && seized_core::harness_board::document_of_page(&s.doc, page).is_some()
        {
            for (k, v) in seized_core::harness_project_prefs::dimension_look(&self.settings) {
                o.props.insert_raw(k, 0, v);
            }
        }
        let label = self.i18n.tr("Dimension").to_string();
        self.commit_on_page(page, label, vec![change])?;
        // Chains go on from this dimension; the others start over (repeat until cancelled).
        self.tools.active = Tool::Dimension(if t.chain == Chain::Single {
            DimTool::new(t.kind, t.chain)
        } else {
            DimTool {
                points: Vec::new(),
                made: Some((id, dim)),
                ..t
            }
        });
        Ok(())
    }
}
