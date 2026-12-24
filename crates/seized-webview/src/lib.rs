//! Web pages inside a window of the program (ECU-036, ADR-0177), shown by the web view of the
//! system: WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux where it is installed
//! and the window is one of X11.
//!
//! Such a page is a window of its own on top of the program's: it has to be moved and hidden
//! along with what it stands in.

use std::path::Path;

use raw_window_handle::HasWindowHandle;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as system;

#[cfg(any(windows, target_os = "macos"))]
mod native;
#[cfg(any(windows, target_os = "macos"))]
use native as system;

#[cfg(target_os = "linux")]
pub use linux::HELPER;

/// Where a page stands in its window, in pixels from the top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// What a new page needs.
#[derive(Debug, Clone, Copy)]
pub struct Page<'a> {
    pub url: &'a str,
    pub bounds: Bounds,
    /// Pixels per point: how much larger than one to one the page is shown.
    pub scale: f32,
    /// Whether it takes clicks and keys.
    pub readonly: bool,
    /// Where the web view keeps what pages store (cookies, cache).
    pub data: &'a Path,
}

/// A web page in a window. It goes with its value.
pub struct WebView(system::WebView);

impl WebView {
    /// Shows `page` in window `parent`.
    pub fn new(parent: &impl HasWindowHandle, page: &Page) -> Result<WebView, String> {
        system::WebView::new(parent, page).map(WebView)
    }

    pub fn load(&mut self, url: &str) -> Result<(), String> {
        self.0.load(url)
    }

    pub fn set_bounds(&mut self, bounds: Bounds) -> Result<(), String> {
        self.0.set_bounds(bounds)
    }

    pub fn set_visible(&mut self, visible: bool) -> Result<(), String> {
        self.0.set_visible(visible)
    }

    /// Gives the keys back to the window: the page keeps them once it was clicked.
    pub fn release_keys(&mut self) -> Result<(), String> {
        self.0.release_keys()
    }

    /// The addresses the page asked to open in a window of their own since the last call.
    pub fn opened(&mut self) -> Vec<String> {
        self.0.opened()
    }

    /// Why the page is not shown after all, where that comes out only later.
    pub fn problem(&mut self) -> Option<String> {
        self.0.problem()
    }
}

/// Runs the page's own process, where the program was started as one, with the arguments
/// `args` after the program's name; never returns then.
pub fn run_helper(args: &[String]) {
    #[cfg(target_os = "linux")]
    if args.first().is_some_and(|a| a == HELPER) {
        std::process::exit(linux::helper(&args[1..]));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = args;
}
