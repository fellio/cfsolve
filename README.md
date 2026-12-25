<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/logo-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="images/logo.svg" />
    <img src="images/logo.svg" alt="Cloudflare Challenge Solver" width="468" />
  </picture>
</p>

<p align="center">
  <a href="https://github.com/proofofbots/cloudflare-challenge-solver/releases/latest"><img src="https://img.shields.io/github/v/release/proofofbots/cloudflare-challenge-solver?label=release" alt="Latest release" /></a>
  <a href="https://github.com/proofofbots/cloudflare-challenge-solver/commits/main"><img src="https://img.shields.io/github/last-commit/proofofbots/cloudflare-challenge-solver?label=last%20update" alt="Last update" /></a>
  <a href="https://github.com/proofofbots/cloudflare-challenge-solver/stargazers"><img src="https://img.shields.io/github/stars/proofofbots/cloudflare-challenge-solver" alt="Stars" /></a>
  <a href="https://discord.gg/PQQUNm7CJa"><img src="https://img.shields.io/badge/Discord-join-5865F2?logo=discord&logoColor=white" alt="Discord" /></a>
  <a href="https://proofofbot.de/"><img src="https://img.shields.io/badge/free_API-proofofbot.de-22c55e" alt="Free hosted API" /></a>
</p>

<p align="center">
  Solves Cloudflare's Managed Challenge and Turnstile without a browser.
</p>

<p align="center">
  <a href="#install">Install</a> •
  <a href="#usage">Usage</a> •
  <a href="#turnstile">Turnstile</a> •
  <a href="#library">Library</a> •
  <a href="#concurrency">Concurrency</a>
</p>

## Highlights

- Solves using a fast and lightweight V8 sandbox.
- Managed Challenge and Turnstile, including widgets are solved.
- About 1.7 s per solve, built-in high-concurrency support.
- A slightly different fingerprint is used for every solve.

## Install

### Prebuilt binaries

<details>
<summary>Linux & MacOS</summary>

```sh
curl -fsSL "https://github.com/proofofbots/cloudflare-challenge-solver/releases/latest/download/cloudflare-challenge-solver-$(uname -s)-$(uname -m).tar.gz" | tar xz
./cloudflare-challenge-solver/cf-solve https://uam.proofofbot.de/
```

</details>

<details>
<summary>Windows (powershell)</summary>

```powershell
Invoke-WebRequest https://github.com/proofofbots/cloudflare-challenge-solver/releases/latest/download/cloudflare-challenge-solver-Windows-x86_64.zip -OutFile solver.zip
Expand-Archive solver.zip -DestinationPath .
.\cloudflare-challenge-solver\cf-solve.exe https://uam.proofofbot.de/
```

</details>

### Build from source

<details>
<summary>Clone, build with cargo</summary>

You need a current stable Rust and CMake. On Windows, use the MSVC toolchain.

```sh
git clone https://github.com/proofofbots/cloudflare-challenge-solver
cd cloudflare-challenge-solver
cargo build --release
```

The binaries land in `target/release/`.

</details>

## Usage

Solve a page and print its body:

```sh
cf-solve https://uam.proofofbot.de/
```

The body goes to stdout and a summary to stderr:

```
$ ./scripts/solve.sh https://uam.satellitelayer7.st/nginx_status
ok
HTTP 200 after 2669 ms, escalated: bad IP rep, solving PoW
fingerprint mac (MacIntel, Chrome 158, Apple M3, 8 cores, 16 GB, 1710x1107 @2x), TLS Chrome 149 (BoringSSL)
state seed 0x84f6fefd8da6b78f, battery 23% discharging, downlink 1.4 Mbps, rtt 300 ms (3g), quota 10.00 GiB
exit FI (HEL)
cookies cf_clearance
2706 ms
```

Print the headers to reuse instead of the body, cookie included:

```sh
cf-solve https://uam.proofofbot.de/ --clearance
```

Go through a proxy, with the time zone taken from the exit's country:

```sh
cf-solve https://uam.proofofbot.de/ --proxy socks5h://user:pass@host:1080 --detect-country
```

## Flags

| flag | meaning |
|---|---|
| `--wait <seconds>` | time limit, default 20 |
| `--proxy <url>` | `http://` or `socks5h://` |
| `--secondary-proxy <url>` | sends the challenge orchestrate script through this proxy instead |
| `--tunnel` | shorthand for `--proxy socks5h://127.0.0.1:1080` |
| `--country <code>` | sets the reported time zone |
| `--detect-country` | looks up the exit's country first and sets the time zone from it |
| `--seed <number>` | pins the machine state and identity |
| `--synthetic` | composes a fresh identity from the seed |
| `--unsafe-gpu` | lets that identity use another Apple GPU class |
| `--machine <dir>` | loads another machine profile than the built-in `profiles/mac` |
| `--clearance` | prints the request headers to reuse instead of the body |
| `--clearance-only` | stops as soon as `cf_clearance` is set |
| `--turnstile` | prints the page's Turnstile token instead of the body |
| `--sitekey <key>` `--action <name>` `--cdata <value>` | builds the Turnstile widget from these instead of loading the page |
| `--json` | prints the whole outcome as one JSON object |
| `--minimal` | prints only the status line |
| `--refresh <n>` | reruns the page's challenge script n times after the solve and reports each new clearance |
| `--rounds <n>` | challenges to solve in one call, default 3 |
| `--v8-flags <flags>` | passed to V8 after the defaults in `src/solve.rs` |
| `--repeat <n>` `--concurrency <n>` | load mode: one seed per solve, prints aggregate stats |

## Turnstile

Run the widgets on a page and print the token:

```sh
cf-solve https://api.proofofbot.de/test/turnstile/basic --turnstile
```

Build the widget from its sitekey without loading the page. Use this when the widget only shows up after a form interaction, or the page is heavy:

```sh
cf-solve https://api.proofofbot.de/test/turnstile/login --sitekey 0x4AAAAAAGtnZwlh62xwDwBR --action login
```

The solver serves a one-widget page at the URL you pass, so Cloudflare checks that origin against the sitekey's allowed hostnames. Pass the site's real URL, and the same `--action` and `--cdata` its own widget uses if the backend checks them.

From Rust:

```rust
use research_cf::{Options, TurnstileWidget};

let outcome = research_cf::solve(&Options::new("https://api.proofofbot.de/test/turnstile/basic").with_turnstile())?;
let token = outcome.turnstile.expect("token");

let widget = TurnstileWidget::new("0x4AAAAAAGtnZwlh62xwDwBR").with_action("login");
let outcome = research_cf::solve(&Options::new("https://api.proofofbot.de/test/turnstile/login").with_turnstile_widget(widget))?;
```

The solver stops the moment a widget posts its token, before the page's own callback runs, because a token passes siteverify only once. Sending it to the site is up to you. It is not tied to the exit address, so you can submit it from anywhere.

A Managed Challenge in front of the page gets solved first. If a widget uses `execution: "execute"` and the page has not called `turnstile.execute()` within 600 ms, the solver calls it.

## Library

```toml
[dependencies]
cloudflare-challenge-solver = { path = "../cloudflare-challenge-solver" }
```

The crate is imported as `research_cf`.

```rust
let outcome = research_cf::solve(&research_cf::Options::new("https://uam.proofofbot.de/").with_tunnel())?;
println!("{} {}", outcome.status, outcome.body);
```

Solve once, then make the requests yourself:

```rust
let outcome = research_cf::solve(&research_cf::Options::new(url))?;
let clearance = &outcome.clearance;

let mut request = ureq::get(url);
for (name, value) in &clearance.headers {
    request = request.set(name, value);
}
let body = request.call()?.into_string()?;
```

`clearance.headers` holds the headers Chrome would send for a document request to that host, in Chrome's order, with the cookie. `cf_clearance` is bound to the exit address and the user agent, so send it from `clearance.exit_address` with the same headers.

To run the challenge over your own HTTP stack, implement `Transport`:

```rust
use research_cf::{HttpRequest, HttpResponse, Reply, Transport};

struct MyStack;

impl Transport for MyStack {
    fn dispatch(&self, request: HttpRequest, reply: Reply) {
        std::thread::spawn(move || match my_https_call(&request) {
            Ok((status, headers, body)) => reply.respond(HttpResponse::new(status, headers, body)),
            Err(error) => reply.fail(error.to_string()),
        });
    }
}

let options = research_cf::Options::new(url).with_transport(std::sync::Arc::new(MyStack));
```

`examples/curl_transport.rs` is a working one that drives the whole challenge through `curl`:

```sh
CF_CURL_PROXY=socks5h://127.0.0.1:1080 cargo run --release --example curl_transport -- https://uam.proofofbot.de/
```

## Concurrency

Each solve has its own thread, V8 isolate, cookie jar, seed, identity and exit. Only the network runtime is shared.

```rust
use research_cf::Options;

let jobs: Vec<_> = (0..200).map(|index| Options::new(url).with_seed(index).with_synthetic_identity()).collect();
let results = research_cf::solve_many(jobs, 20);
```

`solve_many` keeps at most 20 solves in flight and returns results in job order. `solve` is safe to call from your own threads too.

Measured on an Apple M3 (8 cores), 5 solves in a row:

| | passed without PoW | escalated to checkbox |
|---|---|---|
| CPU per solve | 1.5 s | 2.0 s |
| wall time per solve (p50) | 1.7 s | 2.6 s |

## Other tools

* `cf-sites` solves every line of `tests/sites.txt` (`url | status | body marker`) and exits non-zero if one misses. `--only npmjs` runs a subset.
* `cf-request` sends one request exactly as described by JSON on stdin, through the solver's Chrome TLS stack, and prints the response as JSON.
* `cf-fetch <url>` follows redirects without running any JavaScript and prints every hop's headers and the cookies set. `--out <dir>` saves the bodies.

## Fingerprint

The default profile is Chrome on an Apple M3 Mac, recorded into `profiles/mac`. Battery and network state come from the seed and the clock, so runs minutes apart agree and runs hours apart differ the way one laptop's would. Nothing is stored on disk.

`--synthetic` picks display, window size, cores, memory, time zone and languages from `data/mac-corpus.json` and keeps the recorded GPU, so canvas, WebGL, audio and fonts still match the hardware it reports.

## Limitations

* Each solve gets its own time zone only on Linux, where `build.rs` wraps ICU's `TimeZone::createDefault`. Elsewhere the first time zone wins, and a later solve that asks for another one fails.
* The wrapped symbol carries the ICU version. A `v8` upgrade that moves ICU needs the name changed in `build.rs` and `src/session.rs`.
* `--unsafe-gpu` makes the rendered canvas and WebGL output disagree with the reported GPU.
* Only one machine profile ships. Others have to be recorded and passed with `--machine`.

## Contributions
I'd be very delighted if someone could make a PR with a overhauled README that isn't as headache inducing as this.

Also need Npm/Pypi/Go/... packages setup and ci-cd releases to them. 

## Contact 

Email: proofofbot@pm.me

## License

Licensed under the [MIT License](LICENSE). If you use this project, linking back to [this repository](https://github.com/proofofbots/cloudflare-challenge-solver) is appreciated!
