#![windows_subsystem = "windows"]
mod fit;
mod gui;
mod settings;
mod shell;
mod theme;
mod update;

use clap::Parser;
use gui::Start;

/// FindCraft window. All options are optional.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// Folder to search
    folder: Option<String>,
    #[arg(long)]
    name: Option<String>,
    #[arg(long)]
    content: Option<String>,
    /// Save a picture of the window after the search and quit (for the documentation)
    #[arg(long)]
    shot: Option<std::path::PathBuf>,
    /// User interface in English for this start
    #[arg(long)]
    english: bool,
}

fn main() {
    // Bad arguments must not keep the window from opening.
    // A damaged PDF file is only counted as unreadable.
    std::panic::set_hook(Box::new(|_| {}));
    let start = Args::try_parse().map(|a| Start { folder: a.folder, name: a.name, content: a.content, shot: a.shot, english: a.english }).unwrap_or_default();
    if let Err(e) = gui::run(start) {
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("FindCraft").set_description(e.to_string()).show();
    }
}
