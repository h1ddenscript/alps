//! Dropdown — Figma component set "Dropdown" (Default / Hover / Selected / Open / Disabled).
//!
//! "Selected" is the focused state (trigger highlighted, chevron in accent).
//! "Open" shows the options menu 3px below the trigger; the menu flips above
//! the trigger when there is no room below it in the window.

use std::{cell::Cell, rc::Rc};

use gpui::{
	Anchor, App, Bounds, Context, EventEmitter, FocusHandle, Focusable, FontWeight, KeyBinding,
	MouseButton, MouseDownEvent, Pixels, SharedString, Window, actions, anchored, canvas, deferred,
	div, point, prelude::*, px, svg,
};

use crate::assets::icon;
use crate::components::bottom_shade;
use crate::theme::{FONT_FAMILY, REM_BASE, TEXT_LINE_HEIGHT, TEXT_SIZE, color, u};

actions!(dropdown, [Toggle, Close, SelectPrevious, SelectNext]);

const CONTEXT: &str = "Dropdown";

pub fn bind_keys(cx: &mut App) {
	cx.bind_keys([
		KeyBinding::new("enter", Toggle, Some(CONTEXT)),
		KeyBinding::new("space", Toggle, Some(CONTEXT)),
		KeyBinding::new("escape", Close, Some(CONTEXT)),
		KeyBinding::new("up", SelectPrevious, Some(CONTEXT)),
		KeyBinding::new("down", SelectNext, Some(CONTEXT)),
	]);
}

/// Emitted when the user picks an option.
pub struct DropdownChanged(#[allow(dead_code)] pub usize);

pub struct Dropdown {
	focus_handle: FocusHandle,
	placeholder: SharedString,
	options: Vec<SharedString>,
	selected: Option<usize>,
	open: bool,
	disabled: bool,
	trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl EventEmitter<DropdownChanged> for Dropdown {}

impl Dropdown {
	pub fn new(
		placeholder: impl Into<SharedString>,
		options: impl IntoIterator<Item = impl Into<SharedString>>,
		cx: &mut Context<Self>,
	) -> Self {
		Self {
			focus_handle: cx.focus_handle().tab_stop(true),
			placeholder: placeholder.into(),
			options: options.into_iter().map(Into::into).collect(),
			selected: None,
			open: false,
			disabled: false,
			trigger_bounds: Rc::default(),
		}
	}

	pub fn selected_index(&self) -> Option<usize> {
		self.selected
	}

	pub fn with_selected(mut self, index: usize) -> Self {
		self.selected = (index < self.options.len()).then_some(index);
		self
	}

	pub fn selected(&self) -> Option<&SharedString> {
		self.selected.and_then(|index| self.options.get(index))
	}

	#[allow(dead_code)]
	pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
		self.disabled = disabled;
		self.open &= !disabled;
		self.focus_handle = self.focus_handle.clone().tab_stop(!disabled);
		cx.notify();
	}

	fn label(&self) -> SharedString {
		self.selected()
			.cloned()
			.unwrap_or_else(|| self.placeholder.clone())
	}

	fn toggle(&mut self, _: &Toggle, window: &mut Window, cx: &mut Context<Self>) {
		if self.disabled {
			return;
		}
		self.open = !self.open;
		window.focus(&self.focus_handle, cx);
		cx.notify();
	}

	fn close(&mut self, _: &Close, _window: &mut Window, cx: &mut Context<Self>) {
		self.open = false;
		cx.notify();
	}

	fn select_previous(&mut self, _: &SelectPrevious, _window: &mut Window, cx: &mut Context<Self>) {
		let index = match self.selected {
			Some(0) | None => 0,
			Some(index) => index - 1,
		};
		self.select(index, cx);
	}

	fn select_next(&mut self, _: &SelectNext, _window: &mut Window, cx: &mut Context<Self>) {
		let last = self.options.len().saturating_sub(1);
		let index = self.selected.map_or(0, |index| (index + 1).min(last));
		self.select(index, cx);
	}

	/// Selects an option (emitting [`DropdownChanged`] if it changes).
	pub fn set_selected(&mut self, index: usize, cx: &mut Context<Self>) {
		self.select(index, cx);
	}

	fn select(&mut self, index: usize, cx: &mut Context<Self>) {
		if self.disabled || index >= self.options.len() {
			return;
		}
		if self.selected != Some(index) {
			self.selected = Some(index);
			cx.emit(DropdownChanged(index));
		}
		cx.notify();
	}

	fn on_mouse_down_out(&mut self, event: &MouseDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
		// Clicks on the trigger are handled by its own toggle.
		let on_trigger = self
			.trigger_bounds
			.get()
			.is_some_and(|bounds| bounds.contains(&event.position));
		if self.open && !on_trigger {
			self.open = false;
			cx.notify();
		}
	}

	fn render_trigger(&self, focused: bool, cx: &mut Context<Self>) -> impl IntoElement {
		let disabled = self.disabled;
		let highlighted = !disabled && (focused || self.open);

		let (chevron, chevron_color) = if disabled {
			(icon::CHEVRON_DOWN_DISABLED, color::border())
		} else if self.open {
			(icon::CHEVRON_UP, color::accent())
		} else if highlighted {
			(icon::CHEVRON_DOWN_SELECTED, color::accent())
		} else {
			(icon::CHEVRON_DOWN, color::text())
		};

		let bounds_cell = self.trigger_bounds.clone();

		div()
			.id("dropdown-trigger")
			.relative()
			.w_full()
			.h(u(18.0))
			.rounded(u(3.0))
			.border(u(1.0))
			.overflow_hidden()
			.map(|this| {
				if disabled {
					this.bg(color::app_bg()).border_color(color::surface())
				} else if highlighted {
					this.bg(color::surface_selected())
						.border_color(color::accent())
						.cursor_pointer()
				} else {
					this.bg(color::surface())
						.border_color(color::border())
						.cursor_pointer()
						.hover(|style| {
							style
								.bg(color::surface_raised())
								.border_color(color::border_hover())
						})
				}
			})
			.when(!disabled, |this| {
				this.on_click(cx.listener(|this, _, window, cx| this.toggle(&Toggle, window, cx)))
			})
			// Records the trigger's window bounds so the menu can attach to it.
			.child(
				canvas(move |bounds, _, _| bounds_cell.set(Some(bounds)), |_, _, _, _| {})
					.absolute()
					.size_full(),
			)
			.child(bottom_shade(if disabled {
				color::app_bg()
			} else {
				color::surface_raised()
			}))
			.child(
				div()
					.absolute()
					.top_0()
					.bottom_0()
					.left(u(4.0))
					.right(u(20.0))
					.flex()
					.items_center()
					.overflow_hidden()
					.whitespace_nowrap()
					.text_color(if disabled { color::border() } else { color::text() })
					.child(self.label()),
			)
			.child(
				div()
					.absolute()
					.top_0()
					.bottom_0()
					.right(u(4.0))
					.flex()
					.items_center()
					.child(
						svg()
							.path(chevron)
							.w(u(8.0))
							.h(u(6.0))
							.text_color(chevron_color),
					),
			)
	}

	fn render_menu(&self, trigger: Bounds<Pixels>, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
		let gap = window.rem_size() * (3.0 / REM_BASE);

		let options = self.options.iter().enumerate().map(|(index, option)| {
			let is_selected = self.selected == Some(index);
			div()
				.id(index)
				.flex()
				.flex_none()
				.items_center()
				.gap(u(4.0))
				.w_full()
				.h(u(16.0))
				.pl(u(3.0))
				.pr(u(4.0))
				.rounded(u(2.0))
				.overflow_hidden()
				.cursor_pointer()
				.map(|this| {
					if is_selected {
						this.bg(color::surface_selected())
					} else {
						this.hover(|style| style.bg(color::surface_raised()))
					}
				})
				.on_click(cx.listener(move |this, _, window, cx| {
					this.select(index, cx);
					this.open = false;
					window.focus(&this.focus_handle, cx);
				}))
				.child(
					div()
						.flex_1()
						.min_w_0()
						.overflow_hidden()
						.whitespace_nowrap()
						.child(option.clone()),
				)
				.when(is_selected, |this| {
					this.child(
						svg()
							.path(icon::CHECK)
							.flex_none()
							.w(u(8.0))
							.h(u(6.0))
							.text_color(color::accent()),
					)
				})
		});

		deferred(
			anchored()
				.attach(trigger, Anchor::BottomLeft)
				.offset(point(px(0.), gap))
				.child(
					div()
						.id("dropdown-menu")
						.occlude()
						.flex()
						.flex_col()
						.gap(u(1.0))
						.w(trigger.size.width)
						.p(u(3.0))
						.bg(color::surface())
						.border(u(1.0))
						.border_color(color::border())
						.rounded(u(3.0))
						.overflow_hidden()
						.font_family(FONT_FAMILY)
						.font_weight(FontWeight::BOLD)
						.text_size(u(TEXT_SIZE))
						.line_height(u(TEXT_LINE_HEIGHT))
						.text_color(color::text())
						// Keep focus on the dropdown while picking an option.
						.on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
						.on_mouse_down_out(cx.listener(Self::on_mouse_down_out))
						.children(options),
				),
		)
		.priority(1)
	}
}

impl Render for Dropdown {
	fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
		let focused = self.focus_handle.is_focused(window);
		if self.open && !focused {
			// Focus moved elsewhere (e.g. Tab): collapse the menu.
			self.open = false;
		}

		div()
			.relative()
			.w_full()
			.font_family(FONT_FAMILY)
			.font_weight(FontWeight::BOLD)
			.text_size(u(TEXT_SIZE))
			.line_height(u(TEXT_LINE_HEIGHT))
			.when(!self.disabled, |this| {
				this.key_context(CONTEXT)
					.track_focus(&self.focus_handle)
					.on_action(cx.listener(Self::toggle))
					.on_action(cx.listener(Self::close))
					.on_action(cx.listener(Self::select_previous))
					.on_action(cx.listener(Self::select_next))
			})
			.child(self.render_trigger(focused, cx))
			.when_some(
				self.trigger_bounds.get().filter(|_| self.open),
				|this, trigger| this.child(self.render_menu(trigger, window, cx)),
			)
	}
}

impl Focusable for Dropdown {
	fn focus_handle(&self, _: &App) -> FocusHandle {
		self.focus_handle.clone()
	}
}
