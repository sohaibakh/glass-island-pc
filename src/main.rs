// No console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod win;

fn main() {
    #[cfg(windows)]
    win::run();
    #[cfg(not(windows))]
    eprintln!("Glass Island runs on Windows. On this computer, `cargo run --bin preview` draws the screenshots.");
}
