use super::util::*;
use crate::bindings::{v8_str, Kind, Throw};
use crate::dom::NodeId;
use crate::h;
use crate::host::{self, dom, Backing};
use crate::impls::Entry;

enum FormValue {
  Text(String),
  Object(v8::Global<v8::Value>),
}

pub struct FormDataData {
  entries: Vec<(String, FormValue)>,
}

fn illegal() -> Throw {
  Throw::Type("Illegal invocation".into())
}

fn control_entries(form: NodeId) -> Vec<(String, String)> {
  dom(|dom| {
    let mut out = Vec::new();
    for node in dom.descendants(form) {
      let Some(element) = dom.node(node).element() else { continue };
      let Some(name) = dom.attr(node, "name").filter(|name| !name.is_empty()) else { continue };
      if dom.attr(node, "disabled").is_some() {
        continue;
      }
      match element.local.as_str() {
        "input" => {
          let kind = dom.attr(node, "type").map(|value| value.to_ascii_lowercase()).unwrap_or_default();
          if matches!(kind.as_str(), "submit" | "button" | "reset" | "image" | "file") {
            continue;
          }
          if matches!(kind.as_str(), "checkbox" | "radio") {
            let checked = element.checked.unwrap_or_else(|| dom.attr(node, "checked").is_some());
            if checked {
              out.push((name.to_string(), dom.attr(node, "value").unwrap_or("on").to_string()));
            }
            continue;
          }
          out.push((name.to_string(), element.value.clone().unwrap_or_else(|| dom.attr(node, "value").unwrap_or("").to_string())));
        }
        "textarea" => out.push((name.to_string(), element.value.clone().unwrap_or_else(|| dom.child_text(node)))),
        "select" => {
          let options: Vec<NodeId> = dom.descendants(node).into_iter().filter(|id| dom.node(*id).is_html("option")).collect();
          let selected = options.iter().copied().filter(|option| dom.node(*option).element().and_then(|element| element.checked).unwrap_or_else(|| dom.attr(*option, "selected").is_some())).collect::<Vec<_>>();
          let chosen = if selected.is_empty() && dom.attr(node, "multiple").is_none() { options.first().copied().into_iter().collect() } else { selected };
          for option in chosen {
            let value = dom.attr(option, "value").map(str::to_string).unwrap_or_else(|| dom.child_text(option).split_ascii_whitespace().collect::<Vec<_>>().join(" "));
            out.push((name.to_string(), value));
          }
        }
        _ => {}
      }
    }
    out
  })
}

h!(form_data_constructor(scope, args, rv) {
  let mut entries = Vec::new();
  if args.length() > 0 && !args.get(0).is_undefined() {
    let form = host::value_node(scope, args.get(0)).filter(|node| dom(|dom| dom.node(*node).is_html("form")));
    let Some(form) = form else {
      return Err(Throw::Type("Failed to construct 'FormData': parameter 1 is not of type 'HTMLFormElement'.".into()));
    };
    entries = control_entries(form).into_iter().map(|(name, value)| (name, FormValue::Text(value))).collect();
  }
  host::adopt_this(scope, args.this(), Backing::Data(Box::new(FormDataData { entries })));
  Ok(())
});

fn entry_value<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>) -> Result<FormValue, Throw> {
  let value = args.get(1);
  let is_blob = value.is_object() && value.to_object(scope).and_then(|object| host::obj_id(scope, object)).and_then(|id| host::data_ref::<crate::impls::misc::BlobData, _>(id, |_| ())).is_some();
  if is_blob {
    return Ok(FormValue::Object(v8::Global::new(scope, value)));
  }
  Ok(FormValue::Text(host::to_string(scope, value)?))
}

fn value_of<'s>(scope: &mut v8::PinScope<'s, '_>, value: &FormValue) -> v8::Local<'s, v8::Value> {
  match value {
    FormValue::Text(text) => v8_str(scope, text).into(),
    FormValue::Object(object) => v8::Local::new(scope, object),
  }
}

fn clone_value(value: &FormValue) -> FormValue {
  match value {
    FormValue::Text(text) => FormValue::Text(text.clone()),
    FormValue::Object(object) => FormValue::Object(v8::Global::clone(object)),
  }
}

h!(form_data_append(scope, args, rv) {
  host::this_data::<FormDataData, _>(scope, args, |_| ())?;
  need(args, 2, "append", "FormData")?;
  let name = arg_string(scope, args, 0)?;
  let value = entry_value(scope, args)?;
  host::this_data::<FormDataData, _>(scope, args, |data| data.entries.push((name, value)))?;
  Ok(())
});

h!(form_data_set(scope, args, rv) {
  host::this_data::<FormDataData, _>(scope, args, |_| ())?;
  need(args, 2, "set", "FormData")?;
  let name = arg_string(scope, args, 0)?;
  let value = entry_value(scope, args)?;
  host::this_data::<FormDataData, _>(scope, args, |data| {
    let first = data.entries.iter().position(|(existing, _)| *existing == name);
    match first {
      Some(index) => {
        data.entries[index].1 = value;
        let mut position = 0;
        data.entries.retain(|(existing, _)| {
          let keep = position == index || *existing != name;
          position += 1;
          keep
        });
      }
      None => data.entries.push((name, value)),
    }
  })?;
  Ok(())
});

h!(form_data_delete(scope, args, rv) {
  host::this_data::<FormDataData, _>(scope, args, |_| ())?;
  need(args, 1, "delete", "FormData")?;
  let name = arg_string(scope, args, 0)?;
  host::this_data::<FormDataData, _>(scope, args, |data| data.entries.retain(|(existing, _)| *existing != name))?;
  Ok(())
});

h!(form_data_get(scope, args, rv) {
  host::this_data::<FormDataData, _>(scope, args, |_| ())?;
  need(args, 1, "get", "FormData")?;
  let name = arg_string(scope, args, 0)?;
  let found = host::this_data::<FormDataData, _>(scope, args, |data| data.entries.iter().find(|(existing, _)| *existing == name).map(|(_, value)| clone_value(value)))?;
  match found {
    Some(value) => rv.set(value_of(scope, &value)),
    None => rv.set_null(),
  }
  Ok(())
});

h!(form_data_get_all(scope, args, rv) {
  host::this_data::<FormDataData, _>(scope, args, |_| ())?;
  need(args, 1, "getAll", "FormData")?;
  let name = arg_string(scope, args, 0)?;
  let found: Vec<FormValue> = host::this_data::<FormDataData, _>(scope, args, |data| data.entries.iter().filter(|(existing, _)| *existing == name).map(|(_, value)| clone_value(value)).collect())?;
  let values: Vec<v8::Local<v8::Value>> = found.iter().map(|value| value_of(scope, value)).collect();
  rv.set(v8::Array::new_with_elements(scope, &values).into());
  Ok(())
});

h!(form_data_has(scope, args, rv) {
  host::this_data::<FormDataData, _>(scope, args, |_| ())?;
  need(args, 1, "has", "FormData")?;
  let name = arg_string(scope, args, 0)?;
  let found = host::this_data::<FormDataData, _>(scope, args, |data| data.entries.iter().any(|(existing, _)| *existing == name))?;
  rv.set_bool(found);
  Ok(())
});

fn form_data_pairs<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, source: v8::Local<'s, v8::Object>) -> Result<crate::impls::iterators::Pairs<'s>, Throw> {
  let id = host::obj_id(scope, source).ok_or_else(illegal)?;
  let entries: Vec<(String, FormValue)> = host::data_ref::<FormDataData, _>(id, |data| data.entries.iter().map(|(name, value)| (name.clone(), clone_value(value))).collect()).ok_or_else(illegal)?;
  Ok(entries.iter().map(|(name, value)| (v8_str(scope, name).into(), value_of(scope, value))).collect())
}

h!(form_data_iterate(scope, args, rv) {
  crate::impls::iterators::iterate(scope, args, rv, "FormData", form_data_pairs)
});

h!(form_data_for_each(scope, args, rv) {
  crate::impls::iterators::for_each(scope, args, "FormData", form_data_pairs)
});

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  vec![
    ("FormData", "constructor", Construct, form_data_constructor),
    ("FormData", "append", Method, form_data_append),
    ("FormData", "set", Method, form_data_set),
    ("FormData", "delete", Method, form_data_delete),
    ("FormData", "get", Method, form_data_get),
    ("FormData", "getAll", Method, form_data_get_all),
    ("FormData", "has", Method, form_data_has),
    ("FormData", "entries", Method, form_data_iterate),
    ("FormData", "keys", Method, form_data_iterate),
    ("FormData", "values", Method, form_data_iterate),
    ("FormData", "forEach", Method, form_data_for_each),
  ]
}
