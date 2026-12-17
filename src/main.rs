// Release builds are a Windows GUI app, so no console window opens with them.
// Debug builds keep the console for logs and panics.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Expands to a keystroke with the platform's primary modifier (`ctrl` / `cmd`).
#[cfg(target_os = "macos")]
macro_rules! secondary {
	($key:literal) => {
		concat!("cmd-", $key)
	};
}
#[cfg(not(target_os = "macos"))]
macro_rules! secondary {
	($key:literal) => {
		concat!("ctrl-", $key)
	};
}

mod app_example;
mod assets;
mod components;
mod iposg;
mod label;
mod printer;
mod theme;

use gpui::{
	App,
	AppContext,
	Bounds,
	QuitMode,
	TaskExt,
	TitlebarOptions,
	WindowBounds,
	WindowOptions,
};
use gpui_platform::application;

use app_example::AppExample;

/// Reads the UI scale from `--scale <n>` / `--scale=<n>` (defaults to 1x).
fn scale_from_args() -> f32 {
	let mut args = std::env::args().skip(1);
	while let Some(arg) = args.next() {
		let value = match arg.strip_prefix("--scale=") {
			Some(value) => Some(value.to_owned()),
			None if arg == "--scale" => args.next(),
			None => None,
		};
		if let Some(scale) = value.and_then(|v| v.trim_end_matches('x').parse::<f32>().ok()) {
			return scale.clamp(0.5, 4.0);
		}
	}
	theme::SCALES[3]
}

fn main() {
	let scale = scale_from_args();

	application()
		.with_assets(assets::Assets)
		.with_quit_mode(QuitMode::LastWindowClosed)
		.run(move |cx: &mut App| {
			components::bind_keys(cx);
			app_example::bind_keys(cx);

			let bounds = Bounds::centered(None, app_example::window_size(scale), cx);
			cx.open_window(
				WindowOptions {
					window_bounds: Some(WindowBounds::Windowed(bounds)),
					window_min_size: Some(app_example::window_size(theme::SCALES[0])),
					titlebar: Some(TitlebarOptions {
						title: Some("ALPS".into()),
						..Default::default()
					}),
					..Default::default()
				},
				move |window, cx| cx.new(|cx| AppExample::new(scale, window, cx))
			).detach_and_log_err(cx);
			cx.activate(true);
		});
}
