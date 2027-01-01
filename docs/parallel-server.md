# Parallel solve server

`cf-server` is an HTTP wrapper around the V8 cfsolve engine. It is intended for one host serving
multiple independent solve requests without sharing cookies, seeds, identities, browser state, or
V8 isolates.

## Why solves are independent

Every request gets:

- its own OS thread (16 MiB stack), V8 isolate and synthetic browser environment;
- its own identity, machine state, cookie jar, seed and challenge session;
- a fresh HTTP connection pool and TLS session;
- a concurrency permit from `CF_CONCURRENCY`, so one request cannot starve the others.

The only shared resource is the immutable V8 snapshot/runtime and the network runtime. There is no
shared cookie jar or mutable session between requests. A request that fails, times out, or is
cancelled does not affect another request.

## Build

```sh
cargo build --release --bin cf-server
```

The first build compiles V8 and BoringSSL and is slow (allow 10–30 minutes). Prebuilt artifacts for
macOS, Windows and Linux are produced by `.github/workflows/build.yml`.

## Run

```sh
CF_LISTEN=127.0.0.1:8080 CF_CONCURRENCY=4 ./target/release/cf-server
```

- `CF_LISTEN` — listen address, default `127.0.0.1:8080`.
- `CF_CONCURRENCY` — maximum simultaneous solves, default available CPU parallelism. Each active
  solve runs in its own blocking thread; `CF_CONCURRENCY=20` allows 20 active solves, so keep it
  near the real CPU count on small VPS instances (2–3 cores → use 2–3 or leave it unset).
- `CF_QUEUE` — maximum requests waiting for a solve slot, default `100`; `0` disables waiting.
- `CF_MACHINE` — optional profile directory applied to every solve, e.g. `profiles/linux`. When
  unset, each solve randomly picks one of the available `profiles/{mac,win,linux}` directories plus
  the Android profiles `android-vivo-x200s` and `android-oneplus-pjd110` (found through
  `CF_PROFILES_DIR`, the current directory, or ancestors of the executable); with no
  profile directory present, the embedded `profiles/mac` profile is used. Each Docker image sets
  this to its bundled profile. For Turnstile requests (`turnstile:true` or a `sitekey`), Windows
  profiles (`win`, `win-*`, or profiles whose `profile.json` identifies Windows) are never used:
  selection and `CF_MACHINE` fall back to `mac`, then `linux`, then the embedded macOS profile.
  Non-Turnstile/IUAM solves may still use an explicitly selected Windows profile.
- `CF_PROFILES_DIR` — optional root directory containing `mac/`, `win/`, `linux/`, and the
  `android-*` profile directories for unset `CF_MACHINE` random selection. For Turnstile requests
  the `win` candidate is skipped; both Android profiles work for Turnstile and IUAM solves.

Docker images are built per profile with `docker build --build-arg PROFILE=mac .` (also `win`,
`linux`, `android-vivo-x200s`, `android-oneplus-pjd110`); the image entrypoint runs `cf-server`
and exposes port `8080`. The builder produces a
single `base` image per architecture; `Dockerfile.profile` only copies the selected profile into it.
The runtime is distroless nonroot and contains only `cf-server`.

Each solve runs in a blocking worker; the HTTP accept loop stays responsive. When all concurrency
slots are busy, new solve requests wait in a bounded FIFO queue (default 100, `CF_QUEUE`). Only when
the queue is also full does the server answer `429` (`solve queue limit reached`).

Limits: request bodies up to 1 MiB, `wait` clamped to 1–300 seconds, and a 30 second timeout for
reading a request.

## HTTP API

### `GET /health`

```json
{"ok": true, "solver": "cfsolve-v8"}
```

### `POST /solve`

Request:

```json
{
  "url": "https://gitlab.com/users/sign_in",
  "wait": 40,
  "clearance_only": true,
  "proxy": "socks5h://127.0.0.1:1080",
  "country": "VN",
  "seed": 123456789,
  "synthetic": false,
  "include_body": false,
  "turnstile": false,
  "sitekey": null,
  "action": null,
  "cdata": null
}
```

Fields:

- `url` (string, required) — target challenge page.
- `wait` (number, optional) — seconds, default 20, clamped to 1–300.
- `clearance_only` (boolean, optional) — default true; stop as soon as `cf_clearance` is available.
- `proxy`, `secondary_proxy` (string, optional) — `http://` or `socks5h://` egress proxies.
- `country` (string, optional) — two-letter country code used for the reported time zone.
- `seed` (number, optional) — pin the machine state and synthetic identity.
- `synthetic` (boolean, optional) — default false; compose a fresh identity from the seed.
- `include_body` (boolean, optional) — include the cleared HTML body and `response_headers`.
- `turnstile` (boolean, optional) — solve a Turnstile widget page instead of a clearance page.
- `sitekey` (string, optional) — serve a one-widget page for this sitekey at `url`.
- `action`, `cdata` (string, optional) — widget action and cdata, used with `sitekey`.

Only `url` is required. `clearance_only` stops as soon as `cf_clearance` is available, which is the
useful mode for an API. `include_body` and `response_headers` are opt-in to keep responses small.

For a Turnstile widget, set `turnstile: true` (page mode) or pass `sitekey` (plus optional
`action` / `cdata`) to serve a one-widget page at `url`; the response then carries `turnstile`
instead of a clearance cookie:

```json
{"url": "https://dashboard.nonecap.com/signup", "sitekey": "0x4AAAAAADkESu5VN02iaX-3", "wait": 40}
```

Response:

```json
{
  "ok": true,
  "cleared": true,
  "status": 0,
  "verdict": "passed",
  "elapsed_ms": 4863,
  "cookies": [{"name": "cf_clearance", "value": "..."}],
  "cookie_header": "cf_clearance=...",
  "headers": [["user-agent", "..."], ["accept", "..."]],
  "user_agent": "...",
  "exit": {"address": "...", "country": "VN", "colo": "HKG"},
  "fingerprint": {"machine": "mac", "chrome": "159", "tls": "Chrome 149 (BoringSSL)"}
}
```

Reuse the returned `headers`, `user_agent` and the same egress IP for follow-up HTTP requests.
`cf_clearance` is bound to the exit IP and user agent. Do not mix cookies from different solves.

## Measured example

Local macOS x86_64, gitlab g challenge:

- single solve: **4.8 s**, `cleared=true`;
- two concurrent `/solve`: **6.6 s** and **7.6 s**, both cleared with different cookies;
- `wreq-js` session with the server cookie: **3/3 cleared** on `/users/sign_in`,
  `/users/sign_in/`, `/users/sign_in?foo=bar` (HTTP 200, no `cf-mitigated`). `/` redirects to
  `about.gitlab.com` and `/explore` is not challenged, so neither verifies cookie reuse.
- `/users/sign_in.json` is a backend 404 after the challenge clears; repeated requests can hit
  GitLab's rate limit (`429`, `retry-after: 3600`), which is not a Cloudflare challenge.

Timings depend on CPU, network and challenge variant. Use `CF_CONCURRENCY` no higher than real CPU
capacity. V8 solves are CPU-heavy.

## Using the cookie with wreq-js

`POST /solve` returns cookie scope next to each value:

```json
"cookies": [
  {
    "name": "cf_clearance",
    "value": "...",
    "domain": ".gitlab.com",
    "path": "/",
    "secure": true,
    "httpOnly": true,
    "sameSite": "none"
  }
]
```

`path`, `secure` and `httpOnly` are always present; `domain` and `sameSite` are present when
Cloudflare sent them. Restore those cookies into the wreq-js session jar with the origin as the
host-only fallback, then keep clearance headers on the session:

```js
import { createSession } from "wreq-js";

const response = await fetch("http://127.0.0.1:8080/solve", {
  method: "POST",
  headers: { "content-type": "application/json" },
  body: JSON.stringify({ url: "https://gitlab.com/users/sign_in", clearance_only: true }),
});
const outcome = await response.json();
if (outcome.ok !== true || outcome.cleared !== true) throw new Error(outcome.error ?? "solve failed");

// Keep clearance headers off Cookie: a default Cookie header overrides the jar
// and survives clearCookies(). Drop hop-by-hop headers and restore cookies below.
const skip = new Set(["cookie", "host", "content-length", "connection", "accept-encoding"]);
const defaultHeaders = outcome.headers.filter(([name]) => !skip.has(name.toLowerCase()));

// One fresh session per solve. Let wreq-js generate the sessionId.
const os = { mac: "macos", win: "windows", linux: "linux" }[outcome.fingerprint.machine] ?? "macos";
const session = await createSession({ browser: "chrome_149", os, defaultHeaders });
try {
  // cookies carry path "/" and domain ".gitlab.com"; the origin is only the
  // fallback for host-only cookies. Never put cf_clearance in defaultHeaders.Cookie.
  session.setCookies(outcome.cookies, "https://gitlab.com");
  for (const path of ["/users/sign_in", "/users/sign_in/", "/users/sign_in?foo=bar"]) {
    const page = await session.fetch(`https://gitlab.com${path}`, { redirect: "follow" });
    console.log(path, page.status, page.headers.get("cf-mitigated"));
  }
} finally {
  await session.close();
}
```

If you add the clearance as a single host-only cookie yourself, pass the **origin** URL
(`https://gitlab.com`), not the challenged page URL. wreq-js derives the cookie path from the URL:
`setCookie("cf_clearance", value, "https://gitlab.com/users/sign_in")` creates path `/users`, so the
cookie is sent to `/users/*` but not to `/`, `/explore`, or `/users2`. Use the origin, or
`setCookies([{ ...cookie, path: "/" }], "https://gitlab.com")`.

wreq-js 3.3.0 details that matter for clearance reuse:

- A session keeps its cookie jar, connection pool and TLS cache across calls. Different sessions
  have separate jars; ephemeral `fetch()` calls (the default) keep no cookies between calls, though
  a manual `Cookie` header on each call still works for one-off requests.
- Pass per-request headers to `session.fetch()` or put them in `defaultHeaders`, but keep the
  clearance cookie in the jar. `defaultHeaders.Cookie` and a per-request `Cookie` header override the
  jar cookie, and `defaultHeaders.Cookie` is still sent after `clearCookies()`; `clearCookies()`
  clears only the jar.
- `fetch(url, { sessionId })` without `cookieMode: "session"` throws
  `cookieMode 'ephemeral' cannot be combined with sessionId`. Use `session.fetch()`,
  `fetch(url, { session })`, or `fetch(url, { sessionId, cookieMode: "session" })`.
- The npm 3.3.0 build does not implement the `host` field shown in the current online wreq-js docs.
  Its `getAllCookies()` entries for host-only cookies have no `domain`/`host`, and
  `setCookies([{ name, value, host }])` fails with
  `Cookie "cf" has no domain. Host-only cookies lose their origin host when exported, so pass a URL to scope them`.
  Pass the origin as the second `setCookies(cookies, url)` argument; the scoped cookie entries
  emitted by cfsolve also carry `domain`/`path`.
- Do not create two sessions with the same explicit `sessionId`: the second `createSession({ sessionId })`
  resets the jar for both handles, and closing one handle drops the jar for the other even though the
  other handle still reports `closed === false`.
- `browser` and `os` are fixed when a session is created; changing them per request fails with
  `Session browser cannot be changed after creation` / `Session operating system cannot be changed
  after creation`. Match `os` to `outcome.fingerprint.machine` as above.
- `session.websocket()` uses the same jar and path matching as HTTP requests. `setCookies()` batches
  are validated atomically: a rejected batch leaves the previous jar unchanged.

`examples/wreq-session.mjs` is a runnable version of this flow.
## Deployment notes

- Bind to loopback behind your own authenticated reverse proxy. The endpoint fetches arbitrary
  URLs and executes challenge JavaScript; do not expose it as an open proxy.
- Keep one egress IP per solve. Rotating proxies are supported with `proxy`/`secondary_proxy`.
- `429` means the local bounded queue (active solves + `CF_QUEUE` waiters) is full; retry with backoff.
- A failed solve returns `ok:false` with an error; it does not poison later solves.