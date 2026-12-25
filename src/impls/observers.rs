use crate::bindings::{v8_str, Kind, Throw};
use crate::dom::ObjId;
use crate::h;
use crate::host::{self, Backing};
use crate::impls::util::*;
use crate::impls::Entry;

pub struct IntersectionData {
  pub callback: v8::Global<v8::Value>,
  pub root_margin: String,
  pub scroll_margin: String,
  pub thresholds: Vec<f64>,
  pub delay: i32,
  pub track_visibility: bool,
  pub targets: Vec<v8::Global<v8::Value>>,
}

pub struct ResizeData {
  pub callback: v8::Global<v8::Value>,
  pub targets: Vec<v8::Global<v8::Value>>,
}

fn rect<'s>(scope: &mut v8::PinScope<'s, '_>) -> v8::Local<'s, v8::Value> {
  let object = v8::Object::new(scope);
  for name in ["x", "y", "width", "height", "top", "right", "bottom", "left"] {
    let key = v8_str(scope, name);
    let zero = v8::Number::new(scope, 0.0);
    object.set(scope, key.into(), zero.into());
  }
  object.into()
}

fn size_list<'s>(scope: &mut v8::PinScope<'s, '_>) -> v8::Local<'s, v8::Value> {
  let size = v8::Object::new(scope);
  let inline = v8_str(scope, "inlineSize");
  let block = v8_str(scope, "blockSize");
  let zero = v8::Number::new(scope, 0.0);
  size.set(scope, inline.into(), zero.into());
  size.set(scope, block.into(), zero.into());
  let list = v8::Array::new(scope, 1);
  list.set_index(scope, 0, size.into());
  list.into()
}

fn intersection_entry<'s>(scope: &mut v8::PinScope<'s, '_>, target: v8::Local<'s, v8::Value>, time: f64) -> v8::Local<'s, v8::Value> {
  let entry = v8::Object::new(scope);
  let set = |scope: &mut v8::PinScope<'s, '_>, name: &str, value: v8::Local<'s, v8::Value>| {
    let key = v8_str(scope, name);
    entry.set(scope, key.into(), value);
  };
  set(scope, "target", target);
  set(scope, "isIntersecting", v8::Boolean::new(scope, true).into());
  set(scope, "isVisible", v8::Boolean::new(scope, true).into());
  set(scope, "intersectionRatio", v8::Number::new(scope, 1.0).into());
  set(scope, "time", v8::Number::new(scope, time).into());
  let bounding = rect(scope);
  set(scope, "boundingClientRect", bounding);
  let intersection = rect(scope);
  set(scope, "intersectionRect", intersection);
  let root_bounds = rect(scope);
  set(scope, "rootBounds", root_bounds);
  entry.into()
}

fn resize_entry<'s>(scope: &mut v8::PinScope<'s, '_>, target: v8::Local<'s, v8::Value>) -> v8::Local<'s, v8::Value> {
  let entry = v8::Object::new(scope);
  let set = |scope: &mut v8::PinScope<'s, '_>, name: &str, value: v8::Local<'s, v8::Value>| {
    let key = v8_str(scope, name);
    entry.set(scope, key.into(), value);
  };
  set(scope, "target", target);
  let content = rect(scope);
  set(scope, "contentRect", content);
  let content_box = size_list(scope);
  set(scope, "contentBoxSize", content_box);
  let border_box = size_list(scope);
  set(scope, "borderBoxSize", border_box);
  let device_box = size_list(scope);
  set(scope, "devicePixelContentBoxSize", device_box);
  entry.into()
}

h!(intersection_constructor(scope, args, rv) {
  if args.length() == 0 {
    return Err(Throw::Type("Failed to construct 'IntersectionObserver': 1 argument required, but only 0 present.".into()));
  }
  let callback = args.get(0);
  if !callback.is_function() {
    return Err(Throw::Type("Failed to construct 'IntersectionObserver': parameter 1 is not of type 'Function'.".into()));
  }
  let options = args.get(1);
  let root_margin = dict_value(scope, options, "rootMargin").map(|value| value.to_rust_string_lossy(scope)).unwrap_or_else(|| "0px".into());
  let scroll_margin = dict_value(scope, options, "scrollMargin").map(|value| value.to_rust_string_lossy(scope)).unwrap_or_else(|| "0px".into());
  let thresholds = match dict_value(scope, options, "threshold") {
    Some(value) if value.is_array() => {
      let array = v8::Local::<v8::Array>::try_from(value).ok();
      array.map(|array| (0..array.length()).filter_map(|index| array.get_index(scope, index).and_then(|value| value.number_value(scope))).collect()).unwrap_or_else(|| vec![0.0])
    }
    Some(value) => value.number_value(scope).map(|number| vec![number]).unwrap_or_else(|| vec![0.0]),
    None => vec![0.0],
  };
  let delay = dict_f64(scope, options, "delay").unwrap_or(0.0) as i32;
  let track_visibility = dict_bool(scope, options, "trackVisibility").unwrap_or(false);
  let data = IntersectionData { callback: v8::Global::new(scope, callback), root_margin, scroll_margin, thresholds, delay, track_visibility, targets: Vec::new() };
  host::adopt_this(scope, args.this(), Backing::Data(Box::new(data)));
  Ok(())
});

h!(intersection_root(scope, args, rv) {
  host::this_data::<IntersectionData, _>(scope, args, |_| ())?;
  rv.set_null();
  Ok(())
});

h!(intersection_root_margin(scope, args, rv) {
  let value = host::this_data::<IntersectionData, _>(scope, args, |data| data.root_margin.clone())?;
  set_str(scope, rv, &value)
});

h!(intersection_scroll_margin(scope, args, rv) {
  let value = host::this_data::<IntersectionData, _>(scope, args, |data| data.scroll_margin.clone())?;
  set_str(scope, rv, &value)
});

h!(intersection_thresholds(scope, args, rv) {
  let values = host::this_data::<IntersectionData, _>(scope, args, |data| data.thresholds.clone())?;
  let items: Vec<v8::Local<v8::Value>> = values.iter().map(|value| v8::Number::new(scope, *value).into()).collect();
  let array = v8::Array::new_with_elements(scope, &items);
  rv.set(array.into());
  Ok(())
});

h!(intersection_delay(scope, args, rv) {
  let value = host::this_data::<IntersectionData, _>(scope, args, |data| data.delay)?;
  rv.set_int32(value);
  Ok(())
});

h!(intersection_track_visibility(scope, args, rv) {
  let value = host::this_data::<IntersectionData, _>(scope, args, |data| data.track_visibility)?;
  rv.set_bool(value);
  Ok(())
});

h!(intersection_observe(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  need(args, 1, "observe", "IntersectionObserver")?;
  let target = args.get(0);
  if !target.is_object() {
    return Err(Throw::Type("Failed to execute 'observe' on 'IntersectionObserver': parameter 1 is not of type 'Element'.".into()));
  }
  let stored = v8::Global::new(scope, target);
  host::data_mut::<IntersectionData, _>(id, |data| data.targets.push(stored));
  let realm = host::realm_of_context(scope);
  host::queue_task(realm, Box::new(move |scope| {
    let Some((callback, targets)) = host::data_mut::<IntersectionData, _>(id, |data| (v8::Global::clone(&data.callback), std::mem::take(&mut data.targets))) else { return };
    if targets.is_empty() {
      return;
    }
    let time = crate::impls::performance::now(realm);
    let items: Vec<v8::Local<v8::Value>> = targets.iter().map(|target| intersection_entry(scope, v8::Local::new(scope, target), time)).collect();
    let entries = v8::Array::new_with_elements(scope, &items);
    let this = crate::impls::events::obj_value(scope, id);
    let callback = v8::Local::new(scope, &callback);
    call_function(scope, callback, this, &[entries.into()], "intersection observer");
  }));
  Ok(())
});

h!(intersection_unobserve(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  need(args, 1, "unobserve", "IntersectionObserver")?;
  let target = args.get(0);
  host::data_mut::<IntersectionData, _>(id, |data| data.targets.retain(|stored| !stored.eq(&target)));
  Ok(())
});

h!(intersection_disconnect(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  host::data_mut::<IntersectionData, _>(id, |data| data.targets.clear());
  Ok(())
});

h!(intersection_take_records(scope, args, rv) {
  host::this_data::<IntersectionData, _>(scope, args, |_| ())?;
  let array = v8::Array::new(scope, 0);
  rv.set(array.into());
  Ok(())
});

h!(resize_constructor(scope, args, rv) {
  if args.length() == 0 {
    return Err(Throw::Type("Failed to construct 'ResizeObserver': 1 argument required, but only 0 present.".into()));
  }
  let callback = args.get(0);
  if !callback.is_function() {
    return Err(Throw::Type("Failed to construct 'ResizeObserver': parameter 1 is not of type 'Function'.".into()));
  }
  let data = ResizeData { callback: v8::Global::new(scope, callback), targets: Vec::new() };
  host::adopt_this(scope, args.this(), Backing::Data(Box::new(data)));
  Ok(())
});

h!(resize_observe(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  need(args, 1, "observe", "ResizeObserver")?;
  let target = args.get(0);
  if !target.is_object() {
    return Err(Throw::Type("Failed to execute 'observe' on 'ResizeObserver': parameter 1 is not of type 'Element'.".into()));
  }
  let stored = v8::Global::new(scope, target);
  host::data_mut::<ResizeData, _>(id, |data| data.targets.push(stored));
  let realm = host::realm_of_context(scope);
  host::queue_task(realm, Box::new(move |scope| {
    let Some((callback, targets)) = host::data_mut::<ResizeData, _>(id, |data| (v8::Global::clone(&data.callback), std::mem::take(&mut data.targets))) else { return };
    if targets.is_empty() {
      return;
    }
    let items: Vec<v8::Local<v8::Value>> = targets.iter().map(|target| resize_entry(scope, v8::Local::new(scope, target))).collect();
    let entries = v8::Array::new_with_elements(scope, &items);
    let this = crate::impls::events::obj_value(scope, id);
    let callback = v8::Local::new(scope, &callback);
    call_function(scope, callback, this, &[entries.into()], "resize observer");
  }));
  Ok(())
});

h!(resize_unobserve(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  need(args, 1, "unobserve", "ResizeObserver")?;
  let target = args.get(0);
  host::data_mut::<ResizeData, _>(id, |data| data.targets.retain(|stored| !stored.eq(&target)));
  Ok(())
});

h!(resize_disconnect(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  host::data_mut::<ResizeData, _>(id, |data| data.targets.clear());
  Ok(())
});

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  vec![
    ("IntersectionObserver", "constructor", Construct, intersection_constructor),
    ("IntersectionObserver", "root", Get, intersection_root),
    ("IntersectionObserver", "rootMargin", Get, intersection_root_margin),
    ("IntersectionObserver", "scrollMargin", Get, intersection_scroll_margin),
    ("IntersectionObserver", "thresholds", Get, intersection_thresholds),
    ("IntersectionObserver", "delay", Get, intersection_delay),
    ("IntersectionObserver", "trackVisibility", Get, intersection_track_visibility),
    ("IntersectionObserver", "observe", Method, intersection_observe),
    ("IntersectionObserver", "unobserve", Method, intersection_unobserve),
    ("IntersectionObserver", "disconnect", Method, intersection_disconnect),
    ("IntersectionObserver", "takeRecords", Method, intersection_take_records),
    ("ResizeObserver", "constructor", Construct, resize_constructor),
    ("ResizeObserver", "observe", Method, resize_observe),
    ("ResizeObserver", "unobserve", Method, resize_unobserve),
    ("ResizeObserver", "disconnect", Method, resize_disconnect),
  ]
}
