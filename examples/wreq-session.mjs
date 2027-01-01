#!/usr/bin/env node
// Integration example for cfsolve's POST /solve + wreq-js@3.3.0.
// Install the client first: npm install wreq-js@3.3.0
//
// Usage: node examples/wreq-session.mjs [target-url] [path ...]
//        CF_SOLVER_URL=http://127.0.0.1:8080 node examples/wreq-session.mjs

import { pathToFileURL } from "node:url";
import { createSession } from "wreq-js";

const SOLVER_URL = (process.env.CF_SOLVER_URL ?? "http://127.0.0.1:8080").replace(/\/+$/, "");
const TARGET_URL = process.argv[2] ?? "https://gitlab.com/users/sign_in";
const BROWSER = process.env.CF_WREQ_BROWSER ?? "chrome_149";
const OS_BY_MACHINE = { mac: "macos", win: "windows", linux: "linux" };
const SKIP_HEADERS = new Set(["cookie", "host", "content-length", "connection", "accept-encoding"]);

export async function solveClearance(target = TARGET_URL) {
  const response = await fetch(`${SOLVER_URL}/solve`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ url: target, wait: 40, clearance_only: true }),
  });
  const outcome = await response.json();
  if (!response.ok || outcome.ok !== true || outcome.cleared !== true) {
    throw new Error(`cfsolve did not clear ${target}: ${outcome.error ?? `HTTP ${response.status}`}`);
  }
  if (!String(outcome.cookie_header ?? "").includes("cf_clearance=")) {
    throw new Error("cfsolve response has no cf_clearance cookie");
  }
  return outcome;
}

export function clearanceHeaders(outcome) {
  const headers = [];
  for (const [name, value] of outcome.headers ?? []) {
    const lower = name.toLowerCase();
    if (SKIP_HEADERS.has(lower)) continue;
    headers.push([lower, value]);
  }
  if (!headers.some(([name]) => name === "user-agent") && outcome.user_agent) {
    headers.unshift(["user-agent", outcome.user_agent]);
  }
  return headers;
}

export function seedSessionCookies(session, outcome, origin) {
  const target = new URL(origin);
  const cookies = (outcome.cookies ?? []).map((cookie) => {
    const init = {
      name: cookie.name,
      value: cookie.value,
      path: typeof cookie.path === "string" && cookie.path.startsWith("/") ? cookie.path : "/",
      secure: cookie.secure ?? target.protocol === "https:",
      httpOnly: cookie.httpOnly ?? true,
    };
    if (cookie.domain) init.domain = cookie.domain;
    if (cookie.sameSite) init.sameSite = String(cookie.sameSite).toLowerCase();
    return init;
  });

  // Older cfsolve builds only return name/value in `cookies`.
  if (cookies.length === 0) {
    for (const pair of String(outcome.cookie_header ?? "").split("; ")) {
      const at = pair.indexOf("=");
      if (at > 0) cookies.push({ name: pair.slice(0, at), value: pair.slice(at + 1), path: "/", secure: target.protocol === "https:", httpOnly: true });
    }
  }

  // Never put cf_clearance in defaultHeaders.Cookie: a default Cookie header
  // overrides the jar and survives clearCookies(). Restore commands in the jar
  // with their root path, and pass the origin only as the host-only fallback.
  session.setCookies(cookies, target.origin);
}

// One fresh session per solve. Do not pass a shared sessionId: creating a
// second session with the same id resets the jar, and closing one handle drops
// the jar for the other handle.
export async function openSolvedSession(outcome, target = TARGET_URL) {
  const os = OS_BY_MACHINE[outcome.fingerprint?.machine] ?? "macos";
  const session = await createSession({
    browser: BROWSER,
    os,
    defaultHeaders: clearanceHeaders(outcome),
  });
  try {
    seedSessionCookies(session, outcome, new URL(target).origin);
    return session;
  } catch (error) {
    await session.close();
    throw error;
  }
}

function pageTitle(html) {
  return html.match(/<title[^>]*>([^<]*)<\/title>/i)?.[1]?.trim() ?? null;
}

async function main() {
  const outcome = await solveClearance(TARGET_URL);
  const session = await openSolvedSession(outcome, TARGET_URL);
  const origin = new URL(TARGET_URL).origin;
  const paths = process.argv.slice(3, 6);
  if (paths.length === 0) paths.push("/users/sign_in", "/users/sign_in/", "/users/sign_in?foo=bar");
  try {
    for (const path of paths) {
      const url = new URL(path, TARGET_URL).toString();
      const response = await session.fetch(url, { redirect: "follow" });
      const html = await response.text();
      console.log(JSON.stringify({
        url,
        status: response.status,
        cfMitigated: response.headers.get("cf-mitigated"),
        title: pageTitle(html),
        jarCookies: Object.keys(session.getCookies(url)),
        origin,
      }));
    }
  } finally {
    await session.close();
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((error) => {
    console.error(error.message ?? error);
    process.exitCode = 1;
  });
}
