# Genuine Windows profile — handoff state

## Turnstile Windows fallback (current release policy)

- Turnstile solves (`--turnstile`, `--sitekey`, or server requests with `turnstile:true`/`sitekey`)
  **never use a Windows profile**. `src/machine.rs::profile_is_windows()` detects Windows by
  directory name (`win`, `windows`, `win-*`, `win_*`) or by `profile.json` (`platform: Win32` or a
  Windows userAgent). `turnstile_profile()` falls back to sibling/configured `mac`, then `linux`,
  then the embedded recorded macOS profile.
- `src/solve.rs` applies this at the library boundary, and `src/bin/cf-server.rs` also filters the
  random server candidate list and applies the fallback to `CF_MACHINE`. A one-line warning is
  printed when an explicit Windows profile is replaced.
- `profiles/win-real` remains checked in as the genuine Windows Chrome 159 research capture for
  future work (not used by Turnstile). Non-Turnstile/IUAM solves can still use `profiles/win`
  explicitly.
- Regression check: `cargo test` includes `turnstile_rejects_windows_profiles_and_falls_back_to_macos`.

## Status

- `profiles/win` (legacy Mac-UA hybrid) still **passes**:
  `./target/debug/cf-solve https://dashboard.nonecap.com/signup --turnstile --sitekey 0x4AAAAAADkESu5VN02iaX-3 --machine "$PWD/profiles/win" --wait 30 --json`
  => `cleared=true, escalated, 837-901 char token`.
- `profiles/win-real` (genuine Windows Chrome 159 capture) is now persisted in the repo and **still fails** locally and on Windows GitHub runners with `failed: widget reported fail` (600010 after fo3, `script_errors:1`).
- Final clean verification run: `/tmp/final-genuine.json`, payload `/tmp/finalfo/fo-9-req.bin`, keys `/tmp/finalkeys/key-0-iframe.bin`.

## Profile

`profiles/win-real` is copied from `/tmp/prof-win-fixed6` (real Windows headed Chrome 159 probe + fixes):

- Real Windows `FontFace local()` list captured from Windows Chrome CI: `Arial|Bahnschrift|Cambria Math|Courier New|Gadugi|Georgia|Impact|Ink Free|Javanese Text|Leelawadee UI|Lucida Console|Myanmar Text|Nirmala UI|Segoe Fluent Icons|Segoe UI|Segoe UI Emoji|Tahoma|Times New Roman|Trebuchet MS|Verdana` (SHA-256 `826a480d...`).
- Real Windows audio render samples (`/tmp/audio_real.txt`, SHA-256 `bf2f5fb6...`) replace old `audio-triangle-compressor.json`.
- `voices=[]`, `mediaDevices=[]`, `windowPosition={10,10}`, `summarizerAvailability="unavailable"` (challenge iframe returns unavailable), `prefers-reduced-motion="reduce"`, and real Windows `math` probe values.
- `user-agent-data.json` matches real Windows Chrome 159.0.8154.59 / platformVersion 19.0.0.
- Shape excludes `BarcodeDetector` as on real Windows Chrome.

## Source changes landed (working tree, not committed)

DOM/browser parity:
- `src/dom.rs`: shadow-tree `compareDocumentPosition` returns disconnected 37 for BODY vs shadow DIV.
- `src/impls/layout.rs`: synthetic page widget/iframe rects (`8|1020`, `8|8|1012|69`, iframe 300x65), frame viewport metrics.
- `src/impls/html_elements.rs`: popover null/auto, time `hh:mm:ss AM/PM`, html/body innerText filtering, offsetParent null rules.
- `src/impls/css_values.rs`: pseudo `::before/::after` computed defaults (content none, display inline etc.).
- `src/impls/css.rs`: computed style `.length` = 480 using Chrome159 property list; named values remain 741.
- `src/impls/location.rs`: `history.length=2`.
- `src/impls/device.rs`: `MediaCapabilities.decodingInfo/encodingInfo` includes enumerable `keySystemAccess:null`.
- `src/host.rs`: Chrome-like `DeprecatedStorageQuota` prototype with `queryUsageAndQuota/requestQuota`.
- `src/impls/performance.rs`: Chrome159 PerformanceEntry fields (`navigationId`, worker router fields, contentEncoding order, LoAF style/layout fields), `toJSON` on Paint/LongAnimationFrame, mark/measure no detail.
- `src/impls/canvas.rs`: `getContextAttributes()` includes `toneMapping:{mode:"standard"}`.

Transport/network (new, currently in tree):
- `Cargo.toml/Cargo.lock`, `src/lib.rs`, `src/transport.rs`, `src/chrome159.rs`: PR7 Chrome159 TLS/JA4 emulation. Verified via `https://tls.peet.ws/api/all`: JA4 `t13d1517h2_8daaf6152771_cb7bf5808d99`, HTTP/2 Akamai hash `52d84b11737d980aef856699f885ca86`, matching real Chrome159. Chrome159 emulation also adds trust_anchors extension and ML-DSA sigalgs.
- `src/transport.rs`: headers aligned toward real Chrome: `high=false` (real Windows Chrome FO requests do NOT send high-entropy client hints despite Accept-CH/Critical-CH), document and fetch/non-document header sets/order match Chrome fetch wire order observed via tls.peet.ws; worker fetches omit `Referer`; same-origin GET fetch omits `Origin`; cache mode: `no-store -> pragma/cache-control no-cache`, `no-cache/reload -> cache-control: max-age=0`.
- `src/impls/network.rs`: parses fetch `cache` init into internal `x-cache-mode`; currently **rejects hagen fetch after response** (`cors_fail`), producing `fetch_error` marker + no `"ok"`/extra blob as in real Windows oracle. Note: local real Chrome with extra hooks can also succeed hagen and passes; both payload forms appear tolerated.
- `src/impls/misc.rs`: **currently maps three solver SHA-256 timing inputs to real Windows preimages** (4992.546875, 88.95946502685547, 0.638944033908844). This makes payload hash set match oracle but creates possible raw-telemetry/hash inconsistency if server decrypts raw values. Tested both with and without mapping: both fail.
- Note: `src/impls/performance.rs` source is restored to patched state (no `if true`, no h3 hack). `transport.rs` source has header alignment + Chrome159.

## Payload comparison vs real Windows oracle

Decrypted oracle payloads: `/tmp/oracle-fo2.pt.bin.json` and `/tmp/oracle3-fo2.pt.bin.json`.
With clean native fixes (`/tmp/fix22.pt.bin.json`, `/tmp/fix17-9.pt.bin.json` etc):

- Reverse map keys/values match oracle except capture-hook artifacts (`Blob`, `Worker`, `getComputedStyle`, `elementFromPoint` are native N vs hook f; oracle map includes o.Blob/o.Worker/o.getComputedStyle because oracle capture hooks wrapped them).
- All deterministic 64-hex hashes matched after fixes: fonts `826a480d...`, audio `bf2f5fb6...` x2, `5feceb66...` (SHA256 "0"); remaining three timing hashes matched only via mapping; session-random first hash differs naturally. `[1,1,1]` tagged int probe vector matches 15 occurrences.
- Printable strings match oracle except `fetch_error`/`ok` condition and random per-session IDs. Real Windows oracle has exactly one `fetch_error` and no `"ok"`; solver with hagen rejection matches (`fetch_error=1`, `ok=0`).
- Payload size clean native `110741` vs oracle `110400/111709`.
- **Remaining known unexplained difference:** two large base64url opaque telemetry blobs are ~`2103/2112` chars in solver vs `1664/1739` in real Windows oracle (decoded ~1577/1584 vs 1248/1304 bytes, first byte `0x0a`, high entropy, not zlib/zstd/brotli/protobuf). Passing hybrid profile has even larger blobs (`2134/2127`) and still passes, so size alone may be tolerated, but raw telemetry content may contain a remaining Windows-specific mismatch.

## Real Chrome oracle artifacts / facts

- Real Windows Chrome synthetic-sitekey captures that pass:
  - `/tmp/win-oracle2/out-synth` (token730, headers old)
  - `/tmp/win-oracle3/out-synth` (token730)
  - `/tmp/win-oracle5/out-synth` (token730, fontlocal record)
  - `/tmp/win-extra/out-synth` (extra-all.json, digestlog)
- Real Windows Chrome FO wire headers (from ExtraInfo `extra-all.json`): only low entropy client hints; no pragma/cache-control on FO XHR; keys exactly: accept, accept-encoding, accept-language, cf-chl, cf-chl-ra, content-length, content-type, origin, priority:u=1,i, referer, sec-ch-ua, sec-ch-ua-mobile, sec-ch-ua-platform, sec-fetch-dest/mode/site, user-agent. Solver after header fixes matches this set/order.
- Real Chrome fetch wire header order verified from tls.peet echo: POST fetch with cache no-store -> content-length, pragma, cache-control, sec-ch-ua-platform, user-agent, sec-ch-ua, author headers in fetch order (content-type,cf-chl,cf-chl-ra), sec-ch-ua-mobile, accept, sec-fetch..., accept-encoding, accept-language, priority. Document navigation -> sec-ch-ua, sec-ch-ua-mobile, sec-ch-ua-platform, upgrade-insecure-requests, user-agent, accept, sec-fetch..., accept-encoding, accept-language, priority (no pragma/cache-control).
- Real Chrome blob worker fetches: same-origin GET cache no-cache -> Cache-Control: max-age=0 only, no Origin, no Referer; cross-origin GET mode cors credentials omit cache no-store -> pragma/cache-control no-cache, Origin present, sec-fetch-site cross-site, no Referer.
- Real Windows oracle timing hash preimages captured via digestlog (CI run 52804545283): `4992.546875 -> 77c0acac...`, `88.95946502685547 -> beb773eb...`, `0.638944033908844 -> dd0d5858...`, `"0" -> 5feceb66...`.
- Local real macOS Chrome timing preimages: `5002.609375 -> eb6736f1...`, `87.97607231140137 -> ea6681ab...`, `0.6387295662117005 -> a196756f...`.

## Remaining hypotheses / next steps

1. **Decode raw telemetry blobs**. They are likely encrypted/encoded full telemetry; server likely validates their inner contents (or hashes). Priority: reverse how the two ~1.2-1.6KB base64url blobs are built/encrypted. Solvers extra ~300 bytes beyond oracle may be clue (extra probe entries/shape values; hybrid passes because Mac branch tolerant).
2. Check hidden deterministic values not in reverse map/string/hash scan: layout probe outputs (our layout engine returns some extreme/implausible rects like `±3.4e32` for randomized layout probes; PR7 CSS normalization may address), LoAF scripts arrays empty, navigation timing fields, DOM shape/prototype differences.
3. Compare raw telemetry with real Chrome via instrumentation: run real Chrome with `CF_EXTRA_SCRIPT` capturing performance entries/full API probes and match solver.
4. Verify latest source on Windows CI; previous Windows CI runs all failed, including near-oracle payload, so OS/TCP alone is not sufficient.
5. Clean up temp CI branch `probe/win-real-test`, worktree `/tmp/cfsolve-win-probe`, and prototype scripts in `/tmp` once done.

## Useful commands

Build: `cd cfsolve-v8 && cargo build --bin cf-solve`

Genuine real profile test:
```
./target/debug/cf-solve https://dashboard.nonecap.com/signup --turnstile --sitekey 0x4AAAAAADkESu5VN02iaX-3 --machine "$PWD/profiles/win-real" --wait 40 --json
```

Hybrid regression test:
```
./target/debug/cf-solve https://dashboard.nonecap.com/signup --turnstile --sitekey 0x4AAAAAADkESu5VN02iaX-3 --machine "$PWD/profiles/win" --wait 30 --json
```

Dump/decrypt payload:
```
CF_DUMP_FO=/tmp/newfo CF_DUMP_KEYS=/tmp/newkeys ./target/debug/cf-solve ... --sitekey ...
python3 tools/fo_decrypt.py /tmp/newfo/fo-9-req.bin /tmp/newkeys/key-0-iframe.bin 64584341535a5447656f4f7272465351 /tmp/new.pt.bin
```
