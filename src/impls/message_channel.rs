use crate::bindings::{Kind, Throw};
use crate::dom::{ObjId, RealmId};
use crate::h;
use crate::host::{self, with, Backing, EventData};
use crate::impls::Entry;

pub struct PortData {
  pub peer: Option<ObjId>,
  pub closed: bool,
  pub started: bool,
}

pub struct ChannelData {
  pub port1: ObjId,
  pub port2: ObjId,
}

fn new_port<'s>(scope: &mut v8::PinScope<'s, '_>, realm: RealmId) -> (ObjId, v8::Local<'s, v8::Object>) {
  let id = host::add_object(Backing::Data(Box::new(PortData { peer: None, closed: false, started: false })), realm);
  let object = host::create_wrapper(scope, id, "MessagePort");
  (id, object)
}

h!(channel_constructor(scope, args, rv) {
  let realm = host::realm_of_context(scope);
  let (port1, _) = new_port(scope, realm);
  let (port2, _) = new_port(scope, realm);
  host::data_mut::<PortData, _>(port1, |data| data.peer = Some(port2));
  host::data_mut::<PortData, _>(port2, |data| data.peer = Some(port1));
  host::adopt_this(scope, args.this(), Backing::Data(Box::new(ChannelData { port1, port2 })));
  Ok(())
});

h!(channel_port1(scope, args, rv) {
  let port = host::this_data::<ChannelData, _>(scope, args, |data| data.port1)?;
  let object = host::create_wrapper(scope, port, "MessagePort");
  rv.set(object.into());
  Ok(())
});

h!(channel_port2(scope, args, rv) {
  let port = host::this_data::<ChannelData, _>(scope, args, |data| data.port2)?;
  let object = host::create_wrapper(scope, port, "MessagePort");
  rv.set(object.into());
  Ok(())
});

h!(port_post_message(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  let (peer, closed) = host::data_ref::<PortData, _>(id, |data| (data.peer, data.closed)).ok_or(Throw::Type("Illegal invocation".into()))?;
  if closed {
    return Err(Throw::Dom("InvalidStateError", "Failed to execute 'postMessage' on 'MessagePort': The port is closed.".into()));
  }
  let Some(peer) = peer else { return Ok(()) };
  let realm = with(|host| host.objects[peer as usize].realm);
  let copy = crate::impls::frames::clone_value(scope, args.get(0), realm)?;
  let copy = v8::Global::new(scope, copy);
  host::queue_task(realm, Box::new(move |scope| {
    if host::data_ref::<PortData, _>(peer, |data| data.closed).unwrap_or(true) {
      return;
    }
    let stamp = crate::impls::performance::now(realm);
    let mut event = EventData::new("message", false, false, true, stamp);
    event.data = Some(copy);
    let (event_id, _) = crate::impls::events::create_event(scope, realm, "MessageEvent", event);
    crate::impls::events::dispatch(scope, peer, event_id);
  }));
  Ok(())
});

h!(port_start(scope, args, rv) {
  host::this_data::<PortData, _>(scope, args, |data| data.started = true)?;
  Ok(())
});

h!(port_close(scope, args, rv) {
  host::this_data::<PortData, _>(scope, args, |data| data.closed = true)?;
  Ok(())
});

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  vec![
    ("MessageChannel", "constructor", Construct, channel_constructor),
    ("MessageChannel", "port1", Get, channel_port1),
    ("MessageChannel", "port2", Get, channel_port2),
    ("MessagePort", "postMessage", Method, port_post_message),
    ("MessagePort", "start", Method, port_start),
    ("MessagePort", "close", Method, port_close),
  ]
}
