#![windows_subsystem = "windows"]
mod fit;
mod gui;
mod palette;
mod settings;
mod shell;
mod sort;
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
    /// Open the help first, for --shot
    #[arg(long)]
    shot_help: bool,
    /// Open the filter panel of the Arctic theme first, for --shot
    #[arg(long)]
    shot_filters: bool,
    /// light, dark or system, for --shot
    #[arg(long)]
    shot_mode: Option<String>,
    /// Colour theme (graphit, messgeraet, stahlblau, windows11, monochrom, petrol, arctic), for --shot
    #[arg(long)]
    shot_colors: Option<String>,
}

fn main() {
    // Bad arguments must not keep the window from opening.
    // A damaged PDF file is only counted as unreadable.
    std::panic::set_hook(Box::new(|_| {}));
    let start = Args::try_parse().map(|a| Start { folder: a.folder, name: a.name, content: a.content, shot: a.shot, help: a.shot_help, filters: a.shot_filters, mode: a.shot_mode, colors: a.shot_colors }).unwrap_or_default();
    if let Err(e) = gui::run(start) {
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("FindCraft").set_description(e.to_string()).show();
    }
}
