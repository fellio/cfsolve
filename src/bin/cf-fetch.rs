use research_cf::transport;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

const USAGE: &str = "usage: cf-fetch <url> [--hops n] [--proxy url] [--out directory]";

fn main() -> ExitCode {
  let arguments: Vec<String> = std::env::args().skip(1).collect();
  let Some(url) = arguments.first().filter(|first| !first.starts_with('-')) else {
    eprintln!("{USAGE}");
    return ExitCode::from(2);
  };
  let flag = |name: &str| arguments.iter().position(|argument| argument == name).and_then(|index| arguments.get(index + 1)).cloned();
  let hops = flag("--hops").and_then(|value| value.parse().ok()).unwrap_or(4usize);
  let directory = flag("--out");
  let jar = Arc::new(Mutex::new(transport::Jar::new()));
  if let (Some(cookies), Ok(target)) = (flag("--cookie"), url::Url::parse(url)) {
    let host = target.host_str().unwrap_or("").to_string();
    let values: Vec<String> = cookies.split("; ").map(str::to_string).collect();
    transport::seed_cookies(&mut jar.lock().expect("cookie jar"), &host, &values);
  }
  let chain = match transport::fetch_chain(url, hops, flag("--proxy").as_deref(), jar.clone()) {
    Ok(chain) => chain,
    Err(reason) => {
      eprintln!("error {reason}");
      return ExitCode::FAILURE;
    }
  };
  for (index, response) in chain.iter().enumerate() {
    println!("hop {} {} {} {} bytes {}", index + 1, response.status, response.protocol, response.body.len(), response.url);
    for (name, value) in &response.headers {
      println!("  {name}: {}", &value[..value.len().min(200)]);
    }
    if let Some(directory) = &directory {
      let _ = std::fs::create_dir_all(directory);
      let path = format!("{directory}/hop{}.body", index + 1);
      if std::fs::write(&path, &response.body).is_ok() {
        println!("  body written to {path}");
      }
    }
  }
  let locked = jar.lock().expect("cookie jar");
  for (host, cookies) in &locked.cookies {
    for (name, value) in cookies {
      println!("cookie {host} {name}={value}");
    }
  }
  ExitCode::SUCCESS
}
