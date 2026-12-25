use crate::bindings::v8_str;
use crate::dom::{NodeData, NodeId, RealmId};
use crate::host::{self, dom, dom_mut, with};
use crate::impls::util::get_prop;
use crate::net::{self, Request};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
  static LOAD_DELAY: RefCell<HashMap<RealmId, usize>> = RefCell::new(HashMap::new());
  static LOADED: RefCell<HashMap<RealmId, bool>> = RefCell::new(HashMap::new());
}

pub fn install_engine_overrides<'s>(scope: &mut v8::PinScope<'s, '_>, global: v8::Local<'s, v8::Object>) {
  order_math(scope, global);
  extend_console(scope, global);
  let Some(functions) = crate::machine::value("math").and_then(|math| math.as_object()) else { return };
  let Some(math) = get_prop(scope, global, "Math").and_then(|math| math.to_object(scope)) else { return };
  for name in functions.keys().filter(|name| name.as_str() != "sin") {
    let Some(original) = get_prop(scope, math, name).filter(|original| original.is_function()) else { continue };
    let label = v8_str(scope, name);
    let data = v8::Array::new_with_elements(scope, &[label.into(), original]);
    let Some(function) = v8::Function::builder(recorded_math_call).data(data.into()).length(1).constructor_behavior(v8::ConstructorBehavior::Throw).build(scope) else { continue };
    function.set_name(label);
    math.define_own_property(scope, label.into(), function.into(), v8::PropertyAttribute::DONT_ENUM);
  }
}

const MATH_ORDER: [&str; 45] = [
  "abs", "acos", "acosh", "asin", "asinh", "atan", "atanh", "atan2", "ceil", "cbrt", "expm1", "clz32", "cos", "cosh", "exp", "floor", "f16round", "fround", "hypot", "imul", "log", "log1p", "log2", "log10", "max", "min", "pow", "random", "round", "sign", "sin", "sinh", "sqrt", "sumPrecise", "tan", "tanh", "trunc", "E", "LN10", "LN2",
  "LOG10E", "LOG2E", "PI", "SQRT1_2", "SQRT2",
];

fn order_math<'s>(scope: &mut v8::PinScope<'s, '_>, global: v8::Local<'s, v8::Object>) {
  let Some(original) = get_prop(scope, global, "Math").and_then(|math| math.to_object(scope)) else { return };
  let math = v8::Object::new(scope);
  for name in MATH_ORDER {
    let Some(value) = get_prop(scope, original, name) else { continue };
    let attributes = if value.is_number() { v8::PropertyAttribute::DONT_ENUM | v8::PropertyAttribute::READ_ONLY | v8::PropertyAttribute::DONT_DELETE } else { v8::PropertyAttribute::DONT_ENUM };
    let key = v8_str(scope, name);
    math.define_own_property(scope, key.into(), value, attributes);
  }
  let label = v8_str(scope, "Math");
  let tag = v8::Symbol::get_to_string_tag(scope);
  math.define_own_property(scope, tag.into(), label.into(), v8::PropertyAttribute::DONT_ENUM | v8::PropertyAttribute::READ_ONLY);
  global.define_own_property(scope, label.into(), math.into(), v8::PropertyAttribute::DONT_ENUM);
}

fn native<'s>(scope: &mut v8::PinScope<'s, '_>, name: &str, length: i32, callback: impl v8::MapFnTo<v8::FunctionCallback>) -> Option<v8::Local<'s, v8::Function>> {
  let function = v8::Function::builder(callback).length(length).constructor_behavior(v8::ConstructorBehavior::Throw).build(scope)?;
  function.set_name(v8_str(scope, name));
  Some(function)
}

fn throw_error(scope: &mut v8::PinScope, message: &str) {
  let message = v8_str(scope, message);
  let error = v8::Exception::error(scope, message);
  scope.throw_exception(error);
}

fn extend_console<'s>(scope: &mut v8::PinScope<'s, '_>, global: v8::Local<'s, v8::Object>) {
  let Some(console) = get_prop(scope, global, "console").and_then(|console| console.to_object(scope)) else { return };
  if let Some(function) = native(scope, "createTask", 0, create_task) {
    let key = v8_str(scope, "createTask");
    console.set(scope, key.into(), function.into());
  }
  let is_document = get_prop(scope, global, "document").is_some_and(|document| document.is_object());
  if !is_document {
    return;
  }
  let (Some(getter), Some(setter)) = (native(scope, "", 0, console_memory), native(scope, "", 1, ignore_console_memory)) else { return };
  let mut descriptor = v8::PropertyDescriptor::new_from_get_set(getter.into(), setter.into());
  descriptor.set_enumerable(true);
  descriptor.set_configurable(true);
  let key = v8_str(scope, "memory");
  console.define_property(scope, key.into(), &descriptor);
}

fn create_task<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, args: v8::FunctionCallbackArguments<'s>, mut rv: v8::ReturnValue<'s, v8::Value>) {
  let name = args.get(0);
  if !name.is_string() || name.to_rust_string_lossy(scope).is_empty() {
    return throw_error(scope, "First argument must be a non-empty string.");
  }
  let template = v8::FunctionTemplate::new(scope, |_: &mut v8::PinScope, _: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>| {});
  template.set_class_name(v8_str(scope, "Task"));
  let run = v8::FunctionTemplate::builder(run_task).constructor_behavior(v8::ConstructorBehavior::Throw).build(scope);
  let key = v8_str(scope, "run");
  template.prototype_template(scope).set(key.into(), run.into());
  if let Some(task) = template.instance_template(scope).new_instance(scope) {
    rv.set(task.into());
  }
}

fn run_task<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, args: v8::FunctionCallbackArguments<'s>, mut rv: v8::ReturnValue<'s, v8::Value>) {
  let Ok(action) = v8::Local::<v8::Function>::try_from(args.get(0)) else {
    return throw_error(scope, "First argument must be a function.");
  };
  let receiver = v8::undefined(scope).into();
  if let Some(result) = action.call(scope, receiver, &[]) {
    rv.set(result);
  }
}

fn console_memory<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, _args: v8::FunctionCallbackArguments<'s>, mut rv: v8::ReturnValue<'s, v8::Value>) {
  let global = scope.get_current_context().global(scope);
  let memory = get_prop(scope, global, "performance").and_then(|performance| performance.to_object(scope)).and_then(|performance| get_prop(scope, performance, "memory"));
  if let Some(memory) = memory {
    rv.set(memory);
  }
}

fn ignore_console_memory<'s, 'i>(_scope: &mut v8::PinScope<'s, 'i>, _args: v8::FunctionCallbackArguments<'s>, _rv: v8::ReturnValue<'s, v8::Value>) {}

pub fn stream_module<'s>(scope: &mut v8::PinScope<'s, '_>, source: v8::Local<'s, v8::Value>, mut streaming: v8::WasmStreaming<false>) {
  let body = source.to_object(scope).and_then(|object| host::obj_id(scope, object)).and_then(|id| host::data_mut::<crate::impls::network::ResponseData, _>(id, crate::impls::network::take_module_bytes));
  match body.unwrap_or_else(|| Err("An argument must be provided, which must be a Response or Promise<Response> object".into())) {
    Ok(bytes) => {
      streaming.on_bytes_received(&bytes);
      streaming.finish();
    }
    Err(message) => {
      let message = v8_str(scope, &format!("Failed to execute 'compile' on 'WebAssembly': {message}"));
      let error = v8::Exception::type_error(scope, message);
      streaming.abort(Some(error));
    }
  }
}

fn recorded_math_call<'s, 'i>(scope: &mut v8::PinScope<'s, 'i>, args: v8::FunctionCallbackArguments<'s>, mut rv: v8::ReturnValue<'s, v8::Value>) {
  let Ok(data) = v8::Local::<v8::Array>::try_from(args.data()) else { return };
  let (Some(name), Some(original)) = (data.get_index(scope, 0), data.get_index(scope, 1)) else { return };
  let argument = args.get(0);
  if argument.is_number() {
    let name = name.to_rust_string_lossy(scope);
    if let Some(answer) = crate::machine::recorded_math(&name, argument.number_value(scope).unwrap_or(f64::NAN)) {
      rv.set_double(answer);
      return;
    }
  }
  if let Some(result) = v8::Local::<v8::Function>::try_from(original).ok().and_then(|original| original.call(scope, args.this().into(), &[argument])) {
    rv.set(result);
  }
}

pub fn realm_of_node(node: NodeId) -> Option<RealmId> {
  dom(|dom| {
    let doc = dom.node(node).doc;
    match &dom.node(doc).data {
      NodeData::Document(data) => data.realm,
      _ => None,
    }
  })
}

pub fn delay_load(realm: RealmId) {
  LOAD_DELAY.with(|delay| *delay.borrow_mut().entry(realm).or_insert(0) += 1);
}

pub fn release_load<'s>(scope: &mut v8::PinScope<'s, '_>, realm: RealmId) {
  let remaining = LOAD_DELAY.with(|delay| {
    let mut delay = delay.borrow_mut();
    let count = delay.entry(realm).or_insert(1);
    *count = count.saturating_sub(1);
    *count
  });
  if remaining == 0 {
    maybe_finish_load(scope, realm);
  }
}

fn script_url(node: NodeId) -> Option<String> {
  let (src, base) = dom(|dom| (dom.attr(node, "src").map(str::to_string), dom.doc_data(dom.node(node).doc).url.clone()));
  let src = src?;
  if src.is_empty() {
    return None;
  }
  Some(crate::impls::location::resolve_url(&base, &src))
}

fn is_classic(node: NodeId) -> bool {
  dom(|dom| {
    let kind = dom.attr(node, "type").map(|value| value.trim().to_ascii_lowercase());
    matches!(kind.as_deref(), None | Some("") | Some("text/javascript") | Some("application/javascript") | Some("module"))
  })
}

pub fn execute<'s>(scope: &mut v8::PinScope<'s, '_>, node: NodeId, source: &str, url: &str, line: i32) {
  let rewritten = crate::rewrite::script(url, source);
  let source = rewritten.as_deref().unwrap_or(source);
  let Some(realm) = realm_of_node(node) else { return };
  if with(|host| host.realms[realm as usize].closed) {
    return;
  }
  let doc = dom(|dom| dom.node(node).doc);
  let previous = dom_mut(|dom| std::mem::replace(&mut dom.doc_data_mut(doc).current_script, Some(node)));
  host::log(format!("script run realm {realm} {} bytes {}", source.len(), &url[..url.len().min(100)]));
  if let Ok(directory) = std::env::var("CF_DUMP_SCRIPTS") {
    let name = format!("{directory}/realm{realm}-{}-{}.js", source.len(), url.chars().map(|character| if character.is_ascii_alphanumeric() { character } else { '_' }).collect::<String>().chars().rev().take(40).collect::<String>());
    let _ = std::fs::create_dir_all(&directory);
    let _ = std::fs::write(name, source);
  }
  host::run_script(scope, realm, source, url, line, 0);
  dom_mut(|dom| dom.doc_data_mut(doc).current_script = previous);
  crate::impls::node::run_insertion_steps(scope);
}

pub fn script_connected<'s>(scope: &mut v8::PinScope<'s, '_>, node: NodeId) {
  let (started, parser_inserted) = dom(|dom| dom.node(node).element().map(|element| (element.already_started, element.parser_inserted)).unwrap_or((true, false)));
  if started || parser_inserted || !is_classic(node) {
    return;
  }
  let src = script_url(node);
  let has_src = dom(|dom| dom.attr(node, "src").is_some());
  if !has_src && dom(|dom| dom.child_text(node)).is_empty() {
    return;
  }
  dom_mut(|dom| dom.node_mut(node).element_mut().unwrap().already_started = true);
  match src {
    Some(url) => fetch_script(node, url),
    None => {
      if has_src {
        return;
      }
      let (source, doc_url) = dom(|dom| (dom.child_text(node), dom.doc_data(dom.node(node).doc).url.clone()));
      execute(scope, node, &source, &doc_url, 0);
    }
  }
}

fn fetch_script(node: NodeId, url: String) {
  let Some(realm) = realm_of_node(node) else { return };
  delay_load(realm);
  let (label, referrer) = with(|host| (host.realms[realm as usize].label, host.realms[realm as usize].url.clone()));
  let request = Request { method: "GET".into(), url, headers: Vec::new(), body: None, context: label, kind: "script", referrer: Some(referrer) };
  net::send_following(
    request,
    Box::new(move |scope, response| {
      match response {
        Ok(response) if (200..300).contains(&response.status) => {
          let source = String::from_utf8_lossy(&response.body).into_owned();
          execute(scope, node, &source, &response.url, 0);
          fire_element_event(scope, node, "load");
        }
        _ => fire_element_event(scope, node, "error"),
      }
      release_load(scope, realm);
    }),
  );
}

pub fn fire_element_event<'s>(scope: &mut v8::PinScope<'s, '_>, node: NodeId, kind: &str) {
  let Some(realm) = realm_of_node(node) else { return };
  let context = host::context_of(scope, realm);
  let scope = &mut v8::ContextScope::new(scope, context);
  let target = host::node_obj(node);
  crate::impls::events::fire(scope, target, kind, false, false);
}

pub fn parser_script<'s>(scope: &mut v8::PinScope<'s, '_>, node: NodeId, line: u64) {
  if !is_classic(node) {
    return;
  }
  dom_mut(|dom| {
    if let Some(element) = dom.node_mut(node).element_mut() {
      element.already_started = true;
    }
  });
  match script_url(node) {
    Some(url) => fetch_script(node, url),
    None => {
      let (source, doc_url) = dom(|dom| (dom.child_text(node), dom.doc_data(dom.node(node).doc).url.clone()));
      let line = line as i32 - source.matches('\n').count() as i32 - 1;
      execute(scope, node, &source, &doc_url, line.max(0));
    }
  }
}

fn set_ready_state<'s>(scope: &mut v8::PinScope<'s, '_>, realm: RealmId, state: &'static str) {
  let doc = with(|host| host.realms[realm as usize].doc);
  dom_mut(|dom| dom.doc_data_mut(doc).ready_state = state);
  let target = host::node_obj(doc);
  crate::impls::events::fire(scope, target, "readystatechange", false, false);
}

pub fn load_document<'s>(scope: &mut v8::PinScope<'s, '_>, realm: RealmId, html: &str) {
  let doc = with(|host| host.realms[realm as usize].doc);
  let context = host::context_of(scope, realm);
  let scope = &mut v8::ContextScope::new(scope, context);
  delay_load(realm);
  crate::html::parse_document(scope, doc, html, |scope, node, line| parser_script(scope, node, line));
  crate::impls::performance::mark_timing(realm, "domInteractive");
  set_ready_state(scope, realm, "interactive");
  let target = host::node_obj(doc);
  crate::impls::performance::mark_timing(realm, "domContentLoadedEventStart");
  crate::impls::events::fire(scope, target, "DOMContentLoaded", true, false);
  crate::impls::performance::mark_timing(realm, "domContentLoadedEventEnd");
  host::queue_task(realm, Box::new(move |scope| release_load(scope, realm)));
}

fn maybe_finish_load<'s>(scope: &mut v8::PinScope<'s, '_>, realm: RealmId) {
  if LOADED.with(|loaded| loaded.borrow().get(&realm).copied().unwrap_or(false)) {
    return;
  }
  let ready = with(|host| {
    let doc = host.realms[realm as usize].doc;
    host.dom.doc_data(doc).ready_state
  });
  if ready == "loading" {
    return;
  }
  LOADED.with(|loaded| loaded.borrow_mut().insert(realm, true));
  let context = host::context_of(scope, realm);
  let scope = &mut v8::ContextScope::new(scope, context);
  crate::impls::performance::mark_timing(realm, "domComplete");
  set_ready_state(scope, realm, "complete");
  let window = with(|host| host.realms[realm as usize].window);
  crate::impls::performance::mark_timing(realm, "loadEventStart");
  crate::impls::events::fire(scope, window, "load", false, false);
  crate::impls::performance::mark_timing(realm, "loadEventEnd");
  crate::impls::frames::child_loaded(scope, realm);
}

pub fn is_loaded(realm: RealmId) -> bool {
  LOADED.with(|loaded| loaded.borrow().get(&realm).copied().unwrap_or(false))
}

pub fn mark_loaded(realm: RealmId) {
  LOADED.with(|loaded| loaded.borrow_mut().insert(realm, true));
}
