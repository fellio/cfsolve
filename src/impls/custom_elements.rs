use crate::bindings::{v8_str, Kind, Throw};
use crate::dom::{Mutation, NodeId, Ns, RealmId};
use crate::h;
use crate::host::{self, dom, dom_mut, with};
use crate::impls::util::{arg_string, call_function, get_prop, need, set_str};
use crate::impls::Entry;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

const RESERVED_NAMES: [&str; 8] = ["annotation-xml", "color-profile", "font-face", "font-face-src", "font-face-uri", "font-face-format", "font-face-name", "missing-glyph"];
const REACTIONS: [&str; 5] = ["connectedCallback", "disconnectedCallback", "connectedMoveCallback", "adoptedCallback", "attributeChangedCallback"];

struct Definition {
  name: String,
  local: String,
  constructor: v8::Global<v8::Function>,
  reactions: HashMap<&'static str, v8::Global<v8::Function>>,
  observed: Vec<String>,
}

thread_local! {
  static DEFINITIONS: RefCell<HashMap<RealmId, Vec<Rc<Definition>>>> = RefCell::new(HashMap::new());
  static WAITING: RefCell<HashMap<(RealmId, String), v8::Global<v8::PromiseResolver>>> = RefCell::new(HashMap::new());
  static UPGRADED: RefCell<HashSet<NodeId>> = RefCell::new(HashSet::new());
  static CONNECTED: RefCell<HashSet<NodeId>> = RefCell::new(HashSet::new());
  static FAILED: RefCell<HashSet<NodeId>> = RefCell::new(HashSet::new());
  static CONSTRUCTING: RefCell<Vec<Option<NodeId>>> = const { RefCell::new(Vec::new()) };
  static DEFINING: Cell<bool> = const { Cell::new(false) };
}

fn is_valid_name(name: &str) -> bool {
  let is_name_character = |character: char| character.is_ascii_lowercase() || character.is_ascii_digit() || matches!(character, '-' | '.' | '_') || character as u32 >= 0xb7;
  name.starts_with(|character: char| character.is_ascii_lowercase()) && name.contains('-') && name.chars().all(is_name_character) && !RESERVED_NAMES.contains(&name)
}

fn registry_realm<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>) -> Result<RealmId, Throw> {
  let id = host::this_obj(scope, args)?;
  Ok(with(|host| host.objects[id as usize].realm))
}

fn find(realm: RealmId, matches: impl Fn(&Definition) -> bool) -> Option<Rc<Definition>> {
  DEFINITIONS.with(|definitions| definitions.borrow().get(&realm)?.iter().find(|definition| matches(definition)).cloned())
}

fn has_definitions() -> bool {
  DEFINITIONS.with(|definitions| !definitions.borrow().is_empty())
}

fn definition_for(node: NodeId) -> Option<(RealmId, Rc<Definition>)> {
  let (doc, local) = dom(|dom| {
    let element = dom.node(node).element().filter(|element| element.ns == Ns::Html)?;
    Some((dom.node(node).doc, element.local.clone()))
  })?;
  let realm = crate::impls::document::doc_realm(doc)?;
  find(realm, |definition| definition.name == local && definition.local == local).map(|definition| (realm, definition))
}

pub fn is_defined(node: NodeId, local: &str) -> bool {
  !local.contains('-') || !is_valid_name(local) || UPGRADED.with(|upgraded| upgraded.borrow().contains(&node))
}

fn error(kind: &'static str, message: String) -> Throw {
  Throw::Dom(kind, format!("Failed to execute 'define' on 'CustomElementRegistry': {message}"))
}

fn read_member<'s>(scope: &mut v8::PinScope<'s, '_>, object: v8::Local<'s, v8::Object>, name: &str) -> Result<v8::Local<'s, v8::Value>, Throw> {
  let key = v8_str(scope, name);
  object.get(scope, key.into()).ok_or(Throw::Pending)
}

fn read_definition<'s>(scope: &mut v8::PinScope<'s, '_>, constructor: v8::Local<'s, v8::Function>, name: &str, local: &str) -> Result<Definition, Throw> {
  let prototype = read_member(scope, constructor.into(), "prototype")?;
  if !prototype.is_object() {
    return Err(Throw::Type("Failed to execute 'define' on 'CustomElementRegistry': constructor prototype is not an object".into()));
  }
  let prototype = prototype.to_object(scope).ok_or(Throw::Pending)?;
  let mut reactions = HashMap::new();
  for reaction in REACTIONS {
    let callback = read_member(scope, prototype, reaction)?;
    if callback.is_undefined() {
      continue;
    }
    let callback = v8::Local::<v8::Function>::try_from(callback).map_err(|_| Throw::Type(format!("Failed to execute 'define' on 'CustomElementRegistry': \"{reaction}\" is not a callable object")))?;
    reactions.insert(reaction, v8::Global::new(scope, callback));
  }
  let mut observed = Vec::new();
  if reactions.contains_key("attributeChangedCallback") {
    let names = read_member(scope, constructor.into(), "observedAttributes")?;
    if !names.is_undefined() {
      observed = crate::impls::util::strings_of(scope, names)?;
    }
  }
  for feature in ["disabledFeatures", "formAssociated"] {
    read_member(scope, constructor.into(), feature)?;
  }
  Ok(Definition { name: name.into(), local: local.into(), constructor: v8::Global::new(scope, constructor), reactions, observed })
}

h!(define(scope, args, rv) {
  let realm = registry_realm(scope, args)?;
  need(args, 2, "define", "CustomElementRegistry")?;
  let name = arg_string(scope, args, 0)?;
  let constructor = v8::Local::<v8::Function>::try_from(args.get(1)).map_err(|_| Throw::Type("Failed to execute 'define' on 'CustomElementRegistry': parameter 2 is not of type 'Function'.".into()))?;
  let mut extends = None;
  if let Some(options) = args.get(2).to_object(scope).filter(|_| args.get(2).is_object()) {
    let value = read_member(scope, options, "extends")?;
    if !value.is_undefined() {
      extends = Some(host::to_string(scope, value)?);
    }
  }
  if !constructor.is_constructor() {
    return Err(Throw::Type("Failed to execute 'define' on 'CustomElementRegistry': constructor argument is not a constructor".into()));
  }
  if !is_valid_name(&name) {
    return Err(error("SyntaxError", format!("\"{name}\" is not a valid custom element name")));
  }
  if find(realm, |definition| definition.name == name).is_some() {
    return Err(error("NotSupportedError", format!("the name \"{name}\" has already been used with this registry")));
  }
  let handle = v8::Global::new(scope, constructor);
  if find(realm, |definition| definition.constructor == handle).is_some() {
    return Err(error("NotSupportedError", "this constructor has already been used with this registry".into()));
  }
  if let Some(extends) = extends.as_deref() {
    if is_valid_name(extends) {
      return Err(error("NotSupportedError", format!("\"{extends}\" is a valid custom element name")));
    }
  }
  if DEFINING.with(|defining| defining.replace(true)) {
    return Err(error("NotSupportedError", "an element definition is already being processed".into()));
  }
  let definition = read_definition(scope, constructor, &name, extends.as_deref().unwrap_or(&name));
  DEFINING.with(|defining| defining.set(false));
  let definition = Rc::new(definition?);
  DEFINITIONS.with(|definitions| definitions.borrow_mut().entry(realm).or_default().push(definition.clone()));
  let doc = with(|host| host.realms[realm as usize].doc);
  for node in shadow_including_elements(doc) {
    if matches!(definition_for(node), Some((_, found)) if Rc::ptr_eq(&found, &definition)) {
      upgrade(scope, node, &definition);
    }
  }
  if let Some(resolver) = WAITING.with(|waiting| waiting.borrow_mut().remove(&(realm, name))) {
    v8::Local::new(scope, &resolver).resolve(scope, constructor.into());
  }
  Ok(())
});

h!(get(scope, args, rv) {
  let realm = registry_realm(scope, args)?;
  need(args, 1, "get", "CustomElementRegistry")?;
  let name = arg_string(scope, args, 0)?;
  if let Some(definition) = find(realm, |definition| definition.name == name) {
    rv.set(v8::Local::new(scope, &definition.constructor).into());
  }
  Ok(())
});

h!(get_name(scope, args, rv) {
  let realm = registry_realm(scope, args)?;
  need(args, 1, "getName", "CustomElementRegistry")?;
  let constructor = v8::Local::<v8::Function>::try_from(args.get(0)).map_err(|_| Throw::Type("Failed to execute 'getName' on 'CustomElementRegistry': parameter 1 is not of type 'Function'.".into()))?;
  let handle = v8::Global::new(scope, constructor);
  match find(realm, |definition| definition.constructor == handle) {
    Some(definition) => set_str(scope, rv, &definition.name),
    None => {
      rv.set_null();
      Ok(())
    }
  }
});

h!(when_defined(scope, args, rv) {
  let realm = registry_realm(scope, args)?;
  need(args, 1, "whenDefined", "CustomElementRegistry")?;
  let name = arg_string(scope, args, 0)?;
  if !is_valid_name(&name) {
    return Err(Throw::Dom("SyntaxError", format!("Failed to execute 'whenDefined' on 'CustomElementRegistry': \"{name}\" is not a valid custom element name")));
  }
  if let Some(resolver) = WAITING.with(|waiting| waiting.borrow().get(&(realm, name.clone())).cloned()) {
    rv.set(v8::Local::new(scope, &resolver).get_promise(scope).into());
    return Ok(());
  }
  let resolver = v8::PromiseResolver::new(scope).ok_or(Throw::Pending)?;
  rv.set(resolver.get_promise(scope).into());
  match find(realm, |definition| definition.name == name) {
    Some(definition) => {
      let constructor = v8::Local::new(scope, &definition.constructor);
      resolver.resolve(scope, constructor.into());
    }
    None => {
      let handle = v8::Global::new(scope, resolver);
      WAITING.with(|waiting| waiting.borrow_mut().insert((realm, name), handle));
    }
  }
  Ok(())
});

h!(upgrade_tree(scope, args, rv) {
  registry_realm(scope, args)?;
  need(args, 1, "upgrade", "CustomElementRegistry")?;
  let root = crate::impls::util::arg_node(scope, args, 0, "upgrade", "CustomElementRegistry")?;
  for node in shadow_including_elements(root) {
    if let Some((_, definition)) = definition_for(node) {
      upgrade(scope, node, &definition);
    }
  }
  Ok(())
});

fn shadow_including_elements(root: NodeId) -> Vec<NodeId> {
  dom(|dom| {
    let mut found = Vec::new();
    let mut pending = vec![root];
    while let Some(current) = pending.pop() {
      for node in std::iter::once(current).chain(dom.descendants(current)) {
        if let Some(element) = dom.node(node).element() {
          found.push(node);
          pending.extend(element.shadow);
        }
      }
    }
    found
  })
}

pub fn construct<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, rv: &mut v8::ReturnValue<'s, v8::Value>, iface: &str) -> bool {
  let Ok(target) = v8::Local::<v8::Function>::try_from(args.new_target()) else { return false };
  let realm = host::realm_of_context(scope);
  let handle = v8::Global::new(scope, target);
  let Some(definition) = find(realm, |definition| definition.constructor == handle) else { return false };
  let doc = with(|host| host.realms[realm as usize].doc);
  let upgrading = CONSTRUCTING.with(|stack| stack.borrow_mut().last_mut().and_then(Option::take));
  if let Some(node) = upgrading {
    let wrapper = host::wrap_node(scope, node);
    if let Some(prototype) = get_prop(scope, target.into(), "prototype").filter(|prototype| prototype.is_object()) {
      wrapper.set_prototype(scope, prototype);
    }
    rv.set(wrapper.into());
    return true;
  }
  let node = dom_mut(|dom| dom.create_element(doc, Ns::Html, &definition.local, None, Vec::new()));
  if dom(|dom| crate::impls::node::interface_for(dom, node)) != iface {
    return false;
  }
  crate::impls::node::bind_node(scope, args, node);
  UPGRADED.with(|upgraded| upgraded.borrow_mut().insert(node));
  true
}

fn run_constructor<'s>(scope: &mut v8::PinScope<'s, '_>, definition: &Definition, node: Option<NodeId>) -> Option<v8::Local<'s, v8::Object>> {
  let constructor = v8::Local::new(scope, &definition.constructor);
  CONSTRUCTING.with(|stack| stack.borrow_mut().push(node));
  let entry = host::js_enter();
  v8::tc_scope!(let tc, scope);
  let created = constructor.new_instance(tc, &[]);
  host::js_exit(entry, None, "custom element constructor");
  CONSTRUCTING.with(|stack| stack.borrow_mut().pop());
  if created.is_none() {
    if let Some(exception) = tc.exception() {
      host::report_exception(tc, exception, "custom element constructor");
      let realm = host::realm_of_context(tc);
      crate::impls::window::fire_error_event(tc, realm, exception);
    }
  }
  created.map(|created| v8::Local::new(tc, created))
}

pub fn create<'s>(scope: &mut v8::PinScope<'s, '_>, doc: NodeId, local: &str) -> Option<v8::Local<'s, v8::Object>> {
  if !has_definitions() {
    return None;
  }
  let realm = crate::impls::document::doc_realm(doc)?;
  let definition = find(realm, |definition| definition.name == local && definition.local == local)?;
  run_constructor(scope, &definition, None)
}

fn upgrade<'s>(scope: &mut v8::PinScope<'s, '_>, node: NodeId, definition: &Definition) {
  if UPGRADED.with(|upgraded| upgraded.borrow().contains(&node)) || FAILED.with(|failed| failed.borrow().contains(&node)) {
    return;
  }
  if run_constructor(scope, definition, Some(node)).is_none() {
    FAILED.with(|failed| failed.borrow_mut().insert(node));
    return;
  }
  UPGRADED.with(|upgraded| upgraded.borrow_mut().insert(node));
  let attributes: Vec<(String, String)> = dom(|dom| dom.node(node).element().map(|element| element.attrs.iter().map(|attr| (attr.local.clone(), attr.value.clone())).collect()).unwrap_or_default());
  for (name, value) in attributes {
    attribute_changed(scope, node, definition, &name, None, Some(value));
  }
  if dom(|dom| dom.is_connected(node)) {
    connection_changed(scope, node, definition, true);
  }
}

fn connection_changed<'s>(scope: &mut v8::PinScope<'s, '_>, node: NodeId, definition: &Definition, connected: bool) {
  let changed = CONNECTED.with(|nodes| if connected { nodes.borrow_mut().insert(node) } else { nodes.borrow_mut().remove(&node) });
  if changed {
    react_with(scope, node, definition, if connected { "connectedCallback" } else { "disconnectedCallback" }, &[]);
  }
}

fn react_with<'s>(scope: &mut v8::PinScope<'s, '_>, node: NodeId, definition: &Definition, reaction: &str, arguments: &[v8::Local<'s, v8::Value>]) {
  let Some(callback) = definition.reactions.get(reaction) else { return };
  let callback = v8::Local::new(scope, callback);
  let this = host::wrap_node(scope, node);
  call_function(scope, callback.into(), this.into(), arguments, "custom element reaction");
}

fn attribute_changed<'s>(scope: &mut v8::PinScope<'s, '_>, node: NodeId, definition: &Definition, name: &str, old: Option<String>, new: Option<String>) {
  if !definition.observed.iter().any(|observed| observed == name) {
    return;
  }
  let text = |scope: &mut v8::PinScope<'s, '_>, value: Option<String>| -> v8::Local<'s, v8::Value> {
    match value {
      Some(value) => v8_str(scope, &value).into(),
      None => v8::null(scope).into(),
    }
  };
  let arguments = [text(scope, Some(name.to_string())), text(scope, old), text(scope, new), text(scope, None)];
  react_with(scope, node, definition, "attributeChangedCallback", &arguments);
}

pub fn react<'s>(scope: &mut v8::PinScope<'s, '_>, mutations: &[Mutation]) {
  if !has_definitions() {
    return;
  }
  for mutation in mutations {
    match mutation {
      Mutation::ChildList { target, added, removed, .. } => {
        if !dom(|dom| dom.is_connected(*target)) {
          continue;
        }
        for (roots, connected) in [(removed, false), (added, true)] {
          for node in roots.iter().flat_map(|root| shadow_including_elements(*root)) {
            let Some((_, definition)) = definition_for(node) else { continue };
            if UPGRADED.with(|upgraded| upgraded.borrow().contains(&node)) {
              connection_changed(scope, node, &definition, connected);
            } else if connected {
              upgrade(scope, node, &definition);
            }
          }
        }
      }
      Mutation::Attributes { target, name, old } => {
        if !UPGRADED.with(|upgraded| upgraded.borrow().contains(target)) {
          continue;
        }
        if let Some((_, definition)) = definition_for(*target) {
          let new = dom(|dom| dom.attr(*target, name).map(str::to_string));
          attribute_changed(scope, *target, &definition, name, old.clone(), new);
        }
      }
      Mutation::CharacterData { .. } => {}
    }
  }
}

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  vec![
    ("CustomElementRegistry", "define", Method, define),
    ("CustomElementRegistry", "get", Method, get),
    ("CustomElementRegistry", "getName", Method, get_name),
    ("CustomElementRegistry", "whenDefined", Method, when_defined),
    ("CustomElementRegistry", "upgrade", Method, upgrade_tree),
  ]
}
