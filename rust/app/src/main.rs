#![cfg_attr(windows, windows_subsystem = "windows")]
//! Спутник на Rust + Slint. Устройство — docs/rust-architecture.md.
mod cloud;
mod data;
mod notes;
mod notesync;
mod notify;
mod startmenu;
mod state;
mod view;
slint::include_modules!();

fn main() {
    // Ярлык в «Пуске» и id приложения для Windows (src/startmenu.rs): ярлык — в фоне, окно не ждёт.
    startmenu::set_app_id();
    if !data::d1::enabled() || option_env!("SPUTNIK_CHANNEL") == Some("beta") {std::thread::spawn(startmenu::ensure_link);}
    let app = state::App::load();
    let w = view::start(app);
    // «Знания» ↔ Drive: первая сверка сразу, дальше раз в 2 минуты
    notesync::start();
    let result = w.run();
    state::peek(state::App::flush_files);
    result.expect("окно");
}
