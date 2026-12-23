//! What a program with a window needs from its operating system beyond the window (ADR-0226):
//! output on the console it was started from, a message when it cannot open its window, and the
//! files the system asks it to open. The program's only `unsafe` code is here.

use seized_core::APP_NAME;

/// On Windows the released program is a window program, which gets no console; one started from
/// a console writes to it nevertheless (`--self-check`, `--mcp`, errors of the command line).
/// Redirected output keeps its target.
pub fn attach_console() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        // SAFETY: no pointers; it fails without effect when the parent has no console.
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// Tells the user something when there is no window: printed, and shown, since whoever started
/// the program from a menu sees no console.
pub fn tell(text: &str) {
    eprintln!("{APP_NAME}: {text}");
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(APP_NAME)
        .set_description(text)
        .show();
}

/// Ends the start of the window with `error`.
pub fn fail(error: &str) -> ! {
    tell(error);
    std::process::exit(2);
}

/// Opens the window and runs the program until it is closed.
#[cfg(not(target_os = "macos"))]
pub fn run_window(options: eframe::NativeOptions, app: eframe::AppCreator<'_>) -> eframe::Result {
    eframe::run_native(APP_NAME, options, app)
}

#[cfg(target_os = "macos")]
pub use macos::{opened_files, run_window};

#[cfg(target_os = "macos")]
mod macos {
    use std::path::PathBuf;
    use std::sync::Mutex;

    use objc2::ffi::class_addMethod;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{MainThreadMarker, sel};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{NSArray, NSURL};
    use seized_core::APP_NAME;
    use winit::event_loop::EventLoop;

    #[derive(Default)]
    struct Opened {
        files: Vec<PathBuf>,
        /// Set once the window exists, to wake it.
        window: Option<eframe::egui::Context>,
    }

    static OPENED: Mutex<Option<Opened>> = Mutex::new(None);

    fn opened<R>(f: impl FnOnce(&mut Opened) -> R) -> R {
        let mut o = OPENED.lock().unwrap_or_else(|e| e.into_inner());
        f(o.get_or_insert_with(Opened::default))
    }

    /// The files Finder asked for since the last call; `ctx` is woken for the next ones.
    pub fn opened_files(ctx: &eframe::egui::Context) -> Vec<PathBuf> {
        opened(|o| {
            o.window.get_or_insert_with(|| ctx.clone());
            std::mem::take(&mut o.files)
        })
    }

    /// `-[NSApplicationDelegate application:openURLs:]`.
    extern "C-unwind" fn open_urls(
        _: &AnyObject,
        _: Sel,
        _: &NSApplication,
        urls: &NSArray<NSURL>,
    ) {
        opened(|o| {
            o.files.extend(
                urls.iter()
                    .filter_map(|u| u.path())
                    .map(|p| PathBuf::from(p.to_string())),
            );
            if let Some(w) = &o.window {
                w.request_repaint();
            }
        });
    }

    /// Opens the window and runs the program until it is closed. Finder hands a program its
    /// files through the application's delegate, not on the command line, and winit 0.30
    /// brings a delegate that does not listen for them: the method is added to its class
    /// before the loop runs, which is before macOS sends the files of the start.
    pub fn run_window(
        options: eframe::NativeOptions,
        app: eframe::AppCreator<'_>,
    ) -> eframe::Result {
        let events = EventLoop::<eframe::UserEvent>::with_user_event().build()?;
        listen_for_files();
        let mut window = eframe::create_native(APP_NAME, options, app, &events);
        events.run_app(&mut window)?;
        Ok(())
    }

    fn listen_for_files() {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        let application = NSApplication::sharedApplication(main);
        let Some(delegate) = application.delegate() else {
            return;
        };
        let object: Retained<AnyObject> = delegate.clone().into();
        let class = object.class() as *const AnyClass as *mut AnyClass;
        let method: extern "C-unwind" fn(&AnyObject, Sel, &NSApplication, &NSArray<NSURL>) =
            open_urls;
        // SAFETY: the class is registered and alive for the whole program; the function has the
        // signature the encoding names (nothing returned; object, selector, two objects), which
        // is the one AppKit declares for this selector.
        unsafe {
            class_addMethod(
                class,
                sel!(application:openURLs:),
                std::mem::transmute::<
                    extern "C-unwind" fn(&AnyObject, Sel, &NSApplication, &NSArray<NSURL>),
                    Imp,
                >(method),
                c"v@:@@".as_ptr(),
            );
        }
        // AppKit looks up what a delegate answers when it is set.
        application.setDelegate(None);
        application.setDelegate(Some(&delegate));
    }
}
