#!/usr/bin/env node
// Cross-platform port of tools/cdp-capture.py (real Chrome oracle over raw CDP).
//
// Usage: node tools/cdp-capture.mjs <url> <outdir> [click_delay_seconds]
//
// Writes into <outdir>: zc.json, fo-N-req.bin, fo-N-resp.bin, fo-N-headers.json, ray.txt, result.json.
// Needs Node 22+ (global WebSocket) and Chrome (CHROME_PATH or the default install path).
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const TARGET_URL = process.argv[2] ?? "https://dashboard.nonecap.com/signup";
const OUT = process.argv[3] ?? "/tmp/chrome-capture";
const CLICK_DELAY = Number(process.argv[4] ?? 7.0);
mkdirSync(OUT, { recursive: true });

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function chromePath() {
  if (process.env.CHROME_PATH && existsSync(process.env.CHROME_PATH)) return process.env.CHROME_PATH;
  const candidates = process.platform === "win32"
    ? [
        join(process.env.PROGRAMFILES ?? "C:\\Program Files", "Google", "Chrome", "Application", "chrome.exe"),
        join(process.env["PROGRAMFILES(X86)"] ?? "C:\\Program Files (x86)", "Google", "Chrome", "Application", "chrome.exe"),
        join(process.env.LOCALAPPDATA ?? "", "Google", "Chrome", "Application", "chrome.exe"),
        join(process.env.PROGRAMFILES ?? "C:\\Program Files", "Microsoft", "Edge", "Application", "msedge.exe"),
      ]
    : process.platform === "darwin"
      ? ["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"]
      : ["/usr/bin/google-chrome", "/usr/bin/google-chrome-stable", "/usr/bin/chromium", "/usr/bin/chromium-browser"];
  for (const path of candidates) if (existsSync(path)) return path;
  throw new Error("Chrome not found; set CHROME_PATH");
}

class CDP {
  constructor(ws) {
    this.ws = ws;
    this.next = 1;
    this.pending = new Map();
    this.handlers = [];
    ws.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      if (message.id) {
        const pending = this.pending.get(message.id);
        if (!pending) return;
        this.pending.delete(message.id);
        if (message.error) pending.reject(new Error(JSON.stringify(message.error)));
        else pending.resolve(message.result ?? {});
        return;
      }
      for (const handler of this.handlers) {
        if (handler.method !== message.method) continue;
        if (handler.session !== undefined && handler.session !== message.sessionId) continue;
        try {
          handler.fn(message.params ?? {}, message.sessionId);
        } catch (error) {
          console.error("handler error", error);
        }
      }
    });
  }
  send(method, params = {}, session) {
    const id = this.next++;
    const payload = { id, method, params };
    if (session) payload.sessionId = session;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify(payload));
    });
  }
  on(method, fn, session) {
    this.handlers.push({ method, fn, session });
  }
}


const HOOK_CANVAS = process.env.CF_HOOK_CANVAS === "1";
const hookMain = function cfHookMain() {
  const toB64 = (bytes) => {
    let text = "";
    for (let index = 0; index < bytes.length; index += 0x8000) {
      text += String.fromCharCode.apply(null, bytes.subarray(index, index + 0x8000));
    }
    return btoa(text);
  };
  const emit = (record) => {
    try { console.log("__CFHOOK__" + JSON.stringify(record)); } catch {}
  };
  const wrapProto = (Ctor, method, wrapper) => {
    if (!Ctor || !Ctor.prototype || typeof Ctor.prototype[method] !== "function") return;
    const proto = Ctor.prototype;
    const original = proto[method];
    if (original.__cfHookWrapped) return;
    const wrapped = function (...args) {
      return wrapper.call(this, original, args);
    };
    wrapped.__cfHookWrapped = true;
    proto[method] = wrapped;
  };
  const wrapGetImageData = (Ctor, kind) => {
    wrapProto(Ctor, "getImageData", function (original, args) {
      const result = original.apply(this, args);
      try {
        const data = result && result.data;
        if (data && data.buffer) {
          const bytes = new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
          if (bytes.length <= 65536) {
            const canvas = this.canvas || {};
            emit({ kind: "getImageData", ctx: kind, cw: canvas.width || 0, ch: canvas.height || 0, x: args[0], y: args[1], w: args[2], h: args[3], opts: args[4] ? { colorSpace: args[4].colorSpace, pixelFormat: args[4].pixelFormat } : null, ctor: data.constructor ? data.constructor.name : "", len: bytes.length, b64: toB64(bytes) });
          }
        }
      } catch {}
      return result;
    });
  };
  wrapGetImageData(globalThis.CanvasRenderingContext2D, "2d");
  wrapGetImageData(globalThis.OffscreenCanvasRenderingContext2D, "offscreen2d");
  const shaderSources = new WeakMap();
  const shaderKinds = new WeakMap();
  const programShaders = new WeakMap();
  const programFragments = new WeakMap();
  const currentPrograms = new WeakMap();
  const wrapWebGL = (Ctor) => {
    if (!Ctor || !Ctor.prototype) return;
    wrapProto(Ctor, "createShader", function (original, args) {
      const shader = original.apply(this, args);
      try { shaderKinds.set(shader, args[0]); } catch {}
      return shader;
    });
    wrapProto(Ctor, "shaderSource", function (original, args) {
      try { shaderSources.set(args[0], String(args[1])); } catch {}
      return original.apply(this, args);
    });
    wrapProto(Ctor, "attachShader", function (original, args) {
      try {
        const list = programShaders.get(args[0]) || [];
        list.push(args[1]);
        programShaders.set(args[0], list);
      } catch {}
      return original.apply(this, args);
    });
    wrapProto(Ctor, "linkProgram", function (original, args) {
      const result = original.apply(this, args);
      try {
        const list = programShaders.get(args[0]) || [];
        const fragments = list.filter((shader) => shaderKinds.get(shader) === 0x8b30).map((shader) => shaderSources.get(shader) || "");
        programFragments.set(args[0], fragments);
      } catch {}
      return result;
    });
    wrapProto(Ctor, "useProgram", function (original, args) {
      try { currentPrograms.set(this, args[0]); } catch {}
      return original.apply(this, args);
    });
    wrapProto(Ctor, "readPixels", function (original, args) {
      const result = original.apply(this, args);
      try {
        const pixels = args[6];
        let b64 = null;
        let len = 0;
        if (pixels && pixels.buffer) {
          const bytes = new Uint8Array(pixels.buffer, pixels.byteOffset, pixels.byteLength);
          len = bytes.length;
          if (bytes.length <= 65536) b64 = toB64(bytes);
        }
        const program = currentPrograms.get(this);
        const frags = (program && programFragments.get(program)) || [];
        const canvas = this.canvas || {};
        emit({ kind: "readPixels", cw: canvas.width || 0, ch: canvas.height || 0, x: args[0], y: args[1], w: args[2], h: args[3], format: args[4], type: args[5], frags, len, b64 });
      } catch {}
      return result;
    });
  };
  wrapWebGL(globalThis.WebGLRenderingContext);
  wrapWebGL(globalThis.WebGL2RenderingContext);
  try {
    const OrigBlob = globalThis.Blob;
    const blobTexts = new WeakMap();
    if (OrigBlob) {
      const BlobWrapper = function (parts, options) {
        if (Array.isArray(parts) && parts.length && parts.every((part) => typeof part === "string")) {
          try {
            const blob = new OrigBlob(parts, options);
            blobTexts.set(blob, parts.join(""));
            return blob;
          } catch {}
        }
        return new OrigBlob(parts, options);
      };
      BlobWrapper.prototype = OrigBlob.prototype;
      globalThis.Blob = BlobWrapper;
    }
    const origCreate = URL.createObjectURL;
    const urlTexts = new Map();
    URL.createObjectURL = function (object) {
      const url = origCreate.call(this, object);
      try { if (blobTexts.has(object)) urlTexts.set(url, blobTexts.get(object)); } catch {}
      return url;
    };
    const OrigWorker = globalThis.Worker;
    if (OrigWorker) {
      const WorkerWrapper = function (scriptURL, options) {
        try {
          const text = typeof scriptURL === "string" ? urlTexts.get(scriptURL) : null;
          if (text && typeof text === "string") {
            const patched = "(" + cfHookMain.toString() + ")();\n" + (globalThis.__CF_EXTRA_SOURCE__ || "") + "\n" + text;
            const blob = new OrigBlob([patched], { type: "text/javascript" });
            const url = origCreate.call(URL, blob);
            return new OrigWorker(url, options);
          }
        } catch {}
        return new OrigWorker(scriptURL, options);
      };
      WorkerWrapper.prototype = OrigWorker.prototype;
      globalThis.Worker = WorkerWrapper;
    }
  } catch {}
};
const extraPath = process.env.CF_HOOK_EXTRA;
const extraSource = extraPath ? readFileSync(extraPath, "utf8") : "";
const HOOK_SOURCE = `globalThis.__CF_WORKER_EXTRA__ = ${JSON.stringify(extraSource)};\n` + `(${hookMain.toString()})();\n` + (extraSource ? `globalThis.__CF_EXTRA_SOURCE__ = ${JSON.stringify(extraSource)};\n` : "") + extraSource;

async function main() {
  const port = 9333 + Math.floor(Math.random() * 500);
  const headless = process.env.HEADED !== "1";
  const chrome = spawn(chromePath(), [
    ...(headless ? ["--headless=new"] : []),
    `--remote-debugging-port=${port}`,
    `--user-data-dir=${join(tmpdir(), `cdp-capture-${Date.now()}`)}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-blink-features=AutomationControlled",
    "--window-size=1331,939",
    "--lang=en-US",
    "about:blank",
  ], { stdio: "ignore" });
  const cleanup = () => {
    try { chrome.kill("SIGKILL"); } catch {}
  };
  process.on("exit", cleanup);

  let wsUrl = null;
  for (let attempt = 0; attempt < 80 && !wsUrl; attempt += 1) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/version`);
      const info = await response.json();
      wsUrl = info.webSocketDebuggerUrl ?? null;
    } catch {}
    if (!wsUrl) await sleep(250);
  }
  if (!wsUrl) throw new Error("Chrome DevTools endpoint did not come up");

  const ws = new WebSocket(wsUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener("open", resolve);
    ws.addEventListener("error", reject);
  });
  const cdp = new CDP(ws);
  const evaluate = async (expression, session) => {
    const result = await cdp.send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true }, session);
    if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails));
    return result.result?.value;
  };

  const targets = await cdp.send("Target.getTargets");
  const pageInfo = targets.targetInfos.find((target) => target.type === "page");
  if (!pageInfo) throw new Error("no page target");
  const { sessionId: sid } = await cdp.send("Target.attachToTarget", { targetId: pageInfo.targetId, flatten: true });
  await cdp.send("Page.enable", {}, sid);
  if (HOOK_CANVAS) await cdp.send("Page.addScriptToEvaluateOnNewDocument", { source: HOOK_SOURCE }, sid);
  await cdp.send("Runtime.enable", {}, sid);
  await cdp.send("Network.enable", {}, sid);
  await cdp.send("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: true, flatten: true }, sid);

  let foCount = 0;
  const childSessions = new Set();
  const hookRecords = [];
  cdp.on("Runtime.consoleAPICalled", (params) => {
    if (!HOOK_CANVAS) return;
    const first = params.args && params.args[0];
    const value = first && first.value;
    if (typeof value !== "string" || !value.startsWith("__CFHOOK__")) return;
    try {
      const record = JSON.parse(value.slice("__CFHOOK__".length));
      hookRecords.push(record);
      console.log(`[hook] ${record.kind} ${record.w}x${record.h} cw=${record.cw} len=${record.len}`);
    } catch {}
  });
  const foReqs = new Map();
  const armed = new Set();
  let phase = 0;
  let rayId = null;

  const findArray = async (child, frames) => {
    for (const frame of frames) {
      for (const scope of frame.scopeChain ?? []) {
        const objectId = scope.object?.objectId;
        if (!objectId) continue;
        let properties;
        try {
          properties = await cdp.send("Runtime.getProperties", { objectId, ownProperties: true }, child);
        } catch {
          continue;
        }
        for (const property of properties.result ?? []) {
          const value = property.value ?? {};
          const description = value.description ?? "";
          if (value.className === "Uint8Array" && description.includes("128")) return value.objectId;
        }
      }
    }
    return null;
  };

  const readArray = async (child, objectId) => {
    const properties = await cdp.send("Runtime.getProperties", { objectId, ownProperties: true }, child);
    const values = {};
    for (const property of properties.result ?? []) {
      const name = property.name ?? "";
      if (/^\d+$/.test(name)) values[Number(name)] = property.value?.value;
    }
    if (Object.keys(values).length !== 128) return null;
    return Array.from({ length: 128 }, (_, index) => values[index]);
  };

  const onPaused = async (child, params) => {
    try {
      const frames = params.callFrames ?? [];
      if (phase === 0) {
        const found = await findArray(child, frames);
        if (found) {
          phase = 1;
          await cdp.send("Debugger.stepOut", {}, child);
          return;
        }
        await cdp.send("Debugger.resume", {}, child);
        return;
      }
      if (phase === 1) {
        const found = await findArray(child, frames);
        if (found) {
          const array = await readArray(child, found);
          if (array) {
            console.log("captured 128-byte session key");
            writeFileSync(join(OUT, "zc.json"), JSON.stringify(array));
            phase = 2;
          }
        }
        await cdp.send("Debugger.resume", {}, child);
        return;
      }
      await cdp.send("Debugger.resume", {}, child);
    } catch (error) {
      console.error("paused error", error.message);
      try { await cdp.send("Debugger.resume", {}, child); } catch {}
    }
  };

  const onScript = async (child, params) => {
    const url = params.url ?? "";
    if (url.includes("/turnstile/f/av0/rch/")) {
      try {
        const src = await cdp.send("Debugger.getScriptSource", { scriptId: params.scriptId }, child);
        const text = src.scriptSource ?? "";
        if (text.length > 10000) writeFileSync(join(OUT, `challenge-script-${params.scriptId}.js`), text);
      } catch {}
    }
    if (!url.includes("/turnstile/f/av0/rch/") || armed.has(child)) return;
    armed.add(child);
    console.log("challenge script", child.slice(0, 6), params.scriptId);
    try {
      const result = await cdp.send("Runtime.evaluate", { expression: "crypto.getRandomValues", objectGroup: "zc" }, child);
      const objectId = result.result?.objectId;
      if (objectId) {
        const breakpoint = await cdp.send("Debugger.setBreakpointOnFunctionCall", { objectId }, child);
        console.log("armed breakpoint", JSON.stringify(breakpoint));
      }
    } catch (error) {
      console.error("arm error", error.message);
    }
  };

  const onRequest = async (child, params) => {
    const request = params.request ?? {};
    const url = request.url ?? "";
    if (!url.includes("/fo/")) return;
    foCount += 1;
    const entries = request.postDataEntries ?? [];
    const raw = entries.length && entries[0].bytes ? Buffer.from(entries[0].bytes, "base64") : Buffer.from(request.postData ?? "", "latin1");
    writeFileSync(join(OUT, `fo-${foCount}-req.bin`), raw);
    writeFileSync(join(OUT, `fo-${foCount}-headers.json`), JSON.stringify(request.headers ?? {}, null, 1));
    foReqs.set(`${child}:${params.requestId}`, foCount);
    const parts = url.split("/fo/")[1].split("/");
    if (parts.length >= 2 && !rayId) {
      rayId = parts[1];
      writeFileSync(join(OUT, "ray.txt"), rayId);
    }
    console.log(`[fo ${foCount}] req ${raw.length} bytes ray=${parts[1] ?? "?"}`);
  };

  const onFinished = async (child, params) => {
    const key = `${child}:${params.requestId}`;
    if (!foReqs.has(key)) return;
    try {
      const result = await cdp.send("Network.getResponseBody", { requestId: params.requestId }, child);
      const raw = result.base64Encoded ? Buffer.from(result.body, "base64") : Buffer.from(result.body, "latin1");
      writeFileSync(join(OUT, `fo-${foReqs.get(key)}-resp.bin`), raw);
      console.log(`[fo ${foReqs.get(key)}] resp ${raw.length} bytes`);
    } catch (error) {
      console.error("resp error", error.message);
    }
  };

  cdp.on("Target.attachedToTarget", (params) => {
    const child = params.sessionId;
    const info = params.targetInfo ?? {};
    if (info.type === "worker" || info.type === "service_worker" || info.type === "shared_worker") {
      cdp.on("Runtime.consoleAPICalled", (event) => {
        const first = event.args && event.args[0];
        const value = first && first.value;
        if (typeof value !== "string" || !value.startsWith("__CFHOOK__")) return;
        try {
          const record = JSON.parse(value.slice("__CFHOOK__".length));
          hookRecords.push(record);
        } catch {}
      }, child);
      (async () => {
        try {
          await cdp.send("Runtime.enable", {}, child);
        } catch {}
        if (params.waitingForDebugger) {
          try { await cdp.send("Runtime.runIfWaitingForDebugger", {}, child); } catch {}
        }
      })();
      return;
    }
    if (info.type === "iframe") {
      childSessions.add(child);
      console.log("attached iframe", (info.url ?? "").slice(0, 80));
      cdp.on("Debugger.scriptParsed", (event) => { onScript(child, event); }, child);
      cdp.on("Debugger.paused", (event) => { onPaused(child, event); }, child);
      cdp.on("Network.requestWillBeSent", (event) => { onRequest(child, event); }, child);
      cdp.on("Network.loadingFinished", (event) => { onFinished(child, event); }, child);
      (async () => {
        try {
          await cdp.send("Debugger.enable", {}, child);
          if (HOOK_CANVAS) {
            try {
              await cdp.send("Page.enable", {}, child);
              await cdp.send("Page.addScriptToEvaluateOnNewDocument", { source: HOOK_SOURCE }, child);
            } catch (hookError) {
              console.error("iframe hook error", hookError.message);
            }
          }
          await cdp.send("Runtime.enable", {}, child);
          await cdp.send("Network.enable", { maxPostDataSize: 10_000_000, maxResourceBufferSize: 50_000_000, maxTotalBufferSize: 200_000_000 }, child);
        } catch (error) {
          console.error("setup error", error.message);
        }
        if (params.waitingForDebugger) {
          try { await cdp.send("Runtime.runIfWaitingForDebugger", {}, child); } catch {}
        }
      })();
      return;
    }
    if (params.waitingForDebugger) {
      cdp.send("Runtime.runIfWaitingForDebugger", {}, child).catch(() => {});
    }
  }, sid);

  await cdp.send("Page.navigate", { url: TARGET_URL }, sid);
  await sleep(1000);
  for (let attempt = 0; attempt < 20; attempt += 1) {
    const banner = await evaluate(`(() => {
      const b = document.querySelector('[class*="banner"]');
      if (!b) return 'none';
      const btn = [...b.querySelectorAll('button')].find(x => /accept/i.test(x.innerText));
      if (btn) { btn.click(); return 'clicked'; }
      return 'nobtn';
    })()`, sid);
    if (banner === "clicked") {
      console.log("banner accepted");
      break;
    }
    await sleep(300);
  }

  let token = null;
  let clicked = false;
  let lastClick = 0;
  const started = Date.now();
  while (Date.now() - started < 40000) {
    await sleep(400);
    let info;
    try {
      info = JSON.parse(await evaluate(`(() => {
        const d = document.querySelector('.cf-turnstile');
        const inp = document.querySelector('input[name="cf-turnstile-response"]');
        if (!d) return JSON.stringify({d: null});
        const r = d.getBoundingClientRect();
        return JSON.stringify({d: [r.left, r.top, r.width, r.height], token: inp ? inp.value : null});
      })()`, sid));
    } catch {
      continue;
    }
    if (info.token) {
      token = info.token;
      break;
    }
    const elapsed = (Date.now() - started) / 1000;
    if (info.d && info.d[2] > 0 && (!clicked || Date.now() - lastClick > 1600) && elapsed > CLICK_DELAY) {
      const [left, top] = info.d;
      const x = left + 93;
      const y = top + 32.5;
      console.log(`clicking at ${x.toFixed(1)},${y.toFixed(1)} at ${elapsed.toFixed(1)}s`);
      await cdp.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }, sid);
      await cdp.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 }, sid);
      await cdp.send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 }, sid);
      clicked = true;
      lastClick = Date.now();
    }
  }
  console.log("token:", (token ?? "").slice(0, 40), (token ?? "").length);
  writeFileSync(join(OUT, "result.json"), JSON.stringify({ token }));
  if (HOOK_CANVAS) {
    writeFileSync(join(OUT, "canvas-hook.json"), JSON.stringify(hookRecords));
    console.log("hook records:", hookRecords.length);
  }
  if (process.env.CF_SCAN_ARRAYS === "1") {
    const results = [];
    results.push(await scanArrays(cdp, sid, "page"));
    let ci = 0;
    for (const child of childSessions) {
      ci += 1;
      results.push(await scanArrays(cdp, child, "child" + ci));
    }
    writeFileSync(join(OUT, "array-scan.json"), JSON.stringify(results, null, 2));
    console.log("array-scan wrote", results.length, "sessions");
  }
  await sleep(300);
  try { ws.close(); } catch {}
  cleanup();
}


async function scanArrays(cdp, session, label) {
  try {
    const proto = await cdp.send("Runtime.evaluate", { expression: "Array.prototype" }, session);
    const protoId = proto.result?.objectId;
    if (!protoId) return { label, error: "no Array.prototype" };
    const objs = await cdp.send("Runtime.queryObjects", { prototypeObjectId: protoId }, session);
    const listId = objs.objects?.objectId;
    if (!listId) return { label, error: "no queryObjects result" };
    const found = await cdp.send("Runtime.callFunctionOn", {
      objectId: listId,
      functionDeclaration: `function(){
        const cands=[];
        const outers=[];
        const candInfo=[];
        for (const a of this) {
          try {
            if (!a || typeof a.length !== 'number' || a.length < 10 || a.length > 300) continue;
            let ok=true, max=0;
            for (let i=0;i<a.length;i++) { const v=a[i]; if (typeof v !== 'number' || !Number.isInteger(v) || v < 0 || v > 3000) { ok=false; break; } if (v>max) max=v; }
            if (!ok || max < 100) continue;
            // candidate-like: sparse block-of-16 pattern: count distinct high nibble bases
            const blocks=new Set();
            for (let i=0;i<a.length;i++) blocks.add(Math.floor(a[i]/16));
            if (blocks.size < 2) continue;
            cands.push(a);
            candInfo.push({len:a.length, first:Array.prototype.slice.call(a,0,10), max, blocks:blocks.size});
          } catch(e) {}
        }
        for (const a of this) {
          try {
            if (!a || typeof a.length !== 'number' || a.length > 100) continue;
            let has=false;
            for (let i=0;i<a.length;i++) { if (cands.includes(a[i])) { has=true; break; } }
            if (!has) continue;
            const types=Array.prototype.map.call(a, x => Array.isArray(x) ? ('arr:'+x.length) : (typeof x === 'string' ? 'str:'+x.slice(0,20) : typeof x));
            outers.push({len:a.length, types});
          } catch(e) {}
        }
        globalThis.__cfCandArrays = cands;
        return {cands:candInfo.slice(0,30), outers:outers.slice(0,30)};
      }`,
      returnByValue: true
    }, session);
    // find plain objects holding candidate arrays
    const objProto = await cdp.send("Runtime.evaluate", { expression: "Object.prototype" }, session);
    const objProtoId = objProto.result?.objectId;
    let parents = [];
    if (objProtoId) {
      const allObjs = await cdp.send("Runtime.queryObjects", { prototypeObjectId: objProtoId }, session);
      const allId = allObjs.objects?.objectId;
      if (allId) {
        const pres = await cdp.send("Runtime.callFunctionOn", {
          objectId: allId,
          functionDeclaration: `function(){
            const cands=globalThis.__cfCandArrays||[];
            const out=[];
            let scanned=0;
            for (const o of this) {
              if (!o || typeof o !== 'object' || o.nodeType) continue;
              if (++scanned > 20000) break;
              let keys; try { keys=Object.keys(o); } catch(e) { continue; }
              if (keys.length > 40) continue;
              for (const k of keys) {
                let v; try { v=o[k]; } catch(e) { continue; }
                if (cands.includes(v)) {
                  let ctor=''; try { ctor=o.constructor && o.constructor.name || ''; } catch(e) {}
                  let preview=''; try { preview=JSON.stringify(o).slice(0,300); } catch(e) {}
                  out.push({key:k, ctor, keys:keys.slice(0,25), preview});
                  if (out.length > 60) return out;
                  break;
                }
              }
            }
            return out;
          }`,
          returnByValue: true
        }, session);
        parents = pres.result?.value ?? [];
      }
    }
    return { label, found: found.result?.value, parents };
  } catch (e) {
    return { label, error: String(e) };
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
