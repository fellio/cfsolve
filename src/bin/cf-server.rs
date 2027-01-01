//! Parallel HTTP server for cfsolve.
//!
//! Each solve runs on its own thread, V8 isolate, cookie jar and identity. The server caps the
//! number of simultaneous solves with `CF_CONCURRENCY`.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use cfsolve::{solve, Options, Outcome, TurnstileWidget, Verdict};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;

const MAX_BODY: usize = 1 << 20;
const MAX_WAIT_SECONDS: f64 = 300.0;
const DEFAULT_QUEUE_LIMIT: usize = 100;
const READ_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Deserialize)]
struct SolveRequest {
  url: String,
  #[serde(default)]
  wait: Option<f64>,
  #[serde(default)]
  proxy: Option<String>,
  #[serde(default)]
  secondary_proxy: Option<String>,
  #[serde(default)]
  country: Option<String>,
  #[serde(default)]
  seed: Option<u64>,
  #[serde(default)]
  synthetic: bool,
  #[serde(default = "default_true")]
  clearance_only: bool,
  #[serde(default)]
  include_body: bool,
  #[serde(default)]
  turnstile: bool,
  #[serde(default)]
  sitekey: Option<String>,
  #[serde(default)]
  action: Option<String>,
  #[serde(default)]
  cdata: Option<String>,
}

fn default_true() -> bool { true }

static RANDOM_FALLBACK: AtomicUsize = AtomicUsize::new(0);

fn profile_candidates(turnstile: bool) -> Vec<PathBuf> {
  let mut roots = Vec::new();
  if let Ok(root) = std::env::var("CF_PROFILES_DIR") {
    let root = root.trim();
    if !root.is_empty() {
      roots.push(PathBuf::from(root));
    }
  }
  roots.push(PathBuf::from("profiles"));
  if let Ok(executable) = std::env::current_exe() {
    let mut directory = executable.parent();
    while let Some(path) = directory {
      roots.push(path.join("profiles"));
      directory = path.parent();
    }
  }

  let mut candidates = Vec::new();
  for root in roots {
    for name in ["mac", "win", "linux", "android-vivo-x200s", "android-oneplus-pjd110"] {
      let path = root.join(name);
      if path.is_dir() && !(turnstile && cfsolve::profile_is_windows(&path)) {
        let path = path.canonicalize().unwrap_or(path);
        if !candidates.contains(&path) {
          candidates.push(path);
        }
      }
    }
  }
  candidates
}

fn random_profile(turnstile: bool) -> Option<PathBuf> {
  let candidates = profile_candidates(turnstile);
  if candidates.is_empty() {
    return None;
  }
  let mut bytes = [0u8; 8];
  let index = if getrandom::fill(&mut bytes).is_ok() {
    u64::from_le_bytes(bytes) as usize % candidates.len()
  } else {
    RANDOM_FALLBACK.fetch_add(1, Ordering::Relaxed) % candidates.len()
  };
  candidates.into_iter().nth(index)
}

fn selected_profile(turnstile: bool) -> Option<PathBuf> {
  let selected = if let Ok(machine) = std::env::var("CF_MACHINE") {
    let machine = machine.trim();
    if !machine.is_empty() {
      Some(PathBuf::from(machine))
    } else {
      random_profile(turnstile)
    }
  } else {
    random_profile(turnstile)
  };
  if turnstile {
    cfsolve::turnstile_profile(selected.as_deref())
  } else {
    selected
  }
}

fn options(request: &SolveRequest) -> Options {
  let mut options = Options::new(request.url.clone());
  if let Some(wait) = request.wait {
    options.wait = Duration::from_secs_f64(wait.clamp(1.0, MAX_WAIT_SECONDS));
  }
  options.proxy = request.proxy.clone();
  options.secondary_proxy = request.secondary_proxy.clone();
  options.country = request.country.clone();
  options.seed = request.seed;
  options.synthetic = request.synthetic;
  options.stop_at_clearance = request.clearance_only;
  let turnstile = request.turnstile || request.sitekey.is_some();
  options.machine = selected_profile(turnstile);
  if let Some(sitekey) = &request.sitekey {
    let mut widget = TurnstileWidget::new(sitekey.clone());
    if let Some(action) = &request.action {
      widget = widget.with_action(action.clone());
    }
    if let Some(cdata) = &request.cdata {
      widget = widget.with_cdata(cdata.clone());
    }
    options.turnstile = true;
    options.widget = Some(widget);
  } else if request.turnstile {
    options.turnstile = true;
  }
  options
}

fn verdict(verdict: Verdict) -> &'static str {
  match verdict {
    Verdict::Unchallenged => "unchallenged",
    Verdict::Passed => "passed",
    Verdict::Escalated => "escalated",
    Verdict::Blocked => "blocked",
    Verdict::Failed => "failed",
    Verdict::NotCleared => "not_cleared",
  }
}

fn outcome_json(outcome: &Outcome, include_body: bool) -> Value {
  let clearance = &outcome.clearance;
  let fingerprint = &outcome.fingerprint;
  let mut value = json!({
    "ok": true,
    "cleared": outcome.cleared,
    "status": outcome.status,
    "protocol": outcome.protocol,
    "verdict": verdict(outcome.verdict),
    "elapsed_ms": (outcome.elapsed.as_secs_f64() * 1000.0).round() as u64,
    "url": clearance.url,
    "host": clearance.host,
    "cookies": clearance.cookies.iter().map(|cookie| cookie.to_json()).collect::<Vec<_>>(),
    "cookie_header": clearance.cookie_header(),
    "headers": clearance.headers.iter().map(|(name, value)| json!([name, value])).collect::<Vec<_>>(),
    "user_agent": clearance.user_agent,
    "exit": outcome.exit.as_ref().map(|exit| json!({"address": exit.address, "country": exit.country, "colo": exit.colo})),
    "fingerprint": {
      "machine": fingerprint.machine,
      "platform": fingerprint.platform,
      "chrome": fingerprint.chrome,
      "gpu": fingerprint.gpu,
      "cores": fingerprint.cores,
      "memory_gb": fingerprint.memory,
      "screen": {"width": fingerprint.screen.0, "height": fingerprint.screen.1},
      "device_pixel_ratio": fingerprint.device_pixel_ratio,
      "tls": fingerprint.tls,
    },
    "script_errors": outcome.script_errors.len(),
    "turnstile": outcome.turnstile,
  });
  if include_body {
    value["body"] = json!(outcome.body);
    value["response_headers"] = json!(outcome.response_headers);
  }
  value
}

fn error_json(error: impl std::fmt::Display) -> Value {
  json!({"ok": false, "error": error.to_string()})
}

async fn read_request(stream: &mut TcpStream) -> std::io::Result<(String, String, String)> {
  let mut buffer = Vec::with_capacity(8192);
  let header_end;
  loop {
    let mut chunk = [0u8; 4096];
    let read = stream.read(&mut chunk).await?;
    if read == 0 {
      return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "empty request"));
    }
    buffer.extend_from_slice(&chunk[..read]);
    if let Some(index) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
      header_end = index;
      break;
    }
    if buffer.len() > MAX_BODY {
      return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "request too large"));
    }
  }
  let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
  let mut lines = head.split("\r\n");
  let request_line = lines.next().unwrap_or_default();
  let mut parts = request_line.split_whitespace();
  let method = parts.next().unwrap_or_default().to_string();
  let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/").to_string();
  let content_length = lines
    .filter_map(|line| line.split_once(':'))
    .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
    .and_then(|(_, value)| value.trim().parse::<usize>().ok())
    .unwrap_or(0);
  if content_length > MAX_BODY {
    return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "request body too large"));
  }
  let mut body = buffer[header_end + 4..].to_vec();
  while body.len() < content_length {
    let mut chunk = vec![0u8; (content_length - body.len()).min(8192)];
    let read = stream.read(&mut chunk).await?;
    if read == 0 {
      break;
    }
    body.extend_from_slice(&chunk[..read]);
  }
  body.truncate(content_length);
  Ok((method, path, String::from_utf8_lossy(&body).to_string()))
}

async fn respond(stream: &mut TcpStream, status: u16, value: &Value) -> std::io::Result<()> {
  let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{\"ok\":false}".to_vec());
  let reason = match status {
    200 => "OK",
    400 => "Bad Request",
    404 => "Not Found",
    405 => "Method Not Allowed",
    429 => "Too Many Requests",
    500 => "Internal Server Error",
    _ => "Error",
  };
  let head = format!(
    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
    body.len()
  );
  stream.write_all(head.as_bytes()).await?;
  stream.write_all(&body).await?;
  stream.shutdown().await
}

struct QueueSlot {
  pending: Arc<AtomicUsize>,
}

impl Drop for QueueSlot {
  fn drop(&mut self) {
    self.pending.fetch_sub(1, Ordering::AcqRel);
  }
}

fn reserve_queue_slot(pending: &Arc<AtomicUsize>, limit: usize) -> Option<QueueSlot> {
  let mut current = pending.load(Ordering::Relaxed);
  loop {
    if current >= limit {
      return None;
    }
    match pending.compare_exchange_weak(current, current + 1, Ordering::AcqRel, Ordering::Relaxed) {
      Ok(_) => return Some(QueueSlot { pending: pending.clone() }),
      Err(next) => current = next,
    }
  }
}

async fn handle(mut stream: TcpStream, permits: Arc<Semaphore>, queued: Arc<AtomicUsize>, queue_limit: usize) {
  let request = match tokio::time::timeout(READ_TIMEOUT, read_request(&mut stream)).await {
    Ok(Ok(request)) => request,
    Ok(Err(error)) => {
      let _ = respond(&mut stream, 400, &error_json(error)).await;
      return;
    }
    Err(_) => {
      let _ = respond(&mut stream, 400, &error_json("request read timed out")).await;
      return;
    }
  };
  let (method, path, body) = request;
  if method == "GET" && path == "/health" {
    let _ = respond(&mut stream, 200, &json!({"ok": true, "solver": "cfsolve-v8"})).await;
    return;
  }
  if method != "POST" {
    let _ = respond(&mut stream, 405, &error_json("use POST /solve")).await;
    return;
  }
  if path != "/solve" {
    let _ = respond(&mut stream, 404, &error_json("unknown endpoint")).await;
    return;
  }
  let permit = match permits.clone().try_acquire_owned() {
    Ok(permit) => permit,
    Err(_) => {
      let Some(slot) = reserve_queue_slot(&queued, queue_limit) else {
        let _ = respond(&mut stream, 429, &error_json("solve queue limit reached")).await;
        return;
      };
      let permit = permits.clone().acquire_owned().await;
      drop(slot);
      match permit {
        Ok(permit) => permit,
        Err(_) => {
          let _ = respond(&mut stream, 500, &error_json("solve semaphore closed")).await;
          return;
        }
      }
    }
  };
  let result = match serde_json::from_str::<SolveRequest>(&body) {
    Ok(request) => {
      let include_body = request.include_body;
      let options = options(&request);
      tokio::task::spawn_blocking(move || {
        let _permit = permit;
        solve(&options).map(|outcome| outcome_json(&outcome, include_body)).map_err(error_json)
      })
      .await
      .unwrap_or_else(|error| Err(error_json(error)))
    }
    Err(error) => Err(error_json(error)),
  };
  let response = match result {
    Ok(value) => value,
    Err(value) => value,
  };
  let status = if response.get("ok").and_then(Value::as_bool) == Some(false) { 500 } else { 200 };
  let _ = respond(&mut stream, status, &response).await;
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
  let address: SocketAddr = std::env::var("CF_LISTEN")
    .unwrap_or_else(|_| "127.0.0.1:8080".to_string())
    .parse()?;
  let concurrency = std::env::var("CF_CONCURRENCY")
    .ok()
    .and_then(|value| value.parse::<usize>().ok())
    .unwrap_or_else(|| std::thread::available_parallelism().map(|value| value.get()).unwrap_or(2));
  let queue_limit = std::env::var("CF_QUEUE")
    .ok()
    .and_then(|value| value.parse::<usize>().ok())
    .unwrap_or(DEFAULT_QUEUE_LIMIT);
  let permits = Arc::new(Semaphore::new(concurrency.max(1)));
  let queued = Arc::new(AtomicUsize::new(0));
  let listener = TcpListener::bind(address).await?;
  eprintln!("cfsolve server listening on {address} concurrency={} queue={queue_limit}", concurrency.max(1));
  loop {
    let (stream, _) = listener.accept().await?;
    let permits = permits.clone();
    let queued = queued.clone();
    tokio::spawn(async move { handle(stream, permits, queued, queue_limit).await });
  }
}
