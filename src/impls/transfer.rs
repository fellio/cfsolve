use super::util::*;
use crate::bindings::{v8_str, Kind, Throw};
use crate::dom::ObjId;
use crate::h;
use crate::host::{self, Backing};
use crate::impls::Entry;

struct TransferItem {
  kind: String,
  data: String,
  object: Option<ObjId>,
}

pub struct TransferData {
  items: Vec<TransferItem>,
  files: Option<ObjId>,
}

pub struct ItemListRef(ObjId);

pub struct ItemRef {
  kind: String,
  data: String,
}

fn illegal() -> Throw {
  Throw::Type("Illegal invocation".into())
}

fn first_url(list: &str) -> String {
  list.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).find_map(|line| url::Url::parse(line).ok()).map(|url| url.to_string()).unwrap_or_default()
}

fn normalize_format(format: &str) -> String {
  let lower = format.trim().to_ascii_lowercase();
  match lower.as_str() {
    "text" => "text/plain".into(),
    "url" => "text/uri-list".into(),
    _ => lower,
  }
}

fn this_transfer<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>) -> Result<ObjId, Throw> {
  let id = host::this_obj(scope, args)?;
  host::data_ref::<TransferData, _>(id, |_| ()).ok_or_else(illegal)?;
  Ok(id)
}

fn this_list<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>) -> Result<ObjId, Throw> {
  let id = host::this_obj(scope, args)?;
  host::data_ref::<ItemListRef, _>(id, |list| list.0).ok_or_else(illegal)
}

fn set_item(owner: ObjId, kind: String, data: String) {
  host::data_mut::<TransferData, _>(owner, |transfer| {
    transfer.items.retain(|item| item.kind != kind);
    transfer.items.push(TransferItem { kind, data, object: None });
  });
}

fn item_object<'s>(scope: &mut v8::PinScope<'s, '_>, owner: ObjId, index: usize) -> Option<v8::Local<'s, v8::Value>> {
  let (kind, data, existing) = host::data_ref::<TransferData, _>(owner, |transfer| transfer.items.get(index).map(|item| (item.kind.clone(), item.data.clone(), item.object)))??;
  if let Some(wrapper) = existing.and_then(|id| host::wrapper(scope, id)) {
    return Some(wrapper.into());
  }
  let realm = host::with(|host| host.objects[owner as usize].realm);
  let id = host::add_object(Backing::Data(Box::new(ItemRef { kind, data })), realm);
  host::data_mut::<TransferData, _>(owner, |transfer| {
    if let Some(item) = transfer.items.get_mut(index) {
      item.object = Some(id);
    }
  });
  Some(host::create_wrapper(scope, id, "DataTransferItem").into())
}

fn length(id: ObjId) -> Option<u32> {
  let owner = host::data_ref::<ItemListRef, _>(id, |list| list.0)?;
  host::data_ref::<TransferData, _>(owner, |transfer| transfer.items.len() as u32)
}

h!(transfer_constructor(scope, args, rv) {
  host::adopt_this(scope, args.this(), Backing::Data(Box::new(TransferData { items: Vec::new(), files: None })));
  Ok(())
});

h!(effect_none(scope, args, rv) {
  this_transfer(scope, args)?;
  set_str(scope, rv, "none")
});

h!(set_effect_ignored(scope, args, rv) {
  this_transfer(scope, args)?;
  arg_string(scope, args, 0)?;
  Ok(())
});

h!(types(scope, args, rv) {
  let kinds = host::this_data::<TransferData, _>(scope, args, |transfer| transfer.items.iter().map(|item| item.kind.clone()).collect::<Vec<_>>())?;
  let array = string_array(scope, &kinds);
  array.set_integrity_level(scope, v8::IntegrityLevel::Frozen);
  rv.set(array.into());
  Ok(())
});

h!(items(scope, args, rv) {
  let id = this_transfer(scope, args)?;
  let realm = host::with(|host| host.objects[id as usize].realm);
  let list = host::add_object(Backing::Data(Box::new(ItemListRef(id))), realm);
  rv.set(host::create_wrapper(scope, list, "DataTransferItemList").into());
  Ok(())
});

h!(files(scope, args, rv) {
  let id = this_transfer(scope, args)?;
  let existing = host::data_ref::<TransferData, _>(id, |transfer| transfer.files).flatten();
  if let Some(wrapper) = existing.and_then(|files| host::wrapper(scope, files)) {
    rv.set(wrapper.into());
    return Ok(());
  }
  let realm = host::with(|host| host.objects[id as usize].realm);
  let files = host::add_object(Backing::Plain, realm);
  host::data_mut::<TransferData, _>(id, |transfer| transfer.files = Some(files));
  rv.set(host::create_wrapper(scope, files, "FileList").into());
  Ok(())
});

h!(get_data(scope, args, rv) {
  let id = this_transfer(scope, args)?;
  need(args, 1, "getData", "DataTransfer")?;
  let format = arg_string(scope, args, 0)?;
  let kind = normalize_format(&format);
  let data = host::data_ref::<TransferData, _>(id, |transfer| transfer.items.iter().find(|item| item.kind == kind).map(|item| item.data.clone())).flatten().unwrap_or_default();
  let data = if format.trim().eq_ignore_ascii_case("url") { first_url(&data) } else { data };
  set_str(scope, rv, &data)
});

h!(set_data(scope, args, rv) {
  let id = this_transfer(scope, args)?;
  need(args, 2, "setData", "DataTransfer")?;
  let kind = normalize_format(&arg_string(scope, args, 0)?);
  let data = arg_string(scope, args, 1)?;
  set_item(id, kind, data);
  Ok(())
});

h!(clear_data(scope, args, rv) {
  let id = this_transfer(scope, args)?;
  let kind = if args.length() > 0 && !args.get(0).is_undefined() { Some(normalize_format(&arg_string(scope, args, 0)?)) } else { None };
  host::data_mut::<TransferData, _>(id, |transfer| match kind {
    Some(kind) => transfer.items.retain(|item| item.kind != kind),
    None => transfer.items.clear(),
  });
  Ok(())
});

h!(set_drag_image(scope, args, rv) {
  this_transfer(scope, args)?;
  need(args, 3, "setDragImage", "DataTransfer")?;
  if host::value_node(scope, args.get(0)).filter(|node| host::dom(|dom| dom.node(*node).is_element())).is_none() {
    return Err(Throw::Type("Failed to execute 'setDragImage' on 'DataTransfer': parameter 1 is not of type 'Element'.".into()));
  }
  Ok(())
});

h!(list_length(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  rv.set_uint32(length(id).ok_or_else(illegal)?);
  Ok(())
});

h!(list_add(scope, args, rv) {
  let owner = this_list(scope, args)?;
  need(args, 1, "add", "DataTransferItemList")?;
  if args.length() < 2 {
    return Err(Throw::Type("Failed to execute 'add' on 'DataTransferItemList': parameter 1 is not of type 'File'.".into()));
  }
  let data = arg_string(scope, args, 0)?;
  let kind = arg_string(scope, args, 1)?;
  let exists = host::data_ref::<TransferData, _>(owner, |transfer| transfer.items.iter().any(|item| item.kind.eq_ignore_ascii_case(&kind))).unwrap_or(false);
  if exists {
    return Err(Throw::Dom("NotSupportedError", format!("Failed to execute 'add' on 'DataTransferItemList': An item already exists for type '{kind}'.")));
  }
  host::data_mut::<TransferData, _>(owner, |transfer| transfer.items.push(TransferItem { kind, data, object: None }));
  let index = host::data_ref::<TransferData, _>(owner, |transfer| transfer.items.len() - 1).unwrap_or(0);
  match item_object(scope, owner, index) {
    Some(item) => rv.set(item),
    None => rv.set_null(),
  }
  Ok(())
});

h!(list_remove(scope, args, rv) {
  let owner = this_list(scope, args)?;
  need(args, 1, "remove", "DataTransferItemList")?;
  let index = arg_u32(scope, args, 0)? as usize;
  host::data_mut::<TransferData, _>(owner, |transfer| {
    if index < transfer.items.len() {
      transfer.items.remove(index);
    }
  });
  Ok(())
});

h!(list_clear(scope, args, rv) {
  let owner = this_list(scope, args)?;
  host::data_mut::<TransferData, _>(owner, |transfer| transfer.items.clear());
  Ok(())
});

h!(item_kind(scope, args, rv) {
  host::this_data::<ItemRef, _>(scope, args, |_| ())?;
  set_str(scope, rv, "string")
});

h!(item_type(scope, args, rv) {
  let kind = host::this_data::<ItemRef, _>(scope, args, |item| item.kind.clone())?;
  set_str(scope, rv, &kind)
});

h!(item_get_as_string(scope, args, rv) {
  let data = host::this_data::<ItemRef, _>(scope, args, |item| item.data.clone())?;
  need(args, 1, "getAsString", "DataTransferItem")?;
  let callback = args.get(0);
  if callback.is_null() {
    return Ok(());
  }
  if !callback.is_function() {
    return Err(Throw::Type("Failed to execute 'getAsString' on 'DataTransferItem': The callback provided as parameter 1 is not a function.".into()));
  }
  let realm = host::realm_of_context(scope);
  let callback = v8::Global::new(scope, callback);
  host::queue_task(
    realm,
    Box::new(move |scope| {
      let callback = v8::Local::new(scope, &callback);
      let text = v8_str(scope, &data).into();
      let undefined = v8::undefined(scope).into();
      call_function(scope, callback, undefined, &[text], "getAsString callback");
    }),
  );
  Ok(())
});

h!(item_null(scope, args, rv) {
  host::this_data::<ItemRef, _>(scope, args, |_| ())?;
  rv.set_null();
  Ok(())
});

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  vec![
    ("DataTransfer", "constructor", Construct, transfer_constructor),
    ("DataTransfer", "dropEffect", Get, effect_none),
    ("DataTransfer", "dropEffect", Set, set_effect_ignored),
    ("DataTransfer", "effectAllowed", Get, effect_none),
    ("DataTransfer", "effectAllowed", Set, set_effect_ignored),
    ("DataTransfer", "types", Get, types),
    ("DataTransfer", "items", Get, items),
    ("DataTransfer", "files", Get, files),
    ("DataTransfer", "getData", Method, get_data),
    ("DataTransfer", "setData", Method, set_data),
    ("DataTransfer", "clearData", Method, clear_data),
    ("DataTransfer", "setDragImage", Method, set_drag_image),
    ("DataTransferItemList", "length", Get, list_length),
    ("DataTransferItemList", "add", Method, list_add),
    ("DataTransferItemList", "remove", Method, list_remove),
    ("DataTransferItemList", "clear", Method, list_clear),
    ("DataTransferItem", "kind", Get, item_kind),
    ("DataTransferItem", "type", Get, item_type),
    ("DataTransferItem", "getAsString", Method, item_get_as_string),
    ("DataTransferItem", "getAsFile", Method, item_null),
    ("DataTransferItem", "webkitGetAsEntry", Method, item_null),
    ("FileList", "length", Get, crate::impls::collections::length),
    ("FileList", "item", Method, crate::impls::collections::item),
  ]
}
