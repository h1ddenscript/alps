//! Turns what the user typed into the values printed on a label.
//!
//! Each label template has five text objects: `Product`, `Price`, `Contents`,
//! `Note` (the unit price, e.g. "78p/100g") and `Barcode` (EAN-13).

use std::fmt::Write as _;

/// A unit chosen in the contents "Type" dropdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
	Grams,
	Kilograms,
	Millilitres,
	Litres,
}

impl Unit {
	pub const ALL: [Unit; 4] = [Unit::Grams, Unit::Kilograms, Unit::Millilitres, Unit::Litres];

	pub fn symbol(self) -> &'static str {
		match self {
			Unit::Grams => "g",
			Unit::Kilograms => "kg",
			Unit::Millilitres => "ml",
			Unit::Litres => "l",
		}
	}

	fn from_symbol(symbol: &str) -> Option<Self> {
		Self::ALL
			.into_iter()
			.find(|unit| unit.symbol().eq_ignore_ascii_case(symbol))
	}

	/// The quantity a unit price is quoted per: 100g / 100ml, or 1kg / 1l.
	fn price_basis(self) -> (f64, &'static str) {
		match self {
			Unit::Grams => (100.0, "100g"),
			Unit::Millilitres => (100.0, "100ml"),
			Unit::Kilograms => (1.0, "kg"),
			Unit::Litres => (1.0, "l"),
		}
	}
}

/// The templates in `assets/labels`, picked by the label_type dropdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelTemplate {
	Default,
	AmericanImport,
}

impl LabelTemplate {
	pub const ALL: [LabelTemplate; 2] = [LabelTemplate::Default, LabelTemplate::AmericanImport];

	pub fn display_name(self) -> &'static str {
		match self {
			LabelTemplate::Default => "Default",
			LabelTemplate::AmericanImport => "American Import",
		}
	}

	pub fn file_name(self) -> &'static str {
		match self {
			LabelTemplate::Default => "Default.lbx",
			LabelTemplate::AmericanImport => "AmericanImport.lbx",
		}
	}

	pub fn bytes(self) -> &'static [u8] {
		match self {
			LabelTemplate::Default => {
				include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/labels/Default.lbx"))
			}
			LabelTemplate::AmericanImport => include_bytes!(concat!(
				env!("CARGO_MANIFEST_DIR"),
				"/assets/labels/AmericanImport.lbx"
			)),
		}
	}
}

/// Values for the text objects of a label template.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LabelFields {
	pub product: String,
	pub price: String,
	pub contents: String,
	pub note: String,
	/// The 12 data digits of the EAN-13 barcode; the printer adds the check digit.
	pub barcode: String,
}

impl LabelFields {
	/// Template object names paired with their values.
	pub fn objects(&self) -> [(&'static str, &str); 5] {
		[
			("Product", &self.product),
			("Price", &self.price),
			("Contents", &self.contents),
			("Note", &self.note),
			("Barcode", &self.barcode),
		]
	}
}

/// The raw form input.
#[derive(Clone, Debug, Default)]
pub struct LabelInput<'a> {
	pub product: &'a str,
	pub price: &'a str,
	pub contents: &'a str,
	pub unit: Option<Unit>,
	pub barcode: &'a str,
}

/// Shown on the preview while no valid barcode has been entered.
pub const PLACEHOLDER_BARCODE: &str = "000000000000";

/// Builds the label values from the form. Returns the fields and, if the
/// barcode is not usable, why — the preview still renders with a placeholder.
pub fn label_fields(input: &LabelInput) -> (LabelFields, Result<(), &'static str>) {
	let pence = parse_price_pence(input.price);
	let contents = parse_contents(input.contents, input.unit);
	let note = match (pence, contents) {
		(Some(pence), Some((quantity, unit))) => unit_price(pence, quantity, unit).unwrap_or_default(),
		_ => String::new(),
	};
	let (barcode, barcode_ok) = match barcode_data(input.barcode) {
		Ok(digits) => (digits, Ok(())),
		Err(reason) => (PLACEHOLDER_BARCODE.to_owned(), Err(reason)),
	};

	let fields = LabelFields {
		product: input.product.trim().to_owned(),
		price: pence.map(format_pence).unwrap_or_else(|| input.price.trim().to_owned()),
		contents: format_contents(input.contents, input.unit),
		note,
		barcode,
	};
	(fields, barcode_ok)
}

/// Parses "1.99", "£1.99", "1" or "99p" into pence.
pub fn parse_price_pence(input: &str) -> Option<u32> {
	let text = input.trim();
	if let Some(pence) = text.strip_suffix(['p', 'P']) {
		return pence.trim().parse::<u32>().ok();
	}
	let pounds = text.strip_prefix('£').unwrap_or(text).trim();
	let value: f64 = pounds.parse().ok()?;
	(value.is_finite() && value >= 0.0).then(|| (value * 100.0).round() as u32)
}

/// 199 → "£1.99"; under £1 it is shown in pence: 95 → "95p".
pub fn format_pence(pence: u32) -> String {
	if pence < 100 {
		return format!("{pence}p");
	}
	format!("£{}.{:02}", pence / 100, pence % 100)
}

/// "250" + grams → "250g". Text that already carries a unit is kept as typed.
pub fn format_contents(input: &str, unit: Option<Unit>) -> String {
	let text = input.trim();
	match unit {
		Some(unit) if !text.is_empty() && text.parse::<f64>().is_ok() => {
			format!("{text}{}", unit.symbol())
		}
		_ => text.to_owned(),
	}
}

/// Reads the quantity and unit from "250" + a unit, or from text like "250g".
fn parse_contents(input: &str, unit: Option<Unit>) -> Option<(f64, Unit)> {
	let text = input.trim();
	let split = text
		.find(|c: char| !(c.is_ascii_digit() || c == '.'))
		.unwrap_or(text.len());
	let (number, suffix) = text.split_at(split);
	let quantity: f64 = number.parse().ok()?;
	let unit = match suffix.trim() {
		"" => unit?,
		symbol => Unit::from_symbol(symbol)?,
	};
	(quantity > 0.0).then_some((quantity, unit))
}

/// The "Note" text: price per 100g / 100ml, or per kg / l.
/// Under £1 it is shown in pence ("78p/100g"), otherwise in pounds ("£1.20/kg").
pub fn unit_price(pence: u32, quantity: f64, unit: Unit) -> Option<String> {
	if quantity <= 0.0 {
		return None;
	}
	let (basis, basis_label) = unit.price_basis();
	let per_basis = (pence as f64 * basis / quantity).round() as u32;
	let mut text = format_pence(per_basis);
	let _ = write!(text, "/{basis_label}");
	Some(text)
}

/// The 12 data digits for the EAN-13 barcode. Accepts 12 digits, or 13 digits
/// whose last digit is a valid check digit. Spaces and dashes are ignored.
pub fn barcode_data(input: &str) -> Result<String, &'static str> {
	let digits: String = input.chars().filter(|c| !matches!(c, ' ' | '-')).collect();
	if digits.is_empty() {
		return Err("Enter a barcode");
	}
	if !digits.chars().all(|c| c.is_ascii_digit()) {
		return Err("Barcode must be digits only");
	}
	match digits.len() {
		12 => Ok(digits),
		13 => {
			let (data, check) = digits.split_at(12);
			if check_digit(data) == check.parse::<u32>().unwrap_or(10) {
				Ok(data.to_owned())
			} else {
				Err("Barcode check digit is wrong")
			}
		}
		_ => Err("Barcode must be 12 or 13 digits"),
	}
}

/// EAN-13 check digit for 12 data digits.
fn check_digit(data: &str) -> u32 {
	let sum: u32 = data
		.chars()
		.filter_map(|c| c.to_digit(10))
		.enumerate()
		.map(|(i, d)| if i % 2 == 0 { d } else { d * 3 })
		.sum();
	(10 - sum % 10) % 10
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn prices_are_parsed_in_any_common_form() {
		assert_eq!(parse_price_pence("1.99"), Some(199));
		assert_eq!(parse_price_pence("£1.95"), Some(195));
		assert_eq!(parse_price_pence(" 2 "), Some(200));
		assert_eq!(parse_price_pence("99p"), Some(99));
		assert_eq!(parse_price_pence("abc"), None);
		assert_eq!(parse_price_pence(""), None);
	}

	#[test]
	fn prices_are_formatted_in_pounds_or_pence_under_a_pound() {
		assert_eq!(format_pence(199), "£1.99");
		assert_eq!(format_pence(100), "£1.00");
		assert_eq!(format_pence(99), "99p");
		assert_eq!(format_pence(5), "5p");
		assert_eq!(format_pence(0), "0p");
	}

	#[test]
	fn price_under_a_pound_prints_in_pence() {
		let (fields, _) = label_fields(&LabelInput {
			price: "0.95",
			..Default::default()
		});
		assert_eq!(fields.price, "95p");
	}

	#[test]
	fn contents_gets_the_unit_appended() {
		assert_eq!(format_contents("250", Some(Unit::Grams)), "250g");
		assert_eq!(format_contents("1.5", Some(Unit::Litres)), "1.5l");
		assert_eq!(format_contents("250g", Some(Unit::Kilograms)), "250g");
		assert_eq!(format_contents("250", None), "250");
		assert_eq!(format_contents("", Some(Unit::Grams)), "");
	}

	#[test]
	fn unit_price_matches_the_design_example() {
		// £1.95 for 250g is shown as "78p/100g" in the Figma preview.
		assert_eq!(unit_price(195, 250.0, Unit::Grams).as_deref(), Some("78p/100g"));
	}

	#[test]
	fn unit_price_switches_to_pounds_and_per_kilo() {
		assert_eq!(unit_price(450, 300.0, Unit::Grams).as_deref(), Some("£1.50/100g"));
		assert_eq!(unit_price(300, 2.0, Unit::Kilograms).as_deref(), Some("£1.50/kg"));
		assert_eq!(unit_price(150, 2.0, Unit::Litres).as_deref(), Some("75p/l"));
		assert_eq!(unit_price(120, 500.0, Unit::Millilitres).as_deref(), Some("24p/100ml"));
	}

	#[test]
	fn barcode_accepts_12_digits_or_a_valid_13th() {
		assert_eq!(barcode_data("500011268459").as_deref(), Ok("500011268459"));
		// 5000112684599 is the full EAN-13 of the template's sample barcode.
		assert_eq!(barcode_data("5000112684599").as_deref(), Ok("500011268459"));
		assert_eq!(barcode_data("5000 1126 8459").as_deref(), Ok("500011268459"));
		assert!(barcode_data("5000112684597").is_err());
		assert!(barcode_data("12345").is_err());
		assert!(barcode_data("12345678901a").is_err());
		assert!(barcode_data("").is_err());
	}

	#[test]
	fn fields_combine_the_form() {
		let (fields, barcode_ok) = label_fields(&LabelInput {
			product: " Pepsi ",
			price: "1.95",
			contents: "250",
			unit: Some(Unit::Grams),
			barcode: "500011268459",
		});
		assert_eq!(barcode_ok, Ok(()));
		assert_eq!(
			fields,
			LabelFields {
				product: "Pepsi".into(),
				price: "£1.95".into(),
				contents: "250g".into(),
				note: "78p/100g".into(),
				barcode: "500011268459".into(),
			}
		);
	}

	#[test]
	fn invalid_barcode_uses_placeholder_for_preview() {
		let (fields, barcode_ok) = label_fields(&LabelInput {
			barcode: "12",
			..Default::default()
		});
		assert!(barcode_ok.is_err());
		assert_eq!(fields.barcode, PLACEHOLDER_BARCODE);
		assert_eq!(fields.note, "");
	}
}
