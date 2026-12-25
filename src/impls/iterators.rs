use super::util::*;
use crate::bindings::{v8_str, Kind, Res, Throw};
use crate::dom::RealmId;
use crate::h;
use crate::host;
use crate::impls::Entry;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

pub type Pairs<'s> = Vec<(v8::Local<'s, v8::Value>, v8::Local<'s, v8::Value>)>;
pub type Provider = for<'s, 'i> fn(&mut v8::PinScope<'s, 'i>, v8::Local<'s, v8::Object>) -> Result<Pairs<'s>, Throw>;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
  Keys,
  Values,
  Entries,
}

struct IteratorState {
  source: v8::Global<v8::Object>,
  mode: Mode,
  index: usize,
  provider: Provider,
}

thread_local! {
  static STATES: RefCell<HashMap<u32, IteratorState>> = RefCell::new(HashMap::new());
  static NEXT_STATE: Cell<u32> = const { Cell::new(1) };
  static PROTOTYPES: RefCell<HashMap<(RealmId, &'static str), v8::Global<v8::Object>>> = RefCell::new(HashMap::new());
}

fn state_key<'s>(scope: &mut v8::PinScope<'s, '_>) -> v8::Local<'s, v8::Private> {
  let name = v8_str(scope, "webidl iterator state");
  v8::Private::for_api(scope, Some(name))
}

fn iterator_prototype<'s>(scope: &mut v8::PinScope<'s, '_>, iface: &str) -> Option<v8::Local<'s, v8::Value>> {
  let source: v8::Local<v8::Object> = match iface {
    "FontFaceSet" => v8::Set::new(scope).into(),
    "KeyboardLayoutMap" => v8::Map::new(scope).into(),
    _ => v8::Array::new(scope, 0).into(),
  };
  let values = get_prop(scope, source, "values")?;
  let iterator = call_function(scope, values, source.into(), &[], "builtin iterator")?.to_object(scope)?;
  let builtin_prototype = iterator.get_prototype(scope)?;
  match iface {
    "FontFaceSet" | "KeyboardLayoutMap" => Some(builtin_prototype),
    _ => builtin_prototype.to_object(scope)?.get_prototype(scope),
  }
}

fn iterator_result<'s>(scope: &mut v8::PinScope<'s, '_>, value: Option<v8::Local<'s, v8::Value>>) -> v8::Local<'s, v8::Value> {
  let result = v8::Object::new(scope);
  let done = v8::Boolean::new(scope, value.is_none()).into();
  set_prop(scope, result, "done", done);
  let value = value.unwrap_or_else(|| v8::undefined(scope).into());
  set_prop(scope, result, "value", value);
  result.into()
}

h!(iterator_next(scope, args, rv) {
  let this = args.this();
  let key = state_key(scope);
  let id = this.get_private(scope, key).and_then(|value| value.uint32_value(scope)).filter(|id| *id != 0).ok_or(Throw::Type("Illegal invocation".into()))?;
  let state = STATES.with(|states| states.borrow().get(&id).map(|state| (v8::Global::clone(&state.source), state.mode, state.index, state.provider)));
  let Some((source, mode, index, provider)) = state else {
    rv.set(iterator_result(scope, None));
    return Ok(());
  };
  let source = v8::Local::new(scope, &source);
  let pairs = provider(scope, source)?;
  let Some((key, value)) = pairs.get(index).copied() else {
    STATES.with(|states| states.borrow_mut().remove(&id));
    rv.set(iterator_result(scope, None));
    return Ok(());
  };
  STATES.with(|states| {
    if let Some(state) = states.borrow_mut().get_mut(&id) {
      state.index += 1;
    }
  });
  let item = match mode {
    Mode::Keys => key,
    Mode::Values => value,
    Mode::Entries => v8::Array::new_with_elements(scope, &[key, value]).into(),
  };
  rv.set(iterator_result(scope, Some(item)));
  Ok(())
});

fn prototype_for<'s>(scope: &mut v8::PinScope<'s, '_>, iface: &'static str) -> Result<v8::Local<'s, v8::Object>, Throw> {
  let realm = host::realm_of_context(scope);
  if let Some(existing) = PROTOTYPES.with(|prototypes| prototypes.borrow().get(&(realm, iface)).map(|prototype| v8::Local::new(scope, prototype))) {
    return Ok(existing);
  }
  let prototype = v8::Object::new(scope);
  if let Some(parent) = iterator_prototype(scope, iface) {
    prototype.set_prototype(scope, parent);
  }
  let tag_key = v8::Symbol::get_to_string_tag(scope);
  let tag = v8_str(scope, &format!("{iface} Iterator"));
  prototype.define_own_property(scope, tag_key.into(), tag.into(), v8::PropertyAttribute::DONT_ENUM | v8::PropertyAttribute::READ_ONLY);
  let template = v8::FunctionTemplate::builder(iterator_next_raw).length(0).constructor_behavior(v8::ConstructorBehavior::Throw).build(scope);
  let function = template.get_function(scope).ok_or(Throw::Pending)?;
  let name = v8_str(scope, "next");
  function.set_name(name);
  prototype.define_own_property(scope, name.into(), function.into(), v8::PropertyAttribute::NONE);
  PROTOTYPES.with(|prototypes| prototypes.borrow_mut().insert((realm, iface), v8::Global::new(scope, prototype)));
  Ok(prototype)
}

fn iterator_next_raw<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, args: v8::FunctionCallbackArguments<'s>, mut rv: v8::ReturnValue<'s, v8::Value>) {
  if let Err(error) = iterator_next(scope, &args, &mut rv) {
    crate::bindings::throw(scope, error);
  }
}

pub fn make_iterator<'s>(scope: &mut v8::PinScope<'s, '_>, iface: &'static str, source: v8::Local<'s, v8::Object>, mode_name: &str, provider: Provider) -> Result<v8::Local<'s, v8::Value>, Throw> {
  let mode = match mode_name {
    "keys" => Mode::Keys,
    "values" => Mode::Values,
    _ => Mode::Entries,
  };
  let prototype = prototype_for(scope, iface)?;
  let iterator = v8::Object::new(scope);
  iterator.set_prototype(scope, prototype.into());
  let id = NEXT_STATE.with(|next| {
    let id = next.get();
    next.set(id + 1);
    id
  });
  STATES.with(|states| states.borrow_mut().insert(id, IteratorState { source: v8::Global::new(scope, source), mode, index: 0, provider }));
  let key = state_key(scope);
  let value = v8::Integer::new_from_unsigned(scope, id);
  iterator.set_private(scope, key, value.into());
  Ok(iterator.into())
}

pub fn iterate<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, rv: &mut v8::ReturnValue<'s, v8::Value>, iface: &'static str, provider: Provider) -> Res {
  let source = args.this();
  provider(scope, source)?;
  let mode = member_name(args);
  let iterator = make_iterator(scope, iface, source, &mode, provider)?;
  rv.set(iterator);
  Ok(())
}

pub fn for_each<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, iface: &str, provider: Provider) -> Res {
  let source = args.this();
  provider(scope, source)?;
  need(args, 1, "forEach", iface)?;
  let callback = args.get(0);
  if !callback.is_function() {
    return Err(Throw::Type(format!("Failed to execute 'forEach' on '{iface}': The callback provided as parameter 1 is not a function.")));
  }
  let this_arg = args.get(1);
  let owner: v8::Local<v8::Value> = source.into();
  let function = v8::Local::<v8::Function>::try_from(callback).map_err(|_| Throw::Pending)?;
  let mut index = 0;
  loop {
    let pairs = provider(scope, source)?;
    let Some((key, value)) = pairs.get(index).copied() else { break };
    function.call(scope, this_arg, &[value, key, owner]).ok_or(Throw::Pending)?;
    index += 1;
  }
  Ok(())
}

fn headers_pairs<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, source: v8::Local<'s, v8::Object>) -> Result<Pairs<'s>, Throw> {
  let id = host::obj_id(scope, source).ok_or(Throw::Type("Illegal invocation".into()))?;
  let raw = host::data_ref::<crate::impls::network::HeadersData, _>(id, |data| data.0.clone()).ok_or(Throw::Type("Illegal invocation".into()))?;
  let mut combined: Vec<(String, String)> = Vec::new();
  for (name, value) in raw {
    let name = name.to_ascii_lowercase();
    if name == "set-cookie" {
      combined.push((name, value));
      continue;
    }
    match combined.iter_mut().find(|(existing, _)| *existing == name) {
      Some((_, existing)) => {
        existing.push_str(", ");
        existing.push_str(&value);
      }
      None => combined.push((name, value)),
    }
  }
  combined.sort_by(|left, right| left.0.cmp(&right.0));
  Ok(combined.into_iter().map(|(name, value)| (v8_str(scope, &name).into(), v8_str(scope, &value).into())).collect())
}

h!(headers_for_each(scope, args, rv) {
  for_each(scope, args, "Headers", headers_pairs)
});

h!(headers_iterate(scope, args, rv) {
  iterate(scope, args, rv, "Headers", headers_pairs)
});

fn search_params_pairs<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, source: v8::Local<'s, v8::Object>) -> Result<Pairs<'s>, Throw> {
  let id = host::obj_id(scope, source).ok_or(Throw::Type("Illegal invocation".into()))?;
  let pairs = host::data_ref::<crate::impls::misc::SearchParams, _>(id, |data| data.pairs.clone()).ok_or(Throw::Type("Illegal invocation".into()))?;
  Ok(pairs.into_iter().map(|(name, value)| (v8_str(scope, &name).into(), v8_str(scope, &value).into())).collect())
}

h!(search_params_iterate(scope, args, rv) {
  iterate(scope, args, rv, "URLSearchParams", search_params_pairs)
});

fn font_set_pairs<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, source: v8::Local<'s, v8::Object>) -> Result<Pairs<'s>, Throw> {
  let id = host::obj_id(scope, source).ok_or(Throw::Type("Illegal invocation".into()))?;
  let members = crate::impls::text_metrics::font_set_members(id);
  Ok(members.into_iter().map(|face| crate::impls::device::obj_value(scope, face)).map(|face| (face, face)).collect())
}

fn font_set_values_raw<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, args: v8::FunctionCallbackArguments<'s>, mut rv: v8::ReturnValue<'s, v8::Value>) {
  font_set_raw(scope, &args, &mut rv, "values");
}

fn font_set_keys_raw<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, args: v8::FunctionCallbackArguments<'s>, mut rv: v8::ReturnValue<'s, v8::Value>) {
  font_set_raw(scope, &args, &mut rv, "keys");
}

fn font_set_entries_raw<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, args: v8::FunctionCallbackArguments<'s>, mut rv: v8::ReturnValue<'s, v8::Value>) {
  font_set_raw(scope, &args, &mut rv, "entries");
}

fn font_set_for_each_raw<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, args: v8::FunctionCallbackArguments<'s>, _rv: v8::ReturnValue<'s, v8::Value>) {
  if let Err(error) = for_each(scope, &args, "FontFaceSet", font_set_pairs) {
    crate::bindings::throw(scope, error);
  }
}

fn font_set_raw<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, rv: &mut v8::ReturnValue<'s, v8::Value>, mode: &str) {
  let source = args.this();
  let result = font_set_pairs(scope, source).and_then(|_| make_iterator(scope, "FontFaceSet", source, mode, font_set_pairs));
  match result {
    Ok(iterator) => rv.set(iterator),
    Err(error) => crate::bindings::throw(scope, error),
  }
}

fn native_method<'s>(scope: &mut v8::PinScope<'s, '_>, name: &str, length: i32, callback: impl v8::MapFnTo<v8::FunctionCallback>) -> Option<v8::Local<'s, v8::Function>> {
  let template = v8::FunctionTemplate::builder(callback).length(length).constructor_behavior(v8::ConstructorBehavior::Throw).build(scope);
  let function = template.get_function(scope)?;
  let key = v8_str(scope, name);
  function.set_name(key);
  Some(function)
}

pub fn install_realm_fixups<'s>(scope: &mut v8::PinScope<'s, '_>, global: v8::Local<'s, v8::Object>) {
  let Some(prototype) = get_prop(scope, global, "FontFaceSet").and_then(|constructor| constructor.to_object(scope)).and_then(|constructor| get_prop(scope, constructor, "prototype")).and_then(|prototype| prototype.to_object(scope)) else { return };
  let Some(values) = native_method(scope, "values", 0, font_set_values_raw) else { return };
  let Some(entries) = native_method(scope, "entries", 0, font_set_entries_raw) else { return };
  let Some(keys) = native_method(scope, "keys", 0, font_set_keys_raw) else { return };
  let Some(for_each) = native_method(scope, "forEach", 1, font_set_for_each_raw) else { return };
  for (name, function) in [("values", values), ("keys", keys), ("entries", entries), ("forEach", for_each)] {
    let key = v8_str(scope, name);
    prototype.define_own_property(scope, key.into(), function.into(), v8::PropertyAttribute::NONE);
  }
  let iterator = v8::Symbol::get_iterator(scope);
  prototype.define_own_property(scope, iterator.into(), values.into(), v8::PropertyAttribute::DONT_ENUM);
}

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  let mut out: Vec<Entry> = Vec::new();
  for mode in ["entries", "keys", "values"] {
    out.push(("Headers", mode, Method, headers_iterate));
    out.push(("URLSearchParams", mode, Method, search_params_iterate));
  }
  out.push(("Headers", "forEach", Method, headers_for_each));
  out
}
