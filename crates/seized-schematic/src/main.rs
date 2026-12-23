//! Seized Schematic desktop application entry point.

// The released program opens no console window beside its own; `platform::attach_console` gives
// it the console it was started from.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    seized_schematic::run();
}
