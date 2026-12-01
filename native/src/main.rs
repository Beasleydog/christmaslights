#![windows_subsystem = "windows"]

mod anim;
mod config;
mod gfx;
mod overlay;
mod physics;
mod platform;
mod settings_ui;
mod sprites;
mod updater;

fn main() {
    let _ = platform::exe_path(); // remember where we live before any update renames us
    if std::env::args().any(|a| a == "--settings") {
        settings_ui::run();
    } else {
        overlay::run();
    }
}
