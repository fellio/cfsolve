use std::cell::RefCell;

pub struct Order {
  pub iface: &'static str,
  pub member: &'static str,
  pub argument: i32,
  pub keys: &'static [&'static str],
  pub required: &'static [&'static str],
  pub promise: bool,
}

const CONTEXT_ATTRIBUTES: &[&str] = &["alpha", "antialias", "colorSpace", "colorType", "depth", "desynchronized", "failIfMajorPerformanceCaveat", "powerPreference", "premultipliedAlpha", "preserveDrawingBuffer", "stencil", "willReadFrequently", "xrCompatible"];
const EVENT: &[&str] = &["bubbles", "cancelable", "composed"];
const CUSTOM_EVENT: &[&str] = &["bubbles", "cancelable", "composed", "detail"];
const UI_EVENT: &[&str] = &["bubbles", "cancelable", "composed", "detail", "sourceCapabilities", "view"];
const MOUSE_EVENT: &[&str] = &[
  "bubbles", "cancelable", "composed", "detail", "sourceCapabilities", "view", "altKey", "ctrlKey", "metaKey", "modifierAltGraph", "modifierCapsLock", "modifierFn", "modifierNumLock", "modifierScrollLock", "modifierSymbol", "shiftKey", "button", "buttons", "clientX", "clientY", "movementX", "movementY", "region", "relatedTarget", "screenX", "screenY",
];
const RTC_CONFIGURATION: &[&str] = &["alwaysNegotiateDataChannels", "bundlePolicy", "certificates", "encodedInsertableStreams", "iceCandidatePoolSize", "iceServers", "iceTransportPolicy", "rtcpMuxPolicy"];
const MEDIA_TRACK_CONSTRAINTS: &[&str] = &[
  "aspectRatio", "autoGainControl", "brightness", "channelCount", "colorTemperature", "contrast", "deviceId", "displaySurface", "echoCancellation", "exposureCompensation", "exposureMode", "exposureTime", "facingMode", "focusDistance", "focusMode", "frameRate", "groupId", "height", "iso", "latency", "mandatory", "noiseSuppression", "optional", "pan", "pointsOfInterest", "resizeMode", "restrictOwnAudio", "sampleRate", "sampleSize", "saturation", "sharpness", "suppressLocalAudioPlayback", "tilt", "torch", "voiceIsolation", "whiteBalanceMode", "width", "zoom", "advanced",
];
const MUTATION_OBSERVER_INIT: &[&str] = &["attributeFilter", "attributeOldValue", "attributes", "characterData", "characterDataOldValue", "childList", "subtree"];

const fn order(iface: &'static str, member: &'static str, argument: i32, keys: &'static [&'static str]) -> Order {
  Order { iface, member, argument, keys, required: &[], promise: false }
}

pub static ORDERS: &[Order] = &[
  Order { iface: "MediaCapabilities", member: "decodingInfo", argument: 0, keys: &["audio", "video", "keySystemConfiguration", "type"], required: &["type"], promise: true },
  Order { iface: "MediaCapabilities", member: "encodingInfo", argument: 0, keys: &["audio", "video", "type"], required: &["type"], promise: true },
  order("HTMLCanvasElement", "getContext", 1, CONTEXT_ATTRIBUTES),
  order("OffscreenCanvas", "getContext", 1, CONTEXT_ATTRIBUTES),
  Order { iface: "Element", member: "attachShadow", argument: 0, keys: &["clonable", "customElementRegistry", "delegatesFocus", "mode", "referenceTarget", "serializable", "slotAssignment"], required: &["mode"], promise: false },
  Order { iface: "Permissions", member: "query", argument: 0, keys: &["name"], required: &["name"], promise: true },
  order("CanvasRenderingContext2D", "getImageData", 4, &["colorSpace", "pixelFormat"]),
  order("OffscreenCanvasRenderingContext2D", "getImageData", 4, &["colorSpace", "pixelFormat"]),
  order("Event", "constructor", 1, EVENT),
  order("CustomEvent", "constructor", 1, CUSTOM_EVENT),
  order("UIEvent", "constructor", 1, UI_EVENT),
  order("MouseEvent", "constructor", 1, MOUSE_EVENT),
  order("Blob", "constructor", 1, &["endings", "type"]),
  order("GPU", "requestAdapter", 0, &["featureLevel", "forceFallbackAdapter", "powerPreference"]),
  order("EventTarget", "addEventListener", 2, &["capture", "once", "passive", "signal"]),
  order("EventTarget", "removeEventListener", 2, &["capture"]),
  order("RTCPeerConnection", "constructor", 0, RTC_CONFIGURATION),
  order("RTCPeerConnection", "createOffer", 0, &["voiceActivityDetection", "iceRestart", "offerToReceiveAudio", "offerToReceiveVideo"]),
  order("Node", "getRootNode", 0, &["composed"]),
  order("MutationObserver", "observe", 1, MUTATION_OBSERVER_INIT),
  order("TrustedTypePolicyFactory", "createPolicy", 1, &["createHTML", "createParserOptions", "createScript", "createScriptURL"]),
  Order { iface: "MediaStreamTrack", member: "applyConstraints", argument: 0, keys: MEDIA_TRACK_CONSTRAINTS, required: &[], promise: true },
];

pub fn find<'a>(iface: &'a str, member: &'a str) -> impl Iterator<Item = &'static Order> + 'a {
  ORDERS.iter().filter(move |order| order.iface == iface && order.member == member)
}

thread_local! {
  static SNAPSHOTS: RefCell<Vec<(v8::Global<v8::Value>, v8::Global<v8::Object>)>> = const { RefCell::new(Vec::new()) };
}

pub enum Converted<'s> {
  Ready(usize),
  Missing(String),
  Threw,
  Rejected(v8::Local<'s, v8::Value>),
}

pub fn convert<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, iface: &str, member: &str) -> Converted<'s> {
  let depth = SNAPSHOTS.with(|snapshots| snapshots.borrow().len());
  for order in find(iface, member) {
    let value = args.get(order.argument);
    if !value.is_object() || value.is_function() {
      continue;
    }
    let Some(source) = value.to_object(scope) else { continue };
    let snapshot = v8::Object::new(scope);
    for key in order.keys {
      let name = crate::bindings::v8_str(scope, key);
      let read = {
        v8::tc_scope!(let tc, scope);
        let read = source.get(tc, name.into());
        if tc.has_caught() {
          let exception = tc.exception().map(|exception| v8::Global::new(tc, exception));
          tc.reset();
          Err(exception)
        } else {
          Ok(read)
        }
      };
      match read {
        Ok(Some(found)) => {
          if found.is_undefined() && order.required.contains(key) {
            let message = format!("Failed to execute '{member}' on '{iface}': required member {key} is undefined.");
            truncate(depth);
            if order.promise {
              let text = crate::bindings::v8_str(scope, &message);
              let error = v8::Exception::type_error(scope, text);
              let resolver = v8::PromiseResolver::new(scope).unwrap();
              resolver.reject(scope, error);
              return Converted::Rejected(resolver.get_promise(scope).into());
            }
            return Converted::Missing(message);
          }
          snapshot.set(scope, name.into(), found);
        }
        Ok(None) | Err(None) => {
          truncate(depth);
          return Converted::Threw;
        }
        Err(Some(exception)) => {
          truncate(depth);
          let exception = v8::Local::new(scope, &exception);
          if order.promise {
            let resolver = v8::PromiseResolver::new(scope).unwrap();
            resolver.reject(scope, exception);
            return Converted::Rejected(resolver.get_promise(scope).into());
          }
          scope.throw_exception(exception);
          return Converted::Threw;
        }
      }
    }
    let original = v8::Global::new(scope, value);
    let snapshot = v8::Global::new(scope, snapshot);
    SNAPSHOTS.with(|snapshots| snapshots.borrow_mut().push((original, snapshot)));
  }
  Converted::Ready(depth)
}

pub fn depth() -> usize {
  SNAPSHOTS.with(|snapshots| snapshots.borrow().len())
}

pub fn truncate(depth: usize) {
  SNAPSHOTS.with(|snapshots| snapshots.borrow_mut().truncate(depth));
}

pub fn snapshot_of<'s>(scope: &mut v8::PinScope<'s, '_>, object: v8::Local<'s, v8::Object>) -> Option<v8::Local<'s, v8::Object>> {
  let snapshot = SNAPSHOTS.with(|snapshots| {
    let snapshots = snapshots.borrow();
    if snapshots.is_empty() {
      return None;
    }
    let value: v8::Local<v8::Value> = object.into();
    snapshots.iter().rev().find(|(original, _)| v8::Local::new(scope, original).strict_equals(value)).map(|(_, snapshot)| snapshot.clone())
  })?;
  Some(v8::Local::new(scope, &snapshot))
}
