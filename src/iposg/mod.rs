//! Product lookup from the iPOSG cloud stock manager.
//!
//! Signs in the way the website does (login form, then the shop password), then
//! asks the stock manager API for a barcode. The login is read from a local
//! settings file (see [`config_path`]), never from the source.

mod product;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ureq::Agent;

pub use product::Product;

const CLOUD: &str = "https://cloud.iposg.com";
const STOCK_API: &str = "https://stock-manager-api.iposg.com/api";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookupError {
	/// The settings file is missing or incomplete; the message says what to do.
	NotSetUp(String),
	/// The email/password or shop password was rejected.
	SignInFailed(String),
	/// Network or unexpected response.
	Failed(String),
}

impl std::fmt::Display for LookupError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			LookupError::NotSetUp(message)
			| LookupError::SignInFailed(message)
			| LookupError::Failed(message) => f.write_str(message),
		}
	}
}

/// The settings file's contents.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
	pub email: String,
	pub password: String,
	pub shop_id: u32,
	pub shop_password: String,
}

/// `~/.alps/iposg.json`.
pub fn config_path() -> Option<PathBuf> {
	std::env::home_dir().map(|home| home.join(".alps").join("iposg.json"))
}

fn load_config() -> Result<Config, LookupError> {
	let path = config_path()
		.ok_or_else(|| LookupError::NotSetUp("Could not find your home folder".into()))?;
	let text = match std::fs::read_to_string(&path) {
		Ok(text) => text,
		Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
			// Leave a blank file to fill in.
			if let Some(dir) = path.parent() {
				let _ = std::fs::create_dir_all(dir);
			}
			let blank = serde_json::to_string_pretty(&Config::default()).unwrap_or_default();
			let _ = std::fs::write(&path, blank);
			return Err(LookupError::NotSetUp(format!(
				"Add your iPOSG login to {}",
				path.display()
			)));
		}
		Err(error) => {
			return Err(LookupError::NotSetUp(format!("Could not read {}: {error}", path.display())));
		}
	};
	// Notepad and PowerShell may start the file with a byte-order mark.
	let config: Config = serde_json::from_str(text.trim_start_matches('\u{feff}'))
		.map_err(|e| LookupError::NotSetUp(format!("{} is not valid: {e}", path.display())))?;
	if config.email.is_empty()
		|| config.password.is_empty()
		|| config.shop_id == 0
		|| config.shop_password.is_empty()
	{
		return Err(LookupError::NotSetUp(format!(
			"Fill in email, password, shop_id and shop_password in {}",
			path.display()
		)));
	}
	Ok(config)
}

/// A signed-in iPOSG session. Cheap to clone; calls block, so run them off the
/// UI thread.
#[derive(Clone)]
pub struct Iposg {
	session: Arc<Mutex<Option<Agent>>>,
}

impl Iposg {
	pub fn new() -> Self {
		Self {
			session: Arc::new(Mutex::new(None)),
		}
	}

	/// Looks a barcode up. `Ok(None)` means iPOSG has no such product.
	pub fn lookup(&self, barcode: &str) -> Result<Option<Product>, LookupError> {
		let mut session = self.session.lock().unwrap_or_else(|e| e.into_inner());
		// Reuse the session; sign in again once if it has expired.
		for attempt in 0..2 {
			let agent = match session.as_ref() {
				Some(agent) if attempt == 0 => agent.clone(),
				_ => {
					let agent = sign_in(&load_config()?)?;
					*session = Some(agent.clone());
					agent
				}
			};
			match search(&agent, barcode)? {
				Search::Found(product) => return Ok(Some(product)),
				Search::NotFound => return Ok(None),
				Search::SignedOut => *session = None,
			}
		}
		Err(LookupError::SignInFailed("iPOSG keeps signing ALPS out".into()))
	}
}

fn new_agent() -> Agent {
	Agent::config_builder()
		// Windows' own TLS (SChannel): uses the system certificate store and
		// builds for 32-bit without extra tools.
		.tls_config(
			ureq::tls::TlsConfig::builder()
				.provider(ureq::tls::TlsProvider::NativeTls)
				.build(),
		)
		.http_status_as_error(false)
		// Redirects are read, not followed: a redirect to /login means "signed out".
		.max_redirects(0)
		.timeout_global(Some(Duration::from_secs(15)))
		.build()
		.into()
}

fn network(error: ureq::Error) -> LookupError {
	LookupError::Failed(format!("Could not reach iPOSG: {error}"))
}

fn sign_in(config: &Config) -> Result<Agent, LookupError> {
	let agent = new_agent();

	// 1. The login page sets session cookies and carries the CSRF token.
	let page = agent
		.get(format!("{CLOUD}/login"))
		.call()
		.map_err(network)?
		.into_body()
		.read_to_string()
		.map_err(network)?;
	let token = attribute(&page, "csrf")
		.ok_or_else(|| LookupError::Failed("iPOSG's login page has changed".into()))?;

	// 2. Email + password. Success redirects away from /login.
	let response = agent
		.post(format!("{CLOUD}/login"))
		.send_form([
			("_token", token.as_str()),
			("email", config.email.as_str()),
			("password", config.password.as_str()),
		])
		.map_err(network)?;
	let location = response
		.headers()
		.get("location")
		.and_then(|value| value.to_str().ok())
		.unwrap_or_default();
	if !response.status().is_redirection() || location.trim_end_matches('/').ends_with("/login") {
		return Err(LookupError::SignInFailed("iPOSG rejected the email or password".into()));
	}

	// 3. Unlock the shop.
	let xsrf = xsrf_token(&agent)
		.ok_or_else(|| LookupError::Failed("iPOSG did not return a session token".into()))?;
	let response = agent
		.post(format!("{CLOUD}/shop/check-password"))
		.header("Accept", "application/json")
		.header("X-Requested-With", "XMLHttpRequest")
		.header("X-XSRF-TOKEN", xsrf)
		.send_json(serde_json::json!({
			"password": config.shop_password,
			"shop": config.shop_id,
			"session_password": false,
		}))
		.map_err(network)?;
	if !response.status().is_success() {
		return Err(LookupError::SignInFailed(format!(
			"iPOSG rejected the password for shop {}",
			config.shop_id
		)));
	}
	Ok(agent)
}

enum Search {
	Found(Product),
	NotFound,
	SignedOut,
}

#[derive(Deserialize)]
struct SearchResponse {
	status: String,
	data: serde_json::Value,
}

#[derive(Deserialize)]
struct StockProduct {
	name: String,
	#[serde(default)]
	price: Option<String>,
}

fn search(agent: &Agent, barcode: &str) -> Result<Search, LookupError> {
	let response = agent
		.get(format!("{STOCK_API}/stock-manager/search"))
		.query("barcode", barcode)
		.header("Accept", "application/json")
		.header("Origin", CLOUD)
		.call()
		.map_err(network)?;
	let status = response.status();
	if status.is_redirection() || matches!(status.as_u16(), 401 | 403 | 419) {
		return Ok(Search::SignedOut);
	}
	let body = response.into_body().read_to_string().map_err(network)?;
	let Ok(parsed) = serde_json::from_str::<SearchResponse>(&body) else {
		// HTML instead of JSON: the session is gone.
		return Ok(Search::SignedOut);
	};
	if parsed.status != "OK" {
		return Ok(Search::NotFound);
	}
	let product: StockProduct = serde_json::from_value(parsed.data["product"].clone())
		.map_err(|e| LookupError::Failed(format!("Unexpected product data from iPOSG: {e}")))?;
	Ok(Search::Found(Product::from_stock(
		&product.name,
		product.price.as_deref().unwrap_or_default(),
	)))
}

/// The value of `name="…"` in an HTML tag.
fn attribute(html: &str, name: &str) -> Option<String> {
	let start = html.find(&format!("{name}=\""))? + name.len() + 2;
	let end = html[start..].find('"')? + start;
	Some(html[start..end].to_owned()).filter(|value| !value.is_empty())
}

/// Laravel's `XSRF-TOKEN` cookie, URL-decoded for the `X-XSRF-TOKEN` header.
fn xsrf_token(agent: &Agent) -> Option<String> {
	let jar = agent.cookie_jar_lock();
	let value = jar
		.iter()
		.find(|cookie| cookie.name() == "XSRF-TOKEN")
		.map(|cookie| percent_decode(cookie.value()));
	jar.release();
	value
}

fn percent_decode(value: &str) -> String {
	let bytes = value.as_bytes();
	let mut out = Vec::with_capacity(bytes.len());
	let mut i = 0;
	while i < bytes.len() {
		if bytes[i] == b'%'
			&& let Some(hex) = bytes.get(i + 1..i + 3)
			&& let Ok(hex) = std::str::from_utf8(hex)
			&& let Ok(byte) = u8::from_str_radix(hex, 16)
		{
			out.push(byte);
			i += 3;
		} else {
			out.push(bytes[i]);
			i += 1;
		}
	}
	String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn reads_csrf_attribute() {
		let html = r#"<login-form url="x" csrf="abc123" email="">"#;
		assert_eq!(attribute(html, "csrf").as_deref(), Some("abc123"));
		assert_eq!(attribute(r#"csrf="""#, "csrf"), None);
	}

	#[test]
	fn decodes_cookie_values() {
		assert_eq!(percent_decode("eyJpdiI6%3D%3D"), "eyJpdiI6==");
		assert_eq!(percent_decode("plain"), "plain");
		assert_eq!(percent_decode("bad%G"), "bad%G");
	}

	#[test]
	fn parses_search_responses() {
		let found = r#"{"data":{"product":{"name":"SPRITE REGULAR PM90P","price":"0.90"}},"status":"OK"}"#;
		let parsed: SearchResponse = serde_json::from_str(found).unwrap();
		assert_eq!(parsed.status, "OK");
		let product: StockProduct = serde_json::from_value(parsed.data["product"].clone()).unwrap();
		assert_eq!(product.name, "SPRITE REGULAR PM90P");

		let missing = r#"{"data":"Product data Not Found","status":"ERROR","message":"Product data Not Found"}"#;
		let parsed: SearchResponse = serde_json::from_str(missing).unwrap();
		assert_eq!(parsed.status, "ERROR");
	}

	/// Signs in with the settings file and looks up a known product.
	/// `cargo test -- --ignored iposg`
	#[test]
	#[ignore = "needs ~/.alps/iposg.json and network"]
	fn looks_up_a_real_product() {
		let iposg = Iposg::new();
		let product = iposg.lookup("5000112693652").unwrap().expect("product exists");
		assert_eq!(product.name, "Sprite Regular");
		assert_eq!(iposg.lookup("0000000000017"), Ok(None));
	}
}
