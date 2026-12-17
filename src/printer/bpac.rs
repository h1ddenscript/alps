//! Minimal late-bound access to the Brother b-PAC3 COM API (`bpac.Document`).
//!
//! b-PAC is an automation (IDispatch) component, so calls go through
//! `GetIDsOfNames` + `Invoke`. All calls must stay on the thread that created
//! the session (it is initialised as a single-threaded apartment).

use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{SysAllocStringLen, VARIANT_BOOL};
use windows::Win32::System::Com::{
	CLSCTX_INPROC_SERVER, CLSIDFromProgID, COINIT_APARTMENTTHREADED, CoCreateInstance,
	CoInitializeEx, CoUninitialize, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET,
	DISPATCH_PROPERTYPUT, DISPPARAMS, EXCEPINFO, IDispatch, SAFEARRAY,
};
use windows::Win32::System::Ole::{
	DISPID_PROPERTYPUT, SafeArrayAccessData, SafeArrayGetLBound, SafeArrayGetUBound,
	SafeArrayUnaccessData,
};
use windows::Win32::System::Variant::{
	VARENUM, VARIANT, VT_ARRAY, VT_BOOL, VT_BSTR, VT_DISPATCH, VT_I4, VT_UI1, VariantClear,
};
use windows::core::{BSTR, GUID, PCWSTR, w};

pub type Result<T> = std::result::Result<T, String>;

/// `bpac::ExportType::bexBmp` — the only type `GetImageData` accepts.
const EXPORT_BMP: i32 = 0x4;
/// `bpac::PrintOptionConstants::bpoAutoCut` — cut after each label.
const PRINT_AUTO_CUT: i32 = 0x1;

/// An owned VARIANT, cleared on drop.
struct Var(VARIANT);

impl Drop for Var {
	fn drop(&mut self) {
		unsafe {
			let _ = VariantClear(&mut self.0);
		}
	}
}

impl Var {
	fn empty() -> Self {
		Var(VARIANT::default())
	}

	fn with(vt: VARENUM, set: impl FnOnce(&mut windows::Win32::System::Variant::VARIANT_0_0_0)) -> Self {
		let mut variant = VARIANT::default();
		unsafe {
			let inner = &mut *variant.Anonymous.Anonymous;
			inner.vt = vt;
			set(&mut inner.Anonymous);
		}
		Var(variant)
	}

	fn string(value: &str) -> Self {
		// `BSTR::from("")` is a null pointer, which b-PAC rejects ("Unspecified
		// error"); VB-style callers pass an allocated zero-length string instead.
		let bstr = if value.is_empty() {
			unsafe { SysAllocStringLen(Some(&[])) }
		} else {
			BSTR::from(value)
		};
		Self::with(VT_BSTR, |v| v.bstrVal = ManuallyDrop::new(bstr))
	}

	fn int(value: i32) -> Self {
		Self::with(VT_I4, |v| v.lVal = value)
	}

	fn vt(&self) -> VARENUM {
		unsafe { self.0.Anonymous.Anonymous.vt }
	}

	fn as_bool(&self) -> Option<bool> {
		(self.vt() == VT_BOOL).then(|| unsafe { self.0.Anonymous.Anonymous.Anonymous.boolVal } != VARIANT_BOOL(0))
	}

	fn as_string(&self) -> Option<String> {
		(self.vt() == VT_BSTR).then(|| unsafe { self.0.Anonymous.Anonymous.Anonymous.bstrVal.to_string() })
	}

	fn as_dispatch(&self) -> Option<IDispatch> {
		if self.vt() != VT_DISPATCH {
			return None;
		}
		unsafe { (*self.0.Anonymous.Anonymous.Anonymous.pdispVal).clone() }
	}

	/// Copies out a `VT_ARRAY | VT_UI1` byte array.
	fn as_bytes(&self) -> Option<Vec<u8>> {
		if self.vt() != VARENUM(VT_ARRAY.0 | VT_UI1.0) {
			return None;
		}
		unsafe {
			let array: *mut SAFEARRAY = self.0.Anonymous.Anonymous.Anonymous.parray;
			if array.is_null() {
				return None;
			}
			let lower = SafeArrayGetLBound(array, 1).ok()?;
			let upper = SafeArrayGetUBound(array, 1).ok()?;
			let len = usize::try_from(upper - lower + 1).ok()?;
			let mut data = std::ptr::null_mut();
			SafeArrayAccessData(array, &mut data).ok()?;
			let bytes = std::slice::from_raw_parts(data as *const u8, len).to_vec();
			let _ = SafeArrayUnaccessData(array);
			Some(bytes)
		}
	}
}

/// A late-bound automation object.
struct Dispatch(IDispatch);

impl Dispatch {
	fn invoke(&self, name: &str, flags: DISPATCH_FLAGS, args: Vec<Var>) -> Result<Var> {
		let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
		let names = [PCWSTR(wide.as_ptr())];
		let mut id = 0;
		unsafe { self.0.GetIDsOfNames(&GUID::zeroed(), names.as_ptr(), 1, 0, &mut id) }
			.map_err(|e| format!("b-PAC has no member {name}: {e}"))?;

		// IDispatch takes arguments in reverse order.
		let mut raw: Vec<VARIANT> = args
			.into_iter()
			.rev()
			.map(|mut arg| std::mem::take(&mut arg.0))
			.collect();
		let mut put_id = DISPID_PROPERTYPUT;
		let is_put = flags == DISPATCH_PROPERTYPUT;
		let params = DISPPARAMS {
			rgvarg: raw.as_mut_ptr(),
			rgdispidNamedArgs: if is_put { &mut put_id } else { std::ptr::null_mut() },
			cArgs: raw.len() as u32,
			cNamedArgs: u32::from(is_put),
		};

		let mut result = Var::empty();
		let mut exception = EXCEPINFO::default();
		let outcome = unsafe {
			self.0.Invoke(
				id,
				&GUID::zeroed(),
				0,
				flags,
				&params,
				Some(&mut result.0),
				Some(&mut exception),
				None,
			)
		};
		for arg in &mut raw {
			unsafe {
				let _ = VariantClear(arg);
			}
		}
		let description = unsafe {
			let text = exception.bstrDescription.to_string();
			ManuallyDrop::drop(&mut exception.bstrSource);
			ManuallyDrop::drop(&mut exception.bstrDescription);
			ManuallyDrop::drop(&mut exception.bstrHelpFile);
			text
		};
		outcome.map_err(|e| {
			if description.is_empty() {
				format!("b-PAC {name} failed: {e}")
			} else {
				format!("b-PAC {name} failed: {description}")
			}
		})?;
		Ok(result)
	}

	fn call(&self, name: &str, args: Vec<Var>) -> Result<Var> {
		self.invoke(name, DISPATCH_METHOD | DISPATCH_PROPERTYGET, args)
	}

	fn get(&self, name: &str) -> Result<Var> {
		self.invoke(name, DISPATCH_PROPERTYGET, Vec::new())
	}

	fn put(&self, name: &str, value: Var) -> Result<()> {
		self.invoke(name, DISPATCH_PROPERTYPUT, vec![value]).map(|_| ())
	}

	/// Calls a method that returns `VARIANT_BOOL` and fails on `false`.
	fn call_ok(&self, name: &str, args: Vec<Var>) -> Result<()> {
		match self.call(name, args)?.as_bool() {
			Some(true) => Ok(()),
			_ => Err(match self.get("ErrorCode").ok().and_then(|v| error_code(&v)) {
				Some(code) => format!("b-PAC {name} failed (error {code:#x})"),
				None => format!("b-PAC {name} failed"),
			}),
		}
	}
}

fn error_code(value: &Var) -> Option<i32> {
	(value.vt() == VT_I4).then(|| unsafe { value.0.Anonymous.Anonymous.Anonymous.lVal })
}

/// One `bpac.Document`, with at most one template open at a time.
pub struct Session {
	// Released explicitly in `drop`, before COM is uninitialised.
	document: ManuallyDrop<Dispatch>,
	open_path: Option<String>,
}

impl Session {
	pub fn new() -> Result<Self> {
		unsafe {
			CoInitializeEx(None, COINIT_APARTMENTTHREADED)
				.ok()
				.map_err(|e| format!("Could not start COM: {e}"))?;
			let clsid = CLSIDFromProgID(w!("bpac.Document"))
				.map_err(|_| "b-PAC is not installed (bpac.Document is not registered)".to_owned())?;
			let document: IDispatch = CoCreateInstance(&clsid, None, CLSCTX_INPROC_SERVER)
				.map_err(|e| format!("Could not start b-PAC: {e}"))?;
			Ok(Self {
				document: ManuallyDrop::new(Dispatch(document)),
				open_path: None,
			})
		}
	}

	/// Opens a template unless it is already open. Opening is slow (it
	/// enumerates printers), so the open template is kept between calls.
	pub fn open(&mut self, path: &str) -> Result<()> {
		if self.open_path.as_deref() == Some(path) {
			return Ok(());
		}
		if self.open_path.take().is_some() {
			let _ = self.document.call("Close", Vec::new());
		}
		self.document
			.call_ok("Open", vec![Var::string(path)])
			.map_err(|e| format!("Could not open label template {path}: {e}"))?;
		self.open_path = Some(path.to_owned());
		Ok(())
	}

	/// Sets the text of named objects in the open template.
	pub fn set_texts<'a>(&self, values: impl IntoIterator<Item = (&'a str, &'a str)>) -> Result<()> {
		for (name, value) in values {
			let object = self
				.document
				.call("GetObject", vec![Var::string(name)])?
				.as_dispatch()
				.ok_or_else(|| format!("The label template has no object named \"{name}\""))?;
			Dispatch(object)
				.put("Text", Var::string(value))
				.map_err(|e| format!("Could not set {name}: {e}"))?;
		}
		Ok(())
	}

	/// Renders the open template as a monochrome BMP of the given pixel width.
	pub fn preview_bmp(&self, width: u32) -> Result<Vec<u8>> {
		self.document
			.call(
				"GetImageData",
				vec![Var::int(EXPORT_BMP), Var::int(width as i32), Var::int(0)],
			)?
			.as_bytes()
			.ok_or_else(|| "b-PAC returned no preview image".to_owned())
	}

	/// Prints one copy of the open template.
	pub fn print(&self, job_name: &str) -> Result<()> {
		self.document
			.call_ok("StartPrint", vec![Var::string(job_name), Var::int(PRINT_AUTO_CUT)])?;
		let printed = self
			.document
			.call_ok("PrintOut", vec![Var::int(1), Var::int(PRINT_AUTO_CUT)]);
		let ended = self.document.call_ok("EndPrint", Vec::new());
		printed.and(ended)
	}

	/// The printer set in the open template.
	pub fn printer_name(&self) -> Result<String> {
		self.document
			.call("GetPrinterName", Vec::new())?
			.as_string()
			.ok_or_else(|| "b-PAC returned no printer name".to_owned())
	}

	pub fn is_printer_online(&self, printer: &str) -> Result<bool> {
		let printer_object = self
			.document
			.get("Printer")?
			.as_dispatch()
			.ok_or_else(|| "b-PAC returned no printer object".to_owned())?;
		Ok(Dispatch(printer_object)
			.call("IsPrinterOnline", vec![Var::string(printer)])?
			.as_bool()
			.unwrap_or(false))
	}
}

impl Drop for Session {
	fn drop(&mut self) {
		if self.open_path.is_some() {
			let _ = self.document.call("Close", Vec::new());
		}
		unsafe {
			ManuallyDrop::drop(&mut self.document);
			CoUninitialize();
		}
	}
}
