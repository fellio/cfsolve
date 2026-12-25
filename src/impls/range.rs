use super::util::*;
use crate::bindings::{Kind, Throw};
use crate::dom::{NodeData, NodeId};
use crate::h;
use crate::host::{self, dom, Backing};
use crate::impls::Entry;
use std::cmp::Ordering;

#[derive(Clone, Copy, PartialEq)]
pub struct Boundary {
  pub node: NodeId,
  pub offset: u32,
}

#[derive(Clone, Copy)]
pub struct RangeData {
  pub start: Boundary,
  pub end: Boundary,
}

pub struct SelectionData {
  range: Option<v8::Global<v8::Object>>,
  backward: bool,
}

thread_local! {
  static LIVE: std::cell::RefCell<Vec<crate::dom::ObjId>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn track(id: crate::dom::ObjId) {
  LIVE.with(|live| live.borrow_mut().push(id));
}

fn track_object<'s>(scope: &mut v8::PinScope<'s, '_>, object: v8::Local<'s, v8::Object>) {
  if let Some(id) = host::obj_id(scope, object) {
    track(id);
  }
}

pub fn update_live(change: impl Fn(&mut Boundary)) {
  for id in LIVE.with(|live| live.borrow().clone()) {
    host::data_mut::<RangeData, _>(id, |range| {
      change(&mut range.start);
      change(&mut range.end);
    });
  }
}

pub fn text_split(node: NodeId, offset: u32, tail: NodeId) {
  let place = dom(|dom| dom.node(node).parent).map(|parent| (parent, index_of(node)));
  update_live(|point| {
    if point.node == node && point.offset > offset {
      *point = Boundary { node: tail, offset: point.offset - offset };
    } else if let Some((parent, index)) = place {
      if point.node == parent && point.offset > index {
        point.offset += 1;
      }
    }
  });
}

pub fn text_merged(node: NodeId, length: u32, next: NodeId) {
  let place = dom(|dom| dom.node(next).parent).map(|parent| (parent, index_of(next)));
  update_live(|point| {
    if point.node == next {
      *point = Boundary { node, offset: length + point.offset };
    } else if let Some((parent, index)) = place {
      if point.node == parent && point.offset == index {
        *point = Boundary { node, offset: length };
      } else if point.node == parent && point.offset > index {
        point.offset -= 1;
      }
    }
  });
}

pub fn selection_backing() -> Backing {
  Backing::Data(Box::new(SelectionData { range: None, backward: false }))
}

pub fn new_range<'s>(scope: &mut v8::PinScope<'s, '_>, doc: NodeId) -> v8::Local<'s, v8::Object> {
  let realm = host::realm_of_context(scope);
  let point = Boundary { node: doc, offset: 0 };
  let object = host::wrap_new(scope, Backing::Data(Box::new(RangeData { start: point, end: point })), realm, "Range");
  track_object(scope, object);
  object
}

fn node_length(node: NodeId) -> u32 {
  dom(|dom| match &dom.node(node).data {
    NodeData::Doctype { .. } => 0,
    NodeData::Text(text) | NodeData::Comment(text) => text.encode_utf16().count() as u32,
    NodeData::ProcessingInstruction { data, .. } => data.encode_utf16().count() as u32,
    NodeData::Attr { .. } => 0,
    _ => dom.children(node).len() as u32,
  })
}

fn type_name(node: NodeId) -> String {
  dom(|dom| match &dom.node(node).data {
    NodeData::Doctype { name, .. } => name.clone(),
    NodeData::Attr { .. } => dom.qualified_name(node),
    NodeData::Text(_) => "#text".into(),
    NodeData::Comment(_) => "#comment".into(),
    NodeData::Document(_) => "#document".into(),
    NodeData::Fragment | NodeData::ShadowRoot { .. } => "#document-fragment".into(),
    NodeData::ProcessingInstruction { target, .. } => target.clone(),
    NodeData::Element(_) => dom.tag_name(node),
  })
}

fn is_character_data(node: NodeId) -> bool {
  dom(|dom| matches!(dom.node(node).data, NodeData::Text(_) | NodeData::Comment(_) | NodeData::ProcessingInstruction { .. }))
}

fn index_of(node: NodeId) -> u32 {
  dom(|dom| dom.node(node).parent.map(|parent| dom.children(parent).iter().position(|child| *child == node).unwrap_or(0) as u32).unwrap_or(0))
}

fn parent_of(node: NodeId) -> Option<NodeId> {
  dom(|dom| dom.node(node).parent)
}

fn root_of(node: NodeId) -> NodeId {
  dom(|dom| dom.root(node))
}

fn compare_points(a: Boundary, b: Boundary) -> Ordering {
  if a.node == b.node {
    return a.offset.cmp(&b.offset);
  }
  let position = dom(|dom| dom.compare_position(b.node, a.node));
  if position & 4 != 0 {
    return compare_points(b, a).reverse();
  }
  if position & 8 != 0 {
    let mut child = b.node;
    while let Some(parent) = parent_of(child) {
      if parent == a.node {
        break;
      }
      child = parent;
    }
    if index_of(child) < a.offset {
      return Ordering::Greater;
    }
  }
  Ordering::Less
}

fn validate(node: NodeId, offset: u32, method: &str, iface: &str) -> Result<(), Throw> {
  if dom(|dom| matches!(dom.node(node).data, NodeData::Doctype { .. })) {
    return Err(Throw::Dom("InvalidNodeTypeError", format!("Failed to execute '{method}' on '{iface}': The node provided is of type '{}'.", type_name(node))));
  }
  let length = node_length(node);
  if offset > length {
    let message = if is_character_data(node) { format!("The offset {offset} is larger than the node's length ({length}).") } else { format!("There is no child at offset {offset}.") };
    return Err(Throw::Dom("IndexSizeError", format!("Failed to execute '{method}' on '{iface}': {message}")));
  }
  Ok(())
}

fn this_range<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>) -> Result<RangeData, Throw> {
  host::this_data::<RangeData, _>(scope, args, |range| *range)
}

fn object_range<'s>(scope: &mut v8::PinScope<'s, '_>, object: v8::Local<'s, v8::Object>) -> Option<RangeData> {
  let id = host::obj_id(scope, object)?;
  host::data_ref::<RangeData, _>(id, |range| *range)
}

fn store_object<'s>(scope: &mut v8::PinScope<'s, '_>, object: v8::Local<'s, v8::Object>, range: RangeData) {
  if let Some(id) = host::obj_id(scope, object) {
    host::data_mut::<RangeData, _>(id, |current| *current = range);
  }
}

fn set_boundary(range: &mut RangeData, point: Boundary, start: bool) {
  if start {
    range.start = point;
    if root_of(range.end.node) != root_of(point.node) || compare_points(point, range.end) == Ordering::Greater {
      range.end = point;
    }
  } else {
    range.end = point;
    if root_of(range.start.node) != root_of(point.node) || compare_points(point, range.start) == Ordering::Less {
      range.start = point;
    }
  }
}

fn update<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, change: impl FnOnce(&mut RangeData)) -> Result<(), Throw> {
  let mut range = this_range(scope, args)?;
  change(&mut range);
  host::this_data::<RangeData, _>(scope, args, |current| *current = range)
}

fn boundary_setter<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, method: &str, start: bool) -> Result<(), Throw> {
  let node = arg_node(scope, args, 0, method, "Range")?;
  need(args, 2, method, "Range")?;
  let offset = arg_u32(scope, args, 1)?;
  validate(node, offset, method, "Range")?;
  update(scope, args, |range| set_boundary(range, Boundary { node, offset }, start))
}

h!(set_start(scope, args, rv) {
  boundary_setter(scope, args, "setStart", true)
});

h!(set_end(scope, args, rv) {
  boundary_setter(scope, args, "setEnd", false)
});

fn relative_setter<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, method: &str, start: bool, after: bool) -> Result<(), Throw> {
  let node = arg_node(scope, args, 0, method, "Range")?;
  let parent = parent_of(node).ok_or_else(|| Throw::Dom("InvalidNodeTypeError", format!("Failed to execute '{method}' on 'Range': the given Node has no parent.")))?;
  let offset = index_of(node) + u32::from(after);
  update(scope, args, |range| set_boundary(range, Boundary { node: parent, offset }, start))
}

h!(set_start_before(scope, args, rv) {
  relative_setter(scope, args, "setStartBefore", true, false)
});

h!(set_start_after(scope, args, rv) {
  relative_setter(scope, args, "setStartAfter", true, true)
});

h!(set_end_before(scope, args, rv) {
  relative_setter(scope, args, "setEndBefore", false, false)
});

h!(set_end_after(scope, args, rv) {
  relative_setter(scope, args, "setEndAfter", false, true)
});

h!(collapse(scope, args, rv) {
  let to_start = arg_bool(scope, args, 0);
  update(scope, args, |range| if to_start { range.end = range.start } else { range.start = range.end })
});

h!(select_node(scope, args, rv) {
  let node = arg_node(scope, args, 0, "selectNode", "Range")?;
  let parent = parent_of(node).ok_or_else(|| Throw::Dom("InvalidNodeTypeError", "Failed to execute 'selectNode' on 'Range': the given Node has no parent.".into()))?;
  let index = index_of(node);
  update(scope, args, |range| {
    range.start = Boundary { node: parent, offset: index };
    range.end = Boundary { node: parent, offset: index + 1 };
  })
});

h!(select_node_contents(scope, args, rv) {
  let node = arg_node(scope, args, 0, "selectNodeContents", "Range")?;
  if dom(|dom| matches!(dom.node(node).data, NodeData::Doctype { .. })) {
    return Err(Throw::Dom("InvalidNodeTypeError", format!("Failed to execute 'selectNodeContents' on 'Range': The node provided is of type '{}'.", type_name(node))));
  }
  let length = node_length(node);
  update(scope, args, |range| {
    range.start = Boundary { node, offset: 0 };
    range.end = Boundary { node, offset: length };
  })
});

macro_rules! boundary_getter {
  ($node:ident, $offset:ident, $field:ident) => {
    h!($node(scope, args, rv) {
      let range = this_range(scope, args)?;
      set_node(scope, rv, Some(range.$field.node))
    });
    h!($offset(scope, args, rv) {
      rv.set_uint32(this_range(scope, args)?.$field.offset);
      Ok(())
    });
  };
}

boundary_getter!(start_container, start_offset, start);
boundary_getter!(end_container, end_offset, end);

h!(collapsed(scope, args, rv) {
  let range = this_range(scope, args)?;
  rv.set_bool(range.start == range.end);
  Ok(())
});

fn common_ancestor(range: &RangeData) -> NodeId {
  let mut ancestor = range.start.node;
  while !dom(|dom| dom.is_inclusive_ancestor(ancestor, range.end.node)) {
    match parent_of(ancestor) {
      Some(parent) => ancestor = parent,
      None => break,
    }
  }
  ancestor
}

h!(common_ancestor_container(scope, args, rv) {
  let range = this_range(scope, args)?;
  set_node(scope, rv, Some(common_ancestor(&range)))
});

fn utf16_slice(text: &str, from: u32, to: u32) -> String {
  let units: Vec<u16> = text.encode_utf16().collect();
  let from = (from as usize).min(units.len());
  let to = (to as usize).clamp(from, units.len());
  String::from_utf16_lossy(&units[from..to])
}

fn contained(node: NodeId, range: &RangeData) -> bool {
  let length = node_length(node);
  root_of(node) == root_of(range.start.node) && compare_points(Boundary { node, offset: 0 }, range.start) == Ordering::Greater && compare_points(Boundary { node, offset: length }, range.end) == Ordering::Less
}

fn range_text(range: &RangeData) -> String {
  let text_of = |node: NodeId| dom(|dom| match &dom.node(node).data {
    NodeData::Text(text) => Some(text.clone()),
    _ => None,
  });
  if range.start.node == range.end.node {
    if let Some(text) = text_of(range.start.node) {
      return utf16_slice(&text, range.start.offset, range.end.offset);
    }
  }
  let mut out = String::new();
  if range.start.node != range.end.node {
    if let Some(text) = text_of(range.start.node) {
      out.push_str(&utf16_slice(&text, range.start.offset, u32::MAX));
    }
  }
  let root = common_ancestor(range);
  for node in dom(|dom| dom.descendants(root)) {
    if contained(node, range) {
      if let Some(text) = text_of(node) {
        out.push_str(&text);
      }
    }
  }
  if range.start.node != range.end.node {
    if let Some(text) = text_of(range.end.node) {
      out.push_str(&utf16_slice(&text, 0, range.end.offset));
    }
  }
  out
}

h!(to_string(scope, args, rv) {
  let range = this_range(scope, args)?;
  set_str(scope, rv, &range_text(&range))
});

h!(clone_range(scope, args, rv) {
  let range = this_range(scope, args)?;
  let realm = host::realm_of_context(scope);
  let object = host::wrap_new(scope, Backing::Data(Box::new(range)), realm, "Range");
  track_object(scope, object);
  rv.set(object.into());
  Ok(())
});

h!(detach(scope, args, rv) {
  this_range(scope, args)?;
  Ok(())
});

h!(compare_boundary_points(scope, args, rv) {
  need(args, 2, "compareBoundaryPoints", "Range")?;
  let how = arg_u32(scope, args, 0)? & 0xffff;
  let source_value = args.get(1);
  let source = source_value.to_object(scope).filter(|_| source_value.is_object()).and_then(|object| object_range(scope, object)).ok_or_else(|| Throw::Type("Failed to execute 'compareBoundaryPoints' on 'Range': parameter 2 is not of type 'Range'.".into()))?;
  if how > 3 {
    return Err(Throw::Dom("NotSupportedError", format!("Failed to execute 'compareBoundaryPoints' on 'Range': The comparison method provided must be one of 'START_TO_START', 'START_TO_END', 'END_TO_END', or 'END_TO_START'.")));
  }
  let range = this_range(scope, args)?;
  if root_of(range.start.node) != root_of(source.start.node) {
    return Err(Throw::Dom("WrongDocumentError", "Failed to execute 'compareBoundaryPoints' on 'Range': The source range is in a different document than this range.".into()));
  }
  let (this_point, other_point) = match how {
    0 => (range.start, source.start),
    1 => (range.end, source.start),
    2 => (range.end, source.end),
    _ => (range.start, source.end),
  };
  rv.set_int32(match compare_points(this_point, other_point) {
    Ordering::Less => -1,
    Ordering::Equal => 0,
    Ordering::Greater => 1,
  });
  Ok(())
});

fn point_check<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, method: &str) -> Result<Option<(RangeData, Boundary)>, Throw> {
  let node = arg_node(scope, args, 0, method, "Range")?;
  need(args, 2, method, "Range")?;
  let offset = arg_u32(scope, args, 1)?;
  let range = this_range(scope, args)?;
  if root_of(node) != root_of(range.start.node) {
    return Ok(None);
  }
  validate(node, offset, method, "Range")?;
  Ok(Some((range, Boundary { node, offset })))
}

h!(compare_point(scope, args, rv) {
  let Some((range, point)) = point_check(scope, args, "comparePoint")? else {
    return Err(Throw::Dom("WrongDocumentError", "Failed to execute 'comparePoint' on 'Range': The node provided and the Range are not in the same tree.".into()));
  };
  rv.set_int32(if compare_points(point, range.start) == Ordering::Less {
    -1
  } else if compare_points(point, range.end) == Ordering::Greater {
    1
  } else {
    0
  });
  Ok(())
});

h!(is_point_in_range(scope, args, rv) {
  let inside = match point_check(scope, args, "isPointInRange")? {
    Some((range, point)) => compare_points(point, range.start) != Ordering::Less && compare_points(point, range.end) != Ordering::Greater,
    None => false,
  };
  rv.set_bool(inside);
  Ok(())
});

h!(intersects_node(scope, args, rv) {
  let node = arg_node(scope, args, 0, "intersectsNode", "Range")?;
  let range = this_range(scope, args)?;
  let intersects = if root_of(node) != root_of(range.start.node) {
    false
  } else {
    match parent_of(node) {
      None => true,
      Some(parent) => {
        let offset = index_of(node);
        compare_points(Boundary { node: parent, offset }, range.end) == Ordering::Less && compare_points(Boundary { node: parent, offset: offset + 1 }, range.start) == Ordering::Greater
      }
    }
  };
  rv.set_bool(intersects);
  Ok(())
});

h!(insert_node(scope, args, rv) {
  let node = arg_node(scope, args, 0, "insertNode", "Range")?;
  let range = this_range(scope, args)?;
  if is_character_data(range.start.node) && dom(|dom| matches!(dom.node(range.start.node).data, NodeData::Comment(_) | NodeData::ProcessingInstruction { .. })) || range.start.node == node {
    return Err(Throw::Dom("HierarchyRequestError", "Failed to execute 'insertNode' on 'Range': Nodes of type '#comment' may not be inserted inside nodes of type 'Comment'.".into()));
  }
  let (parent, before) = if is_character_data(range.start.node) {
    let parent = parent_of(range.start.node).ok_or(Throw::Pending)?;
    let text = dom(|dom| dom.text(range.start.node).map(str::to_string)).unwrap_or_default();
    let head = utf16_slice(&text, 0, range.start.offset);
    let tail = utf16_slice(&text, range.start.offset, u32::MAX);
    let tail_node = dom_mut_split(range.start.node, head, tail);
    (parent, Some(tail_node))
  } else {
    let children = dom(|dom| dom.children(range.start.node));
    (range.start.node, children.get(range.start.offset as usize).copied())
  };
  if dom(|dom| dom.is_inclusive_ancestor(node, parent)) {
    return Err(Throw::Dom("HierarchyRequestError", "Failed to execute 'insertNode' on 'Range': The new child element contains the parent.".into()));
  }
  if let Some(old_parent) = parent_of(node) {
    host::dom_mut(|dom| dom.remove(old_parent, node));
  }
  host::dom_mut(|dom| dom.insert(parent, node, before));
  if range.start == range.end {
    let offset = index_of(node) + 1;
    update(scope, args, |current| current.end = Boundary { node: parent, offset })?;
  }
  Ok(())
});

fn dom_mut_split(node: NodeId, head: String, tail: String) -> NodeId {
  host::dom_mut(|dom| {
    let doc = dom.node(node).doc;
    let parent = dom.node(node).parent;
    let next = dom.node(node).next;
    dom.set_character_data(node, head);
    let tail_node = dom.add(doc, NodeData::Text(tail));
    if let Some(parent) = parent {
      dom.insert(parent, tail_node, next);
    }
    tail_node
  })
}

h!(bounding_client_rect(scope, args, rv) {
  this_range(scope, args)?;
  rv.set(crate::impls::geometry::dom_rect(scope, 0.0, 0.0, 0.0, 0.0).into());
  Ok(())
});

h!(client_rects(scope, args, rv) {
  this_range(scope, args)?;
  rv.set(crate::impls::geometry::rect_list(scope, Vec::new()).into());
  Ok(())
});

fn selection_range<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>) -> Result<Option<(v8::Local<'s, v8::Object>, RangeData, bool)>, Throw> {
  let (global, backward) = host::this_data::<SelectionData, _>(scope, args, |selection| (selection.range.clone(), selection.backward))?;
  let Some(global) = global else { return Ok(None) };
  let object = v8::Local::new(scope, &global);
  Ok(object_range(scope, object).map(|range| (object, range, backward)))
}

fn set_selection<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, range: Option<v8::Local<'s, v8::Object>>, backward: bool) -> Result<(), Throw> {
  let global = range.map(|object| v8::Global::new(scope, object));
  host::this_data::<SelectionData, _>(scope, args, |selection| {
    selection.range = global;
    selection.backward = backward;
  })
}

fn this_document(scope: &mut v8::PinScope) -> NodeId {
  let realm = host::realm_of_context(scope);
  host::with(|host| host.realms[realm as usize].doc)
}

fn selection_points<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>) -> Result<Option<(Boundary, Boundary)>, Throw> {
  Ok(selection_range(scope, args)?.map(|(_, range, backward)| if backward { (range.end, range.start) } else { (range.start, range.end) }))
}

h!(anchor_node(scope, args, rv) {
  let points = selection_points(scope, args)?;
  set_node(scope, rv, points.map(|(anchor, _)| anchor.node))
});

h!(anchor_offset(scope, args, rv) {
  rv.set_uint32(selection_points(scope, args)?.map(|(anchor, _)| anchor.offset).unwrap_or(0));
  Ok(())
});

h!(focus_node(scope, args, rv) {
  let points = selection_points(scope, args)?;
  set_node(scope, rv, points.map(|(_, focus)| focus.node))
});

h!(focus_offset(scope, args, rv) {
  rv.set_uint32(selection_points(scope, args)?.map(|(_, focus)| focus.offset).unwrap_or(0));
  Ok(())
});

h!(is_collapsed(scope, args, rv) {
  rv.set_bool(selection_range(scope, args)?.map(|(_, range, _)| range.start == range.end).unwrap_or(true));
  Ok(())
});

h!(range_count(scope, args, rv) {
  rv.set_uint32(u32::from(selection_range(scope, args)?.is_some()));
  Ok(())
});

h!(selection_type(scope, args, rv) {
  let kind = match selection_range(scope, args)? {
    None => "None",
    Some((_, range, _)) if range.start == range.end => "Caret",
    Some(_) => "Range",
  };
  set_str(scope, rv, kind)
});

h!(direction(scope, args, rv) {
  let kind = match selection_range(scope, args)? {
    Some((_, range, backward)) if range.start != range.end => if backward { "backward" } else { "forward" },
    _ => "none",
  };
  set_str(scope, rv, kind)
});

h!(get_range_at(scope, args, rv) {
  need(args, 1, "getRangeAt", "Selection")?;
  let index = arg_u32(scope, args, 0)?;
  match selection_range(scope, args)? {
    Some((object, _, _)) if index == 0 => rv.set(object.into()),
    _ => return Err(Throw::Dom("IndexSizeError", format!("Failed to execute 'getRangeAt' on 'Selection': {index} is not a valid index."))),
  }
  Ok(())
});

h!(add_range(scope, args, rv) {
  let value = args.get(0);
  let object = value.to_object(scope).filter(|_| value.is_object() && object_range_value(scope, value)).ok_or_else(|| Throw::Type("Failed to execute 'addRange' on 'Selection': parameter 1 is not of type 'Range'.".into()))?;
  if selection_range(scope, args)?.is_some() {
    return Ok(());
  }
  let range = object_range(scope, object).ok_or(Throw::Pending)?;
  if !dom(|dom| dom.is_connected(range.start.node)) {
    return Ok(());
  }
  set_selection(scope, args, Some(object), false)
});

fn object_range_value<'s>(scope: &mut v8::PinScope<'s, '_>, value: v8::Local<'s, v8::Value>) -> bool {
  value.to_object(scope).and_then(|object| object_range(scope, object)).is_some()
}

h!(remove_range(scope, args, rv) {
  let value = args.get(0);
  if !object_range_value(scope, value) {
    return Err(Throw::Type("Failed to execute 'removeRange' on 'Selection': parameter 1 is not of type 'Range'.".into()));
  }
  let current = selection_range(scope, args)?;
  match current {
    Some((object, _, _)) if object.strict_equals(value) => set_selection(scope, args, None, false),
    _ => Err(Throw::Dom("NotFoundError", "Failed to execute 'removeRange' on 'Selection': The given range isn't in document.".into())),
  }
});

h!(remove_all_ranges(scope, args, rv) {
  set_selection(scope, args, None, false)
});

fn collapse_selection<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, method: &str) -> Result<(), Throw> {
  if args.get(0).is_null() {
    return set_selection(scope, args, None, false);
  }
  let node = arg_node(scope, args, 0, method, "Selection")?;
  let offset = if args.length() > 1 { arg_u32(scope, args, 1)? } else { 0 };
  validate(node, offset, method, "Selection")?;
  if root_of(node) != this_document(scope) {
    return Ok(());
  }
  let doc = this_document(scope);
  let object = new_range(scope, doc);
  store_object(scope, object, RangeData { start: Boundary { node, offset }, end: Boundary { node, offset } });
  set_selection(scope, args, Some(object), false)
}

h!(selection_collapse(scope, args, rv) {
  collapse_selection(scope, args, "collapse")
});

h!(set_position(scope, args, rv) {
  collapse_selection(scope, args, "setPosition")
});

fn collapse_to<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, method: &str, start: bool) -> Result<(), Throw> {
  let Some((_, range, _)) = selection_range(scope, args)? else {
    return Err(Throw::Dom("InvalidStateError", format!("Failed to execute '{method}' on 'Selection': there is no selection.")));
  };
  let point = if start { range.start } else { range.end };
  let doc = this_document(scope);
  let object = new_range(scope, doc);
  store_object(scope, object, RangeData { start: point, end: point });
  set_selection(scope, args, Some(object), false)
}

h!(collapse_to_start(scope, args, rv) {
  collapse_to(scope, args, "collapseToStart", true)
});

h!(collapse_to_end(scope, args, rv) {
  collapse_to(scope, args, "collapseToEnd", false)
});

h!(extend(scope, args, rv) {
  let node = arg_node(scope, args, 0, "extend", "Selection")?;
  let offset = if args.length() > 1 { arg_u32(scope, args, 1)? } else { 0 };
  let Some((_, range, backward)) = selection_range(scope, args)? else {
    return Err(Throw::Dom("InvalidStateError", "Failed to execute 'extend' on 'Selection': This Selection object doesn't have any Ranges.".into()));
  };
  validate(node, offset, "extend", "Selection")?;
  let anchor = if backward { range.end } else { range.start };
  let focus = Boundary { node, offset };
  let backward = compare_points(focus, anchor) == Ordering::Less;
  let (start, end) = if backward { (focus, anchor) } else { (anchor, focus) };
  let doc = this_document(scope);
  let object = new_range(scope, doc);
  store_object(scope, object, RangeData { start, end });
  set_selection(scope, args, Some(object), backward)
});

h!(set_base_and_extent(scope, args, rv) {
  need(args, 4, "setBaseAndExtent", "Selection")?;
  let anchor_node = arg_node(scope, args, 0, "setBaseAndExtent", "Selection")?;
  let anchor_offset = arg_u32(scope, args, 1)?;
  let focus_node = arg_node(scope, args, 2, "setBaseAndExtent", "Selection")?;
  let focus_offset = arg_u32(scope, args, 3)?;
  validate(anchor_node, anchor_offset, "setBaseAndExtent", "Selection")?;
  validate(focus_node, focus_offset, "setBaseAndExtent", "Selection")?;
  let doc = this_document(scope);
  if root_of(anchor_node) != doc || root_of(focus_node) != doc {
    return Ok(());
  }
  let anchor = Boundary { node: anchor_node, offset: anchor_offset };
  let focus = Boundary { node: focus_node, offset: focus_offset };
  let backward = compare_points(focus, anchor) == Ordering::Less;
  let (start, end) = if backward { (focus, anchor) } else { (anchor, focus) };
  let object = new_range(scope, doc);
  store_object(scope, object, RangeData { start, end });
  set_selection(scope, args, Some(object), backward)
});

h!(select_all_children(scope, args, rv) {
  let node = arg_node(scope, args, 0, "selectAllChildren", "Selection")?;
  if dom(|dom| matches!(dom.node(node).data, NodeData::Doctype { .. })) {
    return Err(Throw::Dom("InvalidNodeTypeError", format!("Failed to execute 'selectAllChildren' on 'Selection': The node provided is of type '{}'.", type_name(node))));
  }
  let doc = this_document(scope);
  if root_of(node) != doc {
    return Ok(());
  }
  let length = dom(|dom| dom.children(node).len() as u32);
  let object = new_range(scope, doc);
  store_object(scope, object, RangeData { start: Boundary { node, offset: 0 }, end: Boundary { node, offset: length } });
  set_selection(scope, args, Some(object), false)
});

h!(selection_to_string(scope, args, rv) {
  let text = selection_range(scope, args)?.map(|(_, range, _)| range_text(&range)).unwrap_or_default();
  set_str(scope, rv, &text)
});

h!(contains_node(scope, args, rv) {
  let node = arg_node(scope, args, 0, "containsNode", "Selection")?;
  let partial = arg_bool(scope, args, 1);
  let Some((_, range, _)) = selection_range(scope, args)? else {
    rv.set_bool(false);
    return Ok(());
  };
  let result = if root_of(node) != root_of(range.start.node) {
    false
  } else if partial {
    match parent_of(node) {
      None => true,
      Some(parent) => {
        let offset = index_of(node);
        compare_points(Boundary { node: parent, offset }, range.end) != Ordering::Greater && compare_points(Boundary { node: parent, offset: offset + 1 }, range.start) != Ordering::Less
      }
    }
  } else {
    let length = node_length(node);
    compare_points(Boundary { node, offset: 0 }, range.start) != Ordering::Less && compare_points(Boundary { node, offset: length }, range.end) != Ordering::Greater
  };
  rv.set_bool(result);
  Ok(())
});

h!(modify(scope, args, rv) {
  selection_range(scope, args)?;
  Ok(())
});

h!(delete_from_document(scope, args, rv) {
  selection_range(scope, args)?;
  Ok(())
});

h!(range_constructor(scope, args, rv) {
  let doc = this_document(scope);
  let point = Boundary { node: doc, offset: 0 };
  let id = host::adopt_this(scope, args.this(), Backing::Data(Box::new(RangeData { start: point, end: point })));
  track(id);
  Ok(())
});

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  vec![
    ("Range", "constructor", Construct, range_constructor),
    ("Range", "setStart", Method, set_start),
    ("Range", "setEnd", Method, set_end),
    ("Range", "setStartBefore", Method, set_start_before),
    ("Range", "setStartAfter", Method, set_start_after),
    ("Range", "setEndBefore", Method, set_end_before),
    ("Range", "setEndAfter", Method, set_end_after),
    ("Range", "collapse", Method, collapse),
    ("Range", "selectNode", Method, select_node),
    ("Range", "selectNodeContents", Method, select_node_contents),
    ("Range", "commonAncestorContainer", Get, common_ancestor_container),
    ("Range", "toString", Method, to_string),
    ("Range", "cloneRange", Method, clone_range),
    ("Range", "detach", Method, detach),
    ("Range", "compareBoundaryPoints", Method, compare_boundary_points),
    ("Range", "comparePoint", Method, compare_point),
    ("Range", "isPointInRange", Method, is_point_in_range),
    ("Range", "intersectsNode", Method, intersects_node),
    ("Range", "insertNode", Method, insert_node),
    ("Range", "getBoundingClientRect", Method, bounding_client_rect),
    ("Range", "getClientRects", Method, client_rects),
    ("NodeRange", "startContainer", Get, start_container),
    ("AbstractRange", "startOffset", Get, start_offset),
    ("NodeRange", "endContainer", Get, end_container),
    ("AbstractRange", "endOffset", Get, end_offset),
    ("AbstractRange", "collapsed", Get, collapsed),
    ("Selection", "anchorNode", Get, anchor_node),
    ("Selection", "anchorOffset", Get, anchor_offset),
    ("Selection", "focusNode", Get, focus_node),
    ("Selection", "focusOffset", Get, focus_offset),
    ("Selection", "baseNode", Get, anchor_node),
    ("Selection", "baseOffset", Get, anchor_offset),
    ("Selection", "extentNode", Get, focus_node),
    ("Selection", "extentOffset", Get, focus_offset),
    ("Selection", "isCollapsed", Get, is_collapsed),
    ("Selection", "rangeCount", Get, range_count),
    ("Selection", "type", Get, selection_type),
    ("Selection", "direction", Get, direction),
    ("Selection", "getRangeAt", Method, get_range_at),
    ("Selection", "addRange", Method, add_range),
    ("Selection", "removeRange", Method, remove_range),
    ("Selection", "removeAllRanges", Method, remove_all_ranges),
    ("Selection", "empty", Method, remove_all_ranges),
    ("Selection", "collapse", Method, selection_collapse),
    ("Selection", "setPosition", Method, set_position),
    ("Selection", "collapseToStart", Method, collapse_to_start),
    ("Selection", "collapseToEnd", Method, collapse_to_end),
    ("Selection", "extend", Method, extend),
    ("Selection", "setBaseAndExtent", Method, set_base_and_extent),
    ("Selection", "selectAllChildren", Method, select_all_children),
    ("Selection", "toString", Method, selection_to_string),
    ("Selection", "containsNode", Method, contains_node),
    ("Selection", "modify", Method, modify),
    ("Selection", "deleteFromDocument", Method, delete_from_document),
  ]
}
