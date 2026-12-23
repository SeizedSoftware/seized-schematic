//! A console program embedding the engine (API-016, ADR-0101): opens a project and prints
//! how many pages it has.
//!
//! ```text
//! cargo run -p seized-schematic --example count_pages -- path/to/project.ssch
//! ```

use std::process::ExitCode;

use seized_schematic::engine::Engine;

fn main() -> ExitCode {
    let Some(project) = std::env::args().nth(1) else {
        eprintln!("usage: count_pages <project file>");
        return ExitCode::from(2);
    };
    let mut engine = match Engine::init("") {
        Ok(e) => e,
        Err(e) => {
            eprintln!("count_pages: {e}");
            return ExitCode::FAILURE;
        }
    };
    let result = engine
        .open_project(std::path::Path::new(&project))
        .and_then(|_| engine.pages());
    let code = match result {
        Ok(pages) => {
            println!("{}", pages.len());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("count_pages: {e}");
            ExitCode::FAILURE
        }
    };
    engine.exit();
    code
}
