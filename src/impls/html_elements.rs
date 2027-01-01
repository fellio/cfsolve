use super::util::*;
use crate::bindings::{Handler, Kind, Throw};
use crate::dom::{NodeData, NodeId, Ns};
use crate::h;
use crate::host::{self, dom, dom_mut, with, Backing};
use crate::impls::Entry;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
pub enum Reflect {
  Str(&'static str),
  Url(&'static str),
  Bool(&'static str),
  Long(&'static str, i32),
  ULong(&'static str, u32),
  Enum(&'static str, &'static str, &'static [&'static str]),
}

fn table() -> &'static HashMap<(&'static str, &'static str), Reflect> {
  static TABLE: OnceLock<HashMap<(&'static str, &'static str), Reflect>> = OnceLock::new();
  TABLE.get_or_init(|| {
    use Reflect::*;
    let entries: Vec<(&str, &str, Reflect)> = vec![
      ("HTMLElement", "title", Str("title")),
      ("HTMLElement", "lang", Str("lang")),
      ("HTMLElement", "accessKey", Str("accesskey")),
      ("HTMLElement", "autocapitalize", Str("autocapitalize")),
      ("HTMLElement", "inert", Bool("inert")),
      ("HTMLElement", "popover", Str("popover")),
      ("HTMLElement", "enterKeyHint", Str("enterkeyhint")),
      ("HTMLElement", "inputMode", Str("inputmode")),
      ("HTMLElement", "dir", Enum("dir", "", &["ltr", "rtl", "auto"])),
      ("HTMLAnchorElement", "href", Url("href")),
      ("HTMLAnchorElement", "target", Str("target")),
      ("HTMLAnchorElement", "rel", Str("rel")),
      ("HTMLAnchorElement", "download", Str("download")),
      ("HTMLAnchorElement", "hreflang", Str("hreflang")),
      ("HTMLAnchorElement", "type", Str("type")),
      ("HTMLAnchorElement", "ping", Str("ping")),
      ("HTMLAreaElement", "href", Url("href")),
      ("HTMLAreaElement", "alt", Str("alt")),
      ("HTMLScriptElement", "src", Url("src")),
      ("HTMLScriptElement", "type", Str("type")),
      ("HTMLScriptElement", "defer", Bool("defer")),
      ("HTMLScriptElement", "noModule", Bool("nomodule")),
      ("HTMLScriptElement", "integrity", Str("integrity")),
      ("HTMLScriptElement", "charset", Str("charset")),
      ("HTMLScriptElement", "event", Str("event")),
      ("HTMLScriptElement", "htmlFor", Str("for")),
      ("HTMLIFrameElement", "src", Url("src")),
      ("HTMLIFrameElement", "srcdoc", Str("srcdoc")),
      ("HTMLIFrameElement", "name", Str("name")),
      ("HTMLIFrameElement", "width", Str("width")),
      ("HTMLIFrameElement", "height", Str("height")),
      ("HTMLIFrameElement", "allow", Str("allow")),
      ("HTMLIFrameElement", "allowFullscreen", Bool("allowfullscreen")),
      ("HTMLIFrameElement", "credentialless", Bool("credentialless")),
      ("HTMLIFrameElement", "align", Str("align")),
      ("HTMLIFrameElement", "scrolling", Str("scrolling")),
      ("HTMLIFrameElement", "frameBorder", Str("frameborder")),
      ("HTMLIFrameElement", "longDesc", Url("longdesc")),
      ("HTMLIFrameElement", "marginHeight", Str("marginheight")),
      ("HTMLIFrameElement", "marginWidth", Str("marginwidth")),
      ("HTMLIFrameElement", "loading", Enum("loading", "eager", &["lazy", "eager"])),
      ("HTMLImageElement", "src", Url("src")),
      ("HTMLImageElement", "alt", Str("alt")),
      ("HTMLImageElement", "srcset", Str("srcset")),
      ("HTMLImageElement", "sizes", Str("sizes")),
      ("HTMLImageElement", "useMap", Str("usemap")),
      ("HTMLImageElement", "isMap", Bool("ismap")),
      ("HTMLImageElement", "decoding", Enum("decoding", "auto", &["sync", "async", "auto"])),
      ("HTMLImageElement", "loading", Enum("loading", "eager", &["lazy", "eager"])),
      ("HTMLImageElement", "name", Str("name")),
      ("HTMLImageElement", "align", Str("align")),
      ("HTMLImageElement", "border", Str("border")),
      ("HTMLInputElement", "name", Str("name")),
      ("HTMLInputElement", "defaultValue", Str("value")),
      ("HTMLInputElement", "defaultChecked", Bool("checked")),
      ("HTMLInputElement", "disabled", Bool("disabled")),
      ("HTMLInputElement", "placeholder", Str("placeholder")),
      ("HTMLInputElement", "readOnly", Bool("readonly")),
      ("HTMLInputElement", "required", Bool("required")),
      ("HTMLInputElement", "multiple", Bool("multiple")),
      ("HTMLInputElement", "autocomplete", Str("autocomplete")),
      ("HTMLInputElement", "dirName", Str("dirname")),
      ("HTMLInputElement", "min", Str("min")),
      ("HTMLInputElement", "max", Str("max")),
      ("HTMLInputElement", "step", Str("step")),
      ("HTMLInputElement", "pattern", Str("pattern")),
      ("HTMLInputElement", "accept", Str("accept")),
      ("HTMLInputElement", "alt", Str("alt")),
      ("HTMLInputElement", "src", Url("src")),
      ("HTMLInputElement", "maxLength", Long("maxlength", -1)),
      ("HTMLInputElement", "minLength", Long("minlength", -1)),
      ("HTMLInputElement", "size", ULong("size", 20)),
      ("HTMLButtonElement", "name", Str("name")),
      ("HTMLButtonElement", "value", Str("value")),
      ("HTMLButtonElement", "disabled", Bool("disabled")),
      ("HTMLButtonElement", "type", Enum("type", "submit", &["submit", "reset", "button"])),
      ("HTMLFormElement", "name", Str("name")),
      ("HTMLFormElement", "action", Url("action")),
      ("HTMLFormElement", "target", Str("target")),
      ("HTMLFormElement", "noValidate", Bool("novalidate")),
      ("HTMLFormElement", "acceptCharset", Str("accept-charset")),
      ("HTMLFormElement", "autocomplete", Enum("autocomplete", "on", &["on", "off"])),
      ("HTMLFormElement", "method", Enum("method", "get", &["get", "post", "dialog"])),
      ("HTMLFormElement", "enctype", Enum("enctype", "application/x-www-form-urlencoded", &["application/x-www-form-urlencoded", "multipart/form-data", "text/plain"])),
      ("HTMLLinkElement", "href", Url("href")),
      ("HTMLLinkElement", "rel", Str("rel")),
      ("HTMLLinkElement", "type", Str("type")),
      ("HTMLLinkElement", "media", Str("media")),
      ("HTMLLinkElement", "hreflang", Str("hreflang")),
      ("HTMLLinkElement", "as", Str("as")),
      ("HTMLLinkElement", "integrity", Str("integrity")),
      ("HTMLMetaElement", "name", Str("name")),
      ("HTMLMetaElement", "content", Str("content")),
      ("HTMLMetaElement", "httpEquiv", Str("http-equiv")),
      ("HTMLMetaElement", "scheme", Str("scheme")),
      ("HTMLMetaElement", "media", Str("media")),
      ("HTMLSelectElement", "name", Str("name")),
      ("HTMLSelectElement", "disabled", Bool("disabled")),
      ("HTMLSelectElement", "multiple", Bool("multiple")),
      ("HTMLSelectElement", "required", Bool("required")),
      ("HTMLSelectElement", "autocomplete", Str("autocomplete")),
      ("HTMLSelectElement", "size", ULong("size", 0)),
      ("HTMLOptionElement", "disabled", Bool("disabled")),
      ("HTMLOptionElement", "defaultSelected", Bool("selected")),
      ("HTMLTextAreaElement", "name", Str("name")),
      ("HTMLTextAreaElement", "placeholder", Str("placeholder")),
      ("HTMLTextAreaElement", "dirName", Str("dirname")),
      ("HTMLTextAreaElement", "disabled", Bool("disabled")),
      ("HTMLFieldSetElement", "disabled", Bool("disabled")),
      ("HTMLTextAreaElement", "readOnly", Bool("readonly")),
      ("HTMLTextAreaElement", "required", Bool("required")),
      ("HTMLTextAreaElement", "maxLength", Long("maxlength", -1)),
      ("HTMLTextAreaElement", "minLength", Long("minlength", -1)),
      ("HTMLTextAreaElement", "rows", ULong("rows", 2)),
      ("HTMLTextAreaElement", "cols", ULong("cols", 20)),
      ("HTMLTextAreaElement", "wrap", Str("wrap")),
      ("HTMLLabelElement", "htmlFor", Str("for")),
      ("HTMLStyleElement", "media", Str("media")),
      ("HTMLStyleElement", "type", Str("type")),
      ("HTMLBaseElement", "target", Str("target")),
      ("HTMLHtmlElement", "version", Str("version")),
      ("HTMLMediaElement", "src", Url("src")),
      ("HTMLMediaElement", "autoplay", Bool("autoplay")),
      ("HTMLMediaElement", "loop", Bool("loop")),
      ("HTMLMediaElement", "controls", Bool("controls")),
      ("HTMLMediaElement", "defaultMuted", Bool("muted")),
      ("HTMLMediaElement", "preload", Str("preload")),
      ("HTMLSourceElement", "src", Url("src")),
      ("HTMLSourceElement", "type", Str("type")),
      ("HTMLSourceElement", "srcset", Str("srcset")),
      ("HTMLSourceElement", "media", Str("media")),
      ("HTMLEmbedElement", "src", Url("src")),
      ("HTMLEmbedElement", "type", Str("type")),
      ("HTMLEmbedElement", "width", Str("width")),
      ("HTMLEmbedElement", "height", Str("height")),
      ("HTMLObjectElement", "data", Url("data")),
      ("HTMLObjectElement", "type", Str("type")),
      ("HTMLObjectElement", "name", Str("name")),
      ("HTMLObjectElement", "width", Str("width")),
      ("HTMLObjectElement", "height", Str("height")),
      ("HTMLDetailsElement", "open", Bool("open")),
      ("HTMLDialogElement", "open", Bool("open")),
      ("HTMLSlotElement", "name", Str("name")),
      ("HTMLTimeElement", "dateTime", Str("datetime")),
      ("HTMLDataElement", "value", Str("value")),
      ("HTMLOListElement", "reversed", Bool("reversed")),
      ("HTMLOListElement", "start", Long("start", 1)),
      ("HTMLOListElement", "type", Str("type")),
      ("HTMLTableCellElement", "colSpan", ULong("colspan", 1)),
      ("HTMLTableCellElement", "rowSpan", ULong("rowspan", 1)),
      ("HTMLTrackElement", "src", Url("src")),
      ("HTMLTrackElement", "kind", Str("kind")),
      ("HTMLTrackElement", "label", Str("label")),
      ("HTMLTrackElement", "srclang", Str("srclang")),
      ("HTMLProgressElement", "max", Str("max")),
      ("HTMLMeterElement", "value", Str("value")),
      ("HTMLQuoteElement", "cite", Url("cite")),
      ("HTMLModElement", "cite", Url("cite")),
      ("HTMLModElement", "dateTime", Str("datetime")),
      ("HTMLFrameElement", "src", Url("src")),
      ("HTMLFrameElement", "name", Str("name")),
    ];
    entries.into_iter().map(|(iface, member, spec)| ((iface, member), spec)).collect()
  })
}

fn spec_of(args: &v8::FunctionCallbackArguments) -> Option<Reflect> {
  let id = v8::Local::<v8::Integer>::try_from(args.data()).map(|data| data.value() as usize).ok()?;
  let (iface, member) = crate::bindings::REGISTRY.with(|registry| {
    let registry = registry.borrow();
    let member = &registry.members[id];
    (registry.ifaces[member.iface].name, member.name.clone())
  });
  table().get(&(iface, member.as_str())).copied()
}

fn doc_url(node: NodeId) -> String {
  dom(|dom| dom.doc_data(dom.node(node).doc).url.clone())
}

h!(hyperlink_to_string(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let is_link = dom(|dom| dom.node(node).is_html("a") || dom.node(node).is_html("area"));
  if !is_link {
    return Err(Throw::Type("Illegal invocation".into()));
  }
  let value = dom(|dom| dom.attr(node, "href").map(str::to_string));
  let resolved = value.map(|value| crate::impls::location::resolve_url(&doc_url(node), value.trim())).unwrap_or_default();
  set_str(scope, rv, &resolved)
});

h!(reflect_get(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let spec = spec_of(args).ok_or(Throw::Type("Illegal invocation".into()))?;
  match spec {
    Reflect::Str(attr) => {
      if attr == "popover" {
        let value = dom(|dom| dom.attr(node, attr).map(str::to_string));
        return match value.as_deref() {
          None => {
            rv.set_null();
            Ok(())
          }
          Some("") | Some("auto") => {
            set_str(scope, rv, "auto");
            Ok(())
          }
          Some(_) => {
            set_str(scope, rv, "manual");
            Ok(())
          }
        };
      }
      let value = dom(|dom| dom.attr(node, attr).unwrap_or("").to_string());
      set_str(scope, rv, &value)
    }
    Reflect::Url(attr) => {
      let value = dom(|dom| dom.attr(node, attr).map(str::to_string));
      let resolved = value.map(|value| crate::impls::location::resolve_url(&doc_url(node), value.trim())).unwrap_or_default();
      set_str(scope, rv, &resolved)
    }
    Reflect::Bool(attr) => {
      rv.set_bool(dom(|dom| dom.attr(node, attr).is_some()));
      Ok(())
    }
    Reflect::Long(attr, default) => {
      let value = dom(|dom| dom.attr(node, attr).and_then(|value| value.trim().parse::<i32>().ok())).unwrap_or(default);
      rv.set_int32(value);
      Ok(())
    }
    Reflect::ULong(attr, default) => {
      let value = dom(|dom| dom.attr(node, attr).and_then(|value| value.trim().parse::<u32>().ok())).unwrap_or(default);
      rv.set_uint32(value);
      Ok(())
    }
    Reflect::Enum(attr, default, values) => {
      let value = dom(|dom| dom.attr(node, attr).map(|value| value.to_ascii_lowercase()));
      let value = match value {
        Some(value) if values.contains(&value.as_str()) => value,
        Some(_) | None => default.to_string(),
      };
      set_str(scope, rv, &value)
    }
  }
});

h!(reflect_set(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let spec = spec_of(args).ok_or(Throw::Type("Illegal invocation".into()))?;
  match spec {
    Reflect::Str(attr) | Reflect::Url(attr) | Reflect::Enum(attr, _, _) => {
      let local = dom(|dom| dom.local_name(node).to_string());
      let value = match (local.as_str(), attr) {
        ("script", "src") => crate::impls::trusted_types::sink_text(scope, args.get(0), "TrustedScriptURL", "HTMLScriptElement src", false)?,
        ("iframe", "srcdoc") => crate::impls::trusted_types::sink_text(scope, args.get(0), "TrustedHTML", "HTMLIFrameElement srcdoc", false)?,
        _ => arg_string(scope, args, 0)?,
      };
      crate::impls::node::set_attribute_now(scope, node, attr, &value);
    }
    Reflect::Bool(attr) => {
      if arg_bool(scope, args, 0) {
        crate::impls::node::set_attribute_now(scope, node, attr, "");
      } else {
        dom_mut(|dom| dom.remove_attr(node, attr));
        crate::impls::mutation::collect(scope);
      }
    }
    Reflect::Long(attr, _) => {
      let value = arg_i32(scope, args, 0)?;
      crate::impls::node::set_attribute_now(scope, node, attr, &value.to_string());
    }
    Reflect::ULong(attr, _) => {
      let value = arg_u32(scope, args, 0)?;
      crate::impls::node::set_attribute_now(scope, node, attr, &value.to_string());
    }
  }
  Ok(())
});

fn aria_attribute(member: &str) -> String {
  if member == "role" {
    return "role".into();
  }
  let rest = member.trim_start_matches("aria");
  format!("aria-{}", rest.to_ascii_lowercase())
}

h!(aria_get(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let attr = aria_attribute(&member_name(args));
  let value = dom(|dom| dom.attr(node, &attr).map(str::to_string));
  set_opt_str(scope, rv, value.as_deref())
});

h!(aria_set(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let attr = aria_attribute(&member_name(args));
  if args.get(0).is_null_or_undefined() {
    dom_mut(|dom| dom.remove_attr(node, &attr));
    crate::impls::mutation::collect(scope);
  } else {
    let value = arg_string(scope, args, 0)?;
    crate::impls::node::set_attribute_now(scope, node, &attr, &value);
  }
  Ok(())
});

pub fn generic_reflect(iface: &str, member: &str, kind: Kind) -> Option<Handler> {
  if iface == "Element" && (member == "role" || (member.starts_with("aria") && member.len() > 4)) {
    return match kind {
      Kind::Get => Some(aria_get),
      Kind::Set => Some(aria_set),
      _ => None,
    };
  }
  table().get(&(iface, member))?;
  match kind {
    Kind::Get => Some(reflect_get),
    Kind::Set => Some(reflect_set),
    _ => None,
  }
}

h!(translate(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = dom(|dom| dom.attr(node, "translate").map(|value| value.to_ascii_lowercase()));
  rv.set_bool(value.as_deref() != Some("no"));
  Ok(())
});

h!(draggable(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let (local, attr) = dom(|dom| (dom.local_name(node).to_string(), dom.attr(node, "draggable").map(|value| value.to_ascii_lowercase())));
  let value = match attr.as_deref() {
    Some("true") => true,
    Some("false") => false,
    _ => local == "img" || (local == "a" && dom(|dom| dom.attr(node, "href").is_some())),
  };
  rv.set_bool(value);
  Ok(())
});

h!(spellcheck(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = dom(|dom| dom.attr(node, "spellcheck").map(|value| value.to_ascii_lowercase()));
  rv.set_bool(value.as_deref() != Some("false"));
  Ok(())
});

h!(hidden(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  rv.set_bool(dom(|dom| dom.attr(node, "hidden").is_some()));
  Ok(())
});

h!(set_hidden(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  if arg_bool(scope, args, 0) {
    crate::impls::node::set_attribute_now(scope, node, "hidden", "");
  } else {
    dom_mut(|dom| dom.remove_attr(node, "hidden"));
  }
  Ok(())
});

fn focusable(local: &str, has_href: bool) -> bool {
  matches!(local, "input" | "select" | "textarea" | "button" | "iframe" | "summary") || (local == "a" && has_href)
}

h!(tab_index(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let (attr, local, href) = dom(|dom| (dom.attr(node, "tabindex").and_then(|value| value.trim().parse::<i32>().ok()), dom.local_name(node).to_string(), dom.attr(node, "href").is_some()));
  rv.set_int32(attr.unwrap_or(if focusable(&local, href) { 0 } else { -1 }));
  Ok(())
});

h!(set_tab_index(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = arg_i32(scope, args, 0)?;
  crate::impls::node::set_attribute_now(scope, node, "tabindex", &value.to_string());
  Ok(())
});

fn collect_visible_text(dom: &crate::dom::Dom, node: NodeId, out: &mut String) {
  match &dom.node(node).data {
    NodeData::Text(text) => {
      out.push_str(text);
      return;
    }
    NodeData::Element(element) => {
      if element.ns == Ns::Html && (matches!(element.local.as_str(), "script" | "style" | "noscript" | "template" | "head" | "title") || dom.attr(node, "hidden").is_some()) {
        return;
      }
    }
    NodeData::Comment(_) | NodeData::Doctype { .. } | NodeData::ProcessingInstruction { .. } | NodeData::Document(_) | NodeData::Fragment | NodeData::ShadowRoot { .. } | NodeData::Attr { .. } => {}
  }
  for child in dom.children(node) {
    collect_visible_text(dom, child, out);
  }
}

h!(inner_text(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let text = dom(|dom| {
    let is_html = dom.node(node).is_html("html");
    let is_body = dom.node(node).is_html("body");
    if is_html {
      return dom.body(dom.node(node).doc).map(|body| {
        let mut out = String::new();
        collect_visible_text(dom, body, &mut out);
        out.trim().to_string()
      }).unwrap_or_default();
    }
    if is_body {
      let mut out = String::new();
      collect_visible_text(dom, node, &mut out);
      return out.trim().to_string();
    }
    dom.text_content(node).unwrap_or_default()
  });
  set_str(scope, rv, &text)
});

h!(set_inner_text(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let text = arg_string(scope, args, 0)?;
  crate::impls::node::replace_all_with_text(scope, node, &text);
  Ok(())
});

thread_local! {
  static NONCES: std::cell::RefCell<std::collections::HashMap<NodeId, (String, Option<String>)>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

h!(nonce(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let attribute = dom(|dom| dom.attr(node, "nonce").map(str::to_string));
  let slot = NONCES.with(|nonces| nonces.borrow().get(&node).filter(|(_, seen)| *seen == attribute).map(|(value, _)| value.clone()));
  let value = slot.or(attribute).unwrap_or_default();
  set_str(scope, rv, &value)
});

h!(set_nonce(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = arg_string(scope, args, 0)?;
  let attribute = dom(|dom| dom.attr(node, "nonce").map(str::to_string));
  NONCES.with(|nonces| nonces.borrow_mut().insert(node, (value, attribute)));
  Ok(())
});

h!(click(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  crate::impls::interact::synthetic_click(scope, node, false);
  Ok(())
});

h!(focus(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let doc = dom(|dom| dom.node(node).doc);
  with(|host| {
    let entry = host.misc.entry("focus").or_insert_with(|| Box::new(Vec::<(NodeId, NodeId)>::new()));
    if let Some(focus) = entry.downcast_mut::<Vec<(NodeId, NodeId)>>() {
      focus.retain(|(owner, _)| *owner != doc);
      focus.push((doc, node));
    }
  });
  Ok(())
});

h!(blur(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let doc = dom(|dom| dom.node(node).doc);
  with(|host| {
    if let Some(focus) = host.misc.get_mut("focus").and_then(|value| value.downcast_mut::<Vec<(NodeId, NodeId)>>()) {
      focus.retain(|(owner, focused)| !(*owner == doc && *focused == node));
    }
  });
  Ok(())
});

macro_rules! layout_getter {
  ($name:ident, |$rect:ident| $value:expr) => {
    h!($name(scope, args, rv) {
      let node = host::this_node(scope, args)?;
      let $rect = crate::impls::layout::rect_of(node);
      rv.set_double($value);
      Ok(())
    });
  };
}

layout_getter!(offset_width, |r| r.2.round());
layout_getter!(offset_height, |r| r.3.round());
layout_getter!(offset_left, |r| r.0.round());
layout_getter!(offset_top, |r| r.1.round());
layout_getter!(client_width, |r| r.2.floor());
layout_getter!(client_height, |r| r.3.floor());
layout_getter!(scroll_width, |r| r.2.floor());
layout_getter!(scroll_height, |r| r.3.floor());
layout_getter!(zero, |r| 0.0);

h!(offset_parent(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let candidate = dom(|dom| {
    let doc = dom.node(node).doc;
    if dom.in_flat_tree(node) && dom.document_element(doc) != Some(node) && !dom.node(node).is_html("body") { dom.body(doc) } else { None }
  });
  let parent = match candidate {
    Some(_) if crate::impls::css_values::property_value(&crate::impls::css_values::computed(node, None), "display") != "none" => candidate,
    _ => None,
  };
  set_node(scope, rv, parent)
});

h!(get_bounding_client_rect(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let (x, y, width, height) = crate::impls::layout::rect_of(node);
  let rect = crate::impls::geometry::dom_rect(scope, x, y, width, height);
  rv.set(rect.into());
  Ok(())
});

h!(get_client_rects(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let displayed = dom(|dom| dom.in_flat_tree(node)) && crate::impls::css_values::has_browsing_context(node) && crate::impls::css_values::property_value(&crate::impls::css_values::computed(node, None), "display") != "none";
  let rects = if displayed {
    let (x, y, width, height) = crate::impls::layout::rect_of(node);
    vec![crate::impls::geometry::dom_rect(scope, x, y, width, height)]
  } else {
    Vec::new()
  };
  let list = crate::impls::geometry::rect_list(scope, rects);
  rv.set(list.into());
  Ok(())
});

h!(dataset(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let object = crate::impls::dataset::dataset_object(scope, node);
  rv.set(object);
  Ok(())
});

pub fn image_src_set<'s>(scope: &mut v8::PinScope<'s, '_>, node: NodeId) {
  crate::impls::media::image_src_changed(scope, node);
}

h!(script_text(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let text = dom(|dom| dom.child_text(node));
  set_str(scope, rv, &text)
});

h!(set_script_text(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let text = arg_string(scope, args, 0)?;
  crate::impls::node::replace_all_with_text(scope, node, &text);
  Ok(())
});

h!(script_async(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let (attr, parser) = dom(|dom| (dom.attr(node, "async").is_some(), dom.node(node).element().map(|element| element.parser_inserted).unwrap_or(false)));
  let forced = with(|host| host.misc.get("non-blocking").and_then(|value| value.downcast_ref::<Vec<(NodeId, bool)>>()).and_then(|list| list.iter().find(|(owner, _)| *owner == node).map(|(_, value)| *value)));
  rv.set_bool(attr || forced.unwrap_or(!parser));
  Ok(())
});

h!(set_script_async(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = arg_bool(scope, args, 0);
  with(|host| {
    let entry = host.misc.entry("non-blocking").or_insert_with(|| Box::new(Vec::<(NodeId, bool)>::new()));
    if let Some(list) = entry.downcast_mut::<Vec<(NodeId, bool)>>() {
      list.retain(|(owner, _)| *owner != node);
      list.push((node, false));
    }
  });
  if value {
    crate::impls::node::set_attribute_now(scope, node, "async", "");
  } else {
    dom_mut(|dom| dom.remove_attr(node, "async"));
  }
  Ok(())
});

h!(cross_origin(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = dom(|dom| dom.attr(node, "crossorigin").map(|value| if value.eq_ignore_ascii_case("use-credentials") { "use-credentials".to_string() } else { "anonymous".to_string() }));
  set_opt_str(scope, rv, value.as_deref())
});

h!(referrer_policy(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = dom(|dom| dom.attr(node, "referrerpolicy").unwrap_or("").to_ascii_lowercase());
  set_str(scope, rv, &value)
});

h!(template_content(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let content = dom(|dom| dom.node(node).element().and_then(|element| element.template_content));
  set_node(scope, rv, content)
});

h!(input_type(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = dom(|dom| dom.attr(node, "type").map(|value| value.to_ascii_lowercase()));
  let known = ["hidden", "text", "search", "tel", "url", "email", "password", "date", "month", "week", "time", "datetime-local", "number", "range", "color", "checkbox", "radio", "file", "submit", "image", "reset", "button"];
  let value = value.filter(|value| known.contains(&value.as_str())).unwrap_or_else(|| "text".into());
  set_str(scope, rv, &value)
});

h!(set_input_type(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = arg_string(scope, args, 0)?;
  crate::impls::node::set_attribute_now(scope, node, "type", &value);
  Ok(())
});

h!(input_value(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = dom(|dom| {
    let element = dom.node(node).element()?;
    let kind = dom.attr(node, "type").map(|value| value.to_ascii_lowercase()).unwrap_or_default();
    if matches!(kind.as_str(), "checkbox" | "radio") {
      return Some(dom.attr(node, "value").unwrap_or("on").to_string());
    }
    if element.local == "textarea" {
      return Some(element.value.clone().unwrap_or_else(|| dom.child_text(node)));
    }
    Some(element.value.clone().unwrap_or_else(|| dom.attr(node, "value").unwrap_or("").to_string()))
  });
  set_str(scope, rv, &value.unwrap_or_default())
});

h!(set_input_value(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = arg_string(scope, args, 0)?;
  dom_mut(|dom| {
    if let Some(element) = dom.node_mut(node).element_mut() {
      element.value = Some(value);
    }
  });
  Ok(())
});

h!(content_editable(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = dom(|dom| dom.attr(node, "contenteditable").map(|value| value.to_ascii_lowercase()));
  let state = match value.as_deref() {
    Some("" | "true") => "true",
    Some("false") => "false",
    Some("plaintext-only") => "plaintext-only",
    _ => "inherit",
  };
  set_str(scope, rv, state)
});

h!(set_content_editable(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = arg_string(scope, args, 0)?;
  let lower = value.to_ascii_lowercase();
  match lower.as_str() {
    "true" | "false" | "plaintext-only" => crate::impls::node::set_attribute_now(scope, node, "contenteditable", &lower),
    "inherit" => {
      dom_mut(|dom| dom.remove_attr(node, "contenteditable"));
      crate::impls::mutation::collect(scope);
    }
    _ => return Err(Throw::Dom("SyntaxError", format!("Failed to set the 'contentEditable' property on 'HTMLElement': The value provided ('{value}') is not one of 'true', 'false', 'plaintext-only', or 'inherit'."))),
  }
  Ok(())
});

h!(is_content_editable(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let editable = dom(|dom| {
    let mut current = Some(node);
    while let Some(id) = current {
      if dom.node(id).element().is_some() {
        match dom.attr(id, "contenteditable").map(|value| value.to_ascii_lowercase()).as_deref() {
          Some("" | "true" | "plaintext-only") => return true,
          Some("false") => return false,
          _ => {}
        }
      }
      current = dom.node(id).parent;
    }
    false
  });
  rv.set_bool(editable);
  Ok(())
});

pub struct ValidityRef(pub NodeId);

h!(validity(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let object = crate::impls::collections::cached(scope, node, "validity", || Backing::Data(Box::new(ValidityRef(node))), "ValidityState");
  rv.set(object.into());
  Ok(())
});

fn valid_float(text: &str) -> Option<f64> {
  let body = text.strip_prefix('-').unwrap_or(text);
  if body.is_empty() || !body.starts_with(|character: char| character.is_ascii_digit() || character == '.') || !body.chars().all(|character| character.is_ascii_digit() || matches!(character, '.' | 'e' | 'E' | '+' | '-')) {
    return None;
  }
  text.parse::<f64>().ok().filter(|value| value.is_finite())
}

fn digits(text: &str, length: usize) -> Option<i64> {
  if text.len() != length || !text.chars().all(|character| character.is_ascii_digit()) {
    return None;
  }
  text.parse().ok()
}

fn year_digits(text: &str) -> Option<i64> {
  if text.len() < 4 || !text.chars().all(|character| character.is_ascii_digit()) {
    return None;
  }
  text.parse().ok().filter(|year| *year > 0)
}

fn days_in_month(year: i64, month: i64) -> i64 {
  match month {
    2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
    2 => 28,
    4 | 6 | 9 | 11 => 30,
    _ => 31,
  }
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
  let year = if month <= 2 { year - 1 } else { year };
  let era = year.div_euclid(400);
  let year_of_era = year - era * 400;
  let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
  let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
  era * 146097 + day_of_era - 719468
}

fn parse_date(text: &str) -> Option<f64> {
  let (rest, day) = text.rsplit_once('-')?;
  let (year, month) = rest.rsplit_once('-')?;
  let (year, month, day) = (year_digits(year)?, digits(month, 2)?, digits(day, 2)?);
  if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
    return None;
  }
  Some(days_from_civil(year, month, day) as f64)
}

fn parse_month(text: &str) -> Option<f64> {
  let (year, month) = text.rsplit_once('-')?;
  let (year, month) = (year_digits(year)?, digits(month, 2)?);
  if !(1..=12).contains(&month) {
    return None;
  }
  Some(((year - 1970) * 12 + month - 1) as f64)
}

fn parse_week(text: &str) -> Option<f64> {
  let (year, week) = text.split_once("-W")?;
  let (year, week) = (year_digits(year)?, digits(week, 2)?);
  if !(1..=53).contains(&week) {
    return None;
  }
  Some((year * 53 + week) as f64)
}

fn parse_time(text: &str) -> Option<f64> {
  let mut parts = text.splitn(3, ':');
  let hour = digits(parts.next()?, 2)?;
  let minute = digits(parts.next()?, 2)?;
  let second = match parts.next() {
    Some(second) => {
      let whole = second.split('.').next()?;
      digits(whole, 2)?;
      let value = second.parse::<f64>().ok()?;
      if value >= 60.0 {
        return None;
      }
      value
    }
    None => 0.0,
  };
  if hour > 23 || minute > 59 {
    return None;
  }
  Some((hour * 3600 + minute * 60) as f64 + second)
}

fn parse_datetime_local(text: &str) -> Option<f64> {
  let (date, time) = text.split_once('T').or_else(|| text.split_once(' '))?;
  Some(parse_date(date)? * 86400.0 + parse_time(time)?)
}

fn range_number(kind: &str, text: &str) -> Option<f64> {
  match kind {
    "number" | "range" => valid_float(text),
    "date" => parse_date(text),
    "month" => parse_month(text),
    "week" => parse_week(text),
    "time" => parse_time(text),
    "datetime-local" => parse_datetime_local(text),
    _ => None,
  }
}

fn default_step(kind: &str) -> f64 {
  match kind {
    "time" | "datetime-local" => 60.0,
    _ => 1.0,
  }
}

#[derive(Default)]
struct Validity {
  value_missing: bool,
  range_underflow: bool,
  range_overflow: bool,
  step_mismatch: bool,
  custom_error: bool,
  message: String,
}

impl Validity {
  fn valid(&self) -> bool {
    !(self.value_missing || self.range_underflow || self.range_overflow || self.step_mismatch || self.custom_error)
  }
}

thread_local! {
  static CUSTOM_VALIDITY: std::cell::RefCell<HashMap<NodeId, String>> = std::cell::RefCell::new(HashMap::new());
}

const READONLY_TYPES: [&str; 12] = ["text", "search", "url", "tel", "email", "password", "date", "month", "week", "time", "datetime-local", "number"];

fn input_kind(dom: &crate::dom::Dom, node: NodeId) -> String {
  let kind = dom.attr(node, "type").map(|value| value.to_ascii_lowercase()).unwrap_or_default();
  let known = ["hidden", "text", "search", "tel", "url", "email", "password", "date", "month", "week", "time", "datetime-local", "number", "range", "color", "checkbox", "radio", "file", "submit", "image", "reset", "button"];
  if known.contains(&kind.as_str()) { kind } else { "text".into() }
}

fn disabled_control(dom: &crate::dom::Dom, node: NodeId) -> bool {
  if dom.attr(node, "disabled").is_some() {
    return true;
  }
  let mut current = dom.node(node).parent;
  while let Some(id) = current {
    if dom.node(id).is_html("fieldset") && dom.attr(id, "disabled").is_some() {
      let legend = dom.element_children(id).into_iter().find(|child| dom.node(*child).is_html("legend"));
      let inside_legend = legend.is_some_and(|legend| {
        let mut walk = dom.node(node).parent;
        while let Some(step) = walk {
          if step == legend {
            return true;
          }
          walk = dom.node(step).parent;
        }
        false
      });
      if !inside_legend {
        return true;
      }
    }
    current = dom.node(id).parent;
  }
  false
}

fn in_datalist(dom: &crate::dom::Dom, node: NodeId) -> bool {
  let mut current = dom.node(node).parent;
  while let Some(id) = current {
    if dom.node(id).is_html("datalist") {
      return true;
    }
    current = dom.node(id).parent;
  }
  false
}

fn will_validate_in(dom: &crate::dom::Dom, node: NodeId) -> bool {
  let local = dom.local_name(node);
  let candidate = match local {
    "input" => {
      let kind = input_kind(dom, node);
      !matches!(kind.as_str(), "hidden" | "button" | "reset") && !(dom.attr(node, "readonly").is_some() && READONLY_TYPES.contains(&kind.as_str()))
    }
    "select" => true,
    "textarea" => dom.attr(node, "readonly").is_none(),
    "button" => !matches!(dom.attr(node, "type").map(|value| value.to_ascii_lowercase()).as_deref(), Some("button" | "reset")),
    _ => false,
  };
  candidate && !disabled_control(dom, node) && !in_datalist(dom, node)
}

fn format_number(value: f64) -> String {
  if value.fract() == 0.0 && value.abs() < 1e15 { format!("{}", value as i64) } else { format!("{value}") }
}

fn select_value_missing(node: NodeId) -> bool {
  let (required, multiple, size) = dom(|dom| (dom.attr(node, "required").is_some(), dom.attr(node, "multiple").is_some(), dom.attr(node, "size").and_then(|size| size.trim().parse::<u32>().ok()).unwrap_or(1)));
  if !required {
    return false;
  }
  let options = options_of(node);
  let index = selected_index(node);
  if index < 0 {
    return true;
  }
  if multiple || size > 1 || index != 0 {
    return false;
  }
  let first = options[0];
  dom(|dom| dom.node(first).parent) == Some(node) && option_value(first).is_empty()
}

fn radio_value_missing(dom: &crate::dom::Dom, node: NodeId) -> bool {
  if !dom.is_connected(node) {
    return false;
  }
  let name = dom.attr(node, "name").unwrap_or("").to_string();
  let checked = |id: NodeId| dom.node(id).element().and_then(|element| element.checked).unwrap_or_else(|| dom.attr(id, "checked").is_some());
  if name.is_empty() {
    return !checked(node);
  }
  let doc = dom.node(node).doc;
  let group: Vec<NodeId> = dom.descendants(doc).into_iter().filter(|id| dom.node(*id).is_html("input") && input_kind(dom, *id) == "radio" && dom.attr(*id, "name") == Some(name.as_str())).collect();
  !group.into_iter().any(checked)
}

fn display_date(kind: &str, text: &str) -> String {
  if kind == "date" {
    if let Some((rest, day)) = text.rsplit_once('-') {
      if let Some((year, month)) = rest.rsplit_once('-') {
        return format!("{month}/{day}/{year}");
      }
    }
  }
  if kind == "time" {
    let locale = crate::machine::profile().and_then(|profile| profile.get("languages")).and_then(|languages| languages.as_array()).and_then(|languages| languages.first()).and_then(|language| language.as_str()).unwrap_or("en-US");
    if locale.eq_ignore_ascii_case("en-US") || locale.eq_ignore_ascii_case("en-CA") {
      let mut parts = text.split(':');
      if let (Some(hour), Some(minute)) = (parts.next(), parts.next()) {
        if let Ok(hour) = hour.parse::<u32>() {
          let suffix = if hour >= 12 { "PM" } else { "AM" };
          let twelve = match hour % 12 { 0 => 12, value => value };
          let seconds = parts.next().map(|value| format!(":{value}")).unwrap_or_default();
          return format!("{twelve}:{minute}{seconds} {suffix}");
        }
      }
    }
  }
  text.to_string()
}

fn compute_validity(node: NodeId) -> Validity {
  let custom = CUSTOM_VALIDITY.with(|custom| custom.borrow().get(&node).cloned()).unwrap_or_default();
  let select_missing = dom(|dom| dom.node(node).is_html("select") && will_validate_in(dom, node)) && select_value_missing(node);
  dom(|dom| {
    let mut out = Validity { custom_error: !custom.is_empty(), ..Validity::default() };
    let Some(element) = dom.node(node).element() else { return out };
    if !will_validate_in(dom, node) {
      return out;
    }
    let required = dom.attr(node, "required").is_some();
    let mut message = String::new();
    match element.local.as_str() {
      "textarea" => {
        let value = element.value.clone().unwrap_or_else(|| dom.child_text(node));
        out.value_missing = required && value.is_empty();
        message = "Please fill out this field.".into();
      }
      "input" => {
        let kind = input_kind(dom, node);
        if matches!(kind.as_str(), "checkbox" | "radio") {
          let checked = element.checked.unwrap_or_else(|| dom.attr(node, "checked").is_some());
          out.value_missing = required && if kind == "radio" { radio_value_missing(dom, node) } else { !checked };
          message = if kind == "checkbox" { "Please check this box if you want to proceed.".into() } else { "Please select one of these options.".into() };
        } else {
          let value = element.value.clone().unwrap_or_else(|| dom.attr(node, "value").unwrap_or("").to_string());
          if kind != "range" && kind != "color" {
            out.value_missing = required && value.is_empty();
            message = if kind == "file" { "Please select a file.".into() } else { "Please fill out this field.".into() };
          }
          if !out.value_missing && kind != "range" {
            if let Some(number) = range_number(&kind, &value) {
              let min_text = dom.attr(node, "min").unwrap_or("");
              let max_text = dom.attr(node, "max").unwrap_or("");
              let min = range_number(&kind, min_text);
              let max = range_number(&kind, max_text);
              out.range_underflow = min.is_some_and(|min| number < min);
              out.range_overflow = max.is_some_and(|max| number > max);
              let numeric = kind == "number";
              if out.range_underflow {
                message = if numeric { format!("Value must be greater than or equal to {}.", format_number(min.unwrap_or(0.0))) } else { format!("Value must be {} or later.", display_date(&kind, min_text)) };
              } else if out.range_overflow {
                message = if numeric { format!("Value must be less than or equal to {}.", format_number(max.unwrap_or(0.0))) } else { format!("Value must be {} or earlier.", display_date(&kind, max_text)) };
              }
              let step_text = dom.attr(node, "step").map(|text| text.trim().to_ascii_lowercase());
              if step_text.as_deref() != Some("any") {
                let step = step_text.as_deref().and_then(valid_float).filter(|step| *step > 0.0).unwrap_or_else(|| default_step(&kind));
                let base = min.or_else(|| dom.attr(node, "value").and_then(|text| range_number(&kind, text))).unwrap_or(0.0);
                let steps = (number - base) / step;
                out.step_mismatch = (steps - steps.round()).abs() * step > step * 1e-9 + f64::EPSILON;
                if out.step_mismatch && !out.range_underflow && !out.range_overflow {
                  let lower = base + steps.floor() * step;
                  let upper = lower + step;
                  message = if numeric && max.is_none_or(|max| upper <= max) {
                    format!("Please enter a valid value. The two nearest valid values are {} and {}.", format_number(lower), format_number(upper))
                  } else if numeric {
                    format!("Please enter a valid value. The nearest valid value is {}.", format_number(lower))
                  } else {
                    "Please enter a valid value.".into()
                  };
                }
              }
            }
          }
        }
      }
      "select" => {
        out.value_missing = select_missing;
        message = "Please select an item in the list.".into();
      }
      _ => {}
    }
    out.message = if out.custom_error { custom } else if out.valid() { String::new() } else { message };
    out
  })
}

fn this_validity<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>) -> Result<Validity, Throw> {
  let id = host::this_obj(scope, args)?;
  let node = host::data_ref::<ValidityRef, _>(id, |validity| validity.0).ok_or(Throw::Type("Illegal invocation".into()))?;
  Ok(compute_validity(node))
}

h!(validity_flag(scope, args, rv) {
  let validity = this_validity(scope, args)?;
  let value = match member_name(args).as_str() {
    "valueMissing" => validity.value_missing,
    "rangeUnderflow" => validity.range_underflow,
    "rangeOverflow" => validity.range_overflow,
    "stepMismatch" => validity.step_mismatch,
    "customError" => validity.custom_error,
    "valid" => validity.valid(),
    _ => false,
  };
  rv.set_bool(value);
  Ok(())
});

h!(will_validate(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  rv.set_bool(dom(|dom| will_validate_in(dom, node)));
  Ok(())
});

h!(validation_message(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let message = if dom(|dom| will_validate_in(dom, node)) { compute_validity(node).message } else { String::new() };
  set_str(scope, rv, &message)
});

h!(set_custom_validity(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  need(args, 1, "setCustomValidity", "HTMLInputElement")?;
  let message = arg_string(scope, args, 0)?;
  CUSTOM_VALIDITY.with(|custom| {
    let mut custom = custom.borrow_mut();
    if message.is_empty() {
      custom.remove(&node);
    } else {
      custom.insert(node, message);
    }
  });
  Ok(())
});

fn check_node<'s>(scope: &mut v8::PinScope<'s, '_>, node: NodeId) -> bool {
  if !dom(|dom| will_validate_in(dom, node)) || compute_validity(node).valid() {
    return true;
  }
  let target = host::node_obj(node);
  crate::impls::events::fire(scope, target, "invalid", false, true);
  false
}

h!(check_validity(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  rv.set_bool(check_node(scope, node));
  Ok(())
});

h!(input_checked(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let checked = dom(|dom| dom.node(node).element().and_then(|element| element.checked).unwrap_or_else(|| dom.attr(node, "checked").is_some()));
  rv.set_bool(checked);
  Ok(())
});

h!(set_input_checked(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = arg_bool(scope, args, 0);
  dom_mut(|dom| {
    if let Some(element) = dom.node_mut(node).element_mut() {
      element.checked = Some(value);
    }
  });
  Ok(())
});

h!(form_of(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let form = dom(|dom| {
    let mut current = dom.node(node).parent;
    while let Some(id) = current {
      if dom.node(id).is_html("form") {
        return Some(id);
      }
      current = dom.node(id).parent;
    }
    None
  });
  set_node(scope, rv, form)
});

h!(form_action(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let action = dom(|dom| dom.attr(node, "action").map(str::to_string)).filter(|value| !value.is_empty());
  let base = doc_url(node);
  let resolved = action.map(|action| crate::impls::location::resolve_url(&base, &action)).unwrap_or(base);
  set_str(scope, rv, &resolved)
});

h!(form_elements(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let collection = crate::impls::collections::live_collection(scope, node, crate::impls::collections::Filter::FormControls);
  rv.set(collection.into());
  Ok(())
});

h!(form_length(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let count = dom(|dom| dom.descendants(node).into_iter().filter(|id| dom.node(*id).element().map(|element| element.ns == Ns::Html && matches!(element.local.as_str(), "button" | "fieldset" | "input" | "object" | "output" | "select" | "textarea")).unwrap_or(false)).count());
  rv.set_uint32(count as u32);
  Ok(())
});

h!(form_submit(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  crate::impls::interact::submit_form(scope, node);
  Ok(())
});

h!(select_options(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let collection = crate::impls::collections::live_collection(scope, node, crate::impls::collections::Filter::Options);
  rv.set(collection.into());
  Ok(())
});

fn options_of(node: NodeId) -> Vec<NodeId> {
  dom(|dom| dom.descendants(node).into_iter().filter(|id| dom.node(*id).is_html("option")).collect())
}

fn selected_index(node: NodeId) -> i32 {
  let options = options_of(node);
  let explicit = dom(|dom| options.iter().position(|option| dom.node(*option).element().and_then(|element| element.checked).unwrap_or_else(|| dom.attr(*option, "selected").is_some())));
  match explicit {
    Some(index) => index as i32,
    None if !options.is_empty() && dom(|dom| dom.attr(node, "multiple").is_none()) => 0,
    None => -1,
  }
}

h!(select_selected_index(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  rv.set_int32(selected_index(node));
  Ok(())
});

h!(select_value(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let index = selected_index(node);
  let options = options_of(node);
  let value = if index >= 0 { options.get(index as usize).map(|option| option_value(*option)).unwrap_or_default() } else { String::new() };
  set_str(scope, rv, &value)
});

h!(select_length(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  rv.set_uint32(options_of(node).len() as u32);
  Ok(())
});

h!(select_type(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let multiple = dom(|dom| dom.attr(node, "multiple").is_some());
  set_str(scope, rv, if multiple { "select-multiple" } else { "select-one" })
});

fn option_value(node: NodeId) -> String {
  dom(|dom| dom.attr(node, "value").map(str::to_string).unwrap_or_else(|| dom.text_content(node).unwrap_or_default().split_ascii_whitespace().collect::<Vec<_>>().join(" ")))
}

h!(option_value_get(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  set_str(scope, rv, &option_value(node))
});

h!(option_text(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let text = dom(|dom| dom.text_content(node).unwrap_or_default().split_ascii_whitespace().collect::<Vec<_>>().join(" "));
  set_str(scope, rv, &text)
});

h!(option_label(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let label = dom(|dom| dom.attr(node, "label").map(str::to_string)).unwrap_or_else(|| dom(|dom| dom.text_content(node).unwrap_or_default().split_ascii_whitespace().collect::<Vec<_>>().join(" ")));
  set_str(scope, rv, &label)
});

h!(option_selected(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let parent_select = dom(|dom| {
    let mut current = dom.node(node).parent;
    while let Some(id) = current {
      if dom.node(id).is_html("select") {
        return Some(id);
      }
      current = dom.node(id).parent;
    }
    None
  });
  let selected = match parent_select {
    Some(select) => options_of(select).get(selected_index(select).max(0) as usize) == Some(&node) && selected_index(select) >= 0,
    None => dom(|dom| dom.node(node).element().and_then(|element| element.checked).unwrap_or_else(|| dom.attr(node, "selected").is_some())),
  };
  rv.set_bool(selected);
  Ok(())
});

h!(option_index(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let index = dom(|dom| {
    let mut current = dom.node(node).parent;
    while let Some(id) = current {
      if dom.node(id).is_html("select") {
        return Some(id);
      }
      current = dom.node(id).parent;
    }
    None
  })
  .and_then(|select| options_of(select).iter().position(|option| *option == node))
  .unwrap_or(0);
  rv.set_uint32(index as u32);
  Ok(())
});

h!(option_constructor(scope, args, rv) {
  let realm = host::realm_of_context(scope);
  let doc = with(|host| host.realms[realm as usize].doc);
  let node = dom_mut(|dom| dom.create_element(doc, Ns::Html, "option", None, Vec::new()));
  if args.length() > 0 && !args.get(0).is_undefined() {
    let text = arg_string(scope, args, 0)?;
    if !text.is_empty() {
      dom_mut(|dom| {
        let child = dom.add(doc, NodeData::Text(text));
        dom.insert(node, child, None);
        dom.inserted.clear();
        dom.mutations.clear();
      });
    }
  }
  if args.length() > 1 && !args.get(1).is_undefined() {
    let value = arg_string(scope, args, 1)?;
    dom_mut(|dom| dom.set_attr(node, "value", &value));
  }
  crate::impls::node::bind_node(scope, args, node);
  Ok(())
});

h!(image_constructor(scope, args, rv) {
  let realm = host::realm_of_context(scope);
  let doc = with(|host| host.realms[realm as usize].doc);
  let node = dom_mut(|dom| dom.create_element(doc, Ns::Html, "img", None, Vec::new()));
  if args.length() > 0 && !args.get(0).is_undefined() {
    let width = arg_u32(scope, args, 0)?;
    dom_mut(|dom| dom.set_attr(node, "width", &width.to_string()));
  }
  if args.length() > 1 && !args.get(1).is_undefined() {
    let height = arg_u32(scope, args, 1)?;
    dom_mut(|dom| dom.set_attr(node, "height", &height.to_string()));
  }
  dom_mut(|dom| dom.mutations.clear());
  crate::impls::node::bind_node(scope, args, node);
  Ok(())
});

h!(audio_constructor(scope, args, rv) {
  let realm = host::realm_of_context(scope);
  let doc = with(|host| host.realms[realm as usize].doc);
  let node = dom_mut(|dom| dom.create_element(doc, Ns::Html, "audio", None, Vec::new()));
  dom_mut(|dom| dom.set_attr(node, "preload", "auto"));
  if args.length() > 0 && !args.get(0).is_undefined() {
    let src = arg_string(scope, args, 0)?;
    dom_mut(|dom| dom.set_attr(node, "src", &src));
  }
  dom_mut(|dom| dom.mutations.clear());
  crate::impls::node::bind_node(scope, args, node);
  Ok(())
});

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  let _ = Backing::Plain;
  let mut out: Vec<Entry> = vec![
    ("HTMLElement", "translate", Get, translate),
    ("HTMLElement", "contentEditable", Get, content_editable),
    ("HTMLElement", "contentEditable", Set, set_content_editable),
    ("HTMLElement", "isContentEditable", Get, is_content_editable),
    ("HTMLElement", "draggable", Get, draggable),
    ("HTMLElement", "spellcheck", Get, spellcheck),
    ("HTMLElement", "hidden", Get, hidden),
    ("HTMLElement", "hidden", Set, set_hidden),
    ("HTMLElement", "tabIndex", Get, tab_index),
    ("HTMLElement", "tabIndex", Set, set_tab_index),
    ("HTMLElement", "innerText", Get, inner_text),
    ("HTMLElement", "innerText", Set, set_inner_text),
    ("HTMLElement", "outerText", Get, inner_text),
    ("HTMLElement", "nonce", Get, nonce),
    ("HTMLElement", "nonce", Set, set_nonce),
    ("HTMLElement", "click", Method, click),
    ("HTMLElement", "focus", Method, focus),
    ("HTMLElement", "blur", Method, blur),
    ("HTMLElement", "offsetWidth", Get, offset_width),
    ("HTMLElement", "offsetHeight", Get, offset_height),
    ("HTMLElement", "offsetLeft", Get, offset_left),
    ("HTMLElement", "offsetTop", Get, offset_top),
    ("HTMLElement", "offsetParent", Get, offset_parent),
    ("HTMLElement", "dataset", Get, dataset),
    ("SVGElement", "dataset", Get, dataset),
    ("SVGElement", "tabIndex", Get, tab_index),
    ("SVGElement", "nonce", Get, nonce),
    ("SVGElement", "focus", Method, focus),
    ("SVGElement", "blur", Method, blur),
    ("Element", "clientWidth", Get, client_width),
    ("Element", "clientHeight", Get, client_height),
    ("Element", "clientTop", Get, zero),
    ("Element", "clientLeft", Get, zero),
    ("Element", "scrollWidth", Get, scroll_width),
    ("Element", "scrollHeight", Get, scroll_height),
    ("Element", "scrollTop", Get, zero),
    ("Element", "scrollLeft", Get, zero),
    ("Element", "getBoundingClientRect", Method, get_bounding_client_rect),
    ("Element", "getClientRects", Method, get_client_rects),
    ("HTMLScriptElement", "text", Get, script_text),
    ("HTMLScriptElement", "textContent", Get, crate::impls::node::get_text_content),
    ("HTMLScriptElement", "textContent", Set, crate::impls::node::set_text_content),
    ("HTMLScriptElement", "innerText", Get, inner_text),
    ("HTMLScriptElement", "innerText", Set, set_script_text),
    ("HTMLAnchorElement", "toString", Method, hyperlink_to_string),
    ("HTMLAreaElement", "toString", Method, hyperlink_to_string),
    ("HTMLScriptElement", "text", Set, set_script_text),
    ("HTMLScriptElement", "async", Get, script_async),
    ("HTMLScriptElement", "async", Set, set_script_async),
    ("HTMLScriptElement", "crossOrigin", Get, cross_origin),
    ("HTMLScriptElement", "referrerPolicy", Get, referrer_policy),
    ("HTMLIFrameElement", "referrerPolicy", Get, referrer_policy),
    ("HTMLImageElement", "crossOrigin", Get, cross_origin),
    ("HTMLImageElement", "referrerPolicy", Get, referrer_policy),
    ("HTMLLinkElement", "crossOrigin", Get, cross_origin),
    ("HTMLTemplateElement", "content", Get, template_content),
    ("HTMLInputElement", "type", Get, input_type),
    ("HTMLInputElement", "type", Set, set_input_type),
    ("HTMLInputElement", "value", Get, input_value),
    ("HTMLInputElement", "value", Set, set_input_value),
    ("HTMLInputElement", "checked", Get, input_checked),
    ("HTMLInputElement", "checked", Set, set_input_checked),
    ("HTMLInputElement", "form", Get, form_of),
    ("HTMLTextAreaElement", "value", Get, input_value),
    ("HTMLTextAreaElement", "value", Set, set_input_value),
    ("HTMLTextAreaElement", "defaultValue", Get, script_text),
    ("HTMLTextAreaElement", "form", Get, form_of),
    ("HTMLButtonElement", "form", Get, form_of),
    ("HTMLSelectElement", "form", Get, form_of),
    ("HTMLFormElement", "action", Get, form_action),
    ("HTMLFormElement", "elements", Get, form_elements),
    ("HTMLFormElement", "length", Get, form_length),
    ("HTMLFormElement", "submit", Method, form_submit),
    ("HTMLFormElement", "requestSubmit", Method, form_submit),
    ("HTMLSelectElement", "options", Get, select_options),
    ("HTMLSelectElement", "selectedIndex", Get, select_selected_index),
    ("HTMLSelectElement", "value", Get, select_value),
    ("HTMLSelectElement", "length", Get, select_length),
    ("HTMLSelectElement", "type", Get, select_type),
    ("HTMLOptionElement", "value", Get, option_value_get),
    ("HTMLOptionElement", "text", Get, option_text),
    ("HTMLOptionElement", "label", Get, option_label),
    ("HTMLOptionElement", "selected", Get, option_selected),
    ("HTMLOptionElement", "index", Get, option_index),
    ("HTMLOptionElement", "form", Get, form_of),
    ("Option", "constructor", Construct, option_constructor),
    ("Image", "constructor", Construct, image_constructor),
    ("Audio", "constructor", Construct, audio_constructor),
  ];
  for iface in ["HTMLInputElement", "HTMLTextAreaElement", "HTMLSelectElement", "HTMLButtonElement", "HTMLFieldSetElement", "HTMLOutputElement", "HTMLObjectElement"] {
    out.push((iface, "validity", Get, validity));
    out.push((iface, "willValidate", Get, will_validate));
    out.push((iface, "validationMessage", Get, validation_message));
    out.push((iface, "setCustomValidity", Method, set_custom_validity));
    out.push((iface, "checkValidity", Method, check_validity));
    out.push((iface, "reportValidity", Method, check_validity));
  }
  for flag in ["valueMissing", "typeMismatch", "patternMismatch", "tooLong", "tooShort", "rangeUnderflow", "rangeOverflow", "stepMismatch", "badInput", "customError", "valid"] {
    out.push(("ValidityState", flag, Get, validity_flag));
  }
  out
}
