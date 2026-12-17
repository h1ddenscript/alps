//! Turns an iPOSG stock record into form values.

use crate::label::{Unit, format_pence, parse_price_pence};

/// What a product lookup fills in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Product {
	pub name: String,
	/// The price as shown on labels, e.g. "90p" or "£1.95".
	pub price: Option<String>,
	/// Quantity and unit, e.g. ("370", Millilitres), when the name includes them.
	pub contents: Option<(String, Unit)>,
}

impl Product {
	pub fn from_stock(name: &str, price: &str) -> Self {
		let (name, contents) = tidy_name(name);
		Self {
			name,
			price: parse_price_pence(price).map(format_pence),
			contents,
		}
	}
}

/// "SPRITE REGULAR PM90P" → "Sprite Regular";
/// "NURISH COFFEE CARAMEL 370ML" → ("Nurish Coffee Caramel", 370 ml).
///
/// Drops a price-marked ("PM…") word and everything after it, takes out a size
/// such as "370ML" / "1.5 L" / "33CL", and title-cases what is left.
pub fn tidy_name(raw: &str) -> (String, Option<(String, Unit)>) {
	let mut words: Vec<&str> = raw.split_whitespace().collect();
	if let Some(pm) = words.iter().position(|word| is_price_mark(word)) {
		words.truncate(pm);
	}

	// The last size in the name wins, e.g. "4X250ML" is not split out.
	let mut contents = None;
	let mut index = words.len();
	while index > 0 {
		index -= 1;
		if let Some(size) = parse_size(words[index]) {
			contents = Some(size);
			words.remove(index);
			break;
		}
		// A number followed by its unit as a separate word: "370 ML".
		if index > 0
			&& let Some(size) = parse_size(&format!("{}{}", words[index - 1], words[index]))
		{
			contents = Some(size);
			words.drain(index - 1..=index);
			break;
		}
	}

	let name = words
		.iter()
		.map(|word| title_case(word))
		.collect::<Vec<_>>()
		.join(" ");
	(name, contents)
}

/// "PM", "PM90P", "PM£1.25", "PMP", "PM2FOR£3": a price-marked pack marker.
fn is_price_mark(word: &str) -> bool {
	let upper = word.to_ascii_uppercase();
	let Some(rest) = upper.strip_prefix("PM") else {
		return false;
	};
	rest.is_empty() || rest == "P" || !rest.starts_with(|c: char| c.is_ascii_alphabetic())
}

/// "370ML" → ("370", ml); "1.5L" → ("1.5", l); "33CL" → ("330", ml).
fn parse_size(word: &str) -> Option<(String, Unit)> {
	let upper = word.to_ascii_uppercase();
	let split = upper.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
	let (number, unit) = upper.split_at(split);
	let value: f64 = number.parse().ok()?;
	if value <= 0.0 {
		return None;
	}
	let (quantity, unit) = match unit {
		"G" | "GR" | "GM" => (number.to_owned(), Unit::Grams),
		"KG" => (number.to_owned(), Unit::Kilograms),
		"ML" => (number.to_owned(), Unit::Millilitres),
		"L" | "LTR" | "LT" => (number.to_owned(), Unit::Litres),
		"CL" => (format_number(value * 10.0), Unit::Millilitres),
		_ => return None,
	};
	Some((quantity, unit))
}

fn format_number(value: f64) -> String {
	let text = format!("{value:.2}");
	text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// "COCA-COLA" → "Coca-Cola", "JACOB'S" → "Jacob's", "7UP" → "7Up".
fn title_case(word: &str) -> String {
	let mut out = String::with_capacity(word.len());
	let mut start_of_part = true;
	for c in word.chars() {
		if c.is_alphabetic() {
			if start_of_part {
				out.extend(c.to_uppercase());
				start_of_part = false;
			} else {
				out.extend(c.to_lowercase());
			}
		} else {
			out.push(c);
			if c == '-' || c == '/' || c == '(' {
				start_of_part = true;
			}
		}
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	fn name(raw: &str) -> String {
		tidy_name(raw).0
	}

	#[test]
	fn drops_price_mark_and_everything_after() {
		assert_eq!(name("SPRITE REGULAR PM90P"), "Sprite Regular");
		assert_eq!(name("SPRITE REGULAR PM £1.25 EXTRA"), "Sprite Regular");
		assert_eq!(name("MARS BAR PM£1.25"), "Mars Bar");
		assert_eq!(name("DAIRY MILK PMP"), "Dairy Milk");
	}

	#[test]
	fn keeps_words_that_only_start_with_pm() {
		assert_eq!(name("PMS RELIEF"), "Pms Relief");
	}

	#[test]
	fn splits_contents_out_of_the_name() {
		assert_eq!(
			tidy_name("NURISH COFFEE CARAMEL 370ML"),
			("Nurish Coffee Caramel".to_owned(), Some(("370".to_owned(), Unit::Millilitres)))
		);
		assert_eq!(
			tidy_name("COCA COLA 1.5L PM£2.29"),
			("Coca Cola".to_owned(), Some(("1.5".to_owned(), Unit::Litres)))
		);
		assert_eq!(
			tidy_name("WALKERS READY SALTED 32.5G"),
			("Walkers Ready Salted".to_owned(), Some(("32.5".to_owned(), Unit::Grams)))
		);
		assert_eq!(
			tidy_name("HEINZ BEANS 415 G"),
			("Heinz Beans".to_owned(), Some(("415".to_owned(), Unit::Grams)))
		);
		assert_eq!(
			tidy_name("FOSTERS 33CL"),
			("Fosters".to_owned(), Some(("330".to_owned(), Unit::Millilitres)))
		);
		assert_eq!(tidy_name("SPRITE REGULAR PM90P").1, None);
	}

	#[test]
	fn title_cases_words() {
		assert_eq!(name("COCA-COLA ZERO"), "Coca-Cola Zero");
		assert_eq!(name("JACOB'S CREAM CRACKERS"), "Jacob's Cream Crackers");
		assert_eq!(name("7UP FREE"), "7Up Free");
	}

	#[test]
	fn prices_use_label_format() {
		let product = Product::from_stock("SPRITE REGULAR PM90P", "0.90");
		assert_eq!(product.name, "Sprite Regular");
		assert_eq!(product.price.as_deref(), Some("90p"));
		assert_eq!(Product::from_stock("X", "1.95").price.as_deref(), Some("£1.95"));
	}
}
