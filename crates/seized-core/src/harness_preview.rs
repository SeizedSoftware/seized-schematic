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

/// A view of the 3D window kept for the preview (HDOC-073): the directions to the right and
/// up, the point in its middle and how far it reaches to the right and up of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Kept {
    pub right: [f64; 3],
    pub up: [f64; 3],
    pub middle: [f64; 3],
    pub half: [f64; 2],
}

/// The kept view, on the document.
pub const KEPT_KEY: &str = "harness_document.preview_kept_view";

impl Kept {
    pub fn text(&self) -> String {
        let all = self.right.iter().chain(&self.up).chain(&self.middle);
        let all: Vec<String> = all.chain(&self.half).map(|x| format!("{x:.6}")).collect();
        all.join(" ")
    }

    pub fn parse(text: &str) -> Option<Kept> {
        let n: Vec<f64> = text
            .split_whitespace()
            .map(|x| x.parse().ok().filter(|x: &f64| x.is_finite()))
            .collect::<Option<_>>()?;
        let three = |k: usize| [n[k], n[k + 1], n[k + 2]];
        (n.len() == 11 && n[9] > 0.0 && n[10] > 0.0).then(|| Kept {
            right: three(0),
            up: three(3),
            middle: three(6),
            half: [n[9], n[10]],
        })
    }
}

/// What a preview shows (HDOC-073).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum View {
    /// Everything.
    All(Layout),
    /// What lies within this box, that of the document's background.
    Within(Layout, [f64; 3], [f64; 3]),
    Kept(Kept),
}

impl View {
    fn project(&self, p: [f64; 3]) -> [f64; 2] {
        match self {
            View::All(l) | View::Within(l, ..) => l.project(p),
            View::Kept(k) => {
                let on =
                    |axis: &[f64; 3]| (0..3).map(|n| (p[n] - k.middle[n]) * axis[n]).sum::<f64>();
                [on(&k.right), -on(&k.up)]
            }
        }
    }

    /// The part of the projection that is shown; none: all that is drawn.
    fn frame(&self) -> Option<[[f64; 2]; 2]> {
        match self {
            View::All(_) => None,
            View::Within(l, lo, hi) => bounds((0..8).map(|k| l.project(corner(lo, hi, k)))),
            View::Kept(k) => Some([[-k.half[0], -k.half[1]], k.half]),
        }
    }
}

fn corner(lo: &[f64; 3], hi: &[f64; 3], k: usize) -> [f64; 3] {
    std::array::from_fn(|n| if k & (1 << n) == 0 { lo[n] } else { hi[n] })
}

fn bounds(points: impl Iterator<Item = [f64; 2]>) -> Option<[[f64; 2]; 2]> {
    points.fold(None, |b, p| {
        let [lo, hi] = b.unwrap_or([p, p]);
        Some([
            [lo[0].min(p[0]), lo[1].min(p[1])],
            [hi[0].max(p[0]), hi[1].max(p[1])],
        ])
    })
}

/// The part of line `a` to `b` within `frame` (Liang and Barsky); none outside it.
fn clipped([a, b]: [[f64; 2]; 2], [lo, hi]: [[f64; 2]; 2]) -> Option<[[f64; 2]; 2]> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for n in 0..2 {
        for (step, room) in [(-d[n], a[n] - lo[n]), (d[n], hi[n] - a[n])] {
            if step == 0.0 {
                if room < 0.0 {
                    return None;
                }
            } else if step < 0.0 {
                from = from.max(room / step);
            } else {
                to = to.min(room / step);
            }
        }
    }
    let at = |t: f64| [a[0] + d[0] * t, a[1] + d[1] * t];
    (from <= to).then(|| [at(from), at(to)])
}

/// The 12 edges of each box (`min`, `max`) in `view`, scaled into the unit square (right
/// and down, aspect kept, centred).
pub fn lines(boxes: &[([f64; 3], [f64; 3])], view: &View) -> Vec<[[f64; 2]; 2]> {
    let mut out = Vec::new();
    for (lo, hi) in boxes {
        for a in 0..8usize {
            for bit in [1, 2, 4] {
                if a & bit == 0 {
                    out.push([a, a | bit].map(|k| view.project(corner(lo, hi, k))));
                }
            }
        }
    }
    if let Some(frame) = view.frame() {
        out = out.into_iter().filter_map(|l| clipped(l, frame)).collect();
    }
    let Some([lo, hi]) = view
        .frame()
        .or_else(|| bounds(out.iter().flatten().copied()))
    else {
        return out;
    };
    let size = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-9);
    let pad = [0, 1].map(|n| (size - (hi[n] - lo[n])) / 2.0);
    for p in out.iter_mut().flatten() {
        *p = [0, 1].map(|n| (p[n] - lo[n] + pad[n]) / size);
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
        let top = lines(&b, &View::All(Layout::Top));
        let front = lines(&b, &View::All(Layout::Front));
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
        assert!(lines(&[], &View::All(Layout::Top)).is_empty());
    }

    #[test]
    fn a_kept_view_and_the_background_cut_what_lies_outside() {
        // HDOC-073: two boxes side by side, one of them in the view.
        let b = [
            ([0.0; 3], [10.0, 10.0, 10.0]),
            ([100.0, 0.0, 0.0], [110.0, 10.0, 10.0]),
        ];
        let kept = Kept {
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            middle: [5.0, 5.0, 0.0],
            half: [10.0, 10.0],
        };
        assert_eq!(Kept::parse(&kept.text()), Some(kept));
        assert_eq!(Kept::parse("1 2 3"), None);
        let one = lines(&b, &View::Kept(kept));
        assert_eq!(one.len(), 12);
        // The box takes the middle half of the view.
        let xs = one.iter().flatten().map(|p| p[0]);
        assert_eq!(xs.clone().fold(f64::MAX, f64::min), 0.25);
        assert_eq!(xs.fold(f64::MIN, f64::max), 0.75);
        // The background's lower half cuts the first box through.
        let half = View::Within(Layout::Top, [0.0; 3], [10.0, 5.0, 0.0]);
        let ls = lines(&b, &half);
        assert!(!ls.is_empty());
        for p in ls.iter().flatten() {
            assert!((0.25..=0.75).contains(&p[1]), "{p:?}");
        }
    }
}
