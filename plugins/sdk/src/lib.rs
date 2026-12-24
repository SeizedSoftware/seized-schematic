//! The Seized Schematic plugin SDK (ADR-0096, ADR-0181; `docs/plugins.md`).
//!
//! A plugin implements [`Plugin`] and calls [`export!`] once. Built for
//! `wasm32-unknown-unknown`, it is a plugin file the program loads; built for the machine it
//! is developed on (`cargo test`), the same code runs under [`harness::Harness`], which
//! stands in for the program, so its actions and native methods can be tested and stepped
//! through in a native debugger.
//!
//! ```ignore
//! use seized_plugin_sdk::{Plugin, Value, json};
//!
//! struct Mine;
//!
//! impl Plugin for Mine {
//!     const MANIFEST: &'static str = r#"{ "name": "Mine", "actions": [{ "id": "MineHello" }] }"#;
//!
//!     fn action(name: &str, context: &Value) -> Result<Value, String> {
//!         Ok(json!({ "said": name, "to": context["who"] }))
//!     }
//! }
//!
//! seized_plugin_sdk::export!(Mine);
//! ```

pub use serde_json::{self, Value, json};

/// The plugin API version this SDK builds against (SYS-005).
pub const API_VERSION: i32 = 3;

/// What a plugin implements. Every callback but [`Plugin::action`] has a default that
/// succeeds; 0 is success for the lifecycle callbacks.
pub trait Plugin {
    /// The manifest JSON (name, version, actions, menu, events, modules, methods,
    /// verifications, interactions, ribbon, xml_processors).
    const MANIFEST: &'static str;

    /// Runs action `name` with the caller's parameters `context` (for a native method:
    /// `This`, the component's absolute name, and `Param1` … `ParamN`); returns the result
    /// parameters as an object.
    fn action(name: &str, context: &Value) -> Result<Value, String>;

    fn on_register() -> i32 {
        0
    }
    fn on_init() -> i32 {
        0
    }
    fn on_init_gui() -> i32 {
        0
    }
    fn on_unregister() -> i32 {
        0
    }
    fn on_exit() -> i32 {
        0
    }
    /// Handles event `name`, when the manifest lists it.
    fn event(_name: &str) -> i32 {
        0
    }
}

/// Parameter `ParamN` (1-based) of a native method's context, as text.
pub fn param(context: &Value, n: usize) -> Option<&str> {
    context[format!("Param{n}")].as_str()
}

/// The result of a verification's action: what it found, each about an object id or, without
/// one, about the project.
pub fn findings<'a>(found: impl IntoIterator<Item = (Option<&'a str>, String)>) -> Value {
    let messages: Vec<Value> = found
        .into_iter()
        .map(|(object, text)| json!({ "object": object, "text": text }))
        .collect();
    json!({ "messages": Value::from(messages).to_string() })
}

/// Point `n` (1-based) of an interaction's action, in millimetres.
pub fn point(context: &Value, n: usize) -> Option<(f64, f64)> {
    let of = |axis: &str| context[format!("{axis}{n}")].as_str()?.parse().ok();
    Some((of("X")?, of("Y")?))
}

/// Asks the program for `request` (`execute`, `get_setting`, `set_setting`, `selection`, `schemes`,
/// `message`) and returns its reply, `{"ok": …}` or `{"error": "…"}`.
pub fn host(request: &Value) -> Value {
    let reply = abi::request(&request.to_string());
    serde_json::from_slice(&reply).unwrap_or(Value::Null)
}

/// Writes `text` to the program's system messages; `severity` is `note`, `warning` or
/// `error`.
pub fn message(severity: &str, text: &str) -> Result<(), String> {
    let reply = host(&json!({ "message": { "severity": severity, "text": text } }));
    match reply["error"].as_str() {
        Some(e) => Err(e.to_string()),
        None => Ok(()),
    }
}

/// Runs program action `action` with `params`; its parameters after it ran.
pub fn execute(action: &str, params: &Value) -> Result<Value, String> {
    let reply = host(&json!({ "execute": { "action": action, "params": params } }));
    match reply["error"].as_str() {
        Some(e) => Err(e.to_string()),
        None => Ok(reply["ok"].clone()),
    }
}

/// The host side of the ABI in a plugin file: the program's two imports.
#[cfg(target_arch = "wasm32")]
mod abi {
    #[link(wasm_import_module = "seized")]
    unsafe extern "C" {
        /// Sends one JSON request; returns the length of the reply.
        #[link_name = "request"]
        fn host_request(ptr: *const u8, len: i32) -> i32;
        /// Copies the reply into `ptr`.
        #[link_name = "take_reply"]
        fn host_take_reply(ptr: *mut u8);
    }

    pub fn request(text: &str) -> Vec<u8> {
        // SAFETY: the program reads `len` bytes at `ptr`, which this string holds, and
        // writes the reply's length (as it returned) into the buffer allocated for it.
        unsafe {
            let len = host_request(text.as_ptr(), text.len() as i32).max(0) as usize;
            let mut buf = vec![0u8; len];
            host_take_reply(buf.as_mut_ptr());
            buf
        }
    }
}

/// The host side on the build machine: the harness installed for the current thread.
#[cfg(not(target_arch = "wasm32"))]
mod abi {
    pub fn request(text: &str) -> Vec<u8> {
        let request: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
        crate::harness::serve(&request).to_string().into_bytes()
    }
}

/// The glue [`export!`] expands to; not for direct use.
#[doc(hidden)]
pub mod glue {
    use std::cell::RefCell;

    thread_local! {
        /// The last result handed to the program, kept until the next one.
        static RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    }

    /// A pointer and length packed as the program reads them (`ptr << 32 | len`).
    pub fn pack(ptr: *const u8, len: usize) -> i64 {
        ((ptr as usize as i64) << 32) | len as i64
    }

    /// Hands `data` to the program; it stays valid until the next result.
    pub fn result(data: Vec<u8>) -> i64 {
        RESULT.with(|r| {
            *r.borrow_mut() = data;
            let r = r.borrow();
            pack(r.as_ptr(), r.len())
        })
    }

    /// Memory the program writes arguments into; never freed (arguments are small).
    pub fn alloc(len: i32) -> *mut u8 {
        let mut v = vec![0u8; len.max(0) as usize];
        let p = v.as_mut_ptr();
        std::mem::forget(v);
        p
    }

    /// Bytes the program wrote at `ptr`.
    ///
    /// # Safety
    /// `ptr` and `len` are what the program passed: memory from [`alloc`] holding `len`
    /// bytes.
    pub unsafe fn arg(ptr: *const u8, len: i32) -> &'static [u8] {
        // SAFETY: as the caller guarantees.
        unsafe { std::slice::from_raw_parts(ptr, len.max(0) as usize) }
    }

    /// The result JSON of action `name` with `context`.
    pub fn action<P: crate::Plugin>(name: &[u8], context: &[u8]) -> i64 {
        let name = String::from_utf8_lossy(name);
        let context: serde_json::Value = serde_json::from_slice(context).unwrap_or_default();
        let outcome = match P::action(&name, &context) {
            Ok(params) => serde_json::json!({ "params": params }),
            Err(e) => serde_json::json!({ "error": e }),
        };
        result(outcome.to_string().into_bytes())
    }
}

/// Exports plugin type `$p` (a [`Plugin`]) under the names the program calls (the ABI).
#[macro_export]
macro_rules! export {
    ($p:ty) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn seized_alloc(len: i32) -> *mut u8 {
            $crate::glue::alloc(len)
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn seized_api_version() -> i32 {
            $crate::API_VERSION
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn seized_manifest() -> i64 {
            let m = <$p as $crate::Plugin>::MANIFEST;
            $crate::glue::pack(m.as_ptr(), m.len())
        }
        /// Runs an action for the program.
        ///
        /// # Safety
        /// Called by the program only, with memory from `seized_alloc`, `nl` and `cl` bytes
        /// long.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn seized_action(
            name: *const u8,
            nl: i32,
            ctx: *const u8,
            cl: i32,
        ) -> i64 {
            // SAFETY: as the caller guarantees.
            let (name, ctx) = unsafe { ($crate::glue::arg(name, nl), $crate::glue::arg(ctx, cl)) };
            $crate::glue::action::<$p>(name, ctx)
        }
        /// Handles an event for the program.
        ///
        /// # Safety
        /// As for `seized_action`.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn seized_event(name: *const u8, len: i32) -> i32 {
            // SAFETY: as the caller guarantees.
            let name = unsafe { $crate::glue::arg(name, len) };
            <$p as $crate::Plugin>::event(&String::from_utf8_lossy(name))
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn seized_on_register() -> i32 {
            <$p as $crate::Plugin>::on_register()
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn seized_on_init() -> i32 {
            <$p as $crate::Plugin>::on_init()
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn seized_on_init_gui() -> i32 {
            <$p as $crate::Plugin>::on_init_gui()
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn seized_on_unregister() -> i32 {
            <$p as $crate::Plugin>::on_unregister()
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn seized_on_exit() -> i32 {
            <$p as $crate::Plugin>::on_exit()
        }
    };
}

/// The test harness (ECT-008): on the build machine it stands in for the program, so a
/// plugin's actions and native methods run as ordinary Rust, under `cargo test` and in a
/// native debugger (`rust-gdb`, `rust-lldb`, or an editor's debugger).
#[cfg(not(target_arch = "wasm32"))]
pub mod harness {
    use std::cell::RefCell;
    use std::rc::Rc;

    use serde_json::{Value, json};

    type Reply = Box<dyn FnMut(&Value) -> Value>;
    /// The requests a harness has seen.
    type Log = Rc<RefCell<Vec<Value>>>;

    thread_local! {
        static CURRENT: RefCell<Option<(Reply, Log)>> = const { RefCell::new(None) };
    }

    /// Answers a request from the harness running on this thread.
    pub(crate) fn serve(request: &Value) -> Value {
        CURRENT.with(|c| match &mut *c.borrow_mut() {
            Some((reply, log)) => {
                log.borrow_mut().push(request.clone());
                reply(request)
            }
            None => json!({ "error": "no program: run the plugin inside harness::Harness" }),
        })
    }

    /// A stand-in program: it records every request and answers each with its reply
    /// function (by default `{"ok": null}`).
    pub struct Harness {
        reply: RefCell<Option<Reply>>,
        log: Log,
    }

    impl Default for Harness {
        fn default() -> Self {
            Self::replying(|_| json!({ "ok": null }))
        }
    }

    impl Harness {
        pub fn new() -> Self {
            Self::default()
        }

        /// A harness answering requests with `reply`.
        pub fn replying(reply: impl FnMut(&Value) -> Value + 'static) -> Self {
            Harness {
                reply: RefCell::new(Some(Box::new(reply))),
                log: Rc::default(),
            }
        }

        /// Runs `f` with this harness serving the plugin's requests.
        pub fn with<T>(&self, f: impl FnOnce() -> T) -> T {
            let reply = self.reply.borrow_mut().take().expect("not running already");
            CURRENT.with(|c| *c.borrow_mut() = Some((reply, Rc::clone(&self.log))));
            let out = f();
            let (reply, _) = CURRENT
                .with(|c| c.borrow_mut().take())
                .expect("installed above");
            *self.reply.borrow_mut() = Some(reply);
            out
        }

        /// Runs action `name` of plugin `P` with `context`, as the program would.
        pub fn action<P: crate::Plugin>(
            &self,
            name: &str,
            context: Value,
        ) -> Result<Value, String> {
            self.with(|| P::action(name, &context))
        }

        /// Runs a native method's action of plugin `P` on component `this` (an absolute
        /// name) with arguments `args`, passed as `This` and `Param1` … `ParamN`.
        pub fn method<P: crate::Plugin>(
            &self,
            action: &str,
            this: &str,
            args: &[&str],
        ) -> Result<Value, String> {
            let mut context = json!({ "This": this });
            for (k, a) in args.iter().enumerate() {
                context[format!("Param{}", k + 1)] = json!(a);
            }
            self.action::<P>(action, context)
        }

        /// The requests the plugin made, in order.
        pub fn requests(&self) -> Vec<Value> {
            self.log.borrow().clone()
        }

        /// The texts the plugin wrote to the system messages.
        pub fn messages(&self) -> Vec<String> {
            self.log
                .borrow()
                .iter()
                .filter_map(|r| r["message"]["text"].as_str().map(str::to_string))
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;

    impl Plugin for Echo {
        const MANIFEST: &'static str = r#"{"name":"Echo","actions":[{"id":"Echo"}]}"#;

        fn action(name: &str, context: &Value) -> Result<Value, String> {
            message("note", name)?;
            let got = execute("GetSetting", &json!({ "name": "x" }))?;
            Ok(json!({ "first": param(context, 1), "got": got }))
        }
    }

    #[test]
    fn helpers_write_findings_and_read_points() {
        let v = findings([
            (Some("a1"), "No part".to_string()),
            (None, "Not approved".into()),
        ]);
        assert_eq!(
            v["messages"],
            r#"[{"object":"a1","text":"No part"},{"object":null,"text":"Not approved"}]"#
        );
        let c = json!({ "X1": "10", "Y1": "2.5" });
        assert_eq!(point(&c, 1), Some((10.0, 2.5)));
        assert_eq!(point(&c, 2), None);
    }

    #[test]
    fn the_harness_serves_requests_and_records_them() {
        let h = harness::Harness::replying(|r| {
            if r.get("execute").is_some() {
                json!({ "ok": { "value": "7" } })
            } else {
                json!({ "ok": null })
            }
        });
        let out = h.method::<Echo>("Echo", "P.Station1", &["a"]).unwrap();
        assert_eq!(out, json!({ "first": "a", "got": { "value": "7" } }));
        assert_eq!(h.messages(), ["Echo"]);
        assert_eq!(h.requests().len(), 2);
        // Outside a harness a request is answered with an error, not a crash.
        assert!(message("note", "x").is_err());
    }
}
