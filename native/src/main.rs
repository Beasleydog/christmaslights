#![windows_subsystem = "windows"]

mod anim;
mod config;
mod gfx;
mod overlay;
mod physics;
mod platform;
mod settings_ui;
mod snow;
mod album;
mod advent;
mod decor;
mod feast;
mod gym;
mod trinkets;
mod ground;
mod ink;
mod critter;
mod snowman;
mod sleigh;
mod sound;
mod yard;
mod flakes;
mod install;
mod sprites;
mod timing;
mod updater;

fn main() {
    let _ = platform::exe_path(); // remember where we live before any update renames us
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    if has("--uninstall") {
        install::uninstall();
    } else if let Some(cmd) = std::env::args().skip_while(|a| a != "--admin").nth(1) {
        // dev builds: hand the running copy an admin command (see yard::Shared::admin)
        if updater::dev_build() {
            platform::send_copydata(platform::COPY_ADMIN, cmd.as_bytes());
        }
    } else if has("--settings") {
        settings_ui::run();
    } else {
        // a freshly downloaded copy installs itself and hands over to the installed one
        if install::ensure_installed() {
            return;
        }
        overlay::run();
    }
}
