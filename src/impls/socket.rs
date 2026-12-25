use super::util::*;
use crate::bindings::{Kind, Throw};
use crate::dom::{ObjId, RealmId};
use crate::h;
use crate::host::{self, with, Backing, EventData};
use crate::impls::Entry;

const FAILURE_DELAY: f64 = 35.0;

pub struct SocketData {
  url: String,
  ready_state: u16,
  buffered: f64,
  binary_type: &'static str,
  timer: Option<u32>,
}

fn illegal() -> Throw {
  Throw::Type("Illegal invocation".into())
}

fn valid_protocol(protocol: &str) -> bool {
  !protocol.is_empty() && protocol.chars().all(|character| character.is_ascii() && ('\u{21}'..='\u{7e}').contains(&character) && !"()<>@,;:\\\"/[]?={}".contains(character))
}

fn socket_realm(id: ObjId) -> RealmId {
  with(|host| host.objects[id as usize].realm)
}

fn fire_close<'s>(scope: &mut v8::PinScope<'s, '_>, target: ObjId, code: u16) {
  let realm = socket_realm(target);
  let stamp = crate::impls::performance::now(realm);
  let mut data = EventData::new("close", false, false, true, stamp);
  let code_value: v8::Local<v8::Value> = v8::Integer::new_from_unsigned(scope, code as u32).into();
  let reason: v8::Local<v8::Value> = crate::bindings::v8_str(scope, "").into();
  let clean: v8::Local<v8::Value> = v8::Boolean::new(scope, false).into();
  data.extra.insert("code".into(), v8::Global::new(scope, code_value));
  data.extra.insert("reason".into(), v8::Global::new(scope, reason));
  data.extra.insert("wasClean".into(), v8::Global::new(scope, clean));
  let (event, _) = crate::impls::events::create_event(scope, realm, "CloseEvent", data);
  crate::impls::events::dispatch(scope, target, event);
}

fn schedule_failure<'s>(scope: &mut v8::PinScope<'s, '_>, target: ObjId, delay: f64) {
  let realm = socket_realm(target);
  let timer = crate::impls::device::schedule(
    scope,
    realm,
    delay,
    Box::new(move |scope| {
      let pending = host::data_mut::<SocketData, _>(target, |socket| {
        socket.timer = None;
        if socket.ready_state == 3 {
          return false;
        }
        socket.ready_state = 3;
        true
      });
      if pending != Some(true) {
        return;
      }
      crate::impls::events::fire(scope, target, "error", false, false);
      fire_close(scope, target, 1006);
    }),
  );
  host::data_mut::<SocketData, _>(target, |socket| socket.timer = Some(timer));
}

h!(socket_constructor(scope, args, rv) {
  need(args, 1, "", "WebSocket").map_err(|_| Throw::Type("Failed to construct 'WebSocket': 1 argument required, but only 0 present.".into()))?;
  let input = arg_string(scope, args, 0)?;
  let realm = host::realm_of_context(scope);
  let base = with(|host| host.realms[realm as usize].url.clone());
  let base = url::Url::parse(&base).ok();
  let mut parsed = url::Url::options().base_url(base.as_ref()).parse(&input).map_err(|_| Throw::Dom("SyntaxError", format!("Failed to construct 'WebSocket': The URL '{input}' is invalid.")))?;
  let replacement = match parsed.scheme() {
    "http" => Some("ws"),
    "https" => Some("wss"),
    "ws" | "wss" => None,
    other => return Err(Throw::Dom("SyntaxError", format!("Failed to construct 'WebSocket': The URL's scheme must be either 'http', 'https', 'ws', or 'wss'. '{other}' is not allowed."))),
  };
  if let Some(scheme) = replacement {
    let _ = parsed.set_scheme(scheme);
  }
  if let Some(fragment) = parsed.fragment() {
    return Err(Throw::Dom("SyntaxError", format!("Failed to construct 'WebSocket': The URL contains a fragment identifier ('{fragment}'). Fragment identifiers are not allowed in WebSocket URLs.")));
  }
  if args.length() > 1 && !args.get(1).is_undefined() {
    let value = args.get(1);
    let protocols = if value.is_object() && !value.is_string() {
      let items = sequence_items(scope, value, "Failed to construct 'WebSocket': The provided value cannot be converted to a sequence.")?;
      let mut out = Vec::with_capacity(items.len());
      for item in items {
        out.push(host::to_string(scope, item)?);
      }
      out
    } else {
      vec![host::to_string(scope, value)?]
    };
    for (index, protocol) in protocols.iter().enumerate() {
      if !valid_protocol(protocol) {
        return Err(Throw::Dom("SyntaxError", format!("Failed to construct 'WebSocket': The subprotocol '{protocol}' is invalid.")));
      }
      if protocols[..index].contains(protocol) {
        return Err(Throw::Dom("SyntaxError", format!("Failed to construct 'WebSocket': The subprotocol '{protocol}' is duplicated.")));
      }
    }
  }
  host::log(format!("websocket {parsed}"));
  let data = SocketData { url: parsed.to_string(), ready_state: 0, buffered: 0.0, binary_type: "blob", timer: None };
  let id = host::adopt_this(scope, args.this(), Backing::Data(Box::new(data)));
  schedule_failure(scope, id, FAILURE_DELAY);
  Ok(())
});

h!(socket_url(scope, args, rv) {
  let url = host::this_data::<SocketData, _>(scope, args, |socket| socket.url.clone())?;
  set_str(scope, rv, &url)
});

h!(socket_ready_state(scope, args, rv) {
  let state = host::this_data::<SocketData, _>(scope, args, |socket| socket.ready_state)?;
  rv.set_uint32(state as u32);
  Ok(())
});

h!(socket_buffered_amount(scope, args, rv) {
  let buffered = host::this_data::<SocketData, _>(scope, args, |socket| socket.buffered)?;
  rv.set_double(buffered);
  Ok(())
});

h!(socket_empty(scope, args, rv) {
  host::this_data::<SocketData, _>(scope, args, |_| ())?;
  set_str(scope, rv, "")
});

h!(socket_binary_type(scope, args, rv) {
  let kind = host::this_data::<SocketData, _>(scope, args, |socket| socket.binary_type)?;
  set_str(scope, rv, kind)
});

h!(socket_set_binary_type(scope, args, rv) {
  host::this_data::<SocketData, _>(scope, args, |_| ())?;
  let value = arg_string(scope, args, 0)?;
  let kind = match value.as_str() {
    "blob" => "blob",
    "arraybuffer" => "arraybuffer",
    _ => return Ok(()),
  };
  host::this_data::<SocketData, _>(scope, args, |socket| socket.binary_type = kind)?;
  Ok(())
});

h!(socket_send(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  let state = host::data_ref::<SocketData, _>(id, |socket| socket.ready_state).ok_or_else(illegal)?;
  need(args, 1, "send", "WebSocket")?;
  if state == 0 {
    return Err(Throw::Dom("InvalidStateError", "Failed to execute 'send' on 'WebSocket': Still in CONNECTING state.".into()));
  }
  let value = args.get(0);
  let size = match crate::impls::device::buffer_source(value) {
    Some(bytes) => bytes.len(),
    None => {
      let blob_size = value.to_object(scope).and_then(|object| host::obj_id(scope, object)).and_then(|id| host::data_ref::<crate::impls::misc::BlobData, _>(id, |blob| blob.bytes.len()));
      match blob_size {
        Some(size) => size,
        None => host::to_string(scope, value)?.len(),
      }
    }
  };
  host::data_mut::<SocketData, _>(id, |socket| socket.buffered += size as f64);
  Ok(())
});

h!(socket_close(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  let (state, timer) = host::data_ref::<SocketData, _>(id, |socket| (socket.ready_state, socket.timer)).ok_or_else(illegal)?;
  if args.length() > 0 && !args.get(0).is_undefined() {
    let code = args.get(0).number_value(scope).ok_or(Throw::Pending)?;
    let code = if code.is_finite() { code.trunc().rem_euclid(65536.0) as u32 } else { 0 };
    if code != 1000 && !(3000..=4999).contains(&code) {
      return Err(Throw::Dom("InvalidAccessError", format!("Failed to execute 'close' on 'WebSocket': The close code must be either 1000, or between 3000 and 4999. {code} is neither.")));
    }
  }
  if args.length() > 1 && !args.get(1).is_undefined() {
    let reason = arg_string(scope, args, 1)?;
    if reason.len() > 123 {
      return Err(Throw::Dom("SyntaxError", "Failed to execute 'close' on 'WebSocket': The close reason must not be greater than 123 UTF-8 bytes.".into()));
    }
  }
  if state >= 2 {
    return Ok(());
  }
  if let Some(timer) = timer {
    crate::impls::device::cancel(timer);
  }
  host::data_mut::<SocketData, _>(id, |socket| {
    socket.ready_state = 2;
    socket.timer = None;
  });
  schedule_failure(scope, id, 0.0);
  Ok(())
});

fn close_extra<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, name: &str) -> Result<Option<v8::Local<'s, v8::Value>>, Throw> {
  let id = host::this_obj(scope, args)?;
  let global = crate::impls::events::event_data(id, |data| data.extra.get(name).map(v8::Global::clone)).ok_or_else(illegal)?;
  Ok(global.map(|global| v8::Local::new(scope, &global)))
}

h!(close_code(scope, args, rv) {
  let value = close_extra(scope, args, "code")?;
  let code = match value {
    Some(value) => value.uint32_value(scope).unwrap_or(0) & 0xffff,
    None => 0,
  };
  rv.set_uint32(code);
  Ok(())
});

h!(close_reason(scope, args, rv) {
  let value = close_extra(scope, args, "reason")?;
  let reason = match value {
    Some(value) => host::to_string(scope, value)?,
    None => String::new(),
  };
  set_str(scope, rv, &reason)
});

h!(close_was_clean(scope, args, rv) {
  let value = close_extra(scope, args, "wasClean")?;
  let clean = value.map(|value| value.boolean_value(scope)).unwrap_or(false);
  rv.set_bool(clean);
  Ok(())
});

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  vec![
    ("WebSocket", "constructor", Construct, socket_constructor),
    ("WebSocket", "url", Get, socket_url),
    ("WebSocket", "readyState", Get, socket_ready_state),
    ("WebSocket", "bufferedAmount", Get, socket_buffered_amount),
    ("WebSocket", "protocol", Get, socket_empty),
    ("WebSocket", "extensions", Get, socket_empty),
    ("WebSocket", "binaryType", Get, socket_binary_type),
    ("WebSocket", "binaryType", Set, socket_set_binary_type),
    ("WebSocket", "send", Method, socket_send),
    ("WebSocket", "close", Method, socket_close),
    ("CloseEvent", "code", Get, close_code),
    ("CloseEvent", "reason", Get, close_reason),
    ("CloseEvent", "wasClean", Get, close_was_clean),
  ]
}
