use crate::dom::{Dom, NodeData, NodeId};
use crate::host::{dom, with};
use std::collections::{HashMap, HashSet};

struct Recorded {
  containers: HashMap<String, HashMap<String, [f64; 4]>>,
  lengths: HashSet<usize>,
}

fn recorded() -> &'static Recorded {
  crate::machine::memo(crate::machine::Slot::Layout, || {
    let value: serde_json::Value = serde_json::from_value(crate::machine::file("layout-chrome-158-linux.json")).unwrap_or_default();
    let mut containers = HashMap::new();
    for container in value.get("containers").and_then(|value| value.as_array()).into_iter().flatten() {
      let Some(signature) = container.get("signature").and_then(|value| value.as_str()) else { continue };
      let mut rects = HashMap::new();
      for (path, rect) in container.get("rects").and_then(|value| value.as_object()).into_iter().flatten() {
        let numbers: Vec<f64> = rect.as_array().map(|items| items.iter().filter_map(|item| item.as_f64()).collect()).unwrap_or_default();
        if numbers.len() == 4 {
          rects.insert(path.clone(), [numbers[0], numbers[1], numbers[2], numbers[3]]);
        }
      }
      containers.insert(signature.to_string(), rects);
    }
    let lengths = containers.keys().map(|signature| signature.len()).collect();
    Recorded { containers, lengths }
  })
}

pub fn layout_signature(markup: &str) -> String {
  let bytes = markup.as_bytes();
  let mut seen: HashMap<&str, String> = HashMap::new();
  let mut out = String::with_capacity(markup.len());
  let mut index = 0;
  while index < bytes.len() {
    if bytes[index] == b'_' && index + 25 <= bytes.len() && bytes[index + 1..index + 25].iter().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte)) {
      let token = &markup[index..index + 25];
      let count = seen.len();
      let stable = seen.entry(token).or_insert_with(|| format!("_{count:024}"));
      out.push_str(stable);
      index += 25;
    } else {
      let character = markup[index..].chars().next().unwrap();
      out.push(character);
      index += character.len_utf8();
    }
  }
  out
}

fn recorded_box(node: NodeId) -> Option<[f64; 4]> {
  let recorded = recorded();
  let mut path: Vec<usize> = Vec::new();
  let mut current = node;
  for _ in 0..4 {
    let parent = dom(|dom| dom.parent_element(current))?;
    let index = dom(|dom| dom.element_children(parent).iter().position(|child| *child == current).unwrap_or(0));
    path.insert(0, index);
    let markup = crate::html::outer_html(parent);
    if let Ok(directory) = std::env::var("CF_LAYOUT_DUMP") {
      if markup.starts_with("<div style=\"position: fixed;") {
        let signature = layout_signature(&markup);
        let _ = std::fs::write(format!("{directory}/{}.html", signature.len()), &signature);
      }
    }
    if recorded.lengths.contains(&markup.len()) {
      let key = path.iter().map(|index| index.to_string()).collect::<Vec<_>>().join(".");
      if let Some(rect) = recorded.containers.get(&layout_signature(&markup)).and_then(|rects| rects.get(&key)) {
        return Some(*rect);
      }
    }
    current = parent;
  }
  None
}

const WIDGET_WRAPPER_PATH: &str = "/div[1]/div[1]/div[2]/div[1]/div[1]";
const CONTENT_COLUMN_WIDTH: f64 = 896.0;
const WRAPPER_TOP: f64 = 304.0;
const WRAPPER_HEIGHT: f64 = 72.0;
const FRAME_OFFSET: (f64, f64) = (3.0390625, 3.5);
pub const WIDGET_FRAME: (f64, f64) = (300.0, 65.0);

fn structural_path(dom: &Dom, node: NodeId) -> String {
  let mut path = String::new();
  let mut current = Some(node);
  while let Some(id) = current {
    if dom.local_name(id) == "body" {
      return path;
    }
    let local = dom.local_name(id).to_string();
    let mut position = 1;
    let mut sibling = dom.node(id).prev;
    while let Some(other) = sibling {
      if dom.node(other).is_element() && dom.local_name(other) == local {
        position += 1;
      }
      sibling = dom.node(other).prev;
    }
    path = format!("/{}[{position}]{path}", &local[..local.len().min(3)]);
    current = dom.parent_element(id);
    if current.is_none() {
      return String::new();
    }
  }
  path
}

fn inline_style_value(dom: &Dom, node: NodeId, property: &str) -> Option<String> {
  let style = dom.attr(node, "style")?;
  crate::impls::css::split_top_level(style, ';').into_iter().rev().find_map(|part| {
    let (name, value) = part.split_once(':')?;
    (name.trim().eq_ignore_ascii_case(property)).then(|| value.trim().to_string())
  })
}

fn widget_box(dom: &Dom, node: NodeId, viewport_width: f64) -> Option<[f64; 4]> {
  if !dom.is_connected(node) {
    return None;
  }
  let wrapper_left = (viewport_width - CONTENT_COLUMN_WIDTH) / 2.0;
  let local = dom.local_name(node);
  if local == "iframe" {
    let root = dom.root(node);
    let host = match dom.node(root).data {
      NodeData::ShadowRoot { host, .. } => host,
      _ => return None,
    };
    if structural_path(dom, host) != format!("{WIDGET_WRAPPER_PATH}/div[1]") {
      return None;
    }
    let hidden = inline_style_value(dom, node, "visibility").as_deref() == Some("hidden") || inline_style_value(dom, node, "display").as_deref() == Some("none");
    if hidden {
      return Some([wrapper_left, WRAPPER_TOP, 0.0, 0.0]);
    }
    return Some([wrapper_left + FRAME_OFFSET.0, WRAPPER_TOP + FRAME_OFFSET.1, WIDGET_FRAME.0, WIDGET_FRAME.1]);
  }
  if local != "div" {
    return None;
  }
  let path = structural_path(dom, node);
  if path == WIDGET_WRAPPER_PATH || path == format!("{WIDGET_WRAPPER_PATH}/div[1]") {
    return Some([wrapper_left, WRAPPER_TOP, CONTENT_COLUMN_WIDTH, WRAPPER_HEIGHT]);
  }
  None
}

const CONTROL: [f64; 4] = [9.0, 20.5, 168.1171875, 24.0];
const CONTROL_MARK: [f64; 4] = [9.0, 20.5, 24.0, 24.0];
const CONTROL_TEXT: [f64; 4] = [41.0, 24.25, 136.1171875, 16.5];
const PLAIN_CONTROL: [f64; 4] = [12.0, 11.0, 13.0, 13.0];

fn control_box(node: NodeId) -> Option<[f64; 4]> {
  let is_control = |dom: &Dom, id: NodeId| dom.node(id).is_html("input") && dom.attr(id, "type").is_some_and(|kind| kind.eq_ignore_ascii_case("checkbox"));
  let (input, is_input, index) = dom(|dom| {
    if is_control(dom, node) {
      return Some((node, true, 0));
    }
    let label = if dom.node(node).is_html("label") { node } else { dom.parent_element(node).filter(|parent| dom.node(*parent).is_html("label"))? };
    let children = dom.element_children(label);
    let input = children.iter().copied().find(|child| is_control(dom, *child))?;
    Some((input, false, children.iter().position(|child| *child == node).unwrap_or(0)))
  })?;
  if crate::impls::css_values::property_value(&crate::impls::css_values::computed(input, None), "position") != "absolute" {
    return is_input.then_some(PLAIN_CONTROL);
  }
  Some(match index {
    1 => CONTROL_MARK,
    2 => CONTROL_TEXT,
    _ => CONTROL,
  })
}

pub fn rect_of(node: NodeId) -> (f64, f64, f64, f64) {
  if !dom(|dom| dom.in_flat_tree(node)) {
    return (0.0, 0.0, 0.0, 0.0);
  }
  let realm = crate::impls::scripts::realm_of_node(node);
  let is_page = realm.map(|realm| with(|host| host.realms[realm as usize].kind == crate::host::RealmKind::Page)).unwrap_or(false);
  if is_page {
    let width = crate::impls::window::metrics(realm.unwrap()).inner_width;
    if let Some(rect) = dom(|dom| widget_box(dom, node, width)) {
      return (rect[0], rect[1], rect[2], rect[3]);
    }
  }
  if realm.is_some_and(|realm| with(|host| host.realms[realm as usize].kind == crate::host::RealmKind::Frame)) {
    if let Some(rect) = control_box(node) {
      return (rect[0], rect[1], rect[2], rect[3]);
    }
  }
  match recorded_box(node) {
    Some(rect) => (rect[0], rect[1], rect[2], rect[3]),
    None => (0.0, 0.0, 0.0, 0.0),
  }
}

fn pixels(text: Option<&str>) -> Option<f64> {
  let text = text?.trim();
  let number = text.strip_suffix("px").unwrap_or(text).trim();
  number.parse::<f64>().ok().filter(|value| *value >= 0.0)
}

pub fn frame_viewport(element: NodeId) -> (f64, f64) {
  dom(|dom| {
    let mut current = Some(element);
    while let Some(id) = current {
      if inline_style_value(dom, id, "display").as_deref() == Some("none") {
        return (0.0, 0.0);
      }
      current = dom.parent_element(id);
    }
    let width = pixels(inline_style_value(dom, element, "width").as_deref()).or_else(|| pixels(dom.attr(element, "width"))).unwrap_or(300.0);
    let height = pixels(inline_style_value(dom, element, "height").as_deref()).or_else(|| pixels(dom.attr(element, "height"))).unwrap_or(150.0);
    (width.floor(), height.floor())
  })
}
