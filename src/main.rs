//! Starts Mugen: reads what is kept, puts the window where it was, hands input and closing to the
//! rest and runs.
// No terminal beside the window on Windows. Debug builds keep it, for what they print.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[macro_use]
mod interface;
mod app;
mod app_settings;
mod audio;
mod canvas;
mod commands;
mod export;
mod file;
mod formats;
mod math;
mod object;
mod pages;
mod together;
mod toolbar;
mod tools;

use crate::app::{
    crash_log, titlebar, window_close, window_effects, window_maximize, window_placement,
};
use crate::audio::app_sounds;
use crate::commands::shortcuts;
use crate::object::ink;
use crate::pages::{paper_presets, paper_shader};
use canvas::Canvas;
use rune::{AppSpec, Titlebar};

fn main() {
    crash_log::watch();
    // The icon `build.rs` puts in the executable, for the title bar, taskbar and Alt+Tab.
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    // Listing what is installed takes longer than a frame may, so it is ready before it is asked for.
    std::thread::spawn(object::text::fonts);
    // The opening asks for these before there is a board.
    let prefs = paper_presets::Presets::disk();
    app_settings::load(&prefs);
    app_sounds::prepare();
    let mut app = rune::App::new(AppSpec {
        poll: Some(canvas::frame_loop::poll),
        ..AppSpec::new("Mugen", (1200.0, 800.0), Canvas::default, canvas::window_view::view)
    })
    .titlebar(Titlebar::new(titlebar::BAND).controls(false))
    .on_key_capture(shortcuts::press)
    .on_key_up_capture(shortcuts::release)
    .on_modifiers(shortcuts::modifiers)
    .on_placement(window_placement::placed)
    // The last window closing asks here too, and on a Mac quitting asks nowhere else.
    .on_quit_request(file::quit_request)
    .compositor(app_settings::Easel::default())
    .prewarm_shaders([
        paper_shader::spec(),
        ink::grain_spec(),
        object::image::spec(),
        object::blend::blend_spec(),
    ]);
    let stood = window_placement::stood(&prefs);
    #[cfg(windows)]
    let mut left = Some((
        stood.as_ref().map(|place| place.content_size),
        window_placement::stood_full(&prefs),
    ));
    app = match stood {
        Some(place) => app.window_placement(place),
        None => app.centered(),
    };
    let handle = app.handle();
    let _ = canvas::WAKE.set(std::sync::Arc::new(move || handle.wake()));
    #[cfg(windows)]
    let app = {
        let handle = app.handle();
        let layer = app.overlay(window_effects::layer(), window_effects::Intro::default());
        let shown = layer.clone();
        app.on_window(move |window| {
            let _ = canvas::WINDOW.set(window.clone());
            // Before the opening looks where the window is. Only the first time there is one.
            if let (Some((size, full)), Some(id)) = (left.take(), window_close::hwnd(window)) {
                window_maximize::open(id, size, full);
            }
            window_close::created(window, &layer);
            if let Some(id) = window_close::hwnd(window) {
                window_close::watch_shutdown(id);
            }
            window_effects::created(window, &layer);
        })
        .on_ready(move |window| window_effects::ready(window, &handle, &shown))
        .on_close_request(window_close::close_request)
    };
    #[cfg(not(windows))]
    let app = app
        .on_window(|window| drop(canvas::WINDOW.set(window.clone())))
        .on_close_request(file::close_request);
    #[cfg(not(windows))]
    app_sounds::open();
    rune::fast_exit(|| together::finish(app_sounds::finish));
    app.run();
}
