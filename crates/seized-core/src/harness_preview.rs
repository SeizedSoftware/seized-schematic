//! Document previews drawn from their contents (T10.33; spec HPRJ-017, HPRJ-097): a 3D
//! document without a preview image of its own shows its parts' boxes in the view the
//! project's preview layout setting names.

/// The view a document preview is drawn in (HPRJ-097).
pub const LAYOUT_SETTING: &str = "project.harness_preview_layout";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Isometric,
    Top,
    Front,
    Left,
}

impl Layout {
    pub const ALL: [Layout; 4] = [Layout::Isometric, Layout::Top, Layout::Front, Layout::Left];

    pub fn key(self) -> &'static str {
        match self {
            Layout::Isometric => "isometric",
            Layout::Top => "top",
            Layout::Front => "front",
            Layout::Left => "left",
        }
    }

    /// The layout of a setting value; an unknown value is the default, isometric.
    pub fn of(key: &str) -> Layout {
        Self::ALL
            .into_iter()
            .find(|l| l.key() == key)
            .unwrap_or(Layout::Isometric)
    }

    /// Point `p` in this view: right and down on the screen.
    fn project(self, [x, y, z]: [f64; 3]) -> [f64; 2] {
        match self {
            Layout::Top => [x, -y],
            Layout::Front => [x, -z],
            Layout::Left => [-y, -z],
            Layout::Isometric => {
                let (s, c) = std::f64::consts::FRAC_PI_6.sin_cos();
                [(x - y) * c, (x + y) * s - z]
            }
        }
    }
}

/// The 12 edges of each box (`min`, `max`) in `layout`, scaled into the unit square (right
/// and down, aspect kept, centred).
pub fn lines(boxes: &[([f64; 3], [f64; 3])], layout: Layout) -> Vec<[[f64; 2]; 2]> {
    let mut out = Vec::new();
    for (lo, hi) in boxes {
        let corner = |k: usize| {
            [
                if k & 1 == 0 { lo[0] } else { hi[0] },
                if k & 2 == 0 { lo[1] } else { hi[1] },
                if k & 4 == 0 { lo[2] } else { hi[2] },
            ]
        };
        for a in 0..8usize {
            for bit in [1, 2, 4] {
                if a & bit == 0 {
                    out.push([layout.project(corner(a)), layout.project(corner(a | bit))]);
                }
            }
        }
    }
    let points = || out.iter().flatten();
    let (Some(min_x), Some(max_x), Some(min_y), Some(max_y)) = (
        points().map(|p| p[0]).reduce(f64::min),
        points().map(|p| p[0]).reduce(f64::max),
        points().map(|p| p[1]).reduce(f64::min),
        points().map(|p| p[1]).reduce(f64::max),
    ) else {
        return out;
    };
    let size = (max_x - min_x).max(max_y - min_y).max(1e-9);
    let (dx, dy) = (
        (size - (max_x - min_x)) / 2.0,
        (size - (max_y - min_y)) / 2.0,
    );
    for p in out.iter_mut().flatten() {
        *p = [(p[0] - min_x + dx) / size, (p[1] - min_y + dy) / size];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_changes_the_drawing() {
        // HPRJ-097: a flat, long box seen from the top and from the front.
        let b = [([0.0, 0.0, 0.0], [100.0, 50.0, 10.0])];
        let top = lines(&b, Layout::Top);
        let front = lines(&b, Layout::Front);
        assert_eq!(top.len(), 12);
        assert_ne!(top, front);
        // Everything fits the unit square.
        for p in top.iter().chain(&front).flatten() {
            assert!(
                (0.0..=1.0).contains(&p[0]) && (0.0..=1.0).contains(&p[1]),
                "{p:?}"
            );
        }
        // From the top the box is half as deep as wide; from the front a tenth as high.
        let height = |ls: &[[[f64; 2]; 2]]| {
            let ys = ls.iter().flatten().map(|p| p[1]);
            ys.clone().fold(f64::MIN, f64::max) - ys.fold(f64::MAX, f64::min)
        };
        assert!((height(&top) - 0.5).abs() < 1e-9);
        assert!((height(&front) - 0.1).abs() < 1e-9);
        assert_eq!(Layout::of("front"), Layout::Front);
        assert_eq!(Layout::of("nonsense"), Layout::Isometric);
        assert!(lines(&[], Layout::Top).is_empty());
    }
}
