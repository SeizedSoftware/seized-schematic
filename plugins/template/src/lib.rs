//! A template Seized Schematic plugin (ADR-0096, ADR-0181, `docs/plugins.md`).
//!
//! It implements one native configurator method: `execute` of the command `Acme.Tools.Greet`,
//! which takes one `String` argument. The model declares the method (language native,
//! argument `who: String`); this plugin registers it in its manifest and implements it as
//! the action `TemplateHello`, which writes a greeting to the system messages and returns it
//! as the parameter `greeting`. The action also runs on its own, with the parameter `who`.
//!
//! Build it for the program:
//!
//! ```text
//! rustup target add wasm32-unknown-unknown
//! cargo build --release --target wasm32-unknown-unknown
//! ```
//!
//! copy `target/wasm32-unknown-unknown/release/acme_seizedplugin_template.wasm` as
//! `Acme.SeizedPlugin.Template.wasm` into the drop-in folder (or load it from Tools >
//! Scripts > Plug-ins…), and check it with `seized-schematic-cli plugin check`.
//!
//! Test and debug it on the build machine: `cargo test` runs the tests below under the SDK's
//! harness, and `rust-gdb` (or an editor's debugger) stops at breakpoints in [`greet`].

use seized_plugin_sdk::{Plugin, Value, json};

pub struct Template;

impl Plugin for Template {
    const MANIFEST: &'static str = r#"{
  "name": "Template",
  "version": "0.2.0",
  "description": "A template plugin: the native method Acme.Tools.Greet.execute",
  "autoload": true,
  "actions": [
    {
      "id": "TemplateHello",
      "label": "Hello",
      "description": "Write a greeting to the system messages",
      "params": [{ "name": "who", "description": "Whom to greet", "optional": true, "default": "world" }]
    }
  ],
  "methods": [
    { "type": "Acme.Tools.Greet", "name": "execute", "arguments": ["String"], "static": false, "action": "TemplateHello" }
  ]
}"#;

    /// Called once loaded, without a GUI; 0 is success.
    fn on_init() -> i32 {
        i32::from(seized_plugin_sdk::message("note", "The template plugin is ready").is_err())
    }

    fn action(name: &str, context: &Value) -> Result<Value, String> {
        match name {
            // As a native method the argument comes as Param1; as an action, as `who`.
            "TemplateHello" => {
                let who = seized_plugin_sdk::param(context, 1)
                    .or_else(|| context["who"].as_str())
                    .filter(|w| !w.is_empty())
                    .unwrap_or("world");
                let greeting = greet(who);
                seized_plugin_sdk::message("note", &greeting)?;
                Ok(json!({ "greeting": greeting }))
            }
            other => Err(format!("unknown action {other}")),
        }
    }
}

seized_plugin_sdk::export!(Template);

/// The greeting for `who`.
pub fn greet(who: &str) -> String {
    let name = who.trim();
    format!("Hello, {name}!")
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_plugin_sdk::harness::Harness;

    #[test]
    fn the_native_method_greets_its_argument() {
        let h = Harness::new();
        let out = h
            .method::<Template>("TemplateHello", "P.Station1", &["Anna"])
            .unwrap();
        assert_eq!(out["greeting"], "Hello, Anna!");
        assert_eq!(h.messages(), ["Hello, Anna!"]);
    }

    #[test]
    fn the_action_greets_who_it_is_told() {
        let h = Harness::new();
        let out = h
            .action::<Template>("TemplateHello", json!({ "who": "Ben" }))
            .unwrap();
        assert_eq!(out["greeting"], "Hello, Ben!");
        assert!(h.action::<Template>("Nope", json!({})).is_err());
    }
}
