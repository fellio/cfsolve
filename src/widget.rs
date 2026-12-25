#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnstileWidget {
  pub sitekey: String,
  pub action: Option<String>,
  pub cdata: Option<String>,
}

impl TurnstileWidget {
  pub fn new(sitekey: impl Into<String>) -> Self {
    TurnstileWidget { sitekey: sitekey.into(), action: None, cdata: None }
  }

  pub fn with_action(mut self, action: impl Into<String>) -> Self {
    self.action = Some(action.into());
    self
  }

  pub fn with_cdata(mut self, cdata: impl Into<String>) -> Self {
    self.cdata = Some(cdata.into());
    self
  }

  pub(crate) fn page(&self) -> String {
    let mut attributes = format!(r#"class="cf-turnstile" data-sitekey="{}""#, escape(&self.sitekey));
    if let Some(action) = &self.action {
      attributes.push_str(&format!(r#" data-action="{}""#, escape(action)));
    }
    if let Some(cdata) = &self.cdata {
      attributes.push_str(&format!(r#" data-cdata="{}""#, escape(cdata)));
    }
    format!(
      "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title></title>\n<script src=\"https://challenges.cloudflare.com/turnstile/v0/api.js\" async defer></script>\n</head>\n<body>\n<form method=\"post\"><div {attributes}></div><button type=\"submit\">Submit</button></form>\n</body>\n</html>\n"
    )
  }
}

fn escape(value: &str) -> String {
  value.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
  use super::TurnstileWidget;

  #[test]
  fn page_carries_the_widget_parameters_escaped() {
    let page = TurnstileWidget::new("0x4AAAAAAGtnZwlh62xwDwBR").with_action("login").with_cdata(r#"a"b<c>&d"#).page();
    assert!(page.contains(r#"<div class="cf-turnstile" data-sitekey="0x4AAAAAAGtnZwlh62xwDwBR" data-action="login" data-cdata="a&quot;b&lt;c&gt;&amp;d"></div>"#), "{page}");
    assert!(page.contains("https://challenges.cloudflare.com/turnstile/v0/api.js"));
  }

  #[test]
  fn optional_parameters_are_left_out() {
    let page = TurnstileWidget::new("key").page();
    assert!(page.contains(r#"<div class="cf-turnstile" data-sitekey="key"></div>"#), "{page}");
  }
}
