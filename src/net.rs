use crate::host;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};

#[derive(Clone, Debug)]
pub struct Request {
  pub method: String,
  pub url: String,
  pub headers: Vec<(String, String)>,
  pub body: Option<Vec<u8>>,
  pub context: &'static str,
  pub kind: &'static str,
  pub referrer: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Response {
  pub status: u16,
  pub headers: Vec<(String, String)>,
  pub body: Vec<u8>,
  pub url: String,
  pub protocol: String,
  pub encoded_size: usize,
}

impl Response {
  pub fn header(&self, name: &str) -> Option<&str> {
    self.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
  }
}

pub enum Event {
  Net(u64, Result<Response, String>),
  WorkerMessage(crate::dom::ObjId, Vec<u8>),
}

pub type Continuation = Box<dyn for<'s, 'i> FnOnce(&mut v8::PinScope<'s, 'i>, Result<Response, String>)>;

pub struct Sent {
  pub request: Request,
  pub at: f64,
  pub finished_at: Option<f64>,
  pub status: Option<u16>,
  pub response_bytes: usize,
  pub response: Option<ResponseMeta>,
}

#[derive(Clone, Debug, Default)]
pub struct ResponseMeta {
  pub status: u16,
  pub headers: Vec<(String, String)>,
  pub protocol: String,
  pub encoded_size: usize,
  pub decoded_size: usize,
}

impl ResponseMeta {
  pub fn header(&self, name: &str) -> Option<&str> {
    self.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
  }
}

#[derive(Clone)]
pub enum Backend {
  Live(crate::transport::Outgoing),
  Custom(std::sync::Arc<dyn crate::http::Transport>, std::sync::Arc<std::sync::Mutex<crate::transport::Jar>>),
}

pub struct Net {
  pub backend: Option<Backend>,
  pub pending: HashMap<u64, Continuation>,
  pub next_id: u64,
  pub sent: Vec<Sent>,
  pub ids: HashMap<u64, usize>,
  pub receiver: Option<Receiver<Event>>,
  pub sender: Option<Sender<Event>>,
}

thread_local! {
  pub static NET: RefCell<Net> = RefCell::new(Net { backend: None, pending: HashMap::new(), next_id: 1, sent: Vec::new(), ids: HashMap::new(), receiver: None, sender: None });
}

pub fn response_sender_new() -> Sender<Event> {
  let (sender, receiver) = channel();
  NET.with(|net| {
    let mut net = net.borrow_mut();
    net.receiver = Some(receiver);
    net.sender = Some(sender.clone());
  });
  sender
}

pub fn install(backend: Backend) {
  NET.with(|net| net.borrow_mut().backend = Some(backend));
}

pub fn backend() -> Option<Backend> {
  NET.with(|net| net.borrow().backend.clone())
}

pub fn response_sender() -> Sender<Event> {
  NET.with(|net| net.borrow().sender.clone().expect("network installed"))
}

pub fn next_index() -> usize {
  NET.with(|net| net.borrow().sent.len())
}

pub fn send(request: Request, then: Continuation) {
  let at = host::with(|host| host.started.elapsed().as_secs_f64() * 1000.0);
  host::log(format!("request {} {} {} {}", request.context, request.kind, request.method, &request.url[..request.url.len().min(120)]));
  if let Ok(dir) = std::env::var("CF_DUMP_FO") {
    if request.url.contains("/fo/") {
      if let Some(body) = &request.body {
        let index = NET.with(|net| net.borrow().sent.len());
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(format!("{dir}/fo-{index}-req.bin"), body);
      }
    }
  }
  NET.with(|net| {
    let mut net = net.borrow_mut();
    let id = net.next_id;
    net.next_id += 1;
    net.pending.insert(id, then);
    let index = net.sent.len();
    net.sent.push(Sent { request: request.clone(), at, finished_at: None, status: None, response_bytes: 0, response: None });
    net.ids.insert(id, index);
    let sender = net.sender.clone().expect("network installed");
    if let Some(parsed) = data_url(&request.url) {
      let result = parsed.map(|(media, body)| Response { status: 200, headers: vec![("content-type".into(), media)], encoded_size: body.len(), body, url: request.url.clone(), protocol: String::new() });
      let _ = sender.send(Event::Net(id, result));
      return;
    }
    match net.backend.as_mut() {
      Some(Backend::Live(live)) => {
        let _ = live.send((id, request, sender.clone()));
      }
      Some(Backend::Custom(transport, jar)) => {
        let transport = transport.clone();
        let jar = jar.clone();
        let headers = {
          let locked = jar.lock().expect("cookie jar");
          crate::transport::headers_for(&crate::transport::profile(), &locked, &request)
        };
        let outgoing = crate::http::HttpRequest { method: request.method.clone(), url: request.url.clone(), headers, body: request.body.clone(), context: request.context, kind: request.kind };
        let reply = crate::http::Reply::new(id, request.url.clone(), jar, sender.clone());
        transport.dispatch(outgoing, reply);
      }
      None => {
        let _ = sender.send(Event::Net(id, Err("no network backend".into())));
      }
    }
  });
  host::with(|host| host.pending_network += 1);
}

const MAX_REDIRECTS: usize = 10;

pub fn send_following(request: Request, then: Continuation) {
  follow(request, 0, then);
}

fn follow(request: Request, hop: usize, then: Continuation) {
  let original = request.clone();
  send(
    request,
    Box::new(move |scope, response| {
      if hop < MAX_REDIRECTS {
        if let Ok(ok) = &response {
          if let Some(next) = redirect_request(&original, ok) {
            if same_site(&original.url, &next.url) {
              host::log(format!("redirect {} {} to {}", ok.status, &original.url[..original.url.len().min(80)], &next.url[..next.url.len().min(80)]));
              follow(next, hop + 1, then);
              return;
            }
            host::log(format!("redirect {} {} leaves the site for {}, not followed", ok.status, &original.url[..original.url.len().min(80)], &next.url[..next.url.len().min(80)]));
          }
        }
      }
      then(scope, response)
    }),
  );
}

fn same_site(from: &str, to: &str) -> bool {
  let host = |url: &str| url::Url::parse(url).ok().and_then(|url| url.host_str().map(str::to_string));
  match (host(from), host(to)) {
    (Some(from), Some(to)) => from == to || from.ends_with(&format!(".{to}")) || to.ends_with(&format!(".{from}")),
    _ => true,
  }
}

fn redirect_request(original: &Request, response: &Response) -> Option<Request> {
  if !(300..400).contains(&response.status) {
    return None;
  }
  let location = response.header("location")?;
  let url = crate::impls::location::resolve_url(&original.url, location);
  let keep_method = matches!(response.status, 307 | 308);
  Some(Request {
    method: if keep_method { original.method.clone() } else { "GET".into() },
    url,
    headers: original.headers.clone(),
    body: if keep_method { original.body.clone() } else { None },
    context: original.context,
    kind: original.kind,
    referrer: Some(original.url.clone()),
  })
}

pub fn data_url(url: &str) -> Option<Result<(String, Vec<u8>), String>> {
  let rest = url.strip_prefix("data:").or_else(|| url.get(..5).filter(|scheme| scheme.eq_ignore_ascii_case("data:")).map(|_| &url[5..]))?;
  let rest = rest.split('#').next().unwrap_or("");
  let Some((header, payload)) = rest.split_once(',') else { return Some(Err("invalid data URL".into())) };
  let header = header.trim();
  let (media, base64) = match header.len().checked_sub(7).filter(|start| header.is_char_boundary(*start) && header[*start..].eq_ignore_ascii_case(";base64")) {
    Some(start) => (header[..start].trim(), true),
    None => (header, false),
  };
  let decoded = percent_decode(payload);
  let body = if base64 {
    let text: String = String::from_utf8_lossy(&decoded).chars().filter(|character| !character.is_ascii_whitespace()).collect();
    match crate::impls::window::base64_decode(&text) {
      Some(bytes) => bytes,
      None => return Some(Err("invalid base64 in data URL".into())),
    }
  } else {
    decoded
  };
  let media = if media.is_empty() || media.starts_with(';') { format!("text/plain{}", if media.is_empty() { ";charset=US-ASCII".to_string() } else { media.to_string() }) } else { media.to_string() };
  let media = match media.split_once(';') {
    Some((essence, parameters)) => format!("{};{}", essence.trim().to_ascii_lowercase(), parameters.trim()),
    None => media.trim().to_ascii_lowercase(),
  };
  Some(Ok((media, body)))
}

fn percent_decode(text: &str) -> Vec<u8> {
  let bytes = text.as_bytes();
  let mut out = Vec::with_capacity(bytes.len());
  let mut index = 0;
  while index < bytes.len() {
    if bytes[index] == b'%' && index + 2 < bytes.len() {
      if let Some(value) = std::str::from_utf8(&bytes[index + 1..index + 3]).ok().and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
        out.push(value);
        index += 3;
        continue;
      }
    }
    out.push(bytes[index]);
    index += 1;
  }
  out
}

pub fn sent() -> Vec<(String, String, Option<u16>)> {
  NET.with(|net| net.borrow().sent.iter().map(|sent| (sent.request.method.clone(), sent.request.url.clone(), sent.status)).collect())
}

pub fn pending() -> usize {
  NET.with(|net| net.borrow().pending.len())
}

pub fn take_ready(wait: Option<std::time::Duration>) -> Vec<Event> {
  NET.with(|net| {
    let net = net.borrow();
    let Some(receiver) = net.receiver.as_ref() else { return Vec::new() };
    let mut out = Vec::new();
    if let Some(wait) = wait {
      match receiver.recv_timeout(wait) {
        Ok(item) => out.push(item),
        Err(_) => return out,
      }
    }
    while let Ok(item) = receiver.try_recv() {
      out.push(item);
    }
    out
  })
}

pub fn continuation(id: u64, response: &Result<Response, String>) -> Option<Continuation> {
  let finished = host::with(|host| host.started.elapsed().as_secs_f64() * 1000.0);
  NET.with(|net| {
    let mut net = net.borrow_mut();
    if let Some(index) = net.ids.get(&id).copied() {
      net.sent[index].finished_at = Some(finished);
      if let Ok(response) = response {
        net.sent[index].status = Some(response.status);
        net.sent[index].response_bytes = response.body.len();
        net.sent[index].response = Some(ResponseMeta { status: response.status, headers: response.headers.clone(), protocol: response.protocol.clone(), encoded_size: response.encoded_size, decoded_size: response.body.len() });
        if let Ok(dir) = std::env::var("CF_DUMP_FO") {
          if net.sent[index].request.url.contains("/fo/") {
            let _ = std::fs::write(format!("{dir}/fo-{index}-resp.bin"), &response.body);
          }
        }
      }
    }
    net.pending.remove(&id)
  })
}
