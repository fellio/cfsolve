use crate::bindings::{v8_str, Throw};
use crate::dom::NodeId;
use crate::host::{self, dom, dom_mut, Backing};
use std::cell::RefCell;
use std::collections::HashMap;

pub struct DatasetRef(NodeId);

thread_local! {
  static OBJECTS: RefCell<HashMap<NodeId, v8::Global<v8::Object>>> = RefCell::new(HashMap::new());
}

fn attribute_to_property(attribute: &str) -> Option<String> {
  let rest = attribute.strip_prefix("data-")?;
  if attribute.chars().any(|character| character.is_ascii_uppercase()) {
    return None;
  }
  let mut out = String::with_capacity(rest.len());
  let mut characters = rest.chars().peekable();
  while let Some(character) = characters.next() {
    if character == '-' {
      if let Some(next) = characters.peek().copied().filter(|next| next.is_ascii_lowercase()) {
        out.push(next.to_ascii_uppercase());
        characters.next();
        continue;
      }
    }
    out.push(character);
  }
  Some(out)
}

fn property_to_attribute(property: &str) -> Option<String> {
  let characters: Vec<char> = property.chars().collect();
  if characters.windows(2).any(|pair| pair[0] == '-' && pair[1].is_ascii_lowercase()) {
    return None;
  }
  let mut out = String::from("data-");
  for character in characters {
    if character.is_ascii_uppercase() {
      out.push('-');
      out.push(character.to_ascii_lowercase());
    } else {
      out.push(character);
    }
  }
  Some(out)
}

fn entries(node: NodeId) -> Vec<(String, String)> {
  dom(|dom| {
    dom
      .node(node)
      .element()
      .map(|element| element.attrs.iter().filter(|attr| attr.ns.is_none()).filter_map(|attr| attribute_to_property(&attr.local).map(|name| (name, attr.value.clone()))).collect())
      .unwrap_or_default()
  })
}

fn lookup(node: NodeId, name: &str) -> Option<String> {
  entries(node).into_iter().find(|(property, _)| property == name).map(|(_, value)| value)
}

fn set_named<'s>(scope: &mut v8::PinScope<'s, '_>, node: NodeId, name: &str, value: v8::Local<'s, v8::Value>) -> Result<(), Throw> {
  let Some(attribute) = property_to_attribute(name) else {
    return Err(Throw::Dom("SyntaxError", format!("Failed to set a named property '{name}' on 'DOMStringMap': '{name}' is not a valid property name.")));
  };
  if !crate::impls::node::valid_name(&attribute) {
    return Err(Throw::Dom("InvalidCharacterError", format!("Failed to set a named property '{name}' on 'DOMStringMap': '{attribute}' is not a valid attribute name.")));
  }
  let text = host::to_string(scope, value)?;
  crate::impls::node::set_attribute_now(scope, node, &attribute, &text);
  Ok(())
}

fn node_of<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::PropertyCallbackArguments<'s>) -> Option<NodeId> {
  let id = host::obj_id(scope, args.holder())?;
  host::data_ref::<DatasetRef, _>(id, |dataset| dataset.0)
}

pub fn named_get<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, key: v8::Local<'s, v8::Name>, args: v8::PropertyCallbackArguments<'s>, mut rv: v8::ReturnValue<v8::Value>) -> v8::Intercepted {
  if key.is_symbol() {
    return v8::Intercepted::kNo;
  }
  let name = key.to_rust_string_lossy(scope);
  match node_of(scope, &args).and_then(|node| lookup(node, &name)) {
    Some(value) => {
      rv.set(v8_str(scope, &value).into());
      v8::Intercepted::kYes
    }
    None => v8::Intercepted::kNo,
  }
}

pub fn named_set<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, key: v8::Local<'s, v8::Name>, value: v8::Local<'s, v8::Value>, args: v8::PropertyCallbackArguments<'s>, _rv: v8::ReturnValue<v8::Boolean>) -> v8::Intercepted {
  if key.is_symbol() {
    return v8::Intercepted::kNo;
  }
  let name = key.to_rust_string_lossy(scope);
  let Some(node) = node_of(scope, &args) else { return v8::Intercepted::kNo };
  if let Err(error) = set_named(scope, node, &name, value) {
    crate::bindings::throw(scope, error);
  }
  v8::Intercepted::kYes
}

pub fn named_query<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, key: v8::Local<'s, v8::Name>, args: v8::PropertyCallbackArguments<'s>, mut rv: v8::ReturnValue<v8::Integer>) -> v8::Intercepted {
  if key.is_symbol() {
    return v8::Intercepted::kNo;
  }
  let name = key.to_rust_string_lossy(scope);
  if node_of(scope, &args).and_then(|node| lookup(node, &name)).is_none() {
    return v8::Intercepted::kNo;
  }
  rv.set_int32(v8::PropertyAttribute::NONE.as_u32() as i32);
  v8::Intercepted::kYes
}

pub fn named_delete<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, key: v8::Local<'s, v8::Name>, args: v8::PropertyCallbackArguments<'s>, mut rv: v8::ReturnValue<v8::Boolean>) -> v8::Intercepted {
  if key.is_symbol() {
    return v8::Intercepted::kNo;
  }
  let name = key.to_rust_string_lossy(scope);
  let Some(node) = node_of(scope, &args).filter(|node| lookup(*node, &name).is_some()) else { return v8::Intercepted::kNo };
  if let Some(attribute) = property_to_attribute(&name) {
    dom_mut(|dom| dom.remove_attr(node, &attribute));
    crate::impls::mutation::collect(scope);
  }
  rv.set_bool(true);
  v8::Intercepted::kYes
}

pub fn named_enumerator<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, args: v8::PropertyCallbackArguments<'s>, mut rv: v8::ReturnValue<v8::Array>) {
  let mut names: Vec<String> = Vec::new();
  for (name, _) in node_of(scope, &args).map(entries).unwrap_or_default() {
    if !names.contains(&name) {
      names.push(name);
    }
  }
  let values: Vec<v8::Local<v8::Value>> = names.iter().map(|name| v8_str(scope, name).into()).collect();
  rv.set(v8::Array::new_with_elements(scope, &values));
}

pub fn dataset_object<'s>(scope: &mut v8::PinScope<'s, '_>, node: NodeId) -> v8::Local<'s, v8::Value> {
  if let Some(existing) = OBJECTS.with(|objects| objects.borrow().get(&node).map(|object| v8::Local::new(scope, object))) {
    return existing.into();
  }
  let owner = host::node_obj(node);
  let realm = host::with(|host| host.objects[owner as usize].realm);
  let object = host::wrap_new(scope, Backing::Data(Box::new(DatasetRef(node))), realm, "DOMStringMap");
  OBJECTS.with(|objects| objects.borrow_mut().insert(node, v8::Global::new(scope, object)));
  object.into()
}
