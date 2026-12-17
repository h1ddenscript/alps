//! The "AppExample" frame from the Figma BarcodeApp page.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
	AnyElement, App, Context, Entity, FocusHandle, Focusable, FontWeight, Image, ImageFormat,
	IntoElement, KeyBinding, ObjectFit, ParentElement, Render, SharedString, Styled, StyledImage,
	Subscription, Task, Window, actions, div, img, prelude::*, px, size, svg,
};

use crate::assets::icon;
use crate::components::dropdown::DropdownChanged;
use crate::components::text_box::{Submitted, TextChanged};
use crate::components::{Button, Dropdown, TextBox};
use crate::iposg::{Iposg, LookupError, Product};
use crate::label::{LabelFields, LabelInput, LabelTemplate, Unit, label_fields};
use crate::printer::{LabelPrinter, PrinterStatus};
use crate::theme::{
	APP_HEIGHT, APP_WIDTH, FONT_FAMILY, FOOTER_SIZE, REM_BASE, SCALES, TITLE_SIZE, color, u,
};

actions!(app, [ScaleUp, ScaleDown, ResetScale, FocusNext, FocusPrevious]);

pub fn bind_keys(cx: &mut App) {
	cx.bind_keys([
		KeyBinding::new(secondary!("="), ScaleUp, None),
		KeyBinding::new(secondary!("+"), ScaleUp, None),
		KeyBinding::new(secondary!("-"), ScaleDown, None),
		KeyBinding::new(secondary!("0"), ResetScale, None),
		KeyBinding::new("tab", FocusNext, None),
		KeyBinding::new("shift-tab", FocusPrevious, None),
	]);
}

/// Wait after the last edit before re-rendering the preview.
const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(250);
/// How often the printer's connection is checked.
const STATUS_INTERVAL: Duration = Duration::from_secs(5);
/// How long "Printed" / an error stays in the footer.
const PRINT_MESSAGE_DURATION: Duration = Duration::from_secs(5);
/// Pixel width requested from b-PAC: 4× the 132px preview slot, so it stays
/// sharp at higher UI and display scales.
const PREVIEW_WIDTH_PX: u32 = 132 * 4;

/// Window content size for a given UI scale.
pub fn window_size(scale: f32) -> gpui::Size<gpui::Pixels> {
	size(px(APP_WIDTH * scale), px(APP_HEIGHT * scale))
}

enum PrintState {
	Idle,
	Printing,
	Printed,
	Failed(SharedString),
}

/// Barcode lookup progress, shown to the right of the barcode box.
enum LookupState {
	Idle,
	Fetching,
	Found,
	NotFound,
	Failed(LookupError),
}

pub struct AppExample {
	focus_handle: FocusHandle,
	scale: f32,
	barcode: Entity<TextBox>,
	product_name: Entity<TextBox>,
	price: Entity<TextBox>,
	contents: Entity<TextBox>,
	contents_type: Entity<Dropdown>,
	label_type: Entity<Dropdown>,

	iposg: Iposg,
	lookup_state: LookupState,
	lookup_task: Option<Task<()>>,

	printer: LabelPrinter,
	printer_status: PrinterStatus,
	preview: Option<Arc<Image>>,
	preview_error: Option<SharedString>,
	print_state: PrintState,
	preview_task: Option<Task<()>>,
	print_task: Option<Task<()>>,
	_status_task: Task<()>,
	_subscriptions: Vec<Subscription>,
}

impl AppExample {
	pub fn new(scale: f32, window: &mut Window, cx: &mut Context<Self>) -> Self {
		window.set_rem_size(px(REM_BASE * scale));

		let barcode = cx.new(|cx| TextBox::new("Barcode", cx));
		let product_name = cx.new(|cx| TextBox::new("Product Name", cx));
		let price = cx.new(|cx| TextBox::new("Price", cx));
		let contents = cx.new(|cx| TextBox::new("Contents", cx));
		let contents_type = cx.new(|cx| Dropdown::new("Type", Unit::ALL.map(Unit::symbol), cx));
		let label_type = cx.new(|cx| {
			Dropdown::new(
				"Default",
				LabelTemplate::ALL.map(LabelTemplate::display_name),
				cx,
			)
			.with_selected(0)
		});

		let mut subscriptions = Vec::new();
		subscriptions.push(cx.subscribe(&barcode, |this, _, _: &Submitted, cx| {
			this.look_up_barcode(cx)
		}));
		subscriptions.push(cx.subscribe(&barcode, |this, _, _: &TextChanged, cx| {
			// A result no longer applies once the barcode is edited.
			if !matches!(this.lookup_state, LookupState::Fetching) {
				this.lookup_state = LookupState::Idle;
			}
			cx.notify();
		}));
		for text_box in [&barcode, &product_name, &price, &contents] {
			subscriptions.push(cx.subscribe(text_box, |this, _, _: &TextChanged, cx| {
				this.schedule_preview(cx)
			}));
		}
		subscriptions.push(cx.subscribe(&contents_type, |this, _, _: &DropdownChanged, cx| {
			this.schedule_preview(cx)
		}));
		subscriptions.push(cx.subscribe(&label_type, |this, _, _: &DropdownChanged, cx| {
			this.schedule_preview(cx)
		}));

		let printer = LabelPrinter::start();
		let status_task = Self::poll_printer_status(printer.clone(), cx);

		let mut this = Self {
			focus_handle: cx.focus_handle(),
			scale,
			barcode,
			product_name,
			price,
			contents,
			contents_type,
			label_type,
			iposg: Iposg::new(),
			lookup_state: LookupState::Idle,
			lookup_task: None,
			printer,
			printer_status: PrinterStatus::Checking,
			preview: None,
			preview_error: None,
			print_state: PrintState::Idle,
			preview_task: None,
			print_task: None,
			_status_task: status_task,
			_subscriptions: subscriptions,
		};
		this.schedule_preview(cx);
		this
	}

	/// Fetches the product for the typed barcode from iPOSG and fills in the
	/// name, price and (when the name has one) contents.
	fn look_up_barcode(&mut self, cx: &mut Context<Self>) {
		let barcode: String = self
			.barcode
			.read(cx)
			.text()
			.chars()
			.filter(|c| !c.is_whitespace() && *c != '-')
			.collect();
		if barcode.is_empty() {
			return;
		}
		self.lookup_state = LookupState::Fetching;
		cx.notify();

		let iposg = self.iposg.clone();
		self.lookup_task = Some(cx.spawn(async move |this, cx| {
			let query = barcode.clone();
			let result = cx
				.background_executor()
				.spawn(async move { iposg.lookup(&query) })
				.await;
			let _ = this.update(cx, |this, cx| {
				this.lookup_state = match result {
					Ok(Some(product)) => {
						this.fill_product(product, cx);
						LookupState::Found
					}
					Ok(None) => LookupState::NotFound,
					Err(error) => LookupState::Failed(error),
				};
				cx.notify();
			});
		}));
	}

	fn fill_product(&mut self, product: Product, cx: &mut Context<Self>) {
		self.product_name.update(cx, |text_box, cx| text_box.set_text(product.name, cx));
		if let Some(price) = product.price {
			self.price.update(cx, |text_box, cx| text_box.set_text(price, cx));
		}
		if let Some((quantity, unit)) = product.contents {
			self.contents.update(cx, |text_box, cx| text_box.set_text(quantity, cx));
			if let Some(index) = Unit::ALL.iter().position(|&u| u == unit) {
				self.contents_type
					.update(cx, |dropdown, cx| dropdown.set_selected(index, cx));
			}
		}
	}

	/// The template picked in the label_type dropdown.
	fn template(&self, cx: &App) -> LabelTemplate {
		self.label_type
			.read(cx)
			.selected_index()
			.and_then(|index| LabelTemplate::ALL.get(index).copied())
			.unwrap_or(LabelTemplate::Default)
	}

	/// The label values from the form, and whether the barcode is usable.
	fn label_fields(&self, cx: &App) -> (LabelFields, Result<(), &'static str>) {
		let unit = self
			.contents_type
			.read(cx)
			.selected_index()
			.and_then(|index| Unit::ALL.get(index).copied());
		label_fields(&LabelInput {
			product: self.product_name.read(cx).text(),
			price: self.price.read(cx).text(),
			contents: self.contents.read(cx).text(),
			unit,
			barcode: self.barcode.read(cx).text(),
		})
	}

	/// Re-renders the preview shortly after the last change. A newer call
	/// replaces (and cancels) the pending one.
	fn schedule_preview(&mut self, cx: &mut Context<Self>) {
		let printer = self.printer.clone();
		self.preview_task = Some(cx.spawn(async move |this, cx| {
			cx.background_executor().timer(PREVIEW_DEBOUNCE).await;
			let Ok((template, fields)) =
				this.update(cx, |this, cx| (this.template(cx), this.label_fields(cx).0))
			else {
				return;
			};
			let result = printer.preview(template, fields, PREVIEW_WIDTH_PX).await;
			let _ = this.update(cx, |this, cx| {
				match result {
					Ok(bmp) => {
						this.preview = Some(Arc::new(Image::from_bytes(ImageFormat::Bmp, bmp)));
						this.preview_error = None;
					}
					Err(error) => this.preview_error = Some(error.into()),
				}
				cx.notify();
			});
		}));
	}

	fn poll_printer_status(printer: LabelPrinter, cx: &mut Context<Self>) -> Task<()> {
		cx.spawn(async move |this, cx| {
			loop {
				let Ok(template) = this.update(cx, |this, cx| this.template(cx)) else {
					return;
				};
				let status = printer.status(template).await;
				let updated = this.update(cx, |this, cx| {
					if this.printer_status != status {
						this.printer_status = status;
						cx.notify();
					}
				});
				if updated.is_err() {
					return;
				}
				cx.background_executor().timer(STATUS_INTERVAL).await;
			}
		})
	}

	fn can_print(&self, cx: &App) -> bool {
		self.printer_status.is_online()
			&& !matches!(self.print_state, PrintState::Printing)
			&& self.label_fields(cx).1.is_ok()
	}

	fn print(&mut self, cx: &mut Context<Self>) {
		if !self.can_print(cx) {
			return;
		}
		let template = self.template(cx);
		let (fields, _) = self.label_fields(cx);
		let printer = self.printer.clone();
		self.print_state = PrintState::Printing;
		cx.notify();

		self.print_task = Some(cx.spawn(async move |this, cx| {
			let result = printer.print(template, fields).await;
			let _ = this.update(cx, |this, cx| {
				this.print_state = match result {
					Ok(()) => PrintState::Printed,
					Err(error) => PrintState::Failed(error.into()),
				};
				cx.notify();
			});
			cx.background_executor().timer(PRINT_MESSAGE_DURATION).await;
			let _ = this.update(cx, |this, cx| {
				this.print_state = PrintState::Idle;
				cx.notify();
			});
		}));
	}

	fn set_scale(&mut self, scale: f32, window: &mut Window, cx: &mut Context<Self>) {
		// Always resize, so this also restores the exact design size after a manual resize.
		self.scale = scale;
		window.set_rem_size(px(REM_BASE * scale));
		window.resize(window_size(scale));
		cx.notify();
	}

	fn scale_up(&mut self, _: &ScaleUp, window: &mut Window, cx: &mut Context<Self>) {
		let next = SCALES.iter().copied().find(|&s| s > self.scale).unwrap_or(self.scale);
		self.set_scale(next, window, cx);
	}

	fn scale_down(&mut self, _: &ScaleDown, window: &mut Window, cx: &mut Context<Self>) {
		let next = SCALES.iter().rev().copied().find(|&s| s < self.scale).unwrap_or(self.scale);
		self.set_scale(next, window, cx);
	}

	fn reset_scale(&mut self, _: &ResetScale, window: &mut Window, cx: &mut Context<Self>) {
		self.set_scale(SCALES[0], window, cx);
	}

	fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
		window.focus_next(cx);
	}

	fn focus_previous(&mut self, _: &FocusPrevious, window: &mut Window, cx: &mut Context<Self>) {
		window.focus_prev(cx);
	}

	/// Footer status: the latest print result, then a barcode problem, then the printer.
	fn status_message(&self, cx: &App) -> (SharedString, Option<gpui::Rgba>) {
		match &self.print_state {
			PrintState::Printing => return ("Printing…".into(), None),
			PrintState::Printed => return ("Printed".into(), Some(color::status_online())),
			PrintState::Failed(error) => return (error.clone(), Some(color::status_offline())),
			PrintState::Idle => {}
		}
		if let LookupState::Failed(error) = &self.lookup_state {
			return (error.to_string().into(), Some(color::status_offline()));
		}
		if !self.barcode.read(cx).text().is_empty()
			&& let Err(reason) = self.label_fields(cx).1
		{
			return (reason.into(), Some(color::status_offline()));
		}
		match &self.printer_status {
			PrinterStatus::Checking => ("Checking printer…".into(), None),
			PrinterStatus::Online(name) => (name.clone().into(), None),
			PrinterStatus::Offline(name) => (format!("{name} · Offline").into(), None),
			PrinterStatus::Unavailable(error) => (error.clone().into(), Some(color::status_offline())),
		}
	}

	fn render_preview(&self) -> impl IntoElement {
		let content: Option<AnyElement> = if let Some(image) = &self.preview {
			Some(
				img(image.clone())
					.size_full()
					.object_fit(ObjectFit::Contain)
					.into_any_element(),
			)
		} else {
			self.preview_error.as_ref().map(|error| {
				div()
					.w_full()
					.px(u(14.0))
					.text_size(u(FOOTER_SIZE))
					.font_weight(FontWeight::MEDIUM)
					.text_color(color::border())
					.child(error.clone())
					.into_any_element()
			})
		};

		div()
			.id("preview-image")
			.flex()
			.items_center()
			.justify_center()
			.h(u(98.0))
			.w_full()
			.overflow_hidden()
			.children(content)
	}
}

/// Panel heading ("ALPS", "PREVIEW"): Bold 10, bottom-aligned in a 12px box.
fn panel_title(text: &'static str) -> impl IntoElement {
	div()
		.flex()
		.items_end()
		.h(u(12.0))
		.text_size(u(TITLE_SIZE))
		.line_height(u(12.0))
		.font_weight(FontWeight::BOLD)
		.text_color(color::border())
		.child(text)
}

/// Short lookup status next to the barcode box.
fn lookup_indicator(state: &LookupState) -> Option<impl IntoElement> {
	let (text, text_color) = match state {
		LookupState::Idle => return None,
		LookupState::Fetching => ("Fetching…", color::border_hover()),
		LookupState::Found => ("Success", color::status_online()),
		LookupState::NotFound => ("No Product Found", color::status_offline()),
		LookupState::Failed(LookupError::NotSetUp(_)) => ("iPOSG Not Set Up", color::status_offline()),
		LookupState::Failed(LookupError::SignInFailed(_)) => ("Sign-in Failed", color::status_offline()),
		LookupState::Failed(LookupError::Failed(_)) => ("Fetch Failed", color::status_offline()),
	};
	Some(
		div()
			.min_w_0()
			.overflow_hidden()
			.whitespace_nowrap()
			.text_ellipsis()
			.text_size(u(FOOTER_SIZE))
			.font_weight(FontWeight::MEDIUM)
			.text_color(text_color)
			.child(text),
	)
}

/// Small dot showing whether the label printer is connected.
fn printer_indicator(status: &PrinterStatus) -> impl IntoElement {
	let dot_color = match status {
		PrinterStatus::Online(_) => color::status_online(),
		PrinterStatus::Offline(_) | PrinterStatus::Unavailable(_) => color::status_offline(),
		PrinterStatus::Checking => color::border(),
	};
	div()
		.flex_none()
		.size(u(5.0))
		.rounded_full()
		.bg(dot_color)
}

/// An icon followed by its field(s), 18px tall with a 9px gap.
fn form_row(icon_path: &'static str, field: impl IntoElement) -> impl IntoElement {
	div()
		.flex()
		.items_center()
		.gap(u(9.0))
		.h(u(18.0))
		.child(
			svg()
				.path(icon_path)
				.flex_none()
				.size(u(12.0))
				.text_color(color::border()),
		)
		.child(field)
}

fn sized(width: Option<f32>, child: impl IntoElement) -> AnyElement {
	match width {
		Some(width) => div().flex_none().w(u(width)).child(child).into_any_element(),
		None => div().flex_1().min_w_0().child(child).into_any_element(),
	}
}

impl Render for AppExample {
	fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
		let form = div()
			.flex()
			.flex_col()
			.flex_1()
			.min_w_0()
			.pt(u(16.0))
			.px(u(15.0))
			.child(panel_title("ALPS"))
			.child(
				div()
					.flex()
					.flex_col()
					.gap(u(6.0))
					.mt(u(6.0))
					.child(form_row(
						icon::BARCODE,
						div()
							.flex()
							.flex_1()
							.min_w_0()
							.items_center()
							.gap(u(7.0))
							.child(sized(Some(78.0), self.barcode.clone()))
							.children(lookup_indicator(&self.lookup_state)),
					))
					.child(form_row(icon::PRODUCT, sized(None, self.product_name.clone())))
					.child(form_row(icon::PRICE, sized(None, self.price.clone())))
					.child(form_row(
						icon::CONTENTS,
						div()
							.flex()
							.flex_1()
							.min_w_0()
							.gap(u(7.0))
							.child(sized(None, self.contents.clone()))
							.child(sized(Some(49.0), self.contents_type.clone())),
					))
					.child(form_row(icon::IMAGE, sized(None, self.label_type.clone()))),
			);

		let printing = matches!(self.print_state, PrintState::Printing);
		let preview = div()
			.flex()
			.flex_col()
			.flex_none()
			.w(u(132.0))
			.border_l(u(1.0))
			.border_color(color::surface_raised())
			.child(
				div()
					.flex()
					.items_end()
					.justify_between()
					.pt(u(16.0))
					.pl(u(14.0))
					.pr(u(15.0))
					.child(panel_title("PREVIEW"))
					.child(div().pb(u(3.5)).child(printer_indicator(&self.printer_status))),
			)
			.child(self.render_preview())
			.child(
				div().pt(u(16.0)).pl(u(14.0)).child(
					Button::new("print", if printing { "Printing…" } else { "Print" })
						.width(u(102.0))
						.height(u(19.0))
						.disabled(!self.can_print(cx))
						.on_click(cx.listener(|this, _, _, cx| this.print(cx))),
				),
			);

		let (status_text, status_color) = self.status_message(cx);

		div()
			.id("app-example")
			.key_context("AppExample")
			.track_focus(&self.focus_handle)
			.on_action(cx.listener(Self::scale_up))
			.on_action(cx.listener(Self::scale_down))
			.on_action(cx.listener(Self::reset_scale))
			.on_action(cx.listener(Self::focus_next))
			.on_action(cx.listener(Self::focus_previous))
			.size_full()
			.flex()
			.flex_col()
			.overflow_hidden()
			.bg(color::app_bg())
			.font_family(FONT_FAMILY)
			.child(div().flex().flex_1().min_h_0().child(form).child(preview))
			// Divider ("Line 1").
			.child(div().flex_none().h(u(1.0)).w_full().bg(color::surface_raised()))
			.child(
				div()
					.flex()
					.flex_none()
					.items_center()
					.justify_between()
					.gap(u(8.0))
					.h(u(17.0))
					.pl(u(15.0))
					.pr(u(15.0))
					.text_size(u(FOOTER_SIZE))
					.font_weight(FontWeight::MEDIUM)
					.text_color(color::border())
					.whitespace_nowrap()
					.child(
						div()
							.flex_none()
							.child(SharedString::new_static("Awesome Label Printing Software · 0.0.1")),
					)
					.child(
						div()
							.min_w_0()
							.overflow_hidden()
							.text_ellipsis()
							.when_some(status_color, |this, color| this.text_color(color))
							.child(status_text),
					),
			)
	}
}

impl Focusable for AppExample {
	fn focus_handle(&self, _: &App) -> FocusHandle {
		self.focus_handle.clone()
	}
}
