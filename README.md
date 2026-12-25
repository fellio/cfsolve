<p align="center">
  <a name="top"></a>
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
  Solves Cloudflare Managed Challenges and Turnstile widgets without a browser.
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#reference">Reference</a> ·
  <a href="#benchmarks">Benchmarks</a> ·
  <a href="#limitations">Limits</a>
</p>

## Highlights

- Use `cf-solve` on the command line or `research_cf` in Rust.
- Each concurrent solve has its own V8 isolate, cookie jar and browser fingerprint.
- On an Apple M3, [median solve time](#benchmarks) was **1.7 s** without proof of work and **2.6 s** with a checkbox.

## Install

[Download the latest release](https://github.com/proofofbots/cloudflare-challenge-solver/releases/latest) for Linux (x86-64 or ARM64), macOS (Apple silicon) or Windows (x86-64).

<details>
<summary><a name="prebuilt-binaries"></a><strong>Prebuilt binaries</strong> &nbsp;·&nbsp; Terminal install</summary>
<br>

**Linux and macOS**

```sh
curl -fsSL "https://github.com/proofofbots/cloudflare-challenge-solver/releases/latest/download/cloudflare-challenge-solver-$(uname -s)-$(uname -m).tar.gz" | tar xz
./cloudflare-challenge-solver/cf-solve https://uam.proofofbot.de/
```

**Windows (PowerShell)**

```powershell
Invoke-WebRequest https://github.com/proofofbots/cloudflare-challenge-solver/releases/latest/download/cloudflare-challenge-solver-Windows-x86_64.zip -OutFile solver.zip
Expand-Archive solver.zip -DestinationPath .
.\cloudflare-challenge-solver\cf-solve.exe https://uam.proofofbot.de/
```

</details>

<details>
<summary><a name="build-from-source"></a><strong>From source</strong> &nbsp;·&nbsp; Rust and CMake</summary>
<br>

Building from source requires stable Rust and CMake. Windows also requires the MSVC toolchain.

```sh
git clone https://github.com/proofofbots/cloudflare-challenge-solver
cd cloudflare-challenge-solver
cargo build --release
```

Cargo writes the binaries to `target/release/`.

</details>

## Reference

<details>
<summary><a name="usage"></a><strong>Command line</strong> &nbsp;·&nbsp; Examples</summary>
<br>

**Response body**

```sh
cf-solve https://uam.proofofbot.de/
```

The response body goes to `stdout` and the summary to `stderr`.

```text
$ ./scripts/solve.sh https://uam.satellitelayer7.st/nginx_status
ok
HTTP 200 after 2669 ms, escalated: bad IP rep, solving PoW
fingerprint mac (MacIntel, Chrome 158, Apple M3, 8 cores, 16 GB, 1710x1107 @2x), TLS Chrome 149 (BoringSSL)
state seed 0x84f6fefd8da6b78f, battery 23% discharging, downlink 1.4 Mbps, rtt 300 ms (3g), quota 10.00 GiB
exit FI (HEL)
cookies cf_clearance
2706 ms
```

**Request headers**

```sh
cf-solve https://uam.proofofbot.de/ --clearance
```

**Proxy example**

```sh
cf-solve https://uam.proofofbot.de/ --proxy socks5h://user:pass@host:1080 --detect-country
```

</details>

<details>
<summary><a name="flags"></a><strong>CLI flags</strong> &nbsp;·&nbsp; Options and defaults</summary>
<br>

| Flag | Description |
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

</details>

<details>
<summary><a name="turnstile"></a><strong>Turnstile</strong> &nbsp;·&nbsp; CLI and Rust examples</summary>
<br>

**Page widget**

```sh
cf-solve https://api.proofofbot.de/test/turnstile/basic --turnstile
```

**Widget by sitekey**

```sh
cf-solve https://api.proofofbot.de/test/turnstile/login --sitekey 0x4AAAAAAGtnZwlh62xwDwBR --action login
```

The solver serves a one-widget page at the URL you pass, so Cloudflare checks that origin against the sitekey's allowed hostnames.

**Rust**

```rust
use research_cf::{Options, TurnstileWidget};

let outcome = research_cf::solve(&Options::new("https://api.proofofbot.de/test/turnstile/basic").with_turnstile())?;
let token = outcome.turnstile.expect("token");

let widget = TurnstileWidget::new("0x4AAAAAAGtnZwlh62xwDwBR").with_action("login");
let outcome = research_cf::solve(&Options::new("https://api.proofofbot.de/test/turnstile/login").with_turnstile_widget(widget))?;
```

The solver stops before the page callback runs. Turnstile tokens are single-use.

A Managed Challenge in front of the page gets solved first. If a widget uses `execution: "execute"` and the page has not called `turnstile.execute()` within 600 ms, the solver calls it.

</details>

<details>
<summary><a name="library"></a><strong>Rust library</strong> &nbsp;·&nbsp; Setup and transports</summary>
<br>

```toml
[dependencies]
cloudflare-challenge-solver = { path = "../cloudflare-challenge-solver" }
```

The Rust crate name is `research_cf`.

```rust
let outcome = research_cf::solve(&research_cf::Options::new("https://uam.proofofbot.de/").with_tunnel())?;
println!("{} {}", outcome.status, outcome.body);
```

**HTTP client example**

```rust
let outcome = research_cf::solve(&research_cf::Options::new(url))?;
let clearance = &outcome.clearance;

let mut request = ureq::get(url);
for (name, value) in &clearance.headers {
    request = request.set(name, value);
}
let body = request.call()?.into_string()?;
```

`clearance.headers` holds the headers Chrome would send for a document request to that host, in Chrome's order, with the cookie. `cf_clearance` is bound to the exit address and the user agent.

**Custom transport**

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

`examples/curl_transport.rs` implements `Transport` with `curl`.

```sh
CF_CURL_PROXY=socks5h://127.0.0.1:1080 cargo run --release --example curl_transport -- https://uam.proofofbot.de/
```

</details>

<details>
<summary><a name="concurrency"></a><strong>Concurrency</strong> &nbsp;·&nbsp; State and job order</summary>
<br>

Each solve has its own thread, V8 isolate, cookie jar, seed, identity and exit. Only the network runtime is shared.

```rust
use research_cf::Options;

let jobs: Vec<_> = (0..200).map(|index| Options::new(url).with_seed(index).with_synthetic_identity()).collect();
let results = research_cf::solve_many(jobs, 20);
```

In this example, `solve_many` runs up to 20 jobs at a time and returns results in job order. The single-job `solve` function is thread-safe.

</details>

<details>
<summary><a name="other-tools"></a><strong>Tools</strong> &nbsp;·&nbsp; Site tests and HTTP utilities</summary>
<br>

- `cf-sites` solves every line of `tests/sites.txt` (`url | status | body marker`) and exits non-zero if one misses. `--only npmjs` runs a subset.
- `cf-request` sends one request exactly as described by JSON on stdin, through the solver's Chrome TLS stack, and prints the response as JSON.
- `cf-fetch <url>` follows redirects without running any JavaScript and prints every hop's headers and the cookies set. `--out <dir>` saves the bodies.

</details>

## Benchmarks

Times per solve, measured over five consecutive runs on an eight-core Apple M3.

| Scenario | Median wall time | CPU time |
|:---------|-----------------:|---------:|
| No proof of work | **1.7 s** | 1.5 s |
| Checkbox required | **2.6 s** | 2.0 s |

## Limitations

- The solver supports per-job time zones only on **Linux**.
- The project ships one **browser profile**, recorded with Chrome on an Apple M3 Mac.

<details>
<summary><a name="fingerprint"></a><strong>Technical notes</strong> &nbsp;·&nbsp; Profiles and ICU</summary>
<br>

**Browser profile**

The default profile lives in `profiles/mac`. Battery and network state depend on the seed and the clock. The solver stores neither on disk.

`--synthetic` picks display, window size, cores, memory, time zone and languages from `data/mac-corpus.json` and keeps the recorded GPU, so canvas, WebGL, audio and fonts still match the hardware it reports.

- `--unsafe-gpu` makes the rendered canvas and WebGL output disagree with the reported GPU.
- Additional profiles require a separate recording and `--machine`.

**Time zones**

On macOS and Windows, the first solve sets the time zone for the process. Later solves fail if they request a different one.

On Linux, `build.rs` wraps ICU’s `TimeZone::createDefault`. The symbol includes the ICU version. If a `v8` upgrade changes that version, update the symbol in `build.rs` and `src/session.rs`.

</details>

## Contributions

Help package the project for npm, PyPI or Go and automate releases. [Open an issue](https://github.com/proofofbots/cloudflare-challenge-solver/issues) or [join Discord](https://discord.gg/PQQUNm7CJa).

If you use this project, please consider [linking back to the repository](https://github.com/proofofbots/cloudflare-challenge-solver).

---

<p align="center">
  <a name="license"></a><a href="LICENSE" title="MIT license">MIT</a> &nbsp;·&nbsp;
  <a name="contact"></a><a href="mailto:proofofbot@pm.me">proofofbot@pm.me</a> &nbsp;·&nbsp;
  <a href="#top">Top&nbsp;↑</a>
</p>
