use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vendor {
  Cloudflare,
  Diamwall,
}

impl Vendor {
  pub const ALL: [Vendor; 2] = [Vendor::Cloudflare, Vendor::Diamwall];

  pub fn name(&self) -> &'static str {
    match self {
      Vendor::Cloudflare => "cloudflare",
      Vendor::Diamwall => "diamwall",
    }
  }

  pub fn hosts(&self) -> &'static [&'static str] {
    match self {
      Vendor::Cloudflare => &["challenges.cloudflare.com"],
      Vendor::Diamwall => &["cdn.diamwall.com"],
    }
  }

  pub fn clearance_cookies(&self) -> &'static [&'static str] {
    match self {
      Vendor::Cloudflare => &["cf_clearance"],
      Vendor::Diamwall => &["__Host-dw_session_v2", "__diamwall"],
    }
  }

  fn serves(&self, page: &Page) -> bool {
    match self {
      Vendor::Cloudflare => cloudflare::serves(page),
      Vendor::Diamwall => diamwall::serves(page),
    }
  }

  fn challenge(&self, page: &Page) -> bool {
    match self {
      Vendor::Cloudflare => cloudflare::challenge(page),
      Vendor::Diamwall => diamwall::challenge(page),
    }
  }

  fn blocked(&self, page: &Page) -> bool {
    match self {
      Vendor::Cloudflare => cloudflare::blocked(page),
      Vendor::Diamwall => diamwall::blocked(page),
    }
  }
}

impl fmt::Display for Vendor {
  fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
    out.write_str(self.name())
  }
}

pub struct Page<'a> {
  pub status: u16,
  pub headers: &'a [(String, String)],
  pub body: &'a [u8],
}

impl<'a> Page<'a> {
  pub fn new(status: u16, headers: &'a [(String, String)], body: &'a [u8]) -> Self {
    Page { status, headers, body }
  }

  fn header(&self, name: &str) -> Option<&str> {
    self.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
  }

  fn header_has(&self, name: &str, needle: &str) -> bool {
    self.header(name).map(|value| value.to_ascii_lowercase().contains(needle)).unwrap_or(false)
  }

  fn body_has(&self, needle: &[u8]) -> bool {
    self.body.windows(needle.len()).any(|window| window == needle)
  }
}

pub fn of_page(page: &Page) -> Option<Vendor> {
  Vendor::ALL.into_iter().find(|vendor| vendor.serves(page))
}

pub fn challenge_page(page: &Page) -> Option<Vendor> {
  Vendor::ALL.into_iter().find(|vendor| vendor.challenge(page))
}

pub fn blocked_page(page: &Page) -> Option<Vendor> {
  Vendor::ALL.into_iter().find(|vendor| vendor.blocked(page))
}

pub fn of_cookies(cookies: &[crate::outcome::ClearanceCookie]) -> Option<Vendor> {
  Vendor::ALL.into_iter().find(|vendor| vendor.clearance_cookies().iter().any(|wanted| cookies.iter().any(|cookie| cookie.name == *wanted)))
}

pub fn all_hosts() -> Vec<String> {
  Vendor::ALL.into_iter().flat_map(|vendor| vendor.hosts().iter().map(|host| host.to_string())).collect()
}

pub mod cloudflare {
  use super::Page;

  pub fn serves(page: &Page) -> bool {
    page.header("cf-ray").is_some() || page.header("cf-mitigated").is_some() || page.header_has("server", "cloudflare") || page.body_has(b"cf_chl_opt")
  }

  pub fn challenge(page: &Page) -> bool {
    let mitigated = page.header("cf-mitigated").map(|value| value.eq_ignore_ascii_case("challenge")).unwrap_or(false);
    mitigated || (matches!(page.status, 0 | 403 | 503) && page.body_has(b"cf_chl_opt"))
  }

  pub fn blocked(page: &Page) -> bool {
    let mitigated = page.header("cf-mitigated").map(|value| value.eq_ignore_ascii_case("block")).unwrap_or(false);
    let marks: [&[u8]; 3] = [b"Attention Required! | Cloudflare", b"Sorry, you have been blocked", b"error code: 1020"];
    mitigated || (matches!(page.status, 403 | 503) && marks.iter().any(|mark| page.body_has(mark)))
  }
}

pub mod diamwall {
  use super::Page;

  const VERIFICATION_PATH: &[u8] = b"/.well-known/diamwall/load/";
  const LOADER: &[u8] = b"dw-loader";

  pub fn serves(page: &Page) -> bool {
    page.body_has(b"DiamWall") || page.body_has(b"diamwall") || page.header_has("set-cookie", "__diamwall") || page.header_has("set-cookie", "dw_session")
  }

  pub fn blocked(page: &Page) -> bool {
    page.status == 517 && (page.body_has(b"DiamWall") || page.body_has(b"diamwall"))
  }

  pub fn challenge(page: &Page) -> bool {
    !blocked(page) && !matches!(page.status, 200..=399) && (page.body_has(LOADER) || page.body_has(VERIFICATION_PATH))
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn page<'a>(status: u16, headers: &'a [(String, String)], body: &'a str) -> Page<'a> {
    Page::new(status, headers, body.as_bytes())
  }

  fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect()
  }

  const DIAMWALL_BLOCK: &str = r#"<html><head><title>Access Denied | DiamWall</title></head><body><iframe src="/.well-known/diamwall/load/html/unusual.html"></iframe></body></html>"#;

  #[test]
  fn reads_a_cloudflare_challenge() {
    let head = headers(&[("cf-mitigated", "challenge"), ("server", "cloudflare")]);
    let found = page(403, &head, "window._cf_chl_opt = {cType: 'managed'}");
    assert_eq!(challenge_page(&found), Some(Vendor::Cloudflare));
    assert_eq!(blocked_page(&found), None);
    assert_eq!(of_page(&found), Some(Vendor::Cloudflare));
  }

  #[test]
  fn reads_a_diamwall_refusal_as_a_block_not_a_challenge() {
    let head = headers(&[("server", "openresty")]);
    let found = page(517, &head, DIAMWALL_BLOCK);
    assert_eq!(blocked_page(&found), Some(Vendor::Diamwall));
    assert_eq!(challenge_page(&found), None);
    assert_eq!(of_page(&found), Some(Vendor::Diamwall));
  }

  #[test]
  fn reads_a_diamwall_interstitial_as_a_challenge() {
    let head = headers(&[("server", "openresty")]);
    let found = page(503, &head, r#"<iframe src="/.well-known/diamwall/load/html/check.html">"#);
    assert_eq!(challenge_page(&found), Some(Vendor::Diamwall));
  }

  #[test]
  fn a_served_page_is_not_a_challenge() {
    let head = headers(&[("server", "openresty"), ("set-cookie", "__diamwall=0x1581943029; Path=/")]);
    let found = page(200, &head, "<html>real content</html>");
    assert_eq!(of_page(&found), Some(Vendor::Diamwall));
    assert_eq!(challenge_page(&found), None);
    assert_eq!(blocked_page(&found), None);
  }

  #[test]
  fn an_unprotected_page_has_no_vendor() {
    let head = headers(&[("server", "nginx")]);
    let found = page(200, &head, "<html>hello</html>");
    assert_eq!(of_page(&found), None);
  }
}
