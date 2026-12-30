#!/usr/bin/env node
// Records the environment values a real Chrome reports, for building machine profiles.
// Usage: node tools/fingerprint-probe.mjs <outfile.json> [url]
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

const OUT = process.argv[2] ?? "fingerprint.json";
const PAGE_URL = process.argv[3] ?? "https://example.com/";
mkdirSync(dirname(OUT), { recursive: true });
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function chromePath() {
  if (process.env.CHROME_PATH && existsSync(process.env.CHROME_PATH)) return process.env.CHROME_PATH;
  const candidates = process.platform === "win32"
    ? [
        join(process.env.PROGRAMFILES ?? "C:\\Program Files", "Google", "Chrome", "Application", "chrome.exe"),
        join(process.env["PROGRAMFILES(X86)"] ?? "C:\\Program Files (x86)", "Google", "Chrome", "Application", "chrome.exe"),
        join(process.env.LOCALAPPDATA ?? "", "Google", "Chrome", "Application", "chrome.exe"),
      ]
    : process.platform === "darwin"
      ? ["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"]
      : ["/usr/bin/google-chrome", "/usr/bin/google-chrome-stable", "/usr/bin/chromium", "/usr/bin/chromium-browser"];
  for (const path of candidates) if (existsSync(path)) return path;
  throw new Error("Chrome not found; set CHROME_PATH");
}

const PROBE = String.raw`(async () => {
  const fnv = (text) => { let hash = 0x811c9dc5; for (let i = 0; i < text.length; i += 1) { hash ^= text.charCodeAt(i); hash = Math.imul(hash, 0x01000193) >>> 0; } return hash.toString(16).padStart(8, "0"); };
  const out = {};
  out.navigator = { userAgent: navigator.userAgent, platform: navigator.platform, language: navigator.language, languages: [...navigator.languages], hardwareConcurrency: navigator.hardwareConcurrency, deviceMemory: navigator.deviceMemory, maxTouchPoints: navigator.maxTouchPoints, vendor: navigator.vendor, webdriver: navigator.webdriver };
  if (navigator.userAgentData) {
    out.userAgentData = { brands: navigator.userAgentData.brands, mobile: navigator.userAgentData.mobile, platform: navigator.userAgentData.platform };
    out.highEntropy = await navigator.userAgentData.getHighEntropyValues(["architecture", "bitness", "formFactors", "fullVersionList", "model", "platformVersion", "uaFullVersion", "wow64"]);
  }
  out.screen = { width: screen.width, height: screen.height, availWidth: screen.availWidth, availHeight: screen.availHeight, availLeft: screen.availLeft, availTop: screen.availTop, colorDepth: screen.colorDepth, pixelDepth: screen.pixelDepth };
  out.window = { innerWidth, innerHeight, outerWidth, outerHeight, devicePixelRatio };
  out.timezone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  out.locale = Intl.DateTimeFormat().resolvedOptions().locale;
  out.intl = { date: new Intl.DateTimeFormat("en-US", { dateStyle: "full", timeStyle: "long" }).format(new Date(2026, 0, 15, 12, 0, 0)), number: (1234567.891).toLocaleString("en-US"), compare: new Intl.Collator("en-US").compare("a", "B") };

  const families = ["Arial","Arial Black","Arial Narrow","Bahnschrift","Calibri","Cambria","Cambria Math","Candara","Comic Sans MS","Consolas","Constantia","Corbel","Courier New","Ebrima","Franklin Gothic Medium","Gabriola","Gadugi","Geneva","Georgia","Helvetica","Helvetica Neue","Impact","Javanese Text","Leelawadee UI","Lucida Console","Lucida Sans Unicode","Malgun Gothic","Menlo","Microsoft Himalaya","Microsoft JhengHei","Microsoft New Tai Lue","Microsoft PhagsPa","Microsoft Sans Serif","Microsoft Tai Le","Microsoft YaHei","Microsoft Yi Baiti","Monaco","Mongolian Baiti","MS Gothic","MS PGothic","MS UI Gothic","MV Boli","Myanmar Text","Nirmala UI","Palatino Linotype","PingFang SC","Segoe MDL2 Assets","Segoe Print","Segoe Script","Segoe UI","Segoe UI Black","Segoe UI Emoji","Segoe UI Historic","Segoe UI Light","Segoe UI Semibold","Segoe UI Semilight","Segoe UI Symbol","SimSun","Sitka Banner","Sitka Display","Sitka Heading","Sitka Small","Sitka Subheading","Sitka Text","Sylfaen","Symbol","Tahoma","Times New Roman","Trebuchet MS","Verdana","Webdings","Wingdings","Yu Gothic","Yu Gothic UI","Apple Symbols","Galvji","InaiMathi Bold","Luminari","PingFang HK Light","Hiragino Sans"];
  out.fonts = {};
  for (const family of families) out.fonts[family] = document.fonts.check('16px "' + family + '"');

  const strings = ["mmmmmmmmmmlli", "The quick brown fox jumps over the lazy dog", "0123456789", "😀", "🤣", "🏁", "👍", "日本語", "äöüß"];
  const textFamilies = ["sans-serif", "serif", "monospace", "system-ui", "Arial", "Segoe UI", "Times New Roman", "Calibri", "Consolas", "Verdana", "Tahoma", "Georgia", "Courier New", "Trebuchet MS", "Impact", "Comic Sans MS", "Helvetica", "Lucida Console", "Candara", "Cambria", "Corbel", "Palatino Linotype"];
  const ctx = document.createElement("canvas").getContext("2d");
  out.text = {};
  for (const family of textFamilies) {
    for (const size of [12, 16, 20]) {
      ctx.font = size + 'px "' + family + '"';
      for (const sample of strings) {
        const m = ctx.measureText(sample);
        out.text[size + "px " + family + "|" + sample] = [m.width, m.actualBoundingBoxLeft, m.actualBoundingBoxRight, m.actualBoundingBoxAscent, m.actualBoundingBoxDescent, m.fontBoundingBoxAscent, m.fontBoundingBoxDescent, m.alphabeticBaseline, m.hangingBaseline, m.ideographicBaseline];
      }
    }
  }

  const c = document.createElement("canvas"); c.width = 240; c.height = 60;
  const x = c.getContext("2d");
  x.textBaseline = "top"; x.font = "16px Arial"; x.fillStyle = "#f60"; x.fillRect(100, 1, 62, 20); x.fillStyle = "#069"; x.fillText("Hello, world!", 2, 15); x.fillStyle = "rgba(102,204,0,0.7)"; x.fillText("Hello, world!", 4, 17);
  const data = c.toDataURL();
  out.canvas = { length: data.length, hash: fnv(data), prefix: data.slice(0, 120) };

  const e = document.createElement("canvas"); e.width = 64; e.height = 64;
  const ex = e.getContext("2d"); ex.font = '32px "Segoe UI Emoji"'; ex.fillText("😀", 8, 40);
  out.emojiPixel = [...ex.getImageData(24, 24, 1, 1).data];

  const glCanvas = document.createElement("canvas");
  const gl = glCanvas.getContext("webgl2") || glCanvas.getContext("webgl");
  if (gl) {
    const dbg = gl.getExtension("WEBGL_debug_renderer_info");
    out.webgl = { version: gl.getParameter(gl.VERSION), vendor: dbg ? gl.getParameter(dbg.UNMASKED_VENDOR_WEBGL) : null, renderer: dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : null, extensions: gl.getSupportedExtensions(), params: {} };
    for (const name of ["MAX_TEXTURE_SIZE", "MAX_RENDERBUFFER_SIZE", "MAX_VIEWPORT_DIMS", "MAX_TEXTURE_IMAGE_UNITS", "MAX_VERTEX_ATTRIBS", "MAX_COMBINED_TEXTURE_IMAGE_UNITS", "MAX_CUBE_MAP_TEXTURE_SIZE", "MAX_VERTEX_UNIFORM_VECTORS", "MAX_FRAGMENT_UNIFORM_VECTORS", "MAX_VARYING_VECTORS", "ALIASED_LINE_WIDTH_RANGE", "ALIASED_POINT_SIZE_RANGE", "SHADING_LANGUAGE_VERSION", "MAX_SAMPLES", "MAX_COLOR_ATTACHMENTS", "MAX_DRAW_BUFFERS"]) {
      const value = gl.getParameter(gl[name]);
      out.webgl.params[name] = value && value.length !== undefined ? Array.from(value) : value;
    }
  }

  if (navigator.gpu) {
    try {
      const adapter = await navigator.gpu.requestAdapter();
      if (adapter) {
        out.webgpu = { info: { vendor: adapter.info?.vendor, architecture: adapter.info?.architecture, device: adapter.info?.device, description: adapter.info?.description, subgroupMinSize: adapter.info?.subgroupMinSize, subgroupMaxSize: adapter.info?.subgroupMaxSize, isFallbackAdapter: adapter.info?.isFallbackAdapter }, features: [...adapter.features], limits: Object.fromEntries(Object.keys(adapter.limits).map((key) => [key, adapter.limits[key]])) };
      } else {
        out.webgpu = null;
      }
    } catch (error) {
      out.webgpuError = String(error);
    }
  }

  const codecs = ['video/mp4; codecs="avc1.42E01E"', 'video/mp4; codecs="avc1.4D401E"', 'video/mp4; codecs="avc1.64001E"', 'video/mp4; codecs="hev1.1.6.L93.B0"', 'video/mp4; codecs="hvc1.1.6.L93.B0"', 'video/mp4; codecs="av01.0.01M.08"', 'video/mp4; codecs="vp09.00.10.08"', 'video/webm; codecs="vp09.00.10.08"', 'video/webm; codecs="av01.0.01M.08"'];
  const video = document.createElement("video");
  out.canPlayType = {};
  for (const codec of codecs) out.canPlayType["video|" + codec] = video.canPlayType(codec);
  out.mediaSourceTypes = {};
  if (window.MediaSource) for (const codec of codecs) out.mediaSourceTypes[codec] = MediaSource.isTypeSupported(codec);
  out.decodingInfo = {};
  if (navigator.mediaCapabilities) {
    for (const codec of codecs) {
      const key = JSON.stringify({ type: "file", video: { contentType: codec, width: 1920, height: 1080, bitrate: 2000000, framerate: 30 } });
      try {
        out.decodingInfo[key] = await navigator.mediaCapabilities.decodingInfo({ type: "file", video: { contentType: codec, width: 1920, height: 1080, bitrate: 2000000, framerate: 30 } });
      } catch (error) {
        out.decodingInfo[key] = String(error);
      }
    }
  }
  out.mediaFeatures = {};
  for (const query of ["(prefers-color-scheme: dark)", "(prefers-color-scheme: light)", "(color-gamut: p3)", "(color-gamut: srgb)", "(dynamic-range: high)", "(dynamic-range: standard)", "(prefers-reduced-motion: reduce)", "(pointer: fine)", "(hover: hover)"]) out.mediaFeatures[query] = matchMedia(query).matches;

  out.voices = (speechSynthesis.getVoices() || []).map((voice) => ({ name: voice.name, lang: voice.lang, localService: voice.localService, default: voice.default, voiceURI: voice.voiceURI }));

  try {
    const offline = new OfflineAudioContext(1, 1000, 44100);
    const osc = offline.createOscillator(); osc.type = "triangle"; osc.frequency.value = 9998.123456;
    const comp = offline.createDynamicsCompressor(); comp.threshold.value = -52; comp.knee.value = 40; comp.ratio.value = 12; comp.attack.value = 0.0001; comp.release.value = 0.25;
    osc.connect(comp); comp.connect(offline.destination); osc.start(0);
    const buffer = await offline.startRendering();
    const channel = buffer.getChannelData(0);
    out.audio = Array.from(channel.slice(0, 1000)).map((value) => Math.round(value * 1e7) / 1e7);
    out.audioExact = Array.from(channel.slice(0, 1000));
    out.audioU32 = Array.from(new Uint32Array(channel.buffer, channel.byteOffset, Math.min(1000, channel.length)));
  } catch (error) {
    out.audioError = String(error);
  }

  out.plugins = [...navigator.plugins].map((plugin) => plugin.name);
  out.mimeTypes = [...navigator.mimeTypes].map((type) => type.type);
  out.memory = performance.memory ? { jsHeapSizeLimit: performance.memory.jsHeapSizeLimit } : null;
  try { out.storage = await navigator.storage?.estimate?.(); } catch {}
  try { out.keyboard = navigator.keyboard?.getLayoutMap ? Object.fromEntries((await navigator.keyboard.getLayoutMap()).entries()) : null; } catch {}
  out.computed = {};
  for (const tag of ["body", "input", "button", "textarea", "select"]) {
    const element = document.createElement(tag); document.body.appendChild(element);
    const style = getComputedStyle(element);
    out.computed[tag] = { fontFamily: style.fontFamily, fontSize: style.fontSize, lineHeight: style.lineHeight, color: style.color, backgroundColor: style.backgroundColor, borderTopWidth: style.borderTopWidth, paddingTop: style.paddingTop };
    element.remove();
  }
  return out;
})()`;

async function main() {
  const port = 9333 + Math.floor(Math.random() * 500);
  const chrome = spawn(chromePath(), [
    "--headless=new",
    `--remote-debugging-port=${port}`,
    `--user-data-dir=${join(tmpdir(), `fp-probe-${Date.now()}`)}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-blink-features=AutomationControlled",
    "--window-size=1331,939",
    "--lang=en-US",
    "about:blank",
  ], { stdio: "ignore" });
  process.on("exit", () => { try { chrome.kill("SIGKILL"); } catch {} });

  let wsUrl = null;
  for (let attempt = 0; attempt < 80 && !wsUrl; attempt += 1) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/version`);
      wsUrl = (await response.json()).webSocketDebuggerUrl ?? null;
    } catch {}
    if (!wsUrl) await sleep(250);
  }
  if (!wsUrl) throw new Error("no devtools endpoint");
  const ws = new WebSocket(wsUrl);
  await new Promise((resolve, reject) => { ws.addEventListener("open", resolve); ws.addEventListener("error", reject); });
  let next = 1;
  const pending = new Map();
  ws.addEventListener("message", (event) => {
    const message = JSON.parse(event.data);
    if (message.id && pending.has(message.id)) {
      const entry = pending.get(message.id); pending.delete(message.id);
      if (message.error) entry.reject(new Error(JSON.stringify(message.error))); else entry.resolve(message.result ?? {});
    }
  });
  const send = (method, params = {}, session) => new Promise((resolve, reject) => {
    const id = next++;
    pending.set(id, { resolve, reject });
    ws.send(JSON.stringify(session ? { id, method, params, sessionId: session } : { id, method, params }));
  });
  const targets = await send("Target.getTargets");
  const page = targets.targetInfos.find((target) => target.type === "page");
  const { sessionId } = await send("Target.attachToTarget", { targetId: page.targetId, flatten: true });
  await send("Page.enable", {}, sessionId);
  await send("Runtime.enable", {}, sessionId);
  await send("Page.navigate", { url: PAGE_URL }, sessionId);
  await sleep(2500);
  const result = await send("Runtime.evaluate", { expression: PROBE, awaitPromise: true, returnByValue: true }, sessionId);
  if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails).slice(0, 1000));
  writeFileSync(OUT, JSON.stringify(result.result.value, null, 1));
  console.log("wrote", OUT, "ua:", result.result.value?.navigator?.userAgent);
  try { ws.close(); } catch {}
  try { chrome.kill("SIGKILL"); } catch {}
}

main().catch((error) => { console.error(error); process.exit(1); });
