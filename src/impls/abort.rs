use crate::bindings::{Kind, Throw};
use crate::dom::ObjId;
use crate::h;
use crate::host::{self, with, Backing, EventData};
use crate::impls::Entry;

pub struct SignalData {
  pub aborted: bool,
  pub reason: Option<v8::Global<v8::Value>>,
}

pub struct ControllerData {
  pub signal: ObjId,
}

fn new_signal<'s>(scope: &mut v8::PinScope<'s, '_>) -> (ObjId, v8::Local<'s, v8::Object>) {
  let realm = host::realm_of_context(scope);
  let id = host::add_object(Backing::Data(Box::new(SignalData { aborted: false, reason: None })), realm);
  let object = host::create_wrapper(scope, id, "AbortSignal");
  (id, object)
}

fn abort_signal<'s>(scope: &mut v8::PinScope<'s, '_>, signal: ObjId, reason: Option<v8::Local<'s, v8::Value>>) {
  if host::data_ref::<SignalData, _>(signal, |data| data.aborted).unwrap_or(true) {
    return;
  }
  let stored = reason.map(|value| v8::Global::new(scope, value));
  host::data_mut::<SignalData, _>(signal, |data| {
    data.aborted = true;
    data.reason = stored;
  });
  let realm = with(|host| host.objects[signal as usize].realm);
  let stamp = crate::impls::performance::now(realm);
  let (event, _) = crate::impls::events::create_event(scope, realm, "Event", EventData::new("abort", false, false, true, stamp));
  crate::impls::events::dispatch(scope, signal, event);
}

h!(controller_constructor(scope, args, rv) {
  let (signal, _) = new_signal(scope);
  host::adopt_this(scope, args.this(), Backing::Data(Box::new(ControllerData { signal })));
  Ok(())
});

h!(controller_signal(scope, args, rv) {
  let signal = host::this_data::<ControllerData, _>(scope, args, |data| data.signal)?;
  let object = host::create_wrapper(scope, signal, "AbortSignal");
  rv.set(object.into());
  Ok(())
});

h!(controller_abort(scope, args, rv) {
  let signal = host::this_data::<ControllerData, _>(scope, args, |data| data.signal)?;
  let reason = (args.length() > 0 && !args.get(0).is_undefined()).then(|| args.get(0));
  abort_signal(scope, signal, reason);
  Ok(())
});

h!(signal_aborted(scope, args, rv) {
  let aborted = host::this_data::<SignalData, _>(scope, args, |data| data.aborted)?;
  rv.set_bool(aborted);
  Ok(())
});

h!(signal_reason(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  let (aborted, reason) = host::data_ref::<SignalData, _>(id, |data| (data.aborted, data.reason.clone())).ok_or(Throw::Type("Illegal invocation".into()))?;
  if !aborted {
    return Ok(());
  }
  match reason {
    Some(value) => rv.set(v8::Local::new(scope, value)),
    None => {
      let error = abort_error(scope);
      rv.set(error);
    }
  }
  Ok(())
});

h!(signal_throw_if_aborted(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  let (aborted, reason) = host::data_ref::<SignalData, _>(id, |data| (data.aborted, data.reason.clone())).ok_or(Throw::Type("Illegal invocation".into()))?;
  if !aborted {
    return Ok(());
  }
  let _ = reason;
  Err(Throw::Dom("AbortError", "signal is aborted without reason".into()))
});

fn abort_error<'s>(scope: &mut v8::PinScope<'s, '_>) -> v8::Local<'s, v8::Value> {
  crate::impls::dom_exception(scope, "AbortError", "signal is aborted without reason")
}

h!(signal_abort_static(scope, args, rv) {
  let (signal, object) = new_signal(scope);
  let reason = (args.length() > 0 && !args.get(0).is_undefined()).then(|| args.get(0));
  let stored = reason.map(|value| v8::Global::new(scope, value));
  host::data_mut::<SignalData, _>(signal, |data| {
    data.aborted = true;
    data.reason = stored;
  });
  rv.set(object.into());
  Ok(())
});

h!(signal_timeout_static(scope, args, rv) {
  let _ = args.get(0).number_value(scope);
  let (_, object) = new_signal(scope);
  rv.set(object.into());
  Ok(())
});

h!(signal_any_static(scope, args, rv) {
  let (_, object) = new_signal(scope);
  rv.set(object.into());
  Ok(())
});

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  vec![
    ("AbortController", "constructor", Construct, controller_constructor),
    ("AbortController", "signal", Get, controller_signal),
    ("AbortController", "abort", Method, controller_abort),
    ("AbortSignal", "aborted", Get, signal_aborted),
    ("AbortSignal", "reason", Get, signal_reason),
    ("AbortSignal", "throwIfAborted", Method, signal_throw_if_aborted),
    ("AbortSignal", "abort", StaticMethod, signal_abort_static),
    ("AbortSignal", "timeout", StaticMethod, signal_timeout_static),
    ("AbortSignal", "any", StaticMethod, signal_any_static),
  ]
}
