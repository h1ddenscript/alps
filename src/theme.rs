//! Design tokens taken from the Figma "BarcodeApp" page.
//!
//! Every size in the UI is written in Figma design pixels through [`u`], which
//! converts to rems. The window's rem size is `REM_BASE * scale`, so changing
//! the scale (1x, 1.5x) scales the whole interface uniformly.

use gpui::{ Hsla, Rems, Rgba, rems, rgb, rgba };

/// Rem size, in logical pixels, at 1x scale.
pub const REM_BASE: f32 = 16.0;

/// Supported UI scales.
pub const SCALES: [f32; 4] = [1.0, 1.5, 2.0, 3.0];

/// Size of the AppExample frame at 1x.
pub const APP_WIDTH: f32 = 349.0;
pub const APP_HEIGHT: f32 = 185.0;

/// Converts a Figma design pixel value into scalable units.
pub fn u(design_px: f32) -> Rems {
	rems(design_px / REM_BASE)
}

pub const FONT_FAMILY: &str = "JetBrains Mono";

/// Body text of controls (JetBrains Mono Bold 8).
pub const TEXT_SIZE: f32 = 8.0;
/// Panel titles such as "ALPS" and "PREVIEW" (JetBrains Mono Bold 10).
pub const TITLE_SIZE: f32 = 10.0;
/// Footer text (JetBrains Mono Medium 6).
pub const FOOTER_SIZE: f32 = 6.0;
/// Line height used for 8px control text.
pub const TEXT_LINE_HEIGHT: f32 = 11.0;

/// Colours used across the design.
pub mod color {
	use super::*;

	/// App background, disabled control fill.
	pub fn app_bg() -> Rgba {
		rgb(0x131316)
	}
	/// Default control fill, disabled control border.
	pub fn surface() -> Rgba {
		rgb(0x18181c)
	}
	/// Hover fill, inner bevel, dividers, button fill.
	pub fn surface_raised() -> Rgba {
		rgb(0x202227)
	}
	/// Selected / focused control fill.
	pub fn surface_selected() -> Rgba {
		rgb(0x41414a)
	}
	/// Default border, muted text, icons.
	pub fn border() -> Rgba {
		rgb(0x3e3e42)
	}
	/// Hover border and hover placeholder text.
	pub fn border_hover() -> Rgba {
		rgb(0x656572)
	}
	/// Accent: focused border, pressed button, checkmark.
	pub fn accent() -> Rgba {
		rgb(0xbdbdee)
	}
	/// Primary control text.
	pub fn text() -> Rgba {
		rgb(0xaaaac5)
	}
	/// Text selection highlight in text boxes.
	pub fn selection() -> Rgba {
		rgba(0xbdbdee40)
	}
	pub fn transparent() -> Hsla {
		gpui::transparent_black()
	}
	/// Printer status: connected. (Not in the Figma file.)
	pub fn status_online() -> Rgba {
		rgb(0x6fcf97)
	}
	/// Printer status: offline or failed. (Not in the Figma file.)
	pub fn status_offline() -> Rgba {
		rgb(0xeb5757)
	}
}
