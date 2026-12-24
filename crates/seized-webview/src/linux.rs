//! WebKitGTK in a process of its own, its window put into the program's.
//!
//! GTK wants a thread with its own loop and changes the locale of the whole process, and a
//! program linked to WebKitGTK does not start where that is missing. So the program starts
//! itself a second time as [`HELPER`]: that process loads the libraries at run time, takes
//! commands as lines on its standard input and says on its output `open <address>` or
//! `error <text>`. It ends with its input.

use std::cell::OnceCell;
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_uint, c_ulong, c_void};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::ptr::null_mut;
use std::sync::mpsc;

use libloading::Library;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::{Bounds, Page};

/// The option that makes the program the process of a web page.
pub const HELPER: &str = "--web-view";

pub(crate) struct WebView {
    child: Child,
    commands: ChildStdin,
    /// `open <address>` and `error <text>`.
    said: mpsc::Receiver<String>,
    opened: Vec<String>,
    problem: Option<String>,
}

impl WebView {
    pub(crate) fn new(parent: &impl HasWindowHandle, page: &Page) -> Result<WebView, String> {
        let window = match parent.window_handle().map_err(|e| e.to_string())?.as_raw() {
            RawWindowHandle::Xlib(w) => w.window,
            RawWindowHandle::Xcb(w) => w.window.get().into(),
            _ => return Err("Web pages are shown in the window under X11 only".into()),
        };
        let program = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut child = Command::new(program)
            .args([HELPER, &window.to_string(), &page.scale.to_string()])
            .arg(if page.readonly { "readonly" } else { "open" })
            .env("GDK_BACKEND", "x11")
            // The program says how large the page is shown, in pixels.
            .env("GDK_SCALE", "1")
            .env("XDG_DATA_HOME", page.data)
            .env("XDG_CACHE_HOME", page.data)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let (Some(commands), Some(out)) = (child.stdin.take(), child.stdout.take()) else {
            return Err("The web page's process has no input".into());
        };
        let (tx, said) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    return;
                }
            }
        });
        let mut v = WebView {
            child,
            commands,
            said,
            opened: Vec::new(),
            problem: None,
        };
        v.set_bounds(page.bounds)?;
        v.load(page.url)?;
        v.set_visible(true)?;
        Ok(v)
    }

    fn send(&mut self, command: &str) -> Result<(), String> {
        // One that ended says why on its output; see `problem`.
        let _ = writeln!(self.commands, "{command}");
        Ok(())
    }

    pub(crate) fn load(&mut self, url: &str) -> Result<(), String> {
        self.send(&format!("load {}", url.replace(['\n', '\r'], "")))
    }

    pub(crate) fn set_bounds(&mut self, b: Bounds) -> Result<(), String> {
        self.send(&format!("bounds {} {} {} {}", b.x, b.y, b.width, b.height))
    }

    pub(crate) fn set_visible(&mut self, visible: bool) -> Result<(), String> {
        self.send(if visible { "show" } else { "hide" })
    }

    pub(crate) fn release_keys(&mut self) -> Result<(), String> {
        self.send("release")
    }

    fn listen(&mut self) {
        loop {
            match self.said.try_recv() {
                Ok(l) => {
                    if let Some(url) = l.strip_prefix("open ") {
                        self.opened.push(url.to_string());
                    } else if let Some(e) = l.strip_prefix("error ") {
                        self.problem = Some(e.to_string());
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if self.problem.is_none() {
                        self.problem = Some("The web page's process ended".into());
                    }
                    return;
                }
            }
        }
    }

    pub(crate) fn opened(&mut self) -> Vec<String> {
        self.listen();
        std::mem::take(&mut self.opened)
    }

    pub(crate) fn problem(&mut self) -> Option<String> {
        self.listen();
        self.problem.clone()
    }
}

impl Drop for WebView {
    fn drop(&mut self) {
        // Its window goes with it at once; it has nothing to save.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

type Object = *mut c_void;
type Callback = unsafe extern "C" fn();

/// Declares the functions of the system's libraries this module calls.
macro_rules! functions {
    ($([$library:ident] $($name:ident($($arg:ty),*) $(-> $ret:ty)?;)*)*) => {
        #[allow(non_snake_case)]
        struct Functions {
            $($($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*)*
        }

        impl Functions {
            /// # Safety
            /// The libraries must be the ones the signatures are from.
            unsafe fn load(l: &'static Libraries) -> Result<Functions, String> {
                Ok(Functions {
                    $($($name: unsafe {
                        *l.$library
                            .get(concat!(stringify!($name), "\0").as_bytes())
                            .map_err(|e| e.to_string())?
                    },)*)*
                })
            }
        }
    };
}

struct Libraries {
    webkit: Library,
    gtk: Library,
    gdk: Library,
    gobject: Library,
    glib: Library,
    x11: Library,
}

functions! {
    [webkit]
        webkit_web_view_new() -> Object;
        webkit_web_view_load_uri(Object, *const c_char);
        webkit_web_view_set_zoom_level(Object, c_double);
        webkit_navigation_action_get_request(Object) -> Object;
        webkit_uri_request_get_uri(Object) -> *const c_char;
    [gtk]
        gtk_init_check(*mut c_int, *mut c_void) -> c_int;
        gtk_window_new(c_int) -> Object;
        gtk_window_move(Object, c_int, c_int);
        gtk_window_resize(Object, c_int, c_int);
        gtk_container_add(Object, Object);
        gtk_widget_realize(Object);
        gtk_widget_get_window(Object) -> Object;
        gtk_widget_show(Object);
        gtk_widget_hide(Object);
        gtk_widget_set_sensitive(Object, c_int);
        gtk_main();
        gtk_main_quit();
    [gdk]
        gdk_x11_window_get_xid(Object) -> c_ulong;
        gdk_x11_get_default_xdisplay() -> Object;
    [gobject]
        g_signal_connect_data(Object, *const c_char, Callback, Object, Object, c_int) -> c_ulong;
    [glib]
        g_idle_add(unsafe extern "C" fn(Object) -> c_int, Object) -> c_uint;
    [x11]
        XReparentWindow(Object, c_ulong, c_ulong, c_int, c_int) -> c_int;
        XSetInputFocus(Object, c_ulong, c_int, c_ulong) -> c_int;
        XFlush(Object) -> c_int;
}

/// The page in its process. All of it stays on the thread of GTK's loop.
struct Shown {
    f: Functions,
    /// The window of the program the page stands in.
    parent: c_ulong,
    window: Object,
    page: Object,
    commands: mpsc::Receiver<String>,
}

thread_local! {
    static SHOWN: OnceCell<Shown> = const { OnceCell::new() };
}

/// `RevertToParent` of Xlib.
const REVERT_TO_PARENT: c_int = 2;

/// GTK's `GTK_WINDOW_POPUP`: one the window manager leaves alone.
const POPUP: c_int = 1;

impl Shown {
    fn focus(&self, window: c_ulong) {
        // SAFETY: the display and the windows are GTK's own and live as long as the process.
        unsafe {
            let display = (self.f.gdk_x11_get_default_xdisplay)();
            (self.f.XSetInputFocus)(display, window, REVERT_TO_PARENT, 0);
            (self.f.XFlush)(display);
        }
    }

    fn own_window(&self) -> c_ulong {
        // SAFETY: the window is realized before this value is made.
        unsafe { (self.f.gdk_x11_window_get_xid)((self.f.gtk_widget_get_window)(self.window)) }
    }

    /// Does command `line`.
    fn run(&self, line: &str) {
        let (command, rest) = line.split_once(' ').unwrap_or((line, ""));
        // SAFETY: the widgets are alive, and this is the thread of GTK's loop.
        unsafe {
            match command {
                "load" => {
                    if let Ok(url) = CString::new(rest) {
                        (self.f.webkit_web_view_load_uri)(self.page, url.as_ptr());
                    }
                }
                "bounds" => {
                    let n: Vec<c_int> = rest.split(' ').filter_map(|v| v.parse().ok()).collect();
                    if let [x, y, width, height] = n[..] {
                        (self.f.gtk_window_move)(self.window, x, y);
                        (self.f.gtk_window_resize)(self.window, width.max(1), height.max(1));
                    }
                }
                "show" => (self.f.gtk_widget_show)(self.window),
                "hide" => (self.f.gtk_widget_hide)(self.window),
                "release" => self.focus(self.parent),
                _ => {}
            }
        }
    }
}

/// Runs the commands that have come in.
unsafe extern "C" fn commands_came(_: Object) -> c_int {
    SHOWN.with(|s| {
        let Some(s) = s.get() else { return };
        loop {
            match s.commands.try_recv() {
                Ok(line) => s.run(&line),
                Err(mpsc::TryRecvError::Empty) => return,
                // The program is gone.
                Err(mpsc::TryRecvError::Disconnected) => {
                    // SAFETY: called from within GTK's loop.
                    unsafe { (s.f.gtk_main_quit)() };
                    return;
                }
            }
        }
    });
    0
}

/// A click into the page gives it the keys, which the window manager does for no such window.
unsafe extern "C" fn clicked(_: Object, _: Object, _: Object) -> c_int {
    SHOWN.with(|s| {
        if let Some(s) = s.get() {
            s.focus(s.own_window());
        }
    });
    0
}

/// The page wants a window of its own: the program decides.
unsafe extern "C" fn wants_window(_: Object, action: Object, _: Object) -> Object {
    SHOWN.with(|s| {
        let Some(s) = s.get() else { return };
        // SAFETY: WebKit passes a navigation action, whose request and address it owns.
        let url = unsafe {
            (s.f.webkit_uri_request_get_uri)((s.f.webkit_navigation_action_get_request)(action))
        };
        if !url.is_null() {
            // SAFETY: a C string of WebKit's, alive during this call.
            say(&format!(
                "open {}",
                unsafe { CStr::from_ptr(url) }.to_string_lossy()
            ));
        }
    });
    null_mut()
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", line.replace('\n', " "));
    let _ = out.flush();
}

/// The process of one page, with the arguments after [`HELPER`]. Gives its exit code.
pub(crate) fn helper(args: &[String]) -> i32 {
    match show(args) {
        Ok(()) => 0,
        Err(e) => {
            say(&format!("error {e}"));
            1
        }
    }
}

fn show(args: &[String]) -> Result<(), String> {
    let [parent, scale, access] = args else {
        return Err(format!("{HELPER} is for the program itself"));
    };
    let parent: c_ulong = parent.parse().map_err(|_| "no window")?;
    let scale: c_double = scale.parse().map_err(|_| "no scale")?;
    let library = |name: &str| {
        // SAFETY: these are system libraries whose start has no conditions.
        unsafe { Library::new(name) }.map_err(|_| "Install WebKitGTK to see web pages here")
    };
    // Never unloaded: GTK does not allow it.
    let libraries: &'static Libraries = Box::leak(Box::new(Libraries {
        webkit: library("libwebkit2gtk-4.1.so.0")
            .or_else(|e| library("libwebkit2gtk-4.0.so.37").map_err(|_| e))?,
        gtk: library("libgtk-3.so.0")?,
        gdk: library("libgdk-3.so.0")?,
        gobject: library("libgobject-2.0.so.0")?,
        glib: library("libglib-2.0.so.0")?,
        x11: library("libX11.so.6")?,
    }));
    // SAFETY: the libraries are named with the version their signatures are from.
    let f = unsafe { Functions::load(libraries) }?;
    let (tx, commands) = mpsc::channel();
    let wake = f.g_idle_add;
    // SAFETY: GTK is used on this thread only and set up first; every object is used while it
    // is alive, with the functions of its type. The window is realized, so it has an X window
    // to put into the program's, before anything is shown.
    unsafe {
        if (f.gtk_init_check)(null_mut(), null_mut()) == 0 {
            return Err("There is no X11 display".into());
        }
        let window = (f.gtk_window_new)(POPUP);
        let page = (f.webkit_web_view_new)();
        (f.webkit_web_view_set_zoom_level)(page, scale);
        (f.gtk_container_add)(window, page);
        if access == "readonly" {
            (f.gtk_widget_set_sensitive)(window, 0);
        }
        (f.gtk_widget_show)(page);
        (f.gtk_widget_realize)(window);
        let connect = |object, signal: &CStr, callback: Callback| {
            (f.g_signal_connect_data)(object, signal.as_ptr(), callback, null_mut(), null_mut(), 0);
        };
        connect(
            page,
            c"button-press-event",
            std::mem::transmute::<unsafe extern "C" fn(Object, Object, Object) -> c_int, Callback>(
                clicked,
            ),
        );
        connect(
            page,
            c"create",
            std::mem::transmute::<unsafe extern "C" fn(Object, Object, Object) -> Object, Callback>(
                wants_window,
            ),
        );
        let shown = Shown {
            f,
            parent,
            window,
            page,
            commands,
        };
        let own = shown.own_window();
        let display = (shown.f.gdk_x11_get_default_xdisplay)();
        (shown.f.XReparentWindow)(display, own, parent, 0, 0);
        (shown.f.XFlush)(display);
        SHOWN.with(|s| s.set(shown).map_err(|_| "a second page"))?;
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
                // `g_idle_add` may be called from any thread.
                wake(commands_came, null_mut());
            }
            drop(tx);
            wake(commands_came, null_mut());
        });
        SHOWN.with(|s| {
            if let Some(s) = s.get() {
                (s.f.gtk_main)();
            }
        });
    }
    Ok(())
}
