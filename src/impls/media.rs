use super::util::*;
use crate::bindings::{v8_str, Kind, Throw};
use crate::dom::NodeId;
use crate::h;
use crate::dom::ObjId;
use crate::host::{self, dom, with, Backing};
use crate::impls::Entry;
use crate::net::{self, Request};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
enum State {
  Unavailable,
  Loading,
  Complete(u32, u32),
  Broken,
}

thread_local! {
  static IMAGES: RefCell<HashMap<NodeId, (u64, State)>> = RefCell::new(HashMap::new());
  static GENERATION: RefCell<u64> = const { RefCell::new(0) };
}

pub fn image_size(bytes: &[u8]) -> Option<(u32, u32)> {
  let u32_be = |offset: usize| -> Option<u32> { Some(u32::from_be_bytes(bytes.get(offset..offset + 4)?.try_into().ok()?)) };
  let u16_le = |offset: usize| -> Option<u32> { Some(u16::from_le_bytes(bytes.get(offset..offset + 2)?.try_into().ok()?) as u32) };
  let u16_be = |offset: usize| -> Option<u32> { Some(u16::from_be_bytes(bytes.get(offset..offset + 2)?.try_into().ok()?) as u32) };
  let u32_le = |offset: usize| -> Option<u32> { Some(u32::from_le_bytes(bytes.get(offset..offset + 4)?.try_into().ok()?)) };
  if bytes.len() >= 24 && u32_be(0)? == 0x89504e47 && u32_be(12)? == 0x49484452 {
    return Some((u32_be(16)?, u32_be(20)?));
  }
  if bytes.len() >= 10 && bytes.starts_with(b"GIF") {
    return Some((u16_le(6)?, u16_le(8)?));
  }
  if bytes.len() >= 30 && u32_be(0)? == 0x52494646 && u32_be(8)? == 0x57454250 {
    let format = u32_be(12)?;
    if format == 0x56503858 {
      return Some((1 + (u32_le(24)? & 0xffffff), 1 + (u32_le(27)? & 0xffffff)));
    }
    if format == 0x56503820 {
      return Some((u16_le(26)? & 0x3fff, u16_le(28)? & 0x3fff));
    }
    if format == 0x5650384c {
      let packed = u32_le(21)?;
      return Some((1 + (packed & 0x3fff), 1 + ((packed >> 14) & 0x3fff)));
    }
  }
  if bytes.len() >= 4 && bytes[0] == 0xff && bytes[1] == 0xd8 {
    let mut offset = 2;
    while offset + 9 < bytes.len() && bytes[offset] == 0xff {
      let marker = bytes[offset + 1];
      let length = u16_be(offset + 2)? as usize;
      if (0xc0..=0xcf).contains(&marker) && marker != 0xc4 && marker != 0xc8 && marker != 0xcc {
        return Some((u16_be(offset + 7)?, u16_be(offset + 5)?));
      }
      offset += 2 + length;
    }
  }
  None
}

fn state(node: NodeId) -> State {
  IMAGES.with(|images| images.borrow().get(&node).map(|(_, state)| *state).unwrap_or(State::Unavailable))
}

pub fn image_src_changed<'s>(scope: &mut v8::PinScope<'s, '_>, node: NodeId) {
  let _ = scope;
  let (src, base) = dom(|dom| (dom.attr(node, "src").map(str::to_string), dom.doc_data(dom.node(node).doc).url.clone()));
  let generation = GENERATION.with(|generation| {
    let mut generation = generation.borrow_mut();
    *generation += 1;
    *generation
  });
  let Some(src) = src.filter(|src| !src.trim().is_empty()) else {
    IMAGES.with(|images| images.borrow_mut().insert(node, (generation, State::Unavailable)));
    return;
  };
  let Some(realm) = crate::impls::scripts::realm_of_node(node) else { return };
  let url = crate::impls::location::resolve_url(&base, src.trim());
  IMAGES.with(|images| images.borrow_mut().insert(node, (generation, State::Loading)));
  if let Some(data) = url.strip_prefix("data:") {
    let bytes = data.split_once(',').map(|(meta, payload)| if meta.ends_with(";base64") { crate::impls::window::base64_decode(payload).unwrap_or_default() } else { payload.as_bytes().to_vec() }).unwrap_or_default();
    finish(node, generation, image_size(&bytes));
    host::queue_task(realm, Box::new(move |scope| fire(scope, node, generation)));
    return;
  }
  let (label, referrer) = with(|host| (host.realms[realm as usize].label, host.realms[realm as usize].url.clone()));
  let request = Request { method: "GET".into(), url, headers: Vec::new(), body: None, context: label, kind: "image", referrer: Some(referrer) };
  crate::impls::scripts::delay_load(realm);
  net::send(
    request,
    Box::new(move |scope, response| {
      let size = response.ok().filter(|response| (200..300).contains(&response.status)).and_then(|response| image_size(&response.body));
      finish(node, generation, size);
      fire(scope, node, generation);
      crate::impls::scripts::release_load(scope, realm);
    }),
  );
}

fn finish(node: NodeId, generation: u64, size: Option<(u32, u32)>) {
  IMAGES.with(|images| {
    let mut images = images.borrow_mut();
    if images.get(&node).map(|(current, _)| *current) == Some(generation) {
      images.insert(node, (generation, size.map(|(width, height)| State::Complete(width, height)).unwrap_or(State::Broken)));
    }
  });
}

fn fire<'s>(scope: &mut v8::PinScope<'s, '_>, node: NodeId, generation: u64) {
  let fired = IMAGES.with(|images| images.borrow().get(&node).map(|(current, state)| (*current == generation, *state)));
  let Some((true, state)) = fired else { return };
  let key = (node, generation);
  let already = host::with(|host| {
    let entry = host.misc.entry("image-fired").or_insert_with(|| Box::new(Vec::<(NodeId, u64)>::new()));
    let list = entry.downcast_mut::<Vec<(NodeId, u64)>>().unwrap();
    if list.contains(&key) {
      true
    } else {
      list.push(key);
      false
    }
  });
  if already {
    return;
  }
  match state {
    State::Complete(..) => crate::impls::scripts::fire_element_event(scope, node, "load"),
    State::Broken => crate::impls::scripts::fire_element_event(scope, node, "error"),
    _ => {}
  }
}

h!(complete(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  rv.set_bool(!matches!(state(node), State::Loading));
  Ok(())
});

h!(natural_width(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  rv.set_uint32(match state(node) {
    State::Complete(width, _) => width,
    _ => 0,
  });
  Ok(())
});

h!(natural_height(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  rv.set_uint32(match state(node) {
    State::Complete(_, height) => height,
    _ => 0,
  });
  Ok(())
});

fn dimension(node: NodeId, attr: &str, natural: fn(State) -> u32) -> u32 {
  dom(|dom| dom.attr(node, attr).and_then(|value| value.trim().parse::<u32>().ok())).unwrap_or_else(|| natural(state(node)))
}

h!(image_width(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  rv.set_uint32(dimension(node, "width", |state| if let State::Complete(width, _) = state { width } else { 0 }));
  Ok(())
});

h!(image_height(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  rv.set_uint32(dimension(node, "height", |state| if let State::Complete(_, height) = state { height } else { 0 }));
  Ok(())
});

h!(set_image_width(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = arg_u32(scope, args, 0)?;
  crate::impls::node::set_attribute_now(scope, node, "width", &value.to_string());
  Ok(())
});

h!(set_image_height(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let value = arg_u32(scope, args, 0)?;
  crate::impls::node::set_attribute_now(scope, node, "height", &value.to_string());
  Ok(())
});

h!(current_src(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  let src = match state(node) {
    State::Complete(..) | State::Broken => dom(|dom| dom.attr(node, "src").map(|src| crate::impls::location::resolve_url(&dom.doc_data(dom.node(node).doc).url, src))).unwrap_or_default(),
    _ => String::new(),
  };
  set_str(scope, rv, &src)
});

h!(decode(scope, args, rv) {
  let resolver = v8::PromiseResolver::new(scope).unwrap();
  let undefined = v8::undefined(scope).into();
  resolver.resolve(scope, undefined);
  rv.set(resolver.get_promise(scope).into());
  Ok(())
});

fn playable_codec(container: &str, codec: &str) -> bool {
  let mp4_video = ["avc1.", "avc3.", "av01.", "vp09."].iter().any(|prefix| codec.starts_with(prefix));
  match container {
    "video/mp4" | "audio/mp4" | "audio/x-m4a" | "video/x-m4v" => mp4_video || matches!(codec, "mp4a.40.2" | "mp4a.40.5" | "mp4a.40.29" | "mp4a.69" | "mp4a.6b" | "opus" | "flac"),
    "video/webm" | "audio/webm" | "video/x-matroska" => matches!(codec, "vp8" | "vp9" | "vorbis" | "opus") || codec.starts_with("vp09.") || codec.starts_with("av01."),
    "audio/ogg" | "video/ogg" | "application/ogg" => matches!(codec, "opus" | "vorbis" | "flac"),
    "audio/mpeg" | "audio/mp3" => codec == "mp3",
    "audio/wav" | "audio/x-wav" => codec == "1",
    _ => false,
  }
}

fn playable(kind: &str) -> &'static str {
  let Some(parsed) = crate::impls::device::parse_media_type(kind) else { return "" };
  let container = parsed.container.as_str();
  let without_codecs = match container {
    "video/mp4" | "audio/mp4" | "video/webm" | "audio/webm" | "audio/ogg" | "video/ogg" | "application/ogg" | "audio/wav" | "audio/x-wav" | "audio/x-m4a" | "video/x-m4v" | "video/x-matroska" => "maybe",
    "audio/mpeg" | "audio/mp3" | "audio/flac" | "audio/aac" => "probably",
    _ => return "",
  };
  if parsed.codecs.is_empty() {
    return without_codecs;
  }
  if parsed.codecs.iter().all(|codec| playable_codec(container, codec)) { "probably" } else { "" }
}

h!(can_play_type(scope, args, rv) {
  let kind = arg_string(scope, args, 0)?;
  let this = args.this();
  let local_name = v8_str(scope, "localName");
  let element = this.get(scope, local_name.into()).map(|value| value.to_rust_string_lossy(scope)).unwrap_or_default();
  let recorded = crate::machine::value("canPlayType").and_then(|table| table.get(format!("{element}|{kind}").as_str())).and_then(|value| value.as_str());
  let answer = recorded.unwrap_or_else(|| playable(&kind));
  set_str(scope, rv, answer)
});

h!(video_dimension(scope, args, rv) {
  host::this_node(scope, args)?;
  rv.set_uint32(0);
  Ok(())
});

pub struct MediaStreamData {
  pub id: String,
  pub tracks: Vec<ObjId>,
}

thread_local! {
  static CONSTRAINTS: std::cell::RefCell<std::collections::HashMap<ObjId, v8::Global<v8::Object>>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

pub struct TrackData {
  pub id: String,
  pub kind: &'static str,
  pub canvas: Option<NodeId>,
  pub enabled: bool,
  pub ended: bool,
}

fn illegal() -> Throw {
  Throw::Type("Illegal invocation".into())
}

h!(capture_stream(scope, args, rv) {
  let node = host::this_node(scope, args)?;
  if args.length() > 0 && !args.get(0).is_undefined() {
    let rate = arg_f64(scope, args, 0)?;
    if !rate.is_finite() {
      return Err(Throw::Type("Failed to execute 'captureStream' on 'HTMLCanvasElement': The provided double value is non-finite.".into()));
    }
    if rate < 0.0 {
      return Err(Throw::Dom("NotSupportedError", "Failed to execute 'captureStream' on 'HTMLCanvasElement': Given frame rate is not supported.".into()));
    }
  }
  let realm = host::realm_of_context(scope);
  let track = host::add_object(Backing::Data(Box::new(TrackData { id: crate::impls::misc::random_uuid(), kind: "video", canvas: Some(node), enabled: true, ended: false })), realm);
  let stream = MediaStreamData { id: crate::impls::misc::random_uuid(), tracks: vec![track] };
  let object = host::wrap_new(scope, Backing::Data(Box::new(stream)), realm, "MediaStream");
  rv.set(object.into());
  Ok(())
});

fn track_value<'s>(scope: &mut v8::PinScope<'s, '_>, track: ObjId) -> v8::Local<'s, v8::Value> {
  if let Some(wrapper) = host::wrapper(scope, track) {
    return wrapper.into();
  }
  let canvas = host::data_ref::<TrackData, _>(track, |data| data.canvas.is_some()).unwrap_or(false);
  host::create_wrapper(scope, track, if canvas { "CanvasCaptureMediaStreamTrack" } else { "MediaStreamTrack" }).into()
}

fn stream_tracks(id: ObjId, kind: Option<&str>) -> Vec<ObjId> {
  let tracks = host::data_ref::<MediaStreamData, _>(id, |stream| stream.tracks.clone()).unwrap_or_default();
  tracks.into_iter().filter(|track| kind.is_none() || host::data_ref::<TrackData, _>(*track, |data| data.kind) == kind).collect()
}

h!(stream_constructor(scope, args, rv) {
  let mut tracks = Vec::new();
  if args.length() > 0 && !args.get(0).is_undefined() {
    let source = args.get(0);
    let source_id = source.to_object(scope).and_then(|object| host::obj_id(scope, object));
    if let Some(stream) = source_id.filter(|id| host::data_ref::<MediaStreamData, _>(*id, |_| ()).is_some()) {
      tracks = stream_tracks(stream, None);
    } else {
      let items = sequence_items(scope, source, "Failed to construct 'MediaStream': The provided value cannot be converted to a sequence.")?;
      for item in items {
        let track = item.to_object(scope).and_then(|object| host::obj_id(scope, object)).filter(|id| host::data_ref::<TrackData, _>(*id, |_| ()).is_some());
        let Some(track) = track else {
          return Err(Throw::Type("Failed to construct 'MediaStream': Failed to convert value to 'MediaStreamTrack'.".into()));
        };
        if !tracks.contains(&track) {
          tracks.push(track);
        }
      }
    }
  }
  host::adopt_this(scope, args.this(), Backing::Data(Box::new(MediaStreamData { id: crate::impls::misc::random_uuid(), tracks })));
  Ok(())
});

h!(stream_id(scope, args, rv) {
  let id = host::this_data::<MediaStreamData, _>(scope, args, |stream| stream.id.clone())?;
  set_str(scope, rv, &id)
});

h!(stream_active(scope, args, rv) {
  let tracks = host::this_data::<MediaStreamData, _>(scope, args, |stream| stream.tracks.clone())?;
  rv.set_bool(tracks.iter().any(|track| host::data_ref::<TrackData, _>(*track, |data| !data.ended).unwrap_or(false)));
  Ok(())
});

fn track_array<'s>(scope: &mut v8::PinScope<'s, '_>, tracks: Vec<ObjId>) -> v8::Local<'s, v8::Value> {
  let values: Vec<v8::Local<v8::Value>> = tracks.into_iter().map(|track| track_value(scope, track)).collect();
  v8::Array::new_with_elements(scope, &values).into()
}

h!(stream_get_tracks(scope, args, rv) {
  host::this_data::<MediaStreamData, _>(scope, args, |_| ())?;
  let id = host::this_obj(scope, args)?;
  let kind = match member_name(args).as_str() {
    "getVideoTracks" => Some("video"),
    "getAudioTracks" => Some("audio"),
    _ => None,
  };
  let tracks = stream_tracks(id, kind);
  let array = track_array(scope, tracks);
  rv.set(array);
  Ok(())
});

h!(stream_get_track_by_id(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  host::data_ref::<MediaStreamData, _>(id, |_| ()).ok_or_else(illegal)?;
  need(args, 1, "getTrackById", "MediaStream")?;
  let wanted = arg_string(scope, args, 0)?;
  let found = stream_tracks(id, None).into_iter().find(|track| host::data_ref::<TrackData, _>(*track, |data| data.id == wanted).unwrap_or(false));
  match found {
    Some(track) => rv.set(track_value(scope, track)),
    None => rv.set_null(),
  }
  Ok(())
});

h!(stream_add_track(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  host::data_ref::<MediaStreamData, _>(id, |_| ()).ok_or_else(illegal)?;
  need(args, 1, "addTrack", "MediaStream")?;
  let track = args.get(0).to_object(scope).and_then(|object| host::obj_id(scope, object)).filter(|track| host::data_ref::<TrackData, _>(*track, |_| ()).is_some());
  let Some(track) = track else {
    return Err(Throw::Type("Failed to execute 'addTrack' on 'MediaStream': parameter 1 is not of type 'MediaStreamTrack'.".into()));
  };
  host::data_mut::<MediaStreamData, _>(id, |stream| {
    if !stream.tracks.contains(&track) {
      stream.tracks.push(track);
    }
  });
  Ok(())
});

h!(stream_remove_track(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  host::data_ref::<MediaStreamData, _>(id, |_| ()).ok_or_else(illegal)?;
  need(args, 1, "removeTrack", "MediaStream")?;
  let track = args.get(0).to_object(scope).and_then(|object| host::obj_id(scope, object)).filter(|track| host::data_ref::<TrackData, _>(*track, |_| ()).is_some());
  let Some(track) = track else {
    return Err(Throw::Type("Failed to execute 'removeTrack' on 'MediaStream': parameter 1 is not of type 'MediaStreamTrack'.".into()));
  };
  host::data_mut::<MediaStreamData, _>(id, |stream| stream.tracks.retain(|existing| *existing != track));
  Ok(())
});

h!(stream_clone(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  host::data_ref::<MediaStreamData, _>(id, |_| ()).ok_or_else(illegal)?;
  let realm = host::realm_of_context(scope);
  let tracks: Vec<ObjId> = stream_tracks(id, None)
    .into_iter()
    .filter_map(|track| host::data_ref::<TrackData, _>(track, |data| TrackData { id: crate::impls::misc::random_uuid(), kind: data.kind, canvas: data.canvas, enabled: data.enabled, ended: data.ended }))
    .map(|data| host::add_object(Backing::Data(Box::new(data)), realm))
    .collect();
  let object = host::wrap_new(scope, Backing::Data(Box::new(MediaStreamData { id: crate::impls::misc::random_uuid(), tracks })), realm, "MediaStream");
  rv.set(object.into());
  Ok(())
});

h!(track_field(scope, args, rv) {
  let name = member_name(args);
  let (id, kind, enabled, ended, canvas) = host::this_data::<TrackData, _>(scope, args, |data| (data.id.clone(), data.kind, data.enabled, data.ended, data.canvas))?;
  match name.as_str() {
    "id" => return set_str(scope, rv, &id),
    "kind" => return set_str(scope, rv, kind),
    "label" | "contentHint" => return set_str(scope, rv, ""),
    "readyState" => return set_str(scope, rv, if ended { "ended" } else { "live" }),
    "enabled" => rv.set_bool(enabled),
    "muted" => rv.set_bool(false),
    "canvas" => return set_node(scope, rv, canvas),
    _ => rv.set_undefined(),
  }
  Ok(())
});

h!(track_set_enabled(scope, args, rv) {
  let enabled = arg_bool(scope, args, 0);
  host::this_data::<TrackData, _>(scope, args, |data| data.enabled = enabled)?;
  Ok(())
});

fn legacy_constraints<'s>(scope: &mut v8::PinScope<'s, '_>, source: v8::Local<'s, v8::Object>, target: v8::Local<'s, v8::Object>) {
  let Some(names) = source.get_own_property_names(scope, Default::default()) else { return };
  for index in 0..names.length() {
    let Some(key) = names.get_index(scope, index).map(|key| key.to_rust_string_lossy(scope)) else { continue };
    let Some(value) = get_prop(scope, source, &key).filter(|value| !value.is_undefined()) else { continue };
    let bound = ["min", "max"].into_iter().find(|bound| key.len() > 3 && key.starts_with(bound) && key.as_bytes()[3].is_ascii_uppercase());
    let Some(bound) = bound else {
      set_prop(scope, target, &key, value);
      continue;
    };
    let name = format!("{}{}", key[3..4].to_ascii_lowercase(), &key[4..]);
    let range = match get_prop(scope, target, &name).and_then(|existing| existing.to_object(scope).filter(|_| existing.is_object())) {
      Some(range) => range,
      None => {
        let range = v8::Object::new(scope);
        set_prop(scope, target, &name, range.into());
        range
      }
    };
    let number = v8::Number::new(scope, value.number_value(scope).unwrap_or(f64::NAN)).into();
    set_prop(scope, range, bound, number);
  }
}

h!(track_apply_constraints(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  let result = v8::Object::new(scope);
  let given = args.get(0);
  if let Some(source) = given.to_object(scope).filter(|_| given.is_object()) {
    let source = crate::dictionaries::snapshot_of(scope, source).unwrap_or(source);
    match get_prop(scope, source, "mandatory").and_then(|value| value.to_object(scope).filter(|_| value.is_object())) {
      Some(mandatory) => legacy_constraints(scope, mandatory, result),
      None => {
        if let Some(names) = source.get_own_property_names(scope, Default::default()) {
          for index in 0..names.length() {
            let Some(key) = names.get_index(scope, index).map(|key| key.to_rust_string_lossy(scope)) else { continue };
            if let Some(value) = get_prop(scope, source, &key).filter(|value| !value.is_undefined()) {
              set_prop(scope, result, &key, value);
            }
          }
        }
      }
    }
  }
  let stored = v8::Global::new(scope, result);
  CONSTRAINTS.with(|constraints| constraints.borrow_mut().insert(id, stored));
  crate::impls::device::resolve_with(scope, rv, v8::undefined(scope).into())
});

h!(track_get_constraints(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  let copy = v8::Object::new(scope);
  if let Some(stored) = CONSTRAINTS.with(|constraints| constraints.borrow().get(&id).cloned()) {
    let stored = v8::Local::new(scope, &stored);
    if let Some(names) = stored.get_own_property_names(scope, Default::default()) {
      for index in 0..names.length() {
        let Some(key) = names.get_index(scope, index).map(|key| key.to_rust_string_lossy(scope)) else { continue };
        if let Some(value) = get_prop(scope, stored, &key) {
          set_prop(scope, copy, &key, value);
        }
      }
    }
  }
  rv.set(copy.into());
  Ok(())
});

h!(track_stop(scope, args, rv) {
  host::this_data::<TrackData, _>(scope, args, |data| data.ended = true)?;
  Ok(())
});

h!(track_noop(scope, args, rv) {
  host::this_data::<TrackData, _>(scope, args, |_| ())?;
  Ok(())
});

h!(track_clone(scope, args, rv) {
  let data = host::this_data::<TrackData, _>(scope, args, |data| TrackData { id: crate::impls::misc::random_uuid(), kind: data.kind, canvas: data.canvas, enabled: data.enabled, ended: data.ended })?;
  let realm = host::realm_of_context(scope);
  let track = host::add_object(Backing::Data(Box::new(data)), realm);
  let value = track_value(scope, track);
  rv.set(value);
  Ok(())
});

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  vec![
    ("HTMLVideoElement", "videoWidth", Get, video_dimension),
    ("HTMLVideoElement", "videoHeight", Get, video_dimension),
    ("HTMLCanvasElement", "captureStream", Method, capture_stream),
    ("MediaStream", "constructor", Construct, stream_constructor),
    ("MediaStream", "id", Get, stream_id),
    ("MediaStream", "active", Get, stream_active),
    ("MediaStream", "getTracks", Method, stream_get_tracks),
    ("MediaStream", "getVideoTracks", Method, stream_get_tracks),
    ("MediaStream", "getAudioTracks", Method, stream_get_tracks),
    ("MediaStream", "getTrackById", Method, stream_get_track_by_id),
    ("MediaStream", "addTrack", Method, stream_add_track),
    ("MediaStream", "removeTrack", Method, stream_remove_track),
    ("MediaStream", "clone", Method, stream_clone),
    ("MediaStreamTrack", "id", Get, track_field),
    ("MediaStreamTrack", "kind", Get, track_field),
    ("MediaStreamTrack", "label", Get, track_field),
    ("MediaStreamTrack", "contentHint", Get, track_field),
    ("MediaStreamTrack", "readyState", Get, track_field),
    ("MediaStreamTrack", "enabled", Get, track_field),
    ("MediaStreamTrack", "enabled", Set, track_set_enabled),
    ("MediaStreamTrack", "muted", Get, track_field),
    ("MediaStreamTrack", "stop", Method, track_stop),
    ("MediaStreamTrack", "applyConstraints", Method, track_apply_constraints),
    ("MediaStreamTrack", "getConstraints", Method, track_get_constraints),
    ("MediaStreamTrack", "clone", Method, track_clone),
    ("CanvasCaptureMediaStreamTrack", "canvas", Get, track_field),
    ("CanvasCaptureMediaStreamTrack", "requestFrame", Method, track_noop),
    ("HTMLImageElement", "complete", Get, complete),
    ("HTMLImageElement", "naturalWidth", Get, natural_width),
    ("HTMLImageElement", "naturalHeight", Get, natural_height),
    ("HTMLImageElement", "width", Get, image_width),
    ("HTMLImageElement", "height", Get, image_height),
    ("HTMLImageElement", "width", Set, set_image_width),
    ("HTMLImageElement", "height", Set, set_image_height),
    ("HTMLImageElement", "currentSrc", Get, current_src),
    ("HTMLImageElement", "decode", Method, decode),
    ("HTMLMediaElement", "canPlayType", Method, can_play_type),
  ]
}
