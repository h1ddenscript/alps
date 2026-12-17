pub mod button;
pub mod dropdown;
pub mod text_box;

pub use button::Button;
pub use dropdown::Dropdown;
pub use text_box::TextBox;

use gpui::{Div, Rgba, Styled, div};

use crate::theme::u;

/// The Figma "Inner border" layer of TextBox, Button and Dropdown.
///
/// In Figma it is a rectangle inset 1px with a 2px *outside* stroke. The component
/// clips the stroke and its own 1px border covers it on the top, left and right, so
/// all that shows is a 1px shade along the inside of the bottom edge. Place it as a
/// child of a control with a 1px border: `bottom: 0` sits just above that border.
pub fn bottom_shade(color: Rgba) -> Div {
	div()
		.absolute()
		.left_0()
		.right_0()
		.bottom_0()
		.h(u(1.0))
		.bg(color)
}

pub fn bind_keys(cx: &mut gpui::App) {
	text_box::bind_keys(cx);
	dropdown::bind_keys(cx);
}
