#![windows_subsystem = "windows"]

mod anim;
mod config;
mod gfx;
mod overlay;
mod physics;
mod platform;
mod settings_ui;
mod sprites;

fn main() {
    if std::env::args().any(|a| a == "--settings") {
        settings_ui::run();
    } else {
        overlay::run();
    }
}
