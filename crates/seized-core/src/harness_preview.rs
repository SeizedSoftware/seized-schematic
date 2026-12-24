//! Document previews drawn from their contents (T10.33; spec HPRJ-017, HPRJ-097): a 3D
//! document without a preview image of its own is shown in the view the project's preview
//! layout setting names.

use seized_geom::view3d::{Camera, View as Angles, Viewpoint, basis, v3};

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

    fn viewpoint(self) -> Viewpoint {
        match self {
            Layout::Isometric => Viewpoint::SouthWest,
            Layout::Top => Viewpoint::Top,
            Layout::Front => Viewpoint::Front,
            Layout::Left => Viewpoint::Left,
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

/// Two corners of a box.
pub type Bounds = ([f64; 3], [f64; 3]);

impl View {
    /// The camera showing it in a picture of `size` pixels; `all` is the box around everything
    /// the document shows. None for an empty document that has no view of its own.
    pub fn camera(&self, all: Option<Bounds>, size: (f64, f64)) -> Option<Camera> {
        let (layout, (lo, hi)) = match self {
            View::All(l) => (*l, all?),
            View::Within(l, lo, hi) => (*l, (*lo, *hi)),
            View::Kept(k) => return Some(k.camera(size)),
        };
        let mut c = Camera {
            view: layout.viewpoint().view(),
            ..Camera::default()
        };
        c.fit(v3(lo[0], lo[1], lo[2]), v3(hi[0], hi[1], hi[2]), size);
        Some(c)
    }
}

impl Kept {
    fn camera(&self, size: (f64, f64)) -> Camera {
        let [right, up, middle] = [self.right, self.up, self.middle].map(|a| v3(a[0], a[1], a[2]));
        let eye = right.cross(up);
        let mut view = Angles {
            azimuth: if eye.x.hypot(eye.y) < 1e-6 {
                0.0
            } else {
                eye.y.atan2(eye.x).to_degrees()
            },
            elevation: eye.z.clamp(-1.0, 1.0).asin().to_degrees(),
            roll: 0.0,
        };
        // How far the horizontal of these angles is turned to the kept one.
        let (level, above, _) = basis(view);
        view.roll = right.dot(above).atan2(right.dot(level)).to_degrees();
        Camera {
            target: middle,
            view,
            scale: (2.0 * self.half[0] / size.0).max(2.0 * self.half[1] / size.1),
            y_up: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f64, f64) = (200.0, 100.0);

    #[test]
    fn the_layout_and_the_background_choose_the_camera() {
        // HPRJ-097: a flat, long box seen from the top and from the front.
        let all = Some(([0.0; 3], [100.0, 50.0, 10.0]));
        let of = |v: View| v.camera(all, SIZE).unwrap();
        let top = of(View::All(Layout::Top));
        let front = of(View::All(Layout::Front));
        assert_eq!(top.view, Viewpoint::Top.view());
        assert_eq!(front.view, Viewpoint::Front.view());
        assert!((top.target - v3(50.0, 25.0, 5.0)).length() < 1e-9);
        // HDOC-073: the background alone fills the picture, whatever lies outside.
        let part = of(View::Within(Layout::Top, [0.0; 3], [10.0, 5.0, 1.0]));
        assert!(part.scale < top.scale / 5.0);
        assert!(View::All(Layout::Top).camera(None, SIZE).is_none());
        assert_eq!(Layout::of("front"), Layout::Front);
        assert_eq!(Layout::of("nonsense"), Layout::Isometric);
    }

    #[test]
    fn a_kept_view_is_seen_again_as_it_was() {
        // HDOC-073: also with the second axis up, whose angles are about another one.
        for y_up in [false, true] {
            for (azimuth, elevation, roll) in
                [(-90.0, 90.0, 0.0), (-135.0, 35.0, 0.0), (20.0, -40.0, 70.0)]
            {
                let was = Camera {
                    target: v3(1.0, 2.0, 3.0),
                    view: Angles {
                        azimuth,
                        elevation,
                        roll,
                    },
                    scale: 0.5,
                    y_up,
                };
                let (right, up, _) = was.basis();
                let kept = Kept {
                    right: [right.x, right.y, right.z],
                    up: [up.x, up.y, up.z],
                    middle: [1.0, 2.0, 3.0],
                    half: [50.0, 25.0],
                };
                let kept = Kept::parse(&kept.text()).unwrap();
                let now = View::Kept(kept).camera(None, SIZE).unwrap();
                let (r, u, _) = now.basis();
                assert!((r - right).length() < 1e-4 && (u - up).length() < 1e-4);
                assert_eq!((now.target, now.scale), (was.target, was.scale));
            }
        }
        assert_eq!(Kept::parse("1 2 3"), None);
    }
}
