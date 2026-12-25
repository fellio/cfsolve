use research_cf::transport;
use std::io::Read;
use std::process::ExitCode;
use std::time::Duration;

const USAGE: &str = "usage: cf-request < request.json\n  {\"url\", \"method\", \"headers\": [[name, value]], \"body_base64\"?, \"proxy\"?, \"timeout_ms\"?}";
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encode(bytes: &[u8]) -> String {
  let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
  for chunk in bytes.chunks(3) {
    let value = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
    for index in 0..4 {
      if index <= chunk.len() {
        out.push(ALPHABET[(value >> (18 - 6 * index) & 63) as usize] as char);
      } else {
        out.push('=');
      }
    }
  }
  out
}

fn decode(text: &str) -> Result<Vec<u8>, String> {
  let mut out = Vec::with_capacity(text.len() / 4 * 3);
  let mut buffer = 0u32;
  let mut bits = 0;
  for byte in text.bytes().filter(|byte| !byte.is_ascii_whitespace() && *byte != b'=') {
    let value = ALPHABET.iter().position(|candidate| *candidate == byte).ok_or("body_base64 is not base64")? as u32;
    buffer = buffer << 6 | value;
    bits += 6;
    if bits >= 8 {
      bits -= 8;
      out.push((buffer >> bits) as u8);
      buffer &= (1 << bits) - 1;
    }
  }
  Ok(out)
}

fn fail(message: impl std::fmt::Display) -> ExitCode {
  println!("{}", serde_json::json!({ "error": message.to_string() }));
  ExitCode::FAILURE
}

fn main() -> ExitCode {
  if std::env::args().skip(1).any(|argument| argument == "--help" || argument == "-h") {
    eprintln!("{USAGE}");
    return ExitCode::from(2);
  }
  let mut input = String::new();
  if let Err(error) = std::io::stdin().read_to_string(&mut input) {
    return fail(format!("stdin: {error}"));
  }
  let request: serde_json::Value = match serde_json::from_str(&input) {
    Ok(value) => value,
    Err(error) => return fail(format!("request is not JSON: {error}")),
  };
  let Some(url) = request["url"].as_str() else { return fail("url is required") };
  let method = request["method"].as_str().unwrap_or("GET");
  let headers: Vec<(String, String)> = request["headers"]
    .as_array()
    .map(|pairs| pairs.iter().filter_map(|pair| Some((pair[0].as_str()?.to_string(), pair[1].as_str()?.to_string()))).collect())
    .unwrap_or_default();
  let body = match request["body_base64"].as_str() {
    Some(text) => match decode(text) {
      Ok(bytes) => Some(bytes),
      Err(error) => return fail(error),
    },
    None => None,
  };
  let timeout = Duration::from_millis(request["timeout_ms"].as_u64().unwrap_or(30_000));
  match transport::send_exact(url, method, &headers, body, request["proxy"].as_str(), timeout) {
    Ok(response) => {
      println!(
        "{}",
        serde_json::json!({
          "status": response.status,
          "protocol": response.protocol,
          "headers": response.headers.iter().map(|(name, value)| serde_json::json!([name, value])).collect::<Vec<_>>(),
          "set_cookies": response.set_cookies,
          "body_base64": encode(&response.body),
        })
      );
      ExitCode::SUCCESS
    }
    Err(error) => fail(error),
  }
}

#[cfg(test)]
mod tests {
  use super::{decode, encode};

  #[test]
  fn base64_round_trips() {
    for sample in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar", &[0u8, 255, 128, 7]] {
      assert_eq!(decode(&encode(sample)).unwrap(), sample);
    }
    assert_eq!(encode(b"foobar"), "Zm9vYmFy");
    assert_eq!(encode(b"fo"), "Zm8=");
  }
}
