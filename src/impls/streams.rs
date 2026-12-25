use super::util::*;
use crate::bindings::{Kind, Throw};
use crate::dom::{ObjId, RealmId};
use crate::h;
use crate::host::{self, Backing};
use crate::impls::Entry;
use std::collections::VecDeque;

pub struct StreamData {
  queue: VecDeque<v8::Global<v8::Value>>,
  closed: bool,
  error: Option<v8::Global<v8::Value>>,
  reader: Option<ObjId>,
  pending: VecDeque<v8::Global<v8::PromiseResolver>>,
  pull: Option<v8::Global<v8::Value>>,
  source: Option<v8::Global<v8::Value>>,
  controller: Option<ObjId>,
}

pub struct ControllerRef(ObjId);

pub struct ReaderRef {
  stream: Option<ObjId>,
}

fn illegal() -> Throw {
  Throw::Type("Illegal invocation".into())
}

fn read_result<'s>(scope: &mut v8::PinScope<'s, '_>, value: Option<v8::Local<'s, v8::Value>>) -> v8::Local<'s, v8::Value> {
  let result = v8::Object::new(scope);
  let item = value.unwrap_or_else(|| v8::undefined(scope).into());
  set_prop(scope, result, "value", item);
  let done = v8::Boolean::new(scope, value.is_none()).into();
  set_prop(scope, result, "done", done);
  result.into()
}

fn new_stream(realm: RealmId) -> ObjId {
  let data = StreamData { queue: VecDeque::new(), closed: false, error: None, reader: None, pending: VecDeque::new(), pull: None, source: None, controller: None };
  host::add_object(Backing::Data(Box::new(data)), realm)
}

fn controller_for<'s>(scope: &mut v8::PinScope<'s, '_>, stream: ObjId, realm: RealmId) -> v8::Local<'s, v8::Object> {
  let controller = host::add_object(Backing::Data(Box::new(ControllerRef(stream))), realm);
  host::data_mut::<StreamData, _>(stream, |data| data.controller = Some(controller));
  host::create_wrapper(scope, controller, "ReadableStreamDefaultController")
}

fn settle_pending<'s>(scope: &mut v8::PinScope<'s, '_>, stream: ObjId) {
  loop {
    let step = host::data_mut::<StreamData, _>(stream, |data| {
      if data.pending.is_empty() {
        return None;
      }
      if let Some(chunk) = data.queue.pop_front() {
        return data.pending.pop_front().map(|resolver| (resolver, Some(chunk), None));
      }
      if let Some(error) = data.error.as_ref().map(v8::Global::clone) {
        return data.pending.pop_front().map(|resolver| (resolver, None, Some(error)));
      }
      if data.closed {
        return data.pending.pop_front().map(|resolver| (resolver, None, None));
      }
      None
    });
    let Some(Some((resolver, chunk, error))) = step else { return };
    let resolver = v8::Local::new(scope, &resolver);
    if let Some(error) = error {
      let error = v8::Local::new(scope, &error);
      resolver.reject(scope, error);
      continue;
    }
    let chunk = chunk.map(|chunk| v8::Local::new(scope, &chunk));
    let result = read_result(scope, chunk);
    resolver.resolve(scope, result);
  }
}

fn call_pull<'s>(scope: &mut v8::PinScope<'s, '_>, stream: ObjId) {
  let pull = host::data_ref::<StreamData, _>(stream, |data| {
    if data.closed || data.error.is_some() || !data.queue.is_empty() {
      return None;
    }
    Some((data.pull.as_ref().map(v8::Global::clone)?, data.source.as_ref().map(v8::Global::clone)?, data.controller?))
  });
  let Some(Some((pull, source, controller))) = pull else { return };
  let pull = v8::Local::new(scope, &pull);
  let source = v8::Local::new(scope, &source);
  let controller = crate::impls::device::obj_value(scope, controller);
  call_function(scope, pull, source, &[controller], "ReadableStream pull");
}

pub fn stream_from_bytes<'s>(scope: &mut v8::PinScope<'s, '_>, realm: RealmId, bytes: &[u8]) -> ObjId {
  let stream = new_stream(realm);
  if !bytes.is_empty() {
    let buffer = crate::impls::frames::new_array_buffer(scope, bytes);
    if let Some(chunk) = v8::Uint8Array::new(scope, buffer, 0, bytes.len()) {
      let chunk: v8::Local<v8::Value> = chunk.into();
      let chunk = v8::Global::new(scope, chunk);
      host::data_mut::<StreamData, _>(stream, |data| data.queue.push_back(chunk));
    }
  }
  host::data_mut::<StreamData, _>(stream, |data| data.closed = true);
  stream
}

pub fn is_locked(stream: ObjId) -> bool {
  host::data_ref::<StreamData, _>(stream, |data| data.reader.is_some()).unwrap_or(false)
}

h!(stream_constructor(scope, args, rv) {
  let realm = host::realm_of_context(scope);
  let source = args.get(0);
  let data = StreamData { queue: VecDeque::new(), closed: false, error: None, reader: None, pending: VecDeque::new(), pull: None, source: None, controller: None };
  let stream = host::adopt_this(scope, args.this(), Backing::Data(Box::new(data)));
  if source.is_null_or_undefined() {
    return Ok(());
  }
  let source_object = source.to_object(scope).ok_or_else(|| Throw::Type("Failed to construct 'ReadableStream': The provided value is not of type 'UnderlyingSource'.".into()))?;
  let start = get_prop(scope, source_object, "start").filter(|value| value.is_function());
  let pull = get_prop(scope, source_object, "pull").filter(|value| value.is_function());
  let controller = controller_for(scope, stream, realm);
  let source_global = v8::Global::new(scope, source);
  let pull_global = pull.map(|pull| v8::Global::new(scope, pull));
  host::data_mut::<StreamData, _>(stream, |data| {
    data.source = Some(source_global);
    data.pull = pull_global;
  });
  if let Some(start) = start {
    call_function(scope, start, source, &[controller.into()], "ReadableStream start").ok_or(Throw::Pending)?;
  }
  Ok(())
});

h!(stream_locked(scope, args, rv) {
  let locked = host::this_data::<StreamData, _>(scope, args, |data| data.reader.is_some())?;
  rv.set_bool(locked);
  Ok(())
});

fn acquire_reader<'s>(scope: &mut v8::PinScope<'s, '_>, stream: ObjId, method: &str) -> Result<ObjId, Throw> {
  if is_locked(stream) {
    return Err(Throw::Type(format!("Failed to execute '{method}' on 'ReadableStream': ReadableStreamDefaultReader constructor can only accept readable streams that are not yet locked to a reader")));
  }
  let realm = host::with(|host| host.objects[stream as usize].realm);
  let reader = host::add_object(Backing::Data(Box::new(ReaderRef { stream: Some(stream) })), realm);
  host::data_mut::<StreamData, _>(stream, |data| data.reader = Some(reader));
  let _ = scope;
  Ok(reader)
}

h!(stream_get_reader(scope, args, rv) {
  let stream = host::this_obj(scope, args)?;
  host::data_ref::<StreamData, _>(stream, |_| ()).ok_or_else(illegal)?;
  let mode = dict_string(scope, args.get(0), "mode");
  if let Some(mode) = mode {
    if mode != "byob" {
      return Err(Throw::Type(format!("Failed to execute 'getReader' on 'ReadableStream': Failed to read the 'mode' property from 'ReadableStreamGetReaderOptions': The provided value '{mode}' is not a valid enum value of type ReadableStreamReaderMode.")));
    }
  }
  let reader = acquire_reader(scope, stream, "getReader")?;
  rv.set(host::create_wrapper(scope, reader, "ReadableStreamDefaultReader").into());
  Ok(())
});

h!(stream_cancel(scope, args, rv) {
  let stream = host::this_obj(scope, args)?;
  host::data_ref::<StreamData, _>(stream, |_| ()).ok_or_else(illegal)?;
  if is_locked(stream) {
    return crate::impls::device::reject_type(scope, rv, "Failed to execute 'cancel' on 'ReadableStream': Cannot cancel a locked stream");
  }
  host::data_mut::<StreamData, _>(stream, |data| {
    data.queue.clear();
    data.closed = true;
  });
  crate::impls::device::resolve_undefined(scope, rv)
});

h!(reader_constructor(scope, args, rv) {
  need(args, 1, "", "ReadableStreamDefaultReader").map_err(|_| Throw::Type("Failed to construct 'ReadableStreamDefaultReader': 1 argument required, but only 0 present.".into()))?;
  let stream = args.get(0).to_object(scope).and_then(|object| host::obj_id(scope, object)).filter(|id| host::data_ref::<StreamData, _>(*id, |_| ()).is_some());
  let Some(stream) = stream else {
    return Err(Throw::Type("Failed to construct 'ReadableStreamDefaultReader': parameter 1 is not of type 'ReadableStream'.".into()));
  };
  if is_locked(stream) {
    return Err(Throw::Type("Failed to construct 'ReadableStreamDefaultReader': ReadableStreamDefaultReader constructor can only accept readable streams that are not yet locked to a reader".into()));
  }
  let reader = host::adopt_this(scope, args.this(), Backing::Data(Box::new(ReaderRef { stream: Some(stream) })));
  host::data_mut::<StreamData, _>(stream, |data| data.reader = Some(reader));
  Ok(())
});

h!(reader_read(scope, args, rv) {
  let stream = host::this_data::<ReaderRef, _>(scope, args, |reader| reader.stream)?;
  let Some(stream) = stream else {
    return crate::impls::device::reject_type(scope, rv, "Failed to execute 'read' on 'ReadableStreamDefaultReader': This readable stream reader has been released and cannot be used to read from its previous owner stream");
  };
  let resolver = v8::PromiseResolver::new(scope).ok_or(Throw::Pending)?;
  let promise = resolver.get_promise(scope);
  let global = v8::Global::new(scope, resolver);
  host::data_mut::<StreamData, _>(stream, |data| data.pending.push_back(global));
  call_pull(scope, stream);
  settle_pending(scope, stream);
  rv.set(promise.into());
  Ok(())
});

h!(reader_release(scope, args, rv) {
  let stream = host::this_data::<ReaderRef, _>(scope, args, |reader| reader.stream.take())?;
  if let Some(stream) = stream {
    host::data_mut::<StreamData, _>(stream, |data| data.reader = None);
  }
  Ok(())
});

h!(reader_cancel(scope, args, rv) {
  let stream = host::this_data::<ReaderRef, _>(scope, args, |reader| reader.stream)?;
  if let Some(stream) = stream {
    host::data_mut::<StreamData, _>(stream, |data| {
      data.queue.clear();
      data.closed = true;
    });
    settle_pending(scope, stream);
  }
  crate::impls::device::resolve_undefined(scope, rv)
});

h!(reader_closed(scope, args, rv) {
  host::this_data::<ReaderRef, _>(scope, args, |_| ())?;
  crate::impls::device::resolve_undefined(scope, rv)
});

fn this_controller<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>) -> Result<ObjId, Throw> {
  host::this_data::<ControllerRef, _>(scope, args, |controller| controller.0)
}

h!(controller_enqueue(scope, args, rv) {
  let stream = this_controller(scope, args)?;
  let closed = host::data_ref::<StreamData, _>(stream, |data| data.closed || data.error.is_some()).unwrap_or(true);
  if closed {
    return Err(Throw::Type("Failed to execute 'enqueue' on 'ReadableStreamDefaultController': Cannot enqueue a chunk into a closed readable stream".into()));
  }
  let chunk = v8::Global::new(scope, args.get(0));
  host::data_mut::<StreamData, _>(stream, |data| data.queue.push_back(chunk));
  settle_pending(scope, stream);
  Ok(())
});

h!(controller_close(scope, args, rv) {
  let stream = this_controller(scope, args)?;
  let closed = host::data_ref::<StreamData, _>(stream, |data| data.closed || data.error.is_some()).unwrap_or(true);
  if closed {
    return Err(Throw::Type("Failed to execute 'close' on 'ReadableStreamDefaultController': Cannot close a readable stream that has already been requested to be closed".into()));
  }
  host::data_mut::<StreamData, _>(stream, |data| data.closed = true);
  settle_pending(scope, stream);
  Ok(())
});

h!(controller_error(scope, args, rv) {
  let stream = this_controller(scope, args)?;
  let error = v8::Global::new(scope, args.get(0));
  host::data_mut::<StreamData, _>(stream, |data| {
    data.queue.clear();
    data.error = Some(error);
  });
  settle_pending(scope, stream);
  Ok(())
});

h!(controller_desired_size(scope, args, rv) {
  let stream = this_controller(scope, args)?;
  let state = host::data_ref::<StreamData, _>(stream, |data| (data.closed, data.error.is_some(), data.queue.len())).ok_or_else(illegal)?;
  match state {
    (_, true, _) => rv.set_null(),
    (true, _, _) => rv.set_int32(0),
    (_, _, length) => rv.set_double(1.0 - length as f64),
  }
  Ok(())
});

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  vec![
    ("ReadableStream", "constructor", Construct, stream_constructor),
    ("ReadableStream", "locked", Get, stream_locked),
    ("ReadableStream", "getReader", Method, stream_get_reader),
    ("ReadableStream", "cancel", Method, stream_cancel),
    ("ReadableStreamDefaultReader", "constructor", Construct, reader_constructor),
    ("ReadableStreamDefaultReader", "read", Method, reader_read),
    ("ReadableStreamDefaultReader", "releaseLock", Method, reader_release),
    ("ReadableStreamDefaultReader", "cancel", Method, reader_cancel),
    ("ReadableStreamDefaultReader", "closed", Get, reader_closed),
    ("ReadableStreamDefaultController", "enqueue", Method, controller_enqueue),
    ("ReadableStreamDefaultController", "close", Method, controller_close),
    ("ReadableStreamDefaultController", "error", Method, controller_error),
    ("ReadableStreamDefaultController", "desiredSize", Get, controller_desired_size),
  ]
}
