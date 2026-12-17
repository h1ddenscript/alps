//! Label printing through Brother b-PAC3.
//!
//! b-PAC is a single-threaded COM component, so one worker thread owns it and
//! the UI talks to it through [`LabelPrinter`], whose methods are async.

#[cfg(windows)]
mod bpac;

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use futures_channel::oneshot;

use crate::label::{LabelFields, LabelTemplate};

/// Whether the template's printer can be reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrinterStatus {
	Checking,
	Online(String),
	Offline(String),
	/// b-PAC is missing or failed; the message says why.
	Unavailable(String),
}

impl PrinterStatus {
	pub fn is_online(&self) -> bool {
		matches!(self, PrinterStatus::Online(_))
	}
}

enum Request {
	Preview {
		template: LabelTemplate,
		fields: LabelFields,
		width: u32,
		reply: oneshot::Sender<Result<Vec<u8>, String>>,
	},
	Print {
		template: LabelTemplate,
		fields: LabelFields,
		reply: oneshot::Sender<Result<(), String>>,
	},
	Status {
		template: LabelTemplate,
		reply: oneshot::Sender<PrinterStatus>,
	},
}

/// Handle to the b-PAC worker thread. Cheap to clone.
#[derive(Clone)]
pub struct LabelPrinter {
	requests: mpsc::Sender<Request>,
}

impl LabelPrinter {
	/// Writes the bundled templates to a temp folder (b-PAC opens files by
	/// path) and starts the worker thread.
	pub fn start() -> Self {
		let (requests, receiver) = mpsc::channel();
		std::thread::Builder::new()
			.name("b-pac".into())
			.spawn(move || worker(receiver))
			.expect("failed to start the b-PAC thread");
		Self { requests }
	}

	pub async fn preview(
		&self,
		template: LabelTemplate,
		fields: LabelFields,
		width: u32,
	) -> Result<Vec<u8>, String> {
		let (reply, response) = oneshot::channel();
		self.send(Request::Preview {
			template,
			fields,
			width,
			reply,
		})?;
		response.await.map_err(|_| stopped())?
	}

	pub async fn print(&self, template: LabelTemplate, fields: LabelFields) -> Result<(), String> {
		let (reply, response) = oneshot::channel();
		self.send(Request::Print {
			template,
			fields,
			reply,
		})?;
		response.await.map_err(|_| stopped())?
	}

	pub async fn status(&self, template: LabelTemplate) -> PrinterStatus {
		let (reply, response) = oneshot::channel();
		if let Err(error) = self.send(Request::Status { template, reply }) {
			return PrinterStatus::Unavailable(error);
		}
		response
			.await
			.unwrap_or_else(|_| PrinterStatus::Unavailable(stopped()))
	}

	fn send(&self, request: Request) -> Result<(), String> {
		self.requests.send(request).map_err(|_| stopped())
	}
}

fn stopped() -> String {
	"The label printer service stopped".to_owned()
}

/// Writes the bundled templates where b-PAC can open them, returning the folder.
///
/// Uses a shared temp folder, leaving files alone when they already match (another
/// running ALPS may have them open). If they differ and are locked, falls back to a
/// folder for this process.
fn write_templates() -> Result<PathBuf, String> {
	let shared = std::env::temp_dir().join("alps").join("labels");
	match write_templates_to(&shared) {
		Ok(()) => Ok(shared),
		Err(_) => {
			let own = shared.join(std::process::id().to_string());
			write_templates_to(&own)?;
			Ok(own)
		}
	}
}

fn write_templates_to(dir: &Path) -> Result<(), String> {
	std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
	for template in LabelTemplate::ALL {
		let path = dir.join(template.file_name());
		if std::fs::read(&path).is_ok_and(|existing| existing == template.bytes()) {
			continue;
		}
		std::fs::write(&path, template.bytes())
			.map_err(|e| format!("Could not write {}: {e}", path.display()))?;
	}
	Ok(())
}

#[cfg(windows)]
fn worker(requests: mpsc::Receiver<Request>) {
	let started = write_templates().and_then(|dir| Ok((dir, bpac::Session::new()?)));
	let (template_dir, mut session) = match started {
		Ok(started) => started,
		Err(error) => return fail_all(requests, error),
	};

	let path = |template: LabelTemplate| template_dir.join(template.file_name()).to_string_lossy().into_owned();

	for request in requests {
		match request {
			Request::Preview {
				template,
				fields,
				width,
				reply,
			} => {
				let result = session
					.open(&path(template))
					.and_then(|()| session.set_texts(fields.objects()))
					.and_then(|()| session.preview_bmp(width));
				let _ = reply.send(result);
			}
			Request::Print {
				template,
				fields,
				reply,
			} => {
				let result = session
					.open(&path(template))
					.and_then(|()| session.set_texts(fields.objects()))
					.and_then(|()| session.print("ALPS label"));
				let _ = reply.send(result);
			}
			Request::Status { template, reply } => {
				let status = session
					.open(&path(template))
					.and_then(|()| session.printer_name())
					.and_then(|name| {
						let online = session.is_printer_online(&name)?;
						Ok(if online {
							PrinterStatus::Online(name)
						} else {
							PrinterStatus::Offline(name)
						})
					})
					.unwrap_or_else(PrinterStatus::Unavailable);
				let _ = reply.send(status);
			}
		}
	}
}

#[cfg(not(windows))]
fn worker(requests: mpsc::Receiver<Request>) {
	fail_all(requests, "Label printing needs Brother b-PAC on Windows".to_owned());
}

/// Answers every request with the same error.
fn fail_all(requests: mpsc::Receiver<Request>, error: String) {
	for request in requests {
		match request {
			Request::Preview { reply, .. } => {
				let _ = reply.send(Err(error.clone()));
			}
			Request::Print { reply, .. } => {
				let _ = reply.send(Err(error.clone()));
			}
			Request::Status { reply, .. } => {
				let _ = reply.send(PrinterStatus::Unavailable(error.clone()));
			}
		}
	}
}

#[cfg(all(test, windows))]
mod tests {
	use super::*;
	use crate::label::{LabelInput, Unit, label_fields};

	/// Renders both templates through the installed b-PAC and saves them to the
	/// temp folder. Needs b-PAC (not a printer): `cargo test -- --ignored`.
	#[test]
	#[ignore = "needs Brother b-PAC installed"]
	fn renders_previews_with_b_pac() {
		let printer = LabelPrinter::start();
		let (fields, barcode_ok) = label_fields(&LabelInput {
			product: "Pepsi Max",
			price: "1.95",
			contents: "250",
			unit: Some(Unit::Grams),
			barcode: "5000112684599",
		});
		assert_eq!(barcode_ok, Ok(()));

		for template in LabelTemplate::ALL {
			let bmp = futures_executor_block_on(printer.preview(template, fields.clone(), 528))
				.unwrap_or_else(|e| panic!("{template:?}: {e}"));
			assert_eq!(&bmp[..2], b"BM", "{template:?} did not return a BMP");
			let path = std::env::temp_dir().join(format!("alps_preview_{template:?}.bmp"));
			std::fs::write(&path, &bmp).unwrap();
			println!("{template:?}: {} bytes -> {}", bmp.len(), path.display());
		}
	}

	/// Minimal block_on so the test needs no async runtime.
	fn futures_executor_block_on<F: std::future::Future>(future: F) -> F::Output {
		use std::pin::pin;
		use std::sync::Arc;
		use std::task::{Context, Poll, Wake, Waker};

		struct ThreadWaker(std::thread::Thread);
		impl Wake for ThreadWaker {
			fn wake(self: Arc<Self>) {
				self.0.unpark();
			}
		}
		let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
		let mut cx = Context::from_waker(&waker);
		let mut future = pin!(future);
		loop {
			if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
				return output;
			}
			std::thread::park();
		}
	}
}
