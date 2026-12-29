#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod native_app;
#[cfg(windows)]
mod notification_banners;
#[cfg(windows)]
mod renderer;
#[cfg(windows)]
mod slint_ui;
#[cfg(windows)]
mod taskbar;
mod ui_layout;

#[cfg(windows)]
fn main() {
    if let Err(error) = native_app::run() {
        native_app::show_startup_error(&error.to_string());
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("OLED Saver is a Windows-only application.");
}
