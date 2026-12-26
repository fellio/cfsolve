# AGENTS.md — working on cfsolve

[English README](README.md) | [日本語 README](README_ja.md)

This file is for agents (and humans) maintaining cfsolve when Cloudflare changes the challenge.
It explains how the solver is put together, how to find what changed, and how to fix it.

## 1. Orientation

cfsolve is a request-based Cloudflare Turnstile / Managed Challenge solver. It runs the real
challenge JavaScript inside a V8 isolate with a synthetic browser environment and sends the HTTP
requests itself. There is no browser process.

Key files:

| Path | Role |
| --- | --- |
| `src/solve.rs` | Top-level flow: fetch page, create page realm, load scripts, wait for `interactiveBegin`, click the checkbox, wait for the token / navigation, build the `Outcome`. |
| `src/session.rs` | V8 isolate + realm setup, default locale (`v8::icu::set_default_locale`), time zone, profile loading. |
| `src/host.rs` | Per-thread host state: realms, objects, tasks, timers, logs, errors. `host::log` writes to stderr when `CF_LOG` is set. |
| `src/runtime.rs` | Event loop: runs tasks, timers, microtasks until a deadline or predicate. |
| `src/bindings.rs` | JS ↔ Rust binding layer: interface objects, prototypes, getters/methods/constructors, `value_iterable`, shape application. |
| `src/shape.rs` | Builds the global object and interface prototypes from `data/chrome-shape.json` + `profiles/mac/realm-shape.json`. |
| `src/net.rs` | Request queue between JS and the transport; `CF_DUMP_FO` hooks live here. |
| `src/transport.rs`, `src/http.rs` | HTTP client (wreq/BoringSSL), header order, TLS fingerprint, proxies, cookie jar. |
| `src/impls/` | Browser API implementations (one module per area, each exposes `entries()`). |
| `src/impls/interact.rs` | Checkbox detection and the synthetic click (mouse move, press, release, timing). |
| `src/impls/trace.rs` | Records postMessages, keys (`CF_DUMP_KEYS`), cookies; `turnstile_token()` extracts the token. |
| `src/impls/frames.rs` | iframe realms: loads the challenge iframe document, sets `referrer` (origin-only for cross-origin), `postMessage` routing. |
| `src/impls/scripts.rs` | Script loading/execution, `CF_DUMP_SCRIPTS`. |
| `src/impls/pow.rs`, `worker_thread.rs`, `worker.rs` | Proof-of-work and Web Workers. |
| `profiles/mac/` | Recorded macOS Chrome 159 profile: `profile.json` (UA, screen, window, languages), `user-agent-data.json`, `machine.json` (time zone, GPU, device limits, window position), `realm-shape.json` (global names), `canvas-chrome-158-linux.json` (font widths), `computed-style-chrome-158.json`, etc. |
| `data/chrome-shape.json` | Recorded interface shapes (prototypes, property order, descriptors). |
| `tools/` | Analysis tools: `fo_decrypt.py`, `fo_diff.py`, `cdp-capture.py`. |

## 2. Golden rules

1. **Check upstream first.** Cloudflare changes the challenge every few weeks; proofofbots usually
   pushes a fix within days. Before reverse-engineering anything:
   ```sh
   git fetch upstream
   git log --oneline HEAD..upstream/main
   ```
   If there are new commits, merge them (`git merge upstream/main`), rebuild, and retest. Many
   "new challenge" failures are already fixed upstream.
2. **Do not hammer the endpoint.** Each solve sends 3 `/fo/` requests, 1 `/di/`, several `/eb/`.
   Repeated failures in a short window can return `400020` / `600010`; wait a bit before retrying.
3. **Change as little as possible.** The environment is a recorded fingerprint; a wrong value in one
   probe can fail `fo3` with `600010`. Prefer matching a real Chrome capture over guessing.
4. **Verify with a real token.** A solve is only fixed when `--turnstile` prints a token (858 chars,
   starts with `1.`) and exits 0. Check both page mode and `--sitekey` mode.
5. **Never commit secrets.** `proxies.txt` and any proxy credentials stay out of the repo.

## 3. Triage: what failed?

Run with logging and look at the end of the timeline:

```sh
CF_LOG=1 ./target/release/cf-solve https://dashboard.nonecap.com/signup --turnstile --wait 40 2>&1 | tail -80
```

| Symptom | Likely cause | Where to look |
| --- | --- | --- |
| `message 1->0 event=fail ... "code":"600010"` after `fo3` (checkbox was clicked) | Environment fingerprint mismatch between solver and real Chrome, or stale solver (upstream not merged) | Section 4 (compare `fo3` with Chrome oracle) |
| HTTP 400 on `fo2` | Environment probes wrong (canvas, WebGL, fonts, audio, UA-CH, Intl, …) | Section 4 |
| `illegal constructor X` / `missing call X` / `script error [page] TypeError: ...` | Real page uses a DOM API the solver does not implement (page mode only) | Section 6 |
| `turnstile no token after ... ms` | Widget never rendered or never executed; page scripts failed; `execute` message missing | `CF_LOG=1` timeline, `CF_DUMP_SCRIPTS`, Section 6 |
| `400020` / `400021` / `400070` | Sitekey/domain mismatch (sitekey mode must use the site's real URL so the origin matches) | Use the page URL with `--sitekey` |
| `no response within ... ms` / proxy errors | Network, proxy, timeout | `--wait`, `--proxy`, `CF_NET_THREADS` |
| IUAM / Managed Challenge page fails (`cf-solve <url>` without `--turnstile`) | Challenge-page orchestrator or PoW changed; see section 5.1 | `src/impls/pow.rs`, `worker_thread.rs`, `src/transport.rs`, `src/solve.rs` |
| `fail` with a different code | Read the code from the `fail` message; `600*` = generic challenge failure | Compare payloads |

The challenge build is visible in the timeline: `api.js` redirects to
`https://challenges.cloudflare.com/turnstile/v0/g/<build>/api.js` (e.g. `17ee31ac63b7`). If the
build changed, the payload format or the probes may have changed too.

## 4. Comparing solver payloads with a real Chrome

This is the main workflow for `600010` / `400` failures. You need:

- the solver's dumped `/fo/` payloads and session key (`CF_DUMP_FO`, `CF_DUMP_KEYS`),
- a real Chrome capture of the same flow (`tools/cdp-capture.py`),
- `tools/fo_decrypt.py` and `tools/fo_diff.py`.

### 4.1 Dump the solver's payloads

```sh
rm -rf /tmp/fo /tmp/keys
CF_LOG=1 CF_DUMP_FO=/tmp/fo CF_DUMP_KEYS=/tmp/keys \
  ./target/release/cf-solve https://dashboard.nonecap.com/signup --turnstile --sitekey 0x4AAAAAADkESu5VN02iaX-3 --wait 40 \
  > /tmp/run.log 2>&1
ls -la /tmp/fo /tmp/keys
```

- `fo-<index>-req.bin` / `fo-<index>-resp.bin`: every request whose URL contains `/fo/`. The index
  is the session-wide request counter, so the numbers are not 1/2/3; the three Turnstile payloads
  are the ones with `/fo/` in the URL (sizes ~1.9 KB, ~70 KB, ~73 KB).
- `key-0-iframe.bin`: the 128-byte session key (`zc`) from the challenge iframe.

### 4.2 Decrypt a payload

```sh
python3 tools/fo_decrypt.py /tmp/fo/fo-10-req.bin /tmp/keys/key-0-iframe.bin \
  64584341535a5447656f4f7272465351 /tmp/fo3.pt.bin
```

- `s16` is a 16-byte constant XORed with the session key. It is fixed per challenge build; for
  build `17ee31ac63b7` it is `64584341535a5447656f4f7272465351`. If a new build changes it, the
  decrypted bytes will be garbage (no valid deflate). Re-derive it from the challenge script: it is
  the constant used in the key schedule that mixes the 128-byte `zc` with the 16-byte value (the
  script's `um`/`uc`-style key expansion; the old probe matched functions whose source contains
  `charCodeAt(i%s.length)`).
- The script writes `<out>.pt.bin` (decrypted) and `<out>.pt.bin.json` (inflated, raw deflate after
  a 3-byte prefix).

Payload format (for reading the inflated bytes):

- `20 20` + 8 random bytes + varint section headers + tagged values.
- Value tags: `00` null, `01` typed wrapper (next byte type: `01` bool, `03` int32, `04` double,
  `05` string u16 len, `08` array u16 count, `0a` object, `0b` array, `0d` object, `19`/`1a`
  string-ish), `02` int64, `03` int32, `04` double, `05` string (u16 len), `08` array (u16 count),
  `0b` array.
- The payload is a reverse map: a sequence of `(value, keys[])` pairs grouped by value type code
  from the script's classifier (`r3`): `N` native function, `o` object, `F` false, `T` true,
  `s` string, `v` value, `u` undefined, `x` null, `a` array, `p` promise, `q0` Array constructor.
- Strings are readable as-is, so `tools/fo_diff.py` (string diff) is usually enough to spot a
  mismatch.

### 4.3 Capture a real Chrome oracle

```sh
$BLOWSER_PYTHON tools/cdp-capture.py \
  https://dashboard.nonecap.com/signup /tmp/chrome-oracle 7.0
```

- Uses blowser (headless Chromium) and attaches CDP to the challenge iframe.
- Sets a breakpoint on `crypto.getRandomValues` to capture the 128-byte `zc` (`zc.json`), records
  every `/fo/` request/response (`fo-N-req.bin`, `fo-N-resp.bin`), the ray id (`ray.txt`) and the
  final token (`result.json`).
- Clicks the checkbox after `click_delay` seconds (default 7.0) at the widget's checkbox position.
- If it prints `captured 0`, the breakpoint missed the first pause; rerun.
- `cdp-capture.py` imports blowser from `$BLOWSER_PATH` (default `~/Downloads/unch-browser`); set it
  if blowser lives elsewhere.

Decrypt Chrome's `fo3` the same way (convert `zc.json` to 128 raw bytes first):

```sh
python3 - <<'EOF'
import json
arr = json.load(open('/tmp/chrome-oracle/zc.json'))
open('/tmp/chrome-oracle/zc.bin','wb').write(bytes(arr))
EOF
python3 tools/fo_decrypt.py /tmp/chrome-oracle/fo-3-req.bin /tmp/chrome-oracle/zc.bin \
  64584341535a5447656f4f7272465351 /tmp/chrome-fo3.pt.bin
```

### 4.4 Diff and map to code

```sh
python3 tools/fo_diff.py /tmp/fo3.pt.bin.json /tmp/chrome-fo3.pt.bin.json
```

Ignore session-specific values: `_<24hex>` keys, URLs containing the ray id, ICE candidates,
base64 blobs, timestamps, random numbers. What remains is the fingerprint difference.

| Diff area | Code / data to fix |
| --- | --- |
| Canvas / WebGL renderer, extensions, parameters | `src/impls/canvas.rs`, `src/impls/webgl.rs`, `profiles/mac/machine.json` (`gpu`) |
| WebGPU adapter/device features, limits, WGSL features | `src/impls/webgpu.rs`, `profiles/mac/machine.json` (`gpu.adapter`, `gpu.wgslFeatures`, `gpu.device`) |
| Font widths / text metrics | `src/impls/text_metrics.rs`, `profiles/mac/canvas-chrome-158-linux.json`, `profiles/mac/font-metrics-linux.json`, `profiles/mac/fonts-linux.json` |
| `navigator.userAgentData` / high-entropy values | `src/impls/navigator.rs` (`ua_high_entropy`), `profiles/mac/user-agent-data.json` |
| `navigator` / `screen` / `window` dimensions, DPR, languages | `profiles/mac/profile.json`, `src/impls/window.rs`, `src/impls/navigator.rs` |
| Time zone, `Intl` locale strings | `profiles/mac/machine.json` (`timeZone`), `src/session.rs` (`set_default_locale`) |
| Global names / API surface (missing or extra globals) | `profiles/mac/realm-shape.json`, `data/chrome-shape.json`, `src/shape.rs` |
| CSS computed styles / system colors | `src/impls/css.rs`, `src/impls/css_values.rs`, `profiles/mac/computed-style-chrome-158.json` |
| AudioContext / WebRTC / media | `src/impls/audio.rs`, `src/impls/webrtc.rs`, `src/impls/media.rs` |
| `document.referrer`, iframe URL, `crossOriginIsolated` | `src/impls/frames.rs`, `src/impls/window.rs` |
| Request headers / `nextHopProtocol` / TLS | `src/transport.rs`, `src/http.rs` |

Workflow: fix one area → rebuild → re-dump → re-decrypt → re-diff. Stop when the only remaining
diffs are session-random values, then run the solver and check for a token.

## 5. Where the Turnstile flow lives

1. `src/solve.rs::round` — creates the page realm, loads the page (or the synthetic widget page
   when `--sitekey` is used), runs the event loop until `interactiveBegin` (or `execute`), calls
   `impls::interact::click_checkbox`, then waits for `turnstile_token()` / navigation.
2. `src/impls/frames.rs` — when api.js creates the challenge iframe, `frame_connected` /
   `navigate_isolated` fetch the iframe document and create a `RealmKind::Frame` realm. The
   iframe's `referrer` is the parent's origin + `/` (strict-origin-when-cross-origin).
3. `src/impls/scripts.rs` — loads and runs the iframe's orchestrator script.
4. `src/impls/trace.rs` — records `postMessage` events (`message()`), the token
   (`turnstile_token()`), keys (`session_key()`), cookies.
5. `src/impls/interact.rs` — finds the checkbox in the iframe DOM (`checkbox_ready`,
   `find_checkbox`), computes the click geometry, and dispatches mouse events (`CF_CLICK` tweaks
   the style, e.g. `no-travel`).
6. `src/net.rs` — every JS request goes through `send()`; responses come back via
   `continuation()`. `CF_DUMP_FO` writes `/fo/` bodies here.

### 5.1 IUAM / Managed Challenge pages

A page behind "I'm Under Attack Mode" or a Managed Challenge is solved by passing the page URL
**without** `--turnstile`:

```sh
./target/release/cf-solve https://tools.ozeu.net/ --wait 40
./target/release/cf-solve https://tools.ozeu.net/ --wait 40 --json
./target/release/cf-solve https://tools.ozeu.net/ --wait 40 --clearance
./target/release/cf-solve https://tools.ozeu.net/ --wait 40 --clearance-only
```

Flow (see `src/solve.rs::round` and `src/solve.rs::solve`):

1. `GET <url>` returns `403` (or `503`) with a challenge page containing `cf_chl_opt`
   (`cType: 'managed'` or `'interactive'`, `cFPWv: 'g'`, `cvId`, `cRay`, …). `challenge_page()`
   detects it via `vendor::challenge_page`.
2. The page realm loads the challenge page HTML and its orchestrator script
   (`/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1?ray=…`), which runs in the page realm.
3. The orchestrator creates a Turnstile iframe (`/cdn-cgi/challenge-platform/h/g/turnstile/f/av0/rch/<widget>/<sitekey>/<theme>/fbE/new/normal?lang=auto`)
   and the solver runs it as a frame realm (same as the widget flow, section 5).
4. The orchestrator also runs proof-of-work in a worker (`/cdn-cgi/challenge-platform/h/g/pat/…`,
   `/di/…`, `/i/…` beacons) — `src/impls/pow.rs`, `src/impls/worker_thread.rs`.
5. When the challenge is solved, the page posts to `/cdn-cgi/challenge-platform/h/g/fo/…` and the
   response sets `cf_clearance` (`set-cookie` in the timeline). `solve.rs` then requests the page
   again with the cookie and returns the cleared response (`HTTP 200`, `cleared: true`,
   `verdict: passed` or `escalated` when the checkbox was shown).
6. `--clearance` prints the request headers Chrome would send (including the cookie) for follow-up
   requests; `--clearance-only` stops as soon as `cf_clearance` is set.

When an IUAM page fails:

- `CF_LOG=1` and look for: the `403` challenge page, the `orchestrate/chl_page/v1` request, the
  `turnstile/f/av0/rch/…` iframe, the `pat/…` PoW requests (401 is normal on the first attempt),
  the `fo/…` POSTs, and the `set-cookie … cf_clearance` line.
- If the challenge page never clears, compare the `/fo/` payloads with a real Chrome capture of the
  same URL (`tools/cdp-capture.py <url> <outdir>`) using section 4 — the same environment probes
  are sent by the challenge page.
- If the orchestrator script itself fails (`script error [page] …`), check for a missing DOM API
  (section 6) or a new orchestrator layout (upstream fix).
- `tests/sites.txt` includes two IUAM targets (`tools.ozeu.net`, `capskip.com/captcha-demo/cloudflare-challenge/`);
  `cf-sites` runs them and checks the cleared body marker.

## 6. Adding a missing DOM API (page mode)

When the real page fails with `illegal constructor X` or `missing call X`:

1. Find the interface in `data/chrome-shape.json` (prototype members, property order) and in
   `profiles/mac/realm-shape.json` (global name list).
2. Create `src/impls/<area>.rs` (or add to an existing module) with handlers using the `h!` macro
   and an `entries()` function returning `(iface, member, Kind, handler)` tuples.
3. Register the module in `src/impls/mod.rs`: `pub mod <area>;` and add `<area>::entries()` to the
   `groups` vector in `table()`.
4. Use `host::wrap_new(scope, Backing::Data(Box::new(data)), realm, "Iface")` /
   `host::adopt_this(...)` for objects, `host::this_data::<T, _>` / `host::data_mut::<T, _>` for
   state, `host::queue_task(realm, Box::new(move |scope| { ... }))` for async callbacks, and
   `crate::impls::events::dispatch(scope, target, event_id)` for events. `on*` properties are
   handled generically by `events::generic_handler`.
5. Rebuild and rerun; repeat for the next missing API.

Examples in this repo: `src/impls/message_channel.rs` (`MessageChannel`/`MessagePort`, needed by
Next.js hydration) and `src/impls/observers.rs` (`IntersectionObserver`/`ResizeObserver`, needed by
Next.js link prefetching).

## 7. Updating from upstream

```sh
git fetch upstream
git log --oneline HEAD..upstream/main
git merge upstream/main
# resolve conflicts (usually src/impls/mod.rs, src/net.rs, src/impls/trace.rs)
cargo build --release --bin cf-solve
./target/release/cf-solve https://dashboard.nonecap.com/signup --turnstile --wait 40
```

- If upstream implements `MessageChannel`/`IntersectionObserver` itself, drop our
  `message_channel.rs` / `observers.rs` and their `mod.rs` entries.
- Keep the `CF_DUMP_FO` / `CF_DUMP_KEYS` hooks (they are small and only active when the env vars
  are set).
- `git remote -v` should show `origin` = this repo and `upstream` = proofofbots.

## 8. Debug environment variables

| Variable | Effect |
| --- | --- |
| `CF_LOG=1` | Timeline to stderr: requests, responses, postMessages, script runs, JS timings. |
| `CF_ERRORS=1` | Log script errors even without `CF_LOG`. |
| `CF_DUMP_FO=<dir>` | Save `/fo/` request/response bodies (`fo-<index>-req.bin`, `fo-<index>-resp.bin`). |
| `CF_DUMP_KEYS=<dir>` | Save session keys (`key-<index>-<label>.bin`). |
| `CF_DUMP_SCRIPTS=<dir>` | Save every executed script (`realm<N>-<len>-<url>.js`). |
| `CF_DUMP_WORKERS=<dir>` | Append worker messages to `worker-<id>.messages`. |
| `CF_LAYOUT_DUMP=<dir>` | Dump layout signatures for fixed-position containers. |
| `CF_MISSING=1` | Include arguments in `missing call` / `illegal constructor` logs. |
| `CF_DEBUG=1` | Route `console.*` to the host log (`__hostLog`). |
| `CF_INJECT=<js>` | Inject JS into each realm (debugging). |
| `CF_CLICK=no-travel` | Skip the mouse travel before the checkbox click. |
| `CF_USER_AGENT=<ua>` | Override the user agent. |
| `CF_WEBDRIVER=1` | Set `navigator.webdriver = true`. |
| `CF_PUBLIC_ADDRESS=<ip>` | Override the reported public address. |
| `CF_HEAP_MB=<n>` | V8 heap limit per isolate (default 512). |
| `CF_NET_THREADS=<n>` | Transport worker threads. |
| `CF_NATIVE_POW=0` / `CF_POW_RATE=<n>` | Proof-of-work tuning. |
| `CF_NO_THREADS=1` / `CF_THREAD_ALL=1` | Worker threading behaviour. |
| `CF_RECORD_KEYS=1` | Record keys while building profiles (canvas/WebGPU/text metrics). |
| `CF_REWRITE_MATCH=<s>` / `CF_REWRITE_DUMP=<dir>` | Script rewrite debugging (`src/rewrite.rs`). |
| `CF_ATTEMPTS=<n>` | Retries in `scripts/solve.sh` (default 3). |
| `CF_CURL_PROXY=<url>` | Proxy for `examples/curl_transport.rs`. |

## 9. Verification checklist

After any change:

```sh
cargo build --release --bin cf-solve
./target/release/cf-solve https://dashboard.nonecap.com/signup --turnstile --wait 40
./target/release/cf-solve https://dashboard.nonecap.com/signup --turnstile --sitekey 0x4AAAAAADkESu5VN02iaX-3 --wait 40
./target/release/cf-solve https://dashboard.nonecap.com/signup --turnstile --sitekey 0x4AAAAAADkESu5VN02iaX-3 --wait 40 --json
```

- Token printed (858 chars, starts with `1.`), exit code 0.
- `--json` shows `"cleared": true, "verdict": "passed"`.
- Run each mode 2–3 times; check the summary line (`escalated: checkbox shown and clicked` or
  `passed without checkbox`).
- No `script error` lines in the log.
- IUAM / Managed Challenge pages:
  ```sh
  ./target/release/cf-solve https://tools.ozeu.net/ --wait 40 --json
  ./target/release/cf-solve https://capskip.com/captcha-demo/cloudflare-challenge/ --wait 40 --json
  ```
  Both should print `"cleared": true`, `"status": 200`, a `cf_clearance` cookie and the cleared
  page body (`OZEU Web Tool Portal` / `Cloudflare Challenge Demo`).

## 10. Known pitfalls

- `host::log` must not be called inside `host::data_mut` / `host::with` closures (RefCell already
  borrowed → panic).
- `CF_DUMP_FO` / `CF_DUMP_KEYS` directories are created by the solver; the files are overwritten on
  each run.
- `s16` is per build. If decryption yields garbage after a build change, re-derive it.
- On macOS/Windows the first solve sets the process time zone; later solves with a different
  `--country` fail.
- The token is single-use; the page callback is not executed.
- `--sitekey` mode serves a synthetic page at the URL you pass, so the origin must match the
  sitekey's allowed hostnames (use the real site URL).
- Builds are slow (fat LTO): first build ~3–4 min, incremental ~1–2 min.
