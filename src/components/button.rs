//! Button — Figma component set "Button" (Default / Hover / Click / Disabled).

use gpui::{
	App, ClickEvent, DefiniteLength, ElementId, FontWeight, IntoElement, ParentElement,
	RenderOnce, SharedString, Styled, Window, div, prelude::*,
};

use crate::components::bottom_shade;
use crate::theme::{FONT_FAMILY, TEXT_LINE_HEIGHT, TEXT_SIZE, color, u};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct Button {
	id: ElementId,
	label: SharedString,
	width: DefiniteLength,
	height: DefiniteLength,
	disabled: bool,
	on_click: Option<ClickHandler>,
}

impl Button {
	pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
		Self {
			id: id.into(),
			label: label.into(),
			width: u(106.0).into(),
			height: u(18.0).into(),
			disabled: false,
			on_click: None,
		}
	}

	pub fn width(mut self, width: impl Into<DefiniteLength>) -> Self {
		self.width = width.into();
		self
	}

	pub fn height(mut self, height: impl Into<DefiniteLength>) -> Self {
		self.height = height.into();
		self
	}

	#[allow(dead_code)]
	pub fn disabled(mut self, disabled: bool) -> Self {
		self.disabled = disabled;
		self
	}

	#[allow(dead_code)]
	pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
		self.on_click = Some(Box::new(handler));
		self
	}
}

impl RenderOnce for Button {
	fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
		let group: SharedString = format!("button-{:?}", self.id).into();
		let disabled = self.disabled;

		// Inner border: #18181C by default, #202227 on hover, hidden while pressed.
		let inner_border = bottom_shade(color::surface())
			.id("inner-border")
			.when(!disabled, |this| {
				this.group_hover(group.clone(), |style| style.bg(color::surface_raised()))
					.group_active(group.clone(), |style| style.bg(color::transparent()))
			});

		let label = div()
			.relative()
			.w_full()
			.px(u(4.0))
			.text_center()
			.overflow_hidden()
			.whitespace_nowrap()
			.child(self.label);

		div()
			.id(self.id)
			.group(group)
			.relative()
			.flex()
			.flex_none()
			.items_center()
			.justify_center()
			.w(self.width)
			.h(self.height)
			.rounded(u(3.0))
			.border(u(1.0))
			.overflow_hidden()
			.font_family(FONT_FAMILY)
			.font_weight(FontWeight::BOLD)
			.text_size(u(TEXT_SIZE))
			.line_height(u(TEXT_LINE_HEIGHT))
			.text_color(color::text())
			.map(|this| {
				if disabled {
					this.bg(color::app_bg()).border_color(color::surface())
				} else {
					this.bg(color::surface_raised())
						.border_color(color::surface_raised())
						.cursor_pointer()
						.hover(|style| {
							style
								.bg(color::surface_selected())
								.border_color(color::accent())
						})
						.active(|style| {
							style
								.bg(color::accent())
								.border_color(color::accent())
								.text_color(color::surface_raised())
						})
				}
			})
			.when_some(self.on_click.filter(|_| !disabled), |this, handler| {
				this.on_click(move |event, window, cx| handler(event, window, cx))
			})
			.child(inner_border)
			.child(label)
	}
}
