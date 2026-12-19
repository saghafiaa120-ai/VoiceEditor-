#![windows_subsystem = "windows"]
mod analysis;
mod audio;
mod device;
mod editor;
mod fx;
mod ui;
mod window;
fn main() {
    window::run_app()
}
#[cfg(test)]
mod tests;
