//! Icons exported from the Figma design, embedded in the binary.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

pub mod icon {
	pub const BARCODE: &str = "icons/barcode.svg";
	pub const PRODUCT: &str = "icons/product.svg";
	pub const PRICE: &str = "icons/price.svg";
	pub const CONTENTS: &str = "icons/contents.svg";
	pub const IMAGE: &str = "icons/image.svg";
	pub const CHEVRON_DOWN: &str = "icons/chevron_down.svg";
	pub const CHEVRON_DOWN_DISABLED: &str = "icons/chevron_down_disabled.svg";
	pub const CHEVRON_DOWN_SELECTED: &str = "icons/chevron_down_selected.svg";
	pub const CHEVRON_UP: &str = "icons/chevron_up.svg";
	pub const CHECK: &str = "icons/check.svg";
}

macro_rules! embed {
	($($path:literal),* $(,)?) => {
		&[$(($path, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/", $path)))),*]
	};
}

static FILES: &[(&str, &[u8])] = embed![
	"icons/barcode.svg",
	"icons/product.svg",
	"icons/price.svg",
	"icons/contents.svg",
	"icons/image.svg",
	"icons/chevron_down.svg",
	"icons/chevron_down_disabled.svg",
	"icons/chevron_down_selected.svg",
	"icons/chevron_up.svg",
	"icons/check.svg",
];

pub struct Assets;

impl AssetSource for Assets {
	fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
		Ok(FILES
			.iter()
			.find(|(name, _)| *name == path)
			.map(|(_, bytes)| Cow::Borrowed(*bytes)))
	}

	fn list(&self, path: &str) -> Result<Vec<SharedString>> {
		Ok(FILES
			.iter()
			.filter(|(name, _)| name.starts_with(path))
			.map(|(name, _)| SharedString::from(*name))
			.collect())
	}
}
