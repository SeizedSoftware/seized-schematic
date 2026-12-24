//! WebView2 and WKWebView, through `wry`.

use std::cell::RefCell;
use std::rc::Rc;

use raw_window_handle::HasWindowHandle;
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::{NewWindowResponse, PermissionResponse, Rect, WebContext, WebViewBuilder};

use crate::{Bounds, Page};

/// Run in each page and frame before its own scripts, it keeps clicks and keys from them.
const READONLY: &str = "for (const e of ['click', 'auxclick', 'dblclick', 'mousedown', 'mouseup', \
    'pointerdown', 'pointerup', 'contextmenu', 'keydown', 'keypress', 'keyup', 'beforeinput', \
    'submit', 'dragstart', 'drop'])
  window.addEventListener(e, (x) => { x.preventDefault(); x.stopImmediatePropagation(); }, true);";

pub(crate) struct WebView {
    view: wry::WebView,
    opened: Rc<RefCell<Vec<String>>>,
    // After the view, which uses it.
    _context: WebContext,
}

fn rect(b: Bounds) -> Rect {
    Rect {
        position: PhysicalPosition::new(b.x, b.y).into(),
        size: PhysicalSize::new(b.width, b.height).into(),
    }
}

impl WebView {
    pub(crate) fn new(parent: &impl HasWindowHandle, page: &Page) -> Result<WebView, String> {
        // By default WebView2 writes beside the program, where users may not.
        let mut context = WebContext::new(Some(page.data.to_path_buf()));
        let opened = Rc::new(RefCell::new(Vec::new()));
        let asked = opened.clone();
        let mut builder = WebViewBuilder::new_with_web_context(&mut context)
            .with_url(page.url)
            .with_bounds(rect(page.bounds))
            .with_focused(false)
            // A page of a form has no business with the camera or the place.
            .with_permission_handler(|_| PermissionResponse::Deny)
            .with_new_window_req_handler(move |url, _| {
                asked.borrow_mut().push(url);
                NewWindowResponse::Deny
            });
        if page.readonly {
            builder = builder.with_initialization_script_for_main_only(READONLY, false);
        }
        let view = builder.build_as_child(parent).map_err(|e| e.to_string())?;
        Ok(WebView {
            view,
            opened,
            _context: context,
        })
    }

    pub(crate) fn load(&mut self, url: &str) -> Result<(), String> {
        self.view.load_url(url).map_err(|e| e.to_string())
    }

    pub(crate) fn set_bounds(&mut self, b: Bounds) -> Result<(), String> {
        self.view.set_bounds(rect(b)).map_err(|e| e.to_string())
    }

    pub(crate) fn set_visible(&mut self, visible: bool) -> Result<(), String> {
        self.view.set_visible(visible).map_err(|e| e.to_string())
    }

    pub(crate) fn release_keys(&mut self) -> Result<(), String> {
        self.view.focus_parent().map_err(|e| e.to_string())
    }

    pub(crate) fn opened(&mut self) -> Vec<String> {
        std::mem::take(&mut *self.opened.borrow_mut())
    }

    pub(crate) fn problem(&mut self) -> Option<String> {
        None
    }
}
