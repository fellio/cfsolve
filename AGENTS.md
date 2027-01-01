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
| `profiles/win/`, `profiles/linux/` | Generated from `profiles/mac` by `scripts/gen-profile.ts` (`bun run gen-profile`): platform-visible fields (UA-CH, platform, hardware, screen/window, GPU identity, voices) are overridden, deep recordings (fonts, canvas, audio, WebRTC, shape) stay from the Mac profile. `profiles/win` is a hybrid workaround: it keeps `Win32`/Windows UA-CH/NVIDIA WebGPU/Microsoft voices but uses the recorded macOS UA and Apple Metal WebGL strings, and its canvas/font deep recordings remain macOS. The solver's earlier Windows-UA profile failed Turnstile with `600010`; a real Windows Chrome capture passes Turnstile, and matching canvas/WebGL/fonts to Windows in review testing still failed with the remaining DOM layout probe mismatch. The hybrid passes because the macOS UA, Apple WebGL, and Mac canvas/fonts stay mutually consistent. `profiles/linux` and `profiles/win` work for Turnstile and IUAM. |
| `data/chrome-shape.json` | Recorded interface shapes (prototypes, property order, descriptors). |
| `tools/` | Analysis tools: `fo_decrypt.py`, `fo_diff.py`, `cdp-capture.py`. |
| `src/bin/cf-server.rs` | Parallel HTTP server (`GET /health`, `POST /solve`); `CF_LISTEN`, `CF_CONCURRENCY`, `CF_MACHINE`; see `docs/parallel-server.md`. |
| `Dockerfile` | Distroless nonroot server image; builds one `base` per arch and a `profile` stage (`PROFILE=mac|win|linux`). |
| `Dockerfile.profile` | Tiny profile layer (`FROM cfsolve-base`) used by CI to avoid recompiling per profile. |
| `.github/workflows/docker.yml` | Builds `base` once per arch, then profile images, and uploads `cfsolve-docker-<profile>-<arch>.tar.gz` artifacts without a zip wrapper (`archive: false`). |
| `src/bin/cf-sites.rs`, `cf-request.rs`, `cf-fetch.rs` | Site suite runner and HTTP utilities. |
| `.github/workflows/monitor.yml` | 5-hourly monitor: solves Turnstile (sitekey + page) and IUAM pages, uploads dumps, opens/updates a `monitor` issue on failure. |
| `.github/workflows/build.yml` | Cross-platform artifacts (`cf-solve`, `cf-server`) for macOS (`macos-26-intel` + `xcode-27` arm64), Windows and Linux. |
| `.github/workflows/release.yml` | Tagged release artifacts. |

## 2. Golden rules

1. **Check upstream first — then patch it yourself if upstream is not there yet.** Cloudflare
   changes the challenge every few weeks; proofofbots usually pushes a fix within hours or days.
   Before reverse-engineering anything:
   ```sh
   git fetch upstream
   git log --oneline HEAD..upstream/main
   ```
   If there are new commits, merge them (`git merge upstream/main`), rebuild, and retest. Many
   "new challenge" failures are already fixed upstream. If upstream has nothing yet (its README
   says "BEING UPDATED", or the upstream issue tracker has no fix), diagnose and patch it here —
   section 4.5 is the playbook and section 4.6 is a worked example (29 Dec 2026).
2. **Do not hammer the endpoint.** Each solve sends 3 `/fo/` requests, 1 `/di/`, several `/eb/`.
   Repeated failures in a short window can return `400020` / `600010`; wait a bit before retrying.
3. **Change as little as possible.** The environment is a recorded fingerprint; a wrong value in one
   probe can fail `fo3` with `600010`. Prefer matching a real Chrome capture over guessing.
4. **Verify with a real token.** A solve is only fixed when `--turnstile` prints a token (starts
   with `1.`; 858–880 chars depending on build and platform on 29 Dec 2026) and exits 0. Check both
   page mode and `--sitekey` mode.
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
| `console.*` logging semantics (Error `name`/`message` reads) | `src/impls/scripts.rs` (`extend_console`) |
| `performance.memory` / heap numbers | `src/impls/performance.rs` (`heap_sample`) |
| `document.referrer`, iframe URL, `crossOriginIsolated` | `src/impls/frames.rs`, `src/impls/window.rs` |
| Request headers / `nextHopProtocol` / TLS | `src/transport.rs`, `src/http.rs` |

Workflow: fix one area → rebuild → re-dump → re-decrypt → re-diff. Stop when the only remaining
diffs are session-random values, then run the solver and check for a token.

### 4.5 Patching a new challenge build ahead of upstream

Upstream usually ships a fix within hours or a day. When it has not (upstream README says
"BEING UPDATED", or `git log HEAD..upstream/main` is empty and the upstream issue tracker has no
fix), diagnose and patch it here. Section 4.6 is a worked example (29 Dec 2026).

#### 4.5.1 What changes between builds

| Moving part | How to see it | Notes |
| --- | --- | --- |
| Iframe orchestrator script | `script run realm 1 <bytes> bytes <url>` in the `CF_LOG=1` timeline; `CF_DUMP_SCRIPTS` | Obfuscated (encoded string table, random `_<hex>` identifiers), so grepping the file for API names usually finds nothing. The size varies per session even for the same build (793–850 KB observed) because the random identifiers differ — treat size as a hint only. |
| `api.js` build id | `/turnstile/v0/g/<build>/api.js` in the log | Can stay the same while the orchestrator changes (it did on 29 Dec: `17ee31ac63b7`). |
| `/fo/` payload sizes | `ls -la` of `CF_DUMP_FO` | fo1 ~1.9 KB, fo2 ~70–72 KB, fo3 ~73–75 KB, with ~1 KB session-to-session noise. Decrypt and compare content before drawing conclusions. |
| Payload sections | Decrypt (4.2) and look at the type-map sections | Section names are the classifier's type codes: `s` string, `N` native function, `o` object, `F`/`T` false/true, `u` undefined, `x` null, `a` array, `v` value, `e` error. A section Chrome has and the solver lacks is a probe the solver never reports. |
| Token length | summary line `turnstile token N chars` | Varies by build and platform (858–880 on the 29 Dec 2026 build: 880 on macOS arm64, 858 on the Ubuntu CI runner). Never assert on it. |
| `s16` payload constant | Decryption yields garbage / no deflate | Fixed per build; re-derive from the script if the format changes. |
| Server verdict | `message 1->0 event=fail ... "code":"600010"` | `600010` after fo3 = the server rejected the fo3 payload. `400` on fo2 = an early probe failed. |

#### 4.5.2 Compare the failing run with the last good run

1. Run the failing mode with every dump enabled:

```sh
rm -rf /tmp/red-fo /tmp/red-keys /tmp/red-scripts
CF_LOG=1 CF_DUMP_FO=/tmp/red-fo CF_DUMP_KEYS=/tmp/red-keys CF_DUMP_SCRIPTS=/tmp/red-scripts \
  ./target/release/cf-solve https://dashboard.nonecap.com/signup --turnstile --sitekey 0x4AAAAAADkESu5VN02iaX-3 --wait 40 \
  > /tmp/red.log 2>&1
```

2. Download the last green monitor artifact (or use a local green run from before the break):

```sh
gh run list --workflow monitor --limit 10
gh run download <run-id> -n monitor-<run-number> -D /tmp/green
```

3. Diff the timelines. The monitor logs are `CF_LOG=1` output, so the cheapest signals are there:

```sh
diff <(grep -E 'script run|/fo/|message |summary|script error' /tmp/green/sitekey.log) \
     <(grep -E 'script run|/fo/|message |summary|script error' /tmp/red.log)
```

What to look for:
- Server verdict: `message 1->0 event=fail ... "code":"600010"` after fo3 (the payload was
  rejected) vs `message 1->0 event=complete` (success). On 29 Dec the failing run got `fail` right
  after fo3 where the green run got `complete`.
- postMessage order: on 29 Dec the `meow`/`food` handshake appeared after `interactiveBegin` (after
  the click) in the failing run, where the green run had it before `interactiveBegin`.
- `script error` lines: e.g. `TurnstileError: ... 600010` in the listener is the *consequence* of
  the fail, not a missing DOM API. A `script error [page] TypeError` is a missing API (section 6).
- `/fo/` request/response sizes and `script run realm 1 ... bytes` size: hints only — both vary
  session to session (script 793–850 KB, fo2/fo3 ±1 KB) for the same build. A big jump (like the
  ~10 KB orchestrator growth on 29 Dec) is worth checking, but decrypt the payloads to confirm.
- `/fo/` file indices in `CF_DUMP_FO` are the session-wide request counter, so the three Turnstile
  payloads are not 1/2/3 (they were fo-4/9/10 in the green 29 Dec run).

4. If the timeline stalls before fo3 or shows `missing call X` / `illegal constructor X` with
   `CF_MISSING=1`, it is a missing API (section 6). If all three `/fo/` are sent and `fail 600010`
   comes back, it is a fingerprint problem — continue with 4.5.3.

#### 4.5.3 Compare with a real Chrome oracle

If a real Chrome still gets a token on the same URL, the server-side checks are unchanged and the
difference is in the values the solver reports. Capture Chrome with `tools/cdp-capture.py`
(section 4.3), decrypt its fo1–fo3 and compare:

```sh
python3 tools/fo_diff.py /tmp/red-fo/fo-10-req.pt.bin.json /tmp/chrome-fo3.pt.bin.json
```

- Ignore `_<24hex>` identifiers, URLs containing the ray id, ICE candidates, base64 blobs,
  timestamps and random numbers.
- The payload is a reverse map `(value, keys[])` grouped by value type code, so a difference shows
  up as a key name like `d.cookie`, `n.hardwareConcurrency`, `s.colorDepth` or `o._<hash>` next to
  the value the solver returned. Prefixes: `n.` = `navigator`, `d.` = `document`, `s.` = `screen`,
  `o.` = other objects, `n.cpuPerformance` / `d.*` / `n.*` DOM constants. Those names point at the
  impl to patch (table in 4.4).
- Compare request headers too: `fo-N-headers.json` from `cdp-capture.py` against
  `CF_LOG_HEADERS=1` (section 8). On 29 Dec the headers were identical — not every change is a
  header change.
- A section that only Chrome has (29 Dec: `e`, the error section) or a value that differs is a
  probe to reproduce. If the string diff is empty, the difference is in behaviour the payload does
  not show directly (side effects, WebGPU readback pixels, console handling, heap numbers) — use
  4.5.4.

#### 4.5.4 Runtime introspection (when the payload diff is empty)

The orchestrator script is obfuscated, but the solver can instrument the environment it runs in:

- `CF_MISSING=1` — logs every call into an API the solver does not implement (`missing call X`).
  New challenge builds often start calling a method that was previously unused.
- `CF_DEBUG=1` — routes `console.*` from the challenge script to the host log.
- `CF_INJECT=<js>` — injects JS into every realm before the page scripts run. Use it to wrap an API
  and see how the challenge uses it, e.g.:
  ```sh
  CF_INJECT='(() => { const d = console.dir; console.dir = function(...a) { console.error("console.dir called", a.length); return d.apply(this, a); }; })()' \
    ./target/release/cf-solve https://dashboard.nonecap.com/signup --turnstile --sitekey 0x4AAAAAADkESu5VN02iaX-3 --wait 40
  ```
  Wrap `GPUDevice.prototype.createShaderModule` / `GPUQueue.prototype.writeBuffer`,
  `console.dir`/`dirxml`/`table`, `performance.memory` getters, `navigator.gpu.requestAdapter`,
  `Error.prototype` accessors, etc. to see which probes the new script runs and with what
  arguments.
- `CF_RECORD_KEYS=1` — prints `record gpu <key>` while recording WebGPU shader pixels (see
  `src/impls/webgpu.rs`); compare the keys the solver records with the shaders the script compiles.
- `CF_DUMP_SCRIPTS=<dir>` — keep a copy of the orchestrator script per build
  (`realm1-<bytes>-<reversed-url>.js`); old copies in `/tmp/scripts-*` are the baseline for the
  next change.
- `CF_LOG_HEADERS=1` — print every outgoing request's headers (values truncated to 120 chars) to
  compare against Chrome's `fo-N-headers.json`.

Typical findings from this step on 29 Dec:
- `console.dir`/`dirxml`/`table` were called with native `Error` objects, and Chrome's console
  reads `error.name` / `error.message` when logging them (the solver's `console.dir` did not).
- The WebGPU probe compiled a WGSL triangle shader with randomized `_<hex>` identifiers and read
  back a 16×16 texture (`bytesPerRow` 256). The solver hashed the shader source to look up recorded
  pixels, so the randomized names missed the cache and the buffer stayed empty.
- `performance.memory` heap numbers were read as heap samples.

#### 4.5.5 Where to patch

| Probe | File |
| --- | --- |
| WebGPU shader hashing / readback pixels / adapter+device features and limits | `src/impls/webgpu.rs`, `profiles/mac/machine.json` (`gpu.adapter`, `gpu.wgslFeatures`, `gpu.device`) |
| `console.*` semantics (what Chrome reads when logging values) | `src/impls/scripts.rs` (`extend_console`) |
| `performance.memory` heap numbers | `src/impls/performance.rs` (`heap_sample`) |
| `navigator` / `screen` / `window` / UA-CH | `src/impls/navigator.rs`, `src/impls/window.rs`, `profiles/mac/profile.json`, `profiles/mac/user-agent-data.json` |
| Canvas / WebGL | `src/impls/canvas.rs`, `src/impls/webgl.rs` |
| Fonts / text metrics | `src/impls/text_metrics.rs`, `profiles/mac/*fonts*`, `profiles/mac/*metrics*` |
| CSS / computed styles | `src/impls/css.rs`, `src/impls/css_values.rs` |
| DOM / missing API surface | `src/impls/*.rs`, `profiles/mac/realm-shape.json`, `data/chrome-shape.json` |

Rules of thumb:
- Match real Chrome (capture it) instead of guessing values; one wrong probe fails fo3.
- When the challenge randomizes identifiers in generated code, normalize them before hashing or
  comparing (see `without_random_names` in `src/impls/webgpu.rs`).
- When a probe reads a list (GPU features, limits, languages), the order matters as much as the
  contents — keep `profiles/mac/machine.json` in Chrome's enumeration order.
- Keep patches small and isolated so the next upstream merge is easy; when upstream fixes the same
  thing, drop our version and take theirs (section 7).

#### 4.5.6 Verify and ship a self-patch

1. `cargo build --release --bin cf-solve --bin cf-server`
2. Run all four modes (section 9) — token printed, exit 0, no `script error`.
3. Re-dump the failing mode and re-decrypt; the diff against Chrome should be empty apart from
   session-random values.
4. Commit with a message naming the challenge build and what changed; push `main`.
5. Trigger the monitor to confirm on CI and let it update the issue:
   ```sh
   gh workflow run monitor.yml
   gh run watch
   ```
6. Comment on the monitor issue with the cause, the patch and the run URL, then close it. The
   monitor only auto-closes issues labelled `monitor`; manually opened issues (like #2) need a
   manual close.

### 4.6 Worked example: the 29 Dec 2026 challenge change

Symptoms: since 2026-12-29 ~13:17Z all four modes failed — Turnstile `600010` right after the
third `/fo/` (`message 1->0 event=fail ... "code":"600010"`, `TurnstileError: ... 600010.`),
IUAM issued `cf_clearance` but the next navigation returned 403. A real Chrome on the same URL
still got a token.

What the diff showed:
- api.js build unchanged (`17ee31ac63b7`); orchestrator script grew (~816,776 → ~826,974 bytes in
  the compared runs — session-to-session size noise is ±20 KB, so this is a hint).
- `/fo/` request sizes grew slightly: fo1 1,945 → 1,937, fo2 70,833 → 71,857, fo3 73,241 → 74,121
  bytes (within session noise).
- `meow`/`food` handshake moved after `interactiveBegin` (after the click); the server answered
  `fail` instead of `complete` right after fo3.
- Decrypted payloads had the same sections and probe strings as before; Chrome's payload had an
  extra `e` (error) section the solver never produced.
- Request headers, TLS and request order matched Chrome.

The probes the new build added, and the fix (upstream `81bc7e2`, tag `v1.2.0`, merged as `6f1cbba`):
- WebGPU triangle render + pixel readback with randomized WGSL identifiers → `without_random_names()`
  in `code_key()` and a `probe_triangle()` fallback for the 16×16 / 256-byte-row buffer
  (`src/impls/webgpu.rs`).
- `console.dir`/`dirxml`/`table` read `name`/`message` of native Errors → `error_reading_log`
  wrapper in `src/impls/scripts.rs`.
- `performance.memory` heap sample numbers raised (`RECORDED_TOTAL` 59,174,708 → 90,000,000,
  `RECORDED_USED` 24,739,308 → 72,000,000 in `src/impls/performance.rs`).
- WebGPU `wgslFeatures` / `features` / `limits` order in `profiles/mac/machine.json`.
- Token length became 880 chars on macOS arm64 (858 on the Ubuntu CI runner with the same build —
  the length varies by build and platform).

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

### 5.2 Parallel server (`cf-server`)

`src/bin/cf-server.rs` wraps the solver in a small HTTP server for concurrent solves:

```sh
cargo build --release --bin cf-server
CF_LISTEN=127.0.0.1:8080 CF_CONCURRENCY=4 ./target/release/cf-server
curl -s http://127.0.0.1:8080/health
curl -s -X POST http://127.0.0.1:8080/solve -d '{"url":"https://tools.ozeu.net/","wait":40}'
curl -s -X POST http://127.0.0.1:8080/solve -d '{"url":"https://dashboard.nonecap.com/signup","sitekey":"0x4AAAAAADkESu5VN02iaX-3","wait":40}'
```

- `CF_CONCURRENCY` caps simultaneous solves; each `/solve` takes one permit (default:
  `available_parallelism`, so 2–3 on a small VPS). Requests without a permit wait in a bounded queue
  (`CF_QUEUE`, default 100); only when that queue is full does the server answer `429`.
- Request fields: `url`, `wait` (1–300 s), `clearance_only` (default true), `proxy`,
  `secondary_proxy`, `country`, `seed`, `synthetic`, `include_body`, `turnstile`, `sitekey`,
  `action`, `cdata`.
- The server fetches arbitrary URLs and runs challenge JavaScript: bind it to loopback behind an
  authenticated proxy, never expose it as an open proxy.
- When changing the server, rebuild it and re-run the three curl calls above (health, IUAM solve,
  Turnstile solve) plus a `429` check with `CF_CONCURRENCY=1` and two parallel requests.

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
git fetch upstream --tags
git log --oneline HEAD..upstream/main
git merge upstream/main
# resolve conflicts (src/impls/mod.rs, src/net.rs, src/impls/trace.rs; on 29 Dec also README.md,
# .github/workflows/release.yml and .gitignore)
cargo build --release --bin cf-solve --bin cf-server
./target/release/cf-solve https://dashboard.nonecap.com/signup --turnstile --wait 40
```

- If upstream implements `MessageChannel`/`IntersectionObserver` itself, drop our
  `message_channel.rs` / `observers.rs` and their `mod.rs` entries.
- Keep the `CF_DUMP_FO` / `CF_DUMP_KEYS` hooks (they are small and only active when the env vars
  are set).
- Keep our fork's `README.md` and `.github/workflows/release.yml` on conflict (`git checkout --ours`
  then `git add`); take the union of `.gitignore`.
- Upstream carries extras we do not ship (`bindings/` node/python, `public/` dashboard,
  `images/api.png`). After a merge, drop them: `git rm -r bindings public images/api.png`.
  Upstream is a reference for the solver fixes only — the fork keeps its own CLI, docs and
  workflows.
- `git remote -v` should show `origin` = this repo and `upstream` = proofofbots.
- After pushing a merged fix, trigger the monitor and watch it confirm on CI:
  ```sh
  gh workflow run monitor.yml
  gh run watch
  ```

## 8. Debug environment variables

| Variable | Effect |
| --- | --- |
| `CF_LOG=1` | Timeline to stderr: requests, responses, postMessages, script runs, JS timings. |
| `CF_ERRORS=1` | Log script errors even without `CF_LOG`. |
| `CF_LOG_HEADERS=1` | Print every outgoing request's headers (values up to 120 chars) to compare with Chrome's `fo-N-headers.json`. |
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
| `CF_MACHINE=<dir>` | Server fixed profile directory applied to every solve (Docker images set this). When unset, each solve randomly picks an available `profiles/{mac,win,linux}`. |
| `CF_PROFILES_DIR=<dir>` | Root directory containing `mac/`, `win/`, `linux/` profiles for unset `CF_MACHINE` random selection. |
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

- Token printed (starts with `1.`; 858–880 chars on the 29 Dec 2026 build depending on platform),
  exit code 0.
- `--json` shows `"cleared": true, "verdict": "passed"`.
- Run each mode 2–3 times; check the summary line (`escalated: checkbox shown and clicked` or
  `passed without checkbox`).
- No `script error` lines in the log.
- Parallel server: `cargo build --release --bin cf-server`, then check `/health`, `/solve` (IUAM
  and Turnstile `sitekey`), queueing with `CF_CONCURRENCY=1 CF_QUEUE=1`, and `429` when that queue
  is saturated.
- IUAM / Managed Challenge pages:
  ```sh
  ./target/release/cf-solve https://tools.ozeu.net/ --wait 40 --json
  ./target/release/cf-solve https://capskip.com/captcha-demo/cloudflare-challenge/ --wait 40 --json
  ```
  Both should print `"cleared": true`, `"status": 200`, a `cf_clearance` cookie and the cleared
  page body (`OZEU Web Tool Portal` / `Cloudflare Challenge Demo`).
- CI confirmation: `gh workflow run monitor.yml && gh run watch` builds on Ubuntu and runs all
  four modes; on success the monitor comments "Recovered" and closes issues labelled `monitor`.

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
- The challenge can change without the `api.js` build id changing (29 Dec 2026: build stayed
  `17ee31ac63b7` while the orchestrator grew ~10 KB). Compare `script run realm 1 ... bytes` and
  `/fo/` sizes between runs, not just the build id.
- Token length varies by build and platform (858–880 on the 29 Dec 2026 build); don't assert on
  the length. The orchestrator script size also varies per session (random identifiers), so neither
  is a reliable change signal on its own.
- The orchestrator script is obfuscated and uses random `_<hex>` identifiers per run, so plain
  string search in the dumped script rarely finds API names; rely on runtime logs and payload
  diffs (section 4.5).
