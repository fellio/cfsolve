# cfsolve

**English** | [日本語](README_ja.md) | [AGENTS.md](AGENTS.md)

**Request-based Cloudflare Turnstile and IUAM (Managed Challenge) solver in Rust. No browser.**

cfsolve runs the real Cloudflare challenge script inside a V8 sandbox with a synthetic browser
environment and sends the HTTP requests itself, with a Chrome-like TLS fingerprint. It returns a
Turnstile token for widgets (or a `cf_clearance` cookie for Managed Challenge pages) without
starting Chrome, Playwright or any other browser.

- **No browser process.** One V8 isolate per solve, plus a Rust HTTP transport (BoringSSL).
- **Real challenge script.** The actual `api.js` and `h/g` orchestrator run unmodified; the solver
  only provides the DOM/BOM/WebGL/WebGPU/fonts/Intl/UA-CH surface they probe.
- **Turnstile widgets.** Page mode (`--turnstile`) or sitekey mode (`--sitekey`), with optional
  `--action` / `--cdata`.
- **IUAM / Managed Challenge pages.** Managed Challenges, including proof-of-work, return `cf_clearance`.
- **CLI and Rust library.** `cf-solve` on the command line, `cfsolve` as a crate.

Verified on `https://dashboard.nonecap.com/signup` (sitekey `0x4AAAAAADkESu5VN02iaX-3`, api.js
build `17ee31ac63b7`, `h/g` route): a real Turnstile token (880 characters on macOS arm64, 858 on
Linux, with the 29 Dec 2026 challenge build) is issued in about 3–9 seconds per solve.

### Tested sites

| Site | Mode | Result |
| --- | --- | --- |
| `https://dashboard.nonecap.com/signup` | page / sitekey | token (858–880 chars), ~3–9 s |
| `https://capskip.com/captcha-demo/cloudflare-turnstile/` | page / sitekey | token (858–880 chars), ~8 s |
| `https://nopecha.com/demo/turnstile` | page | token (21-char test token), ~4 s |
| `https://2captcha.com/demo/cloudflare-turnstile` | sitekey | token (21-char test token), ~3 s |
| `https://tools.ozeu.net/` (IUAM) | challenge page | HTTP 200 + `cf_clearance`, ~8 s |
| `https://capskip.com/captcha-demo/cloudflare-challenge/` (IUAM) | challenge page | HTTP 200 + `cf_clearance`, ~10 s |

Page mode needs the site's own scripts to render the widget; if a site's JavaScript fails in the
sandbox (e.g. module-only scripts), use `--sitekey` with the widget's sitekey.

## Build

Requirements: Rust stable (edition 2024), CMake, a C/C++ compiler, libclang, and NASM on
Linux/Windows (BoringSSL). The `v8` crate fetches/builds V8 on first build.

```sh
cargo build --release --bin cf-solve
./target/release/cf-solve https://dashboard.nonecap.com/signup --turnstile --wait 40
```

Release builds use fat LTO; the first build takes a few minutes, incremental builds 1–2 minutes.

## Random UA profiles

The built-in `profiles/mac` is a recorded Chrome 159 profile. Generate a random desktop Chrome
159 user agent with matching `profile.json`, `user-agent-data.json`, and `navigator.json`:

```sh
bun install
bun scripts/gen-profile.ts --platform win --out profiles/win
bun scripts/gen-profile.ts --platform linux --out profiles/linux
bun scripts/gen-profile.ts                 # random platform -> profiles/generated/<platform>
```

`user-agents` is used only at generation time. Each run copies the full `profiles/mac` bundle and
overrides the platform-visible fields: UA/UA-CH, `navigator.platform`, hardware, screen/window,
GPU/WebGL identity, speech voices, and window position. Deep recordings that cannot be synthesized
(fonts, canvas, audio, WebRTC, shape data) remain from the recorded Mac profile. The checked-in
`profiles/win` and `profiles/linux` bundles were produced this way. Use a generated directory with
`cf-solve --machine profiles/win`.

`profiles/mac`, `profiles/linux`, and the real-device Android profiles `profiles/android-vivo-x200s`
(Chrome 157) and `profiles/android-oneplus-pjd110` (Chrome 158) pass Turnstile and IUAM pages.
The Android profiles are opt-in with `--machine profiles/android-vivo-x200s` or `CF_MACHINE`, and
are included in `cf-server` random selection when their directories are present. **Turnstile solves do not use
Windows profiles**: if `--machine`, `CF_MACHINE`, or random selection points at a Windows profile
(directory `win`/`win-*`, or `profile.json` with Win32/platform Windows), the solver falls back to
`mac`, then `linux`, then the embedded macOS profile. IUAM and other non-Turnstile solves may still
use a Windows profile explicitly.

`profiles/win` is an older hybrid workaround: it keeps `navigator.platform: Win32`, Windows
UA-CH, NVIDIA WebGPU identity and Microsoft voices, but uses the recorded macOS UA and Apple Metal
WebGL strings, and its canvas/font deep recordings remain macOS. `profiles/win-real` is a retained
research capture with a genuine Windows Chrome 159 UA/fonts/audio/WebGL identity; a real Windows
Chrome capture passes Turnstile, but the request-based solver still fails with `600010` on that
profile. The remaining mismatch is documented in [WIN_REAL_HANDOFF.md](WIN_REAL_HANDOFF.md):
payload strings, hashes, fonts/audio and API shapes are aligned, while the opaque telemetry blobs
and randomized DOM layout probes still differ from real Chrome. Turnstile therefore rejects both
Windows profiles and falls back to the recorded macOS/Linux paths. The generator still applies the
legacy hybrid when `--platform win` is used.

## Docker

Each profile has its own image. `PROFILE` selects the full profile copied into the image and sets
`CF_MACHINE`:

```sh
docker build --build-arg PROFILE=mac -t cfsolve:mac .
docker build --build-arg PROFILE=win -t cfsolve:win .
docker build --build-arg PROFILE=linux -t cfsolve:linux .

docker run --rm -p 8080:8080 cfsolve:win
curl -s http://127.0.0.1:8080/health
curl -s -X POST http://127.0.0.1:8080/solve \
  -H 'content-type: application/json' \
  --data '{"url":"https://gitlab.com/users/sign_in","wait":40,"clearance_only":true}'
```

`CF_MACHINE` can also be set directly for a non-Docker server:

```sh
CF_MACHINE=profiles/linux CF_LISTEN=127.0.0.1:8080 ./target/release/cf-server
```

When `CF_MACHINE` is unset, every `/solve` randomly picks one of the available `profiles/mac`,
`profiles/win`, or `profiles/linux` directories (looked up through `CF_PROFILES_DIR`, the current
directory, or ancestors of the executable). If no profile directory exists, the embedded macOS
profile is used.

Images use a distroless nonroot runtime with only `cf-server`, a BuildKit Cargo cache, thin LTO, and
one compiled base per architecture; profile jobs only add the selected profile directory.
`.github/workflows/docker.yml` builds `linux/amd64` and `linux/arm64` natively and uploads gzipped
image tarballs (`cfsolve-docker-<profile>-<arch>.tar.gz`, not wrapped in a `.zip`) as workflow
artifacts. Download one from the run page, then load it. `gh run download` cannot fetch these unzipped
artifacts ([cli/cli#13012](https://github.com/cli/cli/issues/13012)); with the GitHub CLI use
`gh api repos/<owner>/<repo>/actions/artifacts/<artifact-id>/zip > <file>.tar.gz` instead.

```sh
docker load -i cfsolve-docker-win-amd64.tar.gz
docker run --rm -p 8080:8080 cfsolve:win
```

## Quick start

```sh
# 1) Page mode: load the real page (runs its scripts, including Next.js hydration)
cf-solve https://dashboard.nonecap.com/signup --turnstile --wait 40

# 2) Sitekey mode: serve a one-widget page at the given URL and solve that
cf-solve https://dashboard.nonecap.com/signup --turnstile --sitekey 0x4AAAAAADkESu5VN02iaX-3 --wait 40
```

- The token is printed to **stdout** (one line); progress and the summary go to **stderr**.
- Exit code `0` means a token was obtained.
- `--json` prints the whole outcome as one JSON object:

```json
{"cleared": true, "status": 200, "verdict": "passed", "elapsed_ms": 2875,
 "turnstile": "1.KVQZV27v39dIGVgMl7cqaGXlHFBKDewnbj_ifJ...", "exit": {"address": "203.0.113.10", "colo": "FRA", "country": "DE"}}
```

- `CF_LOG=1` prints the timeline (requests, postMessages, JS timings) to stderr.

### CLI flags

| Flag | Description |
| --- | --- |
| `--turnstile` | print the page's Turnstile token instead of the body |
| `--sitekey <key>` | build the Turnstile widget from this sitekey instead of loading the page |
| `--action <name>` / `--cdata <value>` | widget action / cdata (with `--sitekey`) |
| `--wait <seconds>` | time limit, default 20 |
| `--proxy <url>` | `http://` or `socks5h://` |
| `--secondary-proxy <url>` | send the challenge orchestrate script through this proxy instead |
| `--tunnel` | shorthand for `--proxy socks5h://127.0.0.1:1080` |
| `--country <code>` | sets the reported time zone |
| `--detect-country` | looks up the exit's country first and sets the time zone from it |
| `--seed <number>` | pins the machine state and identity |
| `--synthetic` | composes a fresh identity from the seed |
| `--unsafe-gpu` | lets that identity use another Apple GPU class |
| `--machine <dir>` | loads another machine profile than the built-in `profiles/mac` |
| `--clearance` | prints the request headers to reuse instead of the body |
| `--clearance-only` | stops as soon as `cf_clearance` is set |
| `--json` | prints the whole outcome as one JSON object |
| `--minimal` | prints only the status line |
| `--refresh <n>` | reruns the page's challenge script n times after the solve |
| `--rounds <n>` | challenges to solve in one call, default 3 |
| `--v8-flags <flags>` | passed to V8 after the defaults in `src/solve.rs` |
| `--repeat <n>` `--concurrency <n>` | load mode: one seed per solve, prints aggregate stats |

### IUAM / Managed Challenge pages

For a page behind "I'm Under Attack Mode" or a Managed Challenge, pass the page URL without
`--turnstile`. The solver runs the challenge page's orchestrator (`/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1`),
solves the proof-of-work and the Turnstile widget it embeds, collects `cf_clearance`, then requests
the page again and prints the cleared body:

```sh
cf-solve https://tools.ozeu.net/ --wait 40            # prints the cleared page (HTTP 200)
cf-solve https://tools.ozeu.net/ --wait 40 --json     # {"cleared": true, "verdict": "passed", "cookies": [{"name": "cf_clearance", ...}], ...}
cf-solve https://tools.ozeu.net/ --wait 40 --clearance  # prints the headers to reuse (with the cookie)
cf-solve https://tools.ozeu.net/ --wait 40 --clearance-only  # stops as soon as cf_clearance is set
```

`cf_clearance` is bound to the exit IP address and the user agent, so reuse the headers from
`--clearance` (or the same `--proxy` and profile) for follow-up requests.

## Parallel server

See [docs/parallel-server.md](docs/parallel-server.md) for the full API, independence and
deployment details.

Build and run the HTTP server:

```sh
cargo build --release --bin cf-server
CF_LISTEN=127.0.0.1:8080 CF_CONCURRENCY=4 ./target/release/cf-server
```

Every solve gets its own thread, V8 isolate, cookie jar and identity. `CF_CONCURRENCY` caps
simultaneous solves (default: available CPU parallelism); extra requests wait in a bounded queue
(default 100, `CF_QUEUE`) and only get HTTP 429 when that queue is full.

Endpoints:

- `GET /health` -> `{ "ok": true, "solver": "cfsolve-v8" }`
- `POST /solve` with `{ "url": "https://...", "wait": 40, "clearance_only": true }`
  (add `"turnstile": true` for a widget page, or `"sitekey": "0x..."` with optional `action` / `cdata`)

Responses include `cookies`, `cookie_header`, `headers`, `user_agent`, `elapsed_ms` and the
solve `exit` (or `turnstile` for widgets). Each cookie entry carries `path`, `secure`, `httpOnly`,
and optional `domain` / `sameSite`, so wreq-js clients can restore it with
`session.setCookies(cookies, origin)` in a fresh session per solve. Reuse the non-Cookie headers and
the same egress IP when sending later requests; see
[docs/parallel-server.md](docs/parallel-server.md#using-the-cookie-with-wreq-js).

## How it works

1. `api.js` is fetched and executed in a V8 isolate. It creates the challenge iframe
   (`/cdn-cgi/challenge-platform/h/g/turnstile/f/av0/rch/<widget>/<sitekey>/auto`), which the solver
   runs as a second realm inside the same isolate.
2. The orchestrator script probes the environment (DOM, canvas, WebGL, WebGPU, fonts, Intl, UA-CH,
   WebRTC, audio, workers, …) and encrypts its payloads. The solver implements those browser APIs
   in `src/impls/` on top of a recorded macOS Chrome profile (`profiles/mac`).
3. Turnstile flow: `fo1` (~1.9 KB) → ~200 KB response → `fo2` (~70 KB) → `interactiveBegin`
   (checkbox shown) → the solver clicks it (`src/impls/interact.rs`) → `fo3` (~73 KB) → `complete`
   message → token extracted from the `postMessage` (`src/impls/trace.rs`).
4. Every `fetch` / `XHR` / WebSocket / WebRTC request made by the script is bridged to the Rust
   transport (`src/transport.rs`, `src/http.rs`), which sends it with Chrome's TLS fingerprint and
   header order.
5. For Managed Challenge pages, the same machinery runs the challenge page's orchestrator,
   including proof-of-work, and collects `cf_clearance`.

## Rust library

```toml
[dependencies]
cfsolve = { path = "../cfsolve" }
```

```rust
use cfsolve::{Options, TurnstileWidget};

let outcome = cfsolve::solve(&Options::new("https://dashboard.nonecap.com/signup").with_turnstile())?;
let token = outcome.turnstile.expect("token");

let widget = TurnstileWidget::new("0x4AAAAAADkESu5VN02iaX-3");
let outcome = cfsolve::solve(&Options::new("https://dashboard.nonecap.com/signup").with_turnstile_widget(widget))?;
```

Each solve has its own thread, V8 isolate, cookie jar, seed, identity and exit; only the network
runtime is shared. `cfsolve::solve_many(jobs, concurrency)` runs a batch.

Other binaries in the crate:

- `cf-sites` solves every line of `tests/sites.txt` (`url | status | body marker`).
- `cf-request` sends one request described by JSON on stdin through the solver's TLS stack.
- `cf-fetch <url>` follows redirects without running JavaScript and prints headers and cookies.

## Debugging and analysis

The solver has built-in hooks for comparing its payloads against a real browser:

```sh
# Dump /fo/ request and response bodies, and the session key
CF_LOG=1 CF_DUMP_FO=/tmp/fo CF_DUMP_KEYS=/tmp/keys \
  cf-solve https://dashboard.nonecap.com/signup --turnstile --sitekey 0x4AAAAAADkESu5VN02iaX-3 --wait 40

# Decrypt a dumped payload (s16 is fixed per challenge build)
python3 tools/fo_decrypt.py /tmp/fo/fo-10-req.bin /tmp/keys/key-0-iframe.bin \
  64584341535a5447656f4f7272465351 /tmp/fo3.pt.bin

# Compare two decrypted payloads as strings
python3 tools/fo_diff.py /tmp/fo3.pt.bin.json /tmp/chrome-fo3.pt.bin.json
```

`tools/cdp-capture.py` captures the same artefacts from a real Chrome (via blowser) as an oracle:
the 128-byte session key, every `/fo/` request/response (plus `fo-N-headers.json` with the request
headers), the ray id and the final token. `CF_DUMP_SCRIPTS=<dir>` saves the challenge scripts and
`CF_LOG_HEADERS=1` prints the solver's outgoing request headers for comparison.

See [AGENTS.md](AGENTS.md) for the full step-by-step workflow when Cloudflare changes the
challenge (new build, `fail 600010`, 400 on `fo2`, missing DOM API, …).

## Limitations

- Turnstile tokens are single-use; the page callback (form submit) is not executed by the solver.
- Cloudflare changes the challenge regularly. When it does, update the environment or the
  transport; AGENTS.md describes how to find the difference.
- One browser profile ships (`profiles/mac`, Chrome 159 on macOS). Other platforms need their own
  recording (`--machine`).
- Per-job time zones are only supported on Linux; on macOS/Windows the first solve sets the process
  time zone.
- Respect rate limits: repeated solves in a short window may return `400020` or `600010`.

## Credits and license

MIT — see [LICENSE](LICENSE).

cfsolve builds on [proofofbots/cloudflare-challenge-solver](https://github.com/proofofbots/cloudflare-challenge-solver)
(MIT), which provides the V8 sandbox, the browser environment and the transport. This project adds
`MessageChannel`/`MessagePort` and `IntersectionObserver`/`ResizeObserver` (needed by real pages
such as Next.js apps), the `CF_DUMP_FO` / `CF_DUMP_KEYS` analysis hooks, and the tools in `tools/`.
