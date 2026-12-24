//! Web pages inside the window (ECU-036, ADR-0177): what draws a page says where it stands, and
//! the application keeps the system's web views on those places. They lie over everything the
//! program draws, so a page hides while something of the program's covers it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use eframe::egui;
use seized_webview::{Bounds, WebView};

use crate::i18n::I18n;

/// How often a page's own wishes are asked for.
const LISTEN: Duration = Duration::from_millis(250);

/// A page drawn in this frame.
#[derive(Debug, Clone, PartialEq)]
struct Wanted {
    id: egui::Id,
    url: String,
    /// The part of its place that is seen.
    rect: egui::Rect,
    readonly: bool,
    covered: bool,
}

fn wanted_id() -> egui::Id {
    egui::Id::unique("web_pages_wanted")
}

fn problem_id() -> egui::Id {
    egui::Id::unique("web_pages_problem")
}

/// The address `url` shows in a page: of the web, or a file. None for others, such as
/// `javascript:`.
pub(crate) fn address(url: &str) -> Option<String> {
    let url = url.trim();
    let starts = |p: &str| {
        url.get(..p.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(p))
    };
    if starts("www.") {
        return Some(format!("https://{url}"));
    }
    ["https://", "http://", "file://"]
        .into_iter()
        .any(starts)
        .then(|| url.to_string())
}

/// Whether something of the program's lies over `rect` of the layer drawn in.
fn covered(ui: &egui::Ui, rect: egui::Rect) -> bool {
    let ctx = ui.ctx();
    let own = ui.layer_id();
    let layers = ctx.memory(|m| m.areas().visible_layer_ids());
    layers.into_iter().filter(|l| *l != own).any(|l| {
        let Some(over) = ctx.memory(|m| m.area_rect(l.id)) else {
            return false;
        };
        let shared = over.intersect(rect);
        shared.is_positive()
            && (l.order > own.order
                || l.order == own.order && ctx.layer_id_at(shared.center()) != Some(own))
    })
}

/// Shows the page at `url` in a place of `size`. The program itself draws there a link that
/// opens the page in the browser, seen when the page is not, and why it is not. True when it
/// was clicked.
pub(crate) fn show(
    ui: &mut egui::Ui,
    i: &I18n,
    url: &str,
    size: egui::Vec2,
    readonly: bool,
) -> bool {
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::hover());
    let problem = ui.data(|d| d.get_temp::<String>(problem_id()));
    ui.painter().rect_stroke(
        rect,
        0.0,
        ui.visuals().widgets.noninteractive.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(ui.spacing().item_spacing.x);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child.shrink_clip_rect(rect);
    let clicked = child.add_enabled(!readonly, egui::Link::new(url)).clicked();
    if let Some(p) = problem {
        child.weak(i.tr(&p));
    }
    let seen = rect.intersect(ui.clip_rect());
    // Another window has a surface of its own, which the application does not reach.
    if let Some(url) = address(url)
        && seen.is_positive()
        && ui.ctx().viewport_id() == egui::ViewportId::ROOT
    {
        let w = Wanted {
            id: r.id,
            url,
            rect: seen.shrink(1.0),
            readonly,
            covered: covered(ui, seen),
        };
        ui.data_mut(|d| {
            d.get_temp_mut_or_default::<Vec<Wanted>>(wanted_id())
                .push(w);
        });
    }
    clicked
}

struct Shown {
    view: WebView,
    url: String,
    readonly: bool,
    bounds: Bounds,
    visible: bool,
}

/// The web views of the window.
#[derive(Default)]
pub(crate) struct WebPages {
    shown: HashMap<egui::Id, Shown>,
    /// Why there are none; asked again once no page is drawn.
    failed: bool,
}

fn bounds(rect: egui::Rect, scale: f32) -> Bounds {
    let px = |v: f32| (v * scale).round() as i32;
    let (x, y) = (px(rect.min.x), px(rect.min.y));
    Bounds {
        x,
        y,
        width: (px(rect.max.x) - x).max(1).cast_unsigned(),
        height: (px(rect.max.y) - y).max(1).cast_unsigned(),
    }
}

impl WebPages {
    /// Brings the web views in line with the pages drawn in this frame. Gives the addresses
    /// they want opened in the browser.
    pub(crate) fn follow(
        &mut self,
        ctx: &egui::Context,
        frame: &eframe::Frame,
        data: impl FnOnce() -> PathBuf,
    ) -> Vec<String> {
        let wanted: Vec<Wanted> = ctx
            .data_mut(|d| d.remove_temp(wanted_id()))
            .unwrap_or_default();
        self.shown
            .retain(|id, _| wanted.iter().any(|w| w.id == *id));
        if wanted.is_empty() {
            if std::mem::take(&mut self.failed) {
                ctx.data_mut(|d| d.remove::<String>(problem_id()));
            }
            return Vec::new();
        }
        if self.failed {
            return Vec::new();
        }
        // The program hears only of the clicks beside the pages.
        let release = ctx.input(|i| i.pointer.any_pressed());
        let data = data();
        let mut opened = Vec::new();
        for w in wanted {
            if let Err(e) = self.place(&w, ctx.pixels_per_point(), frame, &data, release) {
                self.fail(ctx, e);
                return opened;
            }
            if let Some(s) = self.shown.get_mut(&w.id) {
                opened.extend(s.view.opened().iter().filter_map(|u| address(u)));
                if let Some(e) = s.view.problem() {
                    self.fail(ctx, e);
                    return opened;
                }
            }
        }
        ctx.request_repaint_after(LISTEN);
        opened
    }

    fn fail(&mut self, ctx: &egui::Context, why: String) {
        self.shown.clear();
        self.failed = true;
        ctx.data_mut(|d| d.insert_temp(problem_id(), why));
        ctx.request_repaint();
    }

    fn place(
        &mut self,
        w: &Wanted,
        scale: f32,
        frame: &eframe::Frame,
        data: &std::path::Path,
        release: bool,
    ) -> Result<(), String> {
        let bounds = bounds(w.rect, scale);
        // Whether it takes clicks is settled when a view is made.
        self.shown
            .retain(|id, s| *id != w.id || s.readonly == w.readonly);
        let s = match self.shown.entry(w.id) {
            std::collections::hash_map::Entry::Occupied(s) => s.into_mut(),
            std::collections::hash_map::Entry::Vacant(v) => {
                // Not under a menu: it would come up over it.
                if w.covered {
                    return Ok(());
                }
                let page = seized_webview::Page {
                    url: &w.url,
                    bounds,
                    scale,
                    readonly: w.readonly,
                    data,
                };
                v.insert(Shown {
                    view: WebView::new(frame, &page)?,
                    url: w.url.clone(),
                    readonly: w.readonly,
                    bounds,
                    visible: true,
                })
            }
        };
        if s.url != w.url {
            s.view.load(&w.url)?;
            s.url.clone_from(&w.url);
        }
        if s.bounds != bounds {
            s.view.set_bounds(bounds)?;
            s.bounds = bounds;
        }
        if s.visible == w.covered {
            s.view.set_visible(!w.covered)?;
            s.visible = !w.covered;
        }
        if release {
            s.view.release_keys()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;

    #[test]
    fn only_addresses_of_pages_are_shown() {
        assert_eq!(address(" www.x.org ").as_deref(), Some("https://www.x.org"));
        assert_eq!(address("HTTP://x").as_deref(), Some("HTTP://x"));
        assert_eq!(address("file:///a.html").as_deref(), Some("file:///a.html"));
        assert_eq!(address("javascript:alert(1)"), None);
    }

    #[test]
    fn a_page_says_where_it_stands_and_hides_under_a_window() {
        // ECU-036.
        let mut h = Harness::builder()
            .with_size(egui::vec2(600.0, 400.0))
            .build_ui_state(
                |ui: &mut egui::Ui, (over, seen): &mut (bool, Vec<Wanted>)| {
                    show(
                        ui,
                        &I18n::new("en"),
                        "https://example.com",
                        egui::vec2(300.0, 200.0),
                        true,
                    );
                    if *over {
                        egui::Window::new("Over")
                            .id(egui::Id::unique("over"))
                            .fixed_pos([100.0, 100.0])
                            .show(ui.ctx(), |ui| ui.label("x"));
                    }
                    *seen = ui.data_mut(|d| d.remove_temp(wanted_id())).unwrap();
                },
                (false, Vec::new()),
            );
        h.run();
        h.get_by_label("https://example.com");
        let [w] = &h.state().1[..] else {
            panic!("one page: {:?}", h.state().1);
        };
        assert!(w.readonly && !w.covered);
        assert_eq!(w.rect.size(), egui::vec2(298.0, 198.0));
        h.state_mut().0 = true;
        h.run();
        assert!(h.state().1[0].covered, "the window lies over it");
    }

    #[test]
    fn a_page_that_cannot_be_shown_says_why() {
        let mut h = Harness::builder().build_ui_state(
            |ui: &mut egui::Ui, pages: &mut WebPages| {
                show(
                    ui,
                    &I18n::new("en"),
                    "https://example.com",
                    egui::vec2(300.0, 200.0),
                    false,
                );
                let frame = eframe::Frame::_new_kittest();
                pages.follow(ui.ctx(), &frame, || PathBuf::from("/unused"));
            },
            WebPages::default(),
        );
        h.run();
        assert!(h.state().failed);
        assert!(h.state().shown.is_empty());
        assert!(
            h.ctx.data(|d| d.get_temp::<String>(problem_id())).is_some(),
            "and it is shown in its place"
        );
    }
}
