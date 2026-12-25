use super::util::*;
use crate::bindings::{Kind, Throw};
use crate::dom::{NodeId, RealmId};
use crate::h;
use crate::host::{self, dom, with, Backing};
use crate::impls::Entry;
use std::cell::RefCell;
use std::collections::HashMap;

const FEATURES: &[&str] = &[
  "geolocation", "ch-ua-full-version-list", "cross-origin-isolated", "screen-wake-lock", "on-device-speech-recognition", "translator", "publickey-credentials-get", "ch-ua-arch", "compute-pressure", "ch-prefers-reduced-transparency", "deferred-fetch", "usb", "ch-save-data", "publickey-credentials-create", "deferred-fetch-minimal", "ch-downlink", "ch-ua-form-factors", "otp-credentials", "payment", "ch-ua", "ch-ua-model", "ch-ect", "autoplay", "camera", "language-detector", "private-state-token-issuance", "digital-credentials-get", "accelerometer", "ch-ua-platform-version", "idle-detection", "language-model", "speaker-selection", "ch-viewport-height", "captured-surface-control", "local-fonts", "ch-ua-platform", "midi", "ch-ua-full-version", "xr-spatial-tracking", "clipboard-read", "gamepad", "display-capture", "keyboard-map", "aria-notify", "local-network", "ch-ua-high-entropy-values", "ch-width", "ch-prefers-reduced-motion", "encrypted-media", "local-network-access", "gyroscope", "serial", "ch-rtt", "ch-ua-mobile", "window-management", "unload", "ch-dpr", "ch-prefers-color-scheme", "ch-ua-wow64", "fullscreen", "identity-credentials-get", "private-state-token-redemption", "hid", "summarizer", "ch-ua-bitness", "digital-credentials-create", "storage-access", "sync-xhr", "ch-device-memory", "ch-viewport-width", "picture-in-picture", "loopback-network", "magnetometer", "clipboard-write", "media-playback-while-not-visible", "microphone",
];

const ENABLED_FOR_ALL: &[&str] = &["ch-save-data", "deferred-fetch-minimal", "ch-ua", "private-state-token-issuance", "ch-ua-platform", "gamepad", "aria-notify", "ch-ua-high-entropy-values", "ch-ua-mobile", "unload", "private-state-token-redemption", "storage-access", "sync-xhr", "picture-in-picture", "media-playback-while-not-visible"];

thread_local! {
  static ALLOWED: RefCell<HashMap<RealmId, Vec<&'static str>>> = RefCell::new(HashMap::new());
  static ISOLATED: RefCell<HashMap<RealmId, bool>> = RefCell::new(HashMap::new());
  static PENDING: RefCell<Option<Vec<(String, String)>>> = const { RefCell::new(None) };
}

pub fn stage_headers(headers: &[(String, String)]) {
  PENDING.with(|pending| *pending.borrow_mut() = Some(headers.to_vec()));
}

pub fn apply_staged(realm: RealmId) {
  if let Some(headers) = PENDING.with(|pending| pending.borrow_mut().take()) {
    set_document_policy(realm, &headers);
  }
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
  headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.split(';').next().unwrap_or("").trim())
}

pub fn isolated(realm: RealmId) -> Option<bool> {
  ISOLATED.with(|isolated| isolated.borrow().get(&realm).copied())
}

fn header_disabled(header: Option<&str>) -> Vec<String> {
  let Some(header) = header else { return Vec::new() };
  header
    .split(',')
    .filter_map(|entry| {
      let (name, allowlist) = entry.split_once('=')?;
      let allowlist = allowlist.trim();
      let allowed = allowlist == "*" || allowlist.trim_matches(|character| character == '(' || character == ')').split_whitespace().any(|token| token == "*" || token == "self");
      (!allowed).then(|| name.trim().to_ascii_lowercase())
    })
    .collect()
}

fn allow_attribute(value: &str) -> Vec<String> {
  value.split(';').filter_map(|directive| directive.split_whitespace().next()).map(|name| name.to_ascii_lowercase()).collect()
}

fn container_allowed(parent: &[&'static str], allow: &[String], cross_origin: bool) -> Vec<&'static str> {
  if !cross_origin {
    return parent.to_vec();
  }
  parent.iter().copied().filter(|feature| ENABLED_FOR_ALL.contains(feature) || allow.iter().any(|name| name == feature)).collect()
}

fn realm_allowed(realm: RealmId) -> Vec<&'static str> {
  ALLOWED.with(|allowed| allowed.borrow().get(&realm).cloned()).unwrap_or_else(|| {
    let parent = with(|host| host.realms.get(realm as usize).and_then(|realm| realm.parent));
    parent.map(realm_allowed).unwrap_or_else(|| FEATURES.to_vec())
  })
}

fn frame_container(parent: RealmId, frame: NodeId, url: &str) -> Vec<&'static str> {
  let allow = dom(|dom| dom.attr(frame, "allow").map(str::to_string)).unwrap_or_default();
  let parent_origin = with(|host| host.realms[parent as usize].origin.clone());
  let cross_origin = url::Url::parse(url).map(|parsed| parsed.scheme().starts_with("http") && parsed.origin().ascii_serialization() != parent_origin).unwrap_or(false);
  container_allowed(&realm_allowed(parent), &allow_attribute(&allow), cross_origin)
}

pub fn set_document_policy(realm: RealmId, headers: &[(String, String)]) {
  let policy = headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("permissions-policy")).map(|(_, value)| value.as_str());
  let disabled = header_disabled(policy);
  let (parent, frame, url) = with(|host| {
    let realm = &host.realms[realm as usize];
    (realm.parent, realm.frame_element, realm.url.clone())
  });
  let inherited = match (parent, frame) {
    (Some(parent), Some(frame)) => frame_container(parent, frame, &url),
    _ => FEATURES.to_vec(),
  };
  let allowed: Vec<&'static str> = inherited.into_iter().filter(|feature| !disabled.iter().any(|name| name == feature)).collect();
  let embedder = matches!(header(headers, "cross-origin-embedder-policy"), Some("require-corp" | "credentialless"));
  let secure = url.starts_with("https:") || url::Url::parse(&url).ok().and_then(|parsed| parsed.host_str().map(|host| host == "localhost" || host == "127.0.0.1")).unwrap_or(false);
  let permitted = allowed.contains(&"cross-origin-isolated");
  let isolation = match parent {
    Some(parent) => embedder && permitted && crate::impls::window::cross_origin_isolated(parent),
    None => embedder && secure && permitted && header(headers, "cross-origin-opener-policy") == Some("same-origin"),
  };
  ISOLATED.with(|map| map.borrow_mut().insert(realm, isolation));
  ALLOWED.with(|map| map.borrow_mut().insert(realm, allowed));
}

enum Target {
  Document(RealmId),
  Frame(RealmId, NodeId),
}

struct PolicyData(Target);

fn this_allowed<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>) -> Result<(Vec<&'static str>, String), Throw> {
  let target = host::this_data::<PolicyData, _>(scope, args, |data| match data.0 {
    Target::Document(realm) => (realm, None),
    Target::Frame(realm, node) => (realm, Some(node)),
  })?;
  Ok(match target {
    (realm, None) => (realm_allowed(realm), with(|host| host.realms[realm as usize].origin.clone())),
    (realm, Some(node)) => {
      let src = dom(|dom| dom.attr(node, "src").map(str::to_string)).unwrap_or_default();
      let base = with(|host| host.realms[realm as usize].url.clone());
      let resolved = if src.is_empty() { String::new() } else { crate::impls::location::resolve_url(&base, &src) };
      let origin = url::Url::parse(&resolved).map(|parsed| parsed.origin().ascii_serialization()).unwrap_or_else(|_| with(|host| host.realms[realm as usize].origin.clone()));
      (frame_container(realm, node, &resolved), origin)
    }
  })
}

h!(features(scope, args, rv) {
  this_allowed(scope, args)?;
  let list: Vec<String> = FEATURES.iter().map(|feature| feature.to_string()).collect();
  rv.set(string_array(scope, &list).into());
  Ok(())
});

h!(allowed_features(scope, args, rv) {
  let (allowed, _) = this_allowed(scope, args)?;
  let list: Vec<String> = allowed.iter().map(|feature| feature.to_string()).collect();
  rv.set(string_array(scope, &list).into());
  Ok(())
});

h!(allows_feature(scope, args, rv) {
  need(args, 1, "allowsFeature", "FeaturePolicy")?;
  let feature = arg_string(scope, args, 0)?;
  let (allowed, origin) = this_allowed(scope, args)?;
  let permitted = allowed.iter().any(|name| *name == feature);
  let result = if args.length() > 1 && !args.get(1).is_undefined() {
    let other = arg_string(scope, args, 1)?;
    let other = url::Url::parse(&other).map(|parsed| parsed.origin().ascii_serialization()).unwrap_or_default();
    permitted && (other == origin || ENABLED_FOR_ALL.contains(&feature.as_str()))
  } else {
    permitted
  };
  rv.set_bool(result);
  Ok(())
});

h!(allowlist_for_feature(scope, args, rv) {
  need(args, 1, "getAllowlistForFeature", "FeaturePolicy")?;
  let feature = arg_string(scope, args, 0)?;
  let (allowed, origin) = this_allowed(scope, args)?;
  let list: Vec<String> = if !allowed.iter().any(|name| *name == feature) {
    Vec::new()
  } else if ENABLED_FOR_ALL.contains(&feature.as_str()) {
    vec!["*".into()]
  } else {
    vec![origin]
  };
  rv.set(string_array(scope, &list).into());
  Ok(())
});

h!(document_policy(scope, args, rv) {
  let realm = host::realm_of_context(scope);
  let object = crate::impls::window::singleton(scope, realm, "featurePolicy", "PermissionsPolicy", || Backing::Data(Box::new(PolicyData(Target::Document(realm)))));
  rv.set(object.into());
  Ok(())
});

h!(frame_policy(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let realm = host::realm_of_context(scope);
  let object = crate::impls::collections::cached(scope, node, "featurePolicy", move || Backing::Data(Box::new(PolicyData(Target::Frame(realm, node)))), "PermissionsPolicy");
  rv.set(object.into());
  Ok(())
});

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  vec![
    ("Document", "featurePolicy", Get, document_policy),
    ("HTMLIFrameElement", "featurePolicy", Get, frame_policy),
    ("PermissionsPolicy", "features", Method, features),
    ("PermissionsPolicy", "allowedFeatures", Method, allowed_features),
    ("PermissionsPolicy", "allowsFeature", Method, allows_feature),
    ("PermissionsPolicy", "getAllowlistForFeature", Method, allowlist_for_feature),
  ]
}
