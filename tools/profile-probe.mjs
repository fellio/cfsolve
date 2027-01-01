#!/usr/bin/env node
// Records a full machine profile (fonts, canvas text, WebGL, WebRTC, machine constants) from a real Chrome.
//
// Usage: node tools/profile-probe.mjs <outfile.json> [--headed]
//
// Reads the input lists (glyph set, face keys, optical sizes, canvas text keys, WebGL parameter
// names, computed-style property names) from profiles/mac so the output lines up with the files
// the solver loads, then evaluates one probe in Chrome over raw CDP and writes a single JSON
// document with the recorded values.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const OUT = process.argv[2] ?? "profile-probe.json";
const HEADED = process.argv.includes("--headed") || process.env.HEADED === "1";
mkdirSync(dirname(OUT), { recursive: true });
const sleep = (ms) => new Promise((resolvePromise) => setTimeout(resolvePromise, ms));

const REPO = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const readProfile = (name) => JSON.parse(readFileSync(join(REPO, "profiles", "mac", name), "utf8"));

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

const fontsProfile = readProfile("fonts-chrome-159.json");
const canvasProfile = readProfile("canvas-chrome-158-linux.json");
const webglProfile = readProfile("webgl-chrome-158-llvmpipe.json");
const computedProfile = readProfile("computed-style-chrome-158.json");

const faceKeys = Object.keys(fontsProfile.faces);
const glyphs = [...new Set(Object.values(fontsProfile.faces).flatMap((face) => Object.keys(face.glyphs)))].sort().join("");
const opticalSizes = [...new Set(Object.values(fontsProfile.optical).flatMap((face) => Object.keys(face.advances)))].sort((a, b) => Number(a) - Number(b));
const canvasTextKeys = Object.keys(canvasProfile.text);
const webglParams = {
  webgl: Object.keys(webglProfile.webgl.parameters),
  webgl2: Object.keys(webglProfile.webgl2.parameters),
};
const computedNames = computedProfile.values.map((entry) => entry[0]);

const shapeProfile = JSON.parse(readFileSync(join(REPO, "profiles", "mac", "shape-chrome-159.json"), "utf8"));
const globalNames = shapeProfile.page.globals.map((entry) => entry[0]);
const inputs = { faceKeys, glyphs, opticalSizes, canvasTextKeys, webglParams, computedNames, globalNames };

const PROBE = String.raw`(async () => {
  const INPUTS = ${JSON.stringify(inputs)};
  const out = {};
  const canvas = document.createElement("canvas");
  const ctx = canvas.getContext("2d");
  const GENERIC = new Set(["sans-serif", "serif", "monospace", "system-ui"]);
  const familyText = (family) => (GENERIC.has(family) ? family : '"' + family + '"');
  const fontOf = (style, family, size) => (style === "bold" ? "bold " : style === "italic" ? "italic " : "") + size + "px " + familyText(family);
  const measure = (font, text) => { ctx.font = font; return ctx.measureText(text); };
  const round = (value) => Math.round(value);
  const round5 = (value) => Math.round(value * 1e5) / 1e5;

  const faceList = INPUTS.faceKeys.map((key) => {
    const words = key.split(" ");
    const style = words[0];
    return { key, style, family: words.slice(1).join(" ") };
  });
  const glyphChars = [...INPUTS.glyphs];

  out.faces = {};
  for (const face of faceList) {
    const font = fontOf(face.style, face.family, 2048);
    ctx.font = font;
    const metrics = ctx.measureText("0");
    const recordedGlyphs = {};
    const advances = {};
    for (const ch of glyphChars) {
      const m = ctx.measureText(ch);
      recordedGlyphs[ch] = [m.width, m.actualBoundingBoxLeft, m.actualBoundingBoxRight, m.actualBoundingBoxAscent, m.actualBoundingBoxDescent];
      advances[ch] = m.width;
    }
    const kerning = {};
    for (const left of glyphChars) {
      for (const right of glyphChars) {
        const kern = round(ctx.measureText(left + right).width - advances[left] - advances[right]);
        if (kern !== 0) (kerning[left] ??= {})[right] = kern;
      }
    }
    out.faces[face.key] = { ascent: metrics.fontBoundingBoxAscent, descent: metrics.fontBoundingBoxDescent, glyphs: recordedGlyphs, kerning };
  }

  const opticalChars = [];
  for (let code = 0x20; code <= 0x7e; code += 1) opticalChars.push(String.fromCharCode(code));
  out.optical = {};
  for (const style of ["normal", "bold", "italic"]) {
    const advances = {};
    for (const size of INPUTS.opticalSizes) {
      ctx.font = fontOf(style, "system-ui", Number(size));
      advances[size] = opticalChars.map((ch) => ctx.measureText(ch).width);
    }
    ctx.font = fontOf(style, "system-ui", 16);
    const base = {};
    for (const ch of opticalChars) base[ch] = ctx.measureText(ch).width;
    const kerning = {};
    for (const left of opticalChars) {
      for (const right of opticalChars) {
        const kern = round5(ctx.measureText(left + right).width - base[left] - base[right]);
        if (kern !== 0) (kerning[left] ??= {})[right] = kern;
      }
    }
    out.optical[style] = { advances, kerning };
  }

  const outlineFace = (style) => {
    ctx.font = fontOf(style, "Times New Roman", 2048);
    const metrics = ctx.measureText("0");
    const advances = {};
    const widths = {};
    for (const ch of opticalChars) {
      const width = ctx.measureText(ch).width;
      widths[ch] = width;
      advances[ch] = round(width);
    }
    const kerning = {};
    for (const left of opticalChars) {
      for (const right of opticalChars) {
        const kern = round(ctx.measureText(left + right).width - widths[left] - widths[right]);
        if (kern !== 0) (kerning[left] ??= {})[right] = kern;
      }
    }
    return { unitsPerEm: 2048, ascent: metrics.fontBoundingBoxAscent, descent: metrics.fontBoundingBoxDescent, advances, kerning };
  };
  out.fontMetrics = {
    outline: { family: "Times New Roman", regular: outlineFace("normal"), italic: outlineFace("italic") },
    emoji: { family: "Times New Roman", strikeSize: 109, strikeAdvance: 109 },
  };

  out.canvasText = {};
  for (const key of INPUTS.canvasTextKeys) {
    const index = key.indexOf("|");
    const font = key.slice(0, index);
    const text = key.slice(index + 1);
    const m = measure(font, text);
    out.canvasText[key] = [m.width, m.actualBoundingBoxLeft, m.actualBoundingBoxRight, m.actualBoundingBoxAscent, m.actualBoundingBoxDescent, m.fontBoundingBoxAscent, m.fontBoundingBoxDescent, m.emHeightAscent ?? null, m.emHeightDescent ?? null, m.hangingBaseline, m.alphabeticBaseline, m.ideographicBaseline];
  }

  const strikeProbe = (font) => {
    const m = measure(font, "😀");
    return { font, width: m.width, left: m.actualBoundingBoxLeft, right: m.actualBoundingBoxRight, ascent: m.actualBoundingBoxAscent, descent: m.actualBoundingBoxDescent, fontAscent: m.fontBoundingBoxAscent, fontDescent: m.fontBoundingBoxDescent };
  };
  out.emojiStrikeProbes = [strikeProbe('109px "Apple Color Emoji"'), strikeProbe('109px "Segoe UI Emoji"'), strikeProbe("109px system-ui"), strikeProbe('109px "Noto Color Emoji"')];

  const meanColor = (glyph) => {
    const c = document.createElement("canvas");
    c.width = 64; c.height = 64;
    const g = c.getContext("2d");
    g.font = '64px "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif';
    g.fillText(glyph, 0, 57);
    const data = g.getImageData(0, 0, 64, 64).data;
    let r = 0, gr = 0, b = 0, weight = 0;
    for (let i = 0; i < data.length; i += 4) {
      const alpha = data[i + 3];
      if (alpha === 0) continue;
      r += data[i] * alpha; gr += data[i + 1] * alpha; b += data[i + 2] * alpha; weight += alpha;
    }
    return weight ? [Math.round(r / weight), Math.round(gr / weight), Math.round(b / weight)] : [0, 0, 0];
  };
  out.emojiColors = { face: meanColor("😀"), flag: meanColor("🇺🇸") };
  out.emojiStrike = { ascent: measure('109px "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif', "😀").actualBoundingBoxAscent, descent: measure('109px "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif', "😀").actualBoundingBoxDescent };

  const audio = new AudioContext();
  out.audioContext = { sampleRate: audio.sampleRate, baseLatency: audio.baseLatency, outputLatency: audio.outputLatency, maxChannelCount: audio.destination.maxChannelCount, channelCount: audio.destination.channelCount };
  await audio.close().catch(() => {});

  out.mediaFeatures = {};
  for (const query of ["(prefers-color-scheme: dark)", "(prefers-color-scheme: light)", "(color-gamut: p3)", "(color-gamut: srgb)", "(dynamic-range: high)", "(dynamic-range: standard)", "(prefers-reduced-motion: reduce)", "(pointer: fine)", "(hover: hover)"]) out.mediaFeatures[query] = matchMedia(query).matches;

  const codecs = ['video/mp4; codecs="avc1.42E01E"', 'video/mp4; codecs="avc1.4D401E"', 'video/mp4; codecs="avc1.64001E"', 'video/mp4; codecs="hev1.1.6.L93.B0"', 'video/mp4; codecs="hvc1.1.6.L93.B0"', 'video/mp4; codecs="av01.0.01M.08"', 'video/mp4; codecs="vp09.00.10.08"', 'video/webm; codecs="vp09.00.10.08"', 'video/webm; codecs="av01.0.01M.08"'];
  const video = document.createElement("video");
  out.canPlayType = {};
  for (const codec of codecs) out.canPlayType["video|" + codec] = video.canPlayType(codec);
  out.mediaSourceTypes = {};
  if (window.MediaSource) for (const codec of codecs) out.mediaSourceTypes[codec] = MediaSource.isTypeSupported(codec);
  out.decodingInfo = {};
  if (navigator.mediaCapabilities) {
    for (const codec of codecs) {
      const config = { type: "file", video: { contentType: codec, width: 1920, height: 1080, bitrate: 2646242, framerate: "25" } };
      const key = JSON.stringify(config);
      try { out.decodingInfo[key] = await navigator.mediaCapabilities.decodingInfo(config); } catch (error) { out.decodingInfo[key] = String(error); }
    }
  }

  out.voices = (speechSynthesis.getVoices() || []).map((voice) => ({ name: voice.name, lang: voice.lang, localService: voice.localService, default: voice.default, voiceURI: voice.voiceURI }));
  try { out.keyboard = navigator.keyboard?.getLayoutMap ? [...(await navigator.keyboard.getLayoutMap()).entries()] : null; } catch { out.keyboard = null; }
  out.plugins = [...navigator.plugins].map((plugin) => ({ name: plugin.name, filename: plugin.filename, description: plugin.description }));
  out.mimeTypes = [...navigator.mimeTypes].map((type) => ({ type: type.type, suffixes: type.suffixes, description: type.description }));
  out.memory = performance.memory ? { jsHeapSizeLimit: performance.memory.jsHeapSizeLimit } : null;
  try { out.storage = await navigator.storage?.estimate?.(); } catch { out.storage = null; }
  try { out.battery = await (await navigator.getBattery()).then((battery) => ({ charging: battery.charging, chargingTime: battery.chargingTime, dischargingTime: battery.dischargingTime === Infinity ? "Infinity" : battery.dischargingTime, level: battery.level })); } catch { out.battery = null; }
  try { const permission = await navigator.permissions.query({ name: "midi" }); out.permissionStates = { midi: permission.state }; } catch { out.permissionStates = null; }
  try { out.mediaDevices = (await navigator.mediaDevices.enumerateDevices()).map((device) => ({ kind: device.kind, label: device.label, deviceId: device.deviceId, groupId: device.groupId })); } catch { out.mediaDevices = null; }
  if (navigator.connection) out.connection = { downlink: navigator.connection.downlink, effectiveType: navigator.connection.effectiveType, rtt: navigator.connection.rtt, saveData: navigator.connection.saveData };
  out.math = { sinh: { "3.141592653589793": Math.sinh(3.141592653589793), "1.4142135623730951": Math.sinh(1.4142135623730951) }, tanh: { "0.7": Math.tanh(0.7), "0.8": Math.tanh(0.8) }, sin: { "2.5": Math.sin(2.5), "0.7941248096574199": Math.sin(0.7941248096574199) } };
  out.timeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  out.summarizerAvailability = "unavailable";
  try { if (window.Summarizer) out.summarizerAvailability = await Summarizer.availability(); } catch {}
  out.windowPosition = { screenX, screenY };

  const parseParameter = (value) => {
    if (value === null || value === undefined) return null;
    if (typeof value === "number" || typeof value === "boolean" || typeof value === "string") return value;
    if (value instanceof Float32Array) return { float32: Array.from(value) };
    if (value instanceof Int32Array) return { int32: Array.from(value) };
    if (value instanceof Uint32Array) return { uint32: Array.from(value) };
    if (typeof value.length === "number") return { int32: Array.from(value) };
    return String(value);
  };
  const recordContext = (name) => {
    const glCanvas = document.createElement("canvas");
    const gl = glCanvas.getContext(name);
    if (!gl) return null;
    const dbg = gl.getExtension("WEBGL_debug_renderer_info");
    const extensions = gl.getSupportedExtensions() || [];
    const parameters = {};
    for (const key of INPUTS.webglParams[name]) parameters[key] = parseParameter(gl.getParameter(Number(key)));
    const precision = {};
    for (const shader of [35632, 35633]) {
      precision[String(shader)] = {};
      for (const type of [36336, 36337, 36338, 36339, 36340, 36341]) {
        const format = gl.getShaderPrecisionFormat(shader, type);
        precision[String(shader)][String(type)] = format ? [format.rangeMin, format.rangeMax, format.precision] : null;
      }
    }
    const extensionParameters = {};
    const anisotropic = gl.getExtension("EXT_texture_filter_anisotropic");
    if (anisotropic) extensionParameters.EXT_texture_filter_anisotropic = { 34047: gl.getParameter(anisotropic.MAX_TEXTURE_MAX_ANISOTROPY_EXT) };
    const derivatives = gl.getExtension("OES_standard_derivatives");
    if (derivatives) extensionParameters.OES_standard_derivatives = { 35723: gl.getParameter(derivatives.FRAGMENT_SHADER_DERIVATIVE_HINT_OES) };
    const timer = gl.getExtension("EXT_disjoint_timer_query");
    if (timer) extensionParameters.EXT_disjoint_timer_query = { 36795: gl.getParameter(timer.GPU_DISJOINT_EXT) };
    const debug = gl.getExtension("WEBGL_debug_renderer_info");
    if (debug) extensionParameters.WEBGL_debug_renderer_info = { 37445: gl.getParameter(debug.UNMASKED_VENDOR_WEBGL), 37446: gl.getParameter(debug.UNMASKED_RENDERER_WEBGL) };
    if (name === "webgl2") {
      const clip = gl.getExtension("WEBGL_clip_cull_distance");
      if (clip) extensionParameters.WEBGL_clip_cull_distance = { 33529: gl.getParameter(clip.MAX_CLIP_DISTANCES_WEBGL), 33530: gl.getParameter(clip.MAX_CULL_DISTANCES_WEBGL) };
      const pixel = gl.getExtension("WEBGL_shader_pixel_local_storage");
      if (pixel) extensionParameters.WEBGL_shader_pixel_local_storage = { 38625: gl.getParameter(pixel.MAX_PIXEL_LOCAL_STORAGE_PLANES_WEBGL) };
    }
    const attributes = gl.getContextAttributes() || {};
    const extraExtensionConstants = {};
    for (const extName of ["EXT_disjoint_timer_query", "EXT_disjoint_timer_query_webgl2"]) {
      const ext = gl.getExtension(extName);
      if (!ext) continue;
      const constants = {};
      for (const key of Object.keys(ext).concat(Object.getOwnPropertyNames(Object.getPrototypeOf(ext) || {}))) {}
      for (const constant of ["QUERY_COUNTER_BITS_EXT", "CURRENT_QUERY_EXT", "QUERY_RESULT_EXT", "QUERY_RESULT_AVAILABLE_EXT", "TIME_ELAPSED_EXT", "TIMESTAMP_EXT", "GPU_DISJOINT_EXT"]) {
        if (constant in ext) constants[constant] = ext[constant];
      }
      extraExtensionConstants[extName] = constants;
    }
    const result = { version: gl.getParameter(gl.VERSION), shadingLanguageVersion: gl.getParameter(gl.SHADING_LANGUAGE_VERSION), extensions, parameters, extensionParameters, precision, powerPreference: attributes.powerPreference };
    if (name === "webgl2") {
      const renderbufferSamples = {};
      for (const format of [32849, 32854, 32855, 32856, 32857, 33189, 33190, 33321, 33323, 33325, 33326, 33327, 33328, 33329, 33330, 33331, 33332, 33333, 33334, 33335, 33336, 33337, 33338, 33339, 33340, 34836, 34842, 35056, 35898, 35901, 35905, 35907, 36012, 36013, 36168, 36194, 36208, 36209, 36214, 36215, 36220, 36221, 36226, 36227, 36232, 36233, 36238, 36239, 36756, 36757, 36758, 36759, 36975]) {
        try { const samples = gl.getInternalformatParameter(gl.RENDERBUFFER, format, gl.SAMPLES); renderbufferSamples[String(format)] = samples && samples.length ? Array.from(samples) : null; } catch { renderbufferSamples[String(format)] = null; }
      }
      result.renderbufferSamples = renderbufferSamples;
    }
    const astc = gl.getExtension("WEBGL_compressed_texture_astc");
    result.astcProfiles = astc ? astc.getSupportedProfiles() : null;
    result.extraExtensionConstants = extraExtensionConstants;
    return result;
  };
  out.webgl1 = recordContext("webgl");
  out.webgl2 = recordContext("webgl2");

  try {
    const pc = new RTCPeerConnection();
    pc.addTransceiver("audio", { direction: "recvonly" });
    pc.addTransceiver("video", { direction: "recvonly" });
    pc.createDataChannel("x");
    const offer = await pc.createOffer();
    const lines = offer.sdp.split(/\r?\n/).filter((line) => line.length > 0 && !line.startsWith("a=candidate:"));
    const sections = { session: [], audio: [], video: [], application: [] };
    let current = "session";
    for (const line of lines) {
      if (line.startsWith("m=audio ")) current = "audio";
      else if (line.startsWith("m=video ")) current = "video";
      else if (line.startsWith("m=application ")) current = "application";
      sections[current].push(line);
    }
    const normalize = (line) => line
      .replace(/^o=- \d+ 2 /, "o=- {session} 2 ")
      .replace(/^a=group:BUNDLE .*$/, "a=group:BUNDLE {mids}")
      .replace(/^a=ice-ufrag:.*$/, "a=ice-ufrag:{ufrag}")
      .replace(/^a=ice-pwd:.*$/, "a=ice-pwd:{password}")
      .replace(/^a=fingerprint:sha-256 .*$/, "a=fingerprint:sha-256 {fingerprint}")
      .replace(/^a=mid:.*$/, "a=mid:{mid}");
    const codecsFromSdp = (kind) => {
      const lines = sections[kind];
      const header = lines.find((line) => line.startsWith("m=")) ?? "";
      const payloads = header.split(" ").slice(3);
      const rtpmap = {};
      const fmtp = {};
      for (const line of lines) {
        const map = /^a=rtpmap:(\d+) ([^/]+)\/(\d+)(?:\/(\d+))?$/.exec(line);
        if (map) rtpmap[map[1]] = { name: map[2], clockRate: Number(map[3]), channels: map[4] ? Number(map[4]) : undefined };
        const param = /^a=fmtp:(\d+) (.*)$/.exec(line);
        if (param) fmtp[param[1]] = param[2];
      }
      return payloads.filter((payload) => rtpmap[payload]).map((payload) => {
        const entry = rtpmap[payload];
        const item = { clockRate: entry.clockRate, mimeType: kind + "/" + entry.name };
        if (entry.channels !== undefined) item.channels = entry.channels;
        if (fmtp[payload]) item.sdpFmtpLine = fmtp[payload];
        return item;
      });
    };
    const codecsFromCapabilities = (kind) => (RTCRtpReceiver.getCapabilities(kind)?.codecs ?? []).map((codec) => {
      const item = { clockRate: codec.clockRate, mimeType: codec.mimeType };
      if (codec.channels !== undefined) item.channels = codec.channels;
      if (codec.sdpFmtpLine) item.sdpFmtpLine = codec.sdpFmtpLine;
      return item;
    });
    out.webrtc = {
      audioCodecs: codecsFromCapabilities("audio"),
      videoCodecs: codecsFromCapabilities("video"),
      audioCodecsSdp: codecsFromSdp("audio"),
      videoCodecsSdp: codecsFromSdp("video"),
      audioHeaderExtensions: (RTCRtpReceiver.getCapabilities("audio")?.headerExtensions ?? []).map((extension) => extension.uri),
      videoHeaderExtensions: (RTCRtpReceiver.getCapabilities("video")?.headerExtensions ?? []).map((extension) => extension.uri),
      offer: Object.fromEntries(Object.entries(sections).map(([key, list]) => [key, list.map(normalize)])),
    };
    pc.close();
  } catch (error) {
    out.webrtcError = String(error);
  }

  out.missingGlobals = INPUTS.globalNames.filter((name) => typeof globalThis[name] === "undefined");

  out.computed = {};
  const frame = document.createElement("iframe");
  frame.style.width = "0"; frame.style.height = "0";
  document.body.appendChild(frame);
  const probeElement = frame.contentDocument.body;
  const style = getComputedStyle(probeElement);
  for (const name of INPUTS.computedNames) out.computed[name] = style[name] ?? "";
  frame.remove();
  out.computedProperties = INPUTS.computedNames;

  out.uaData = null;
  if (navigator.userAgentData) {
    const high = await navigator.userAgentData.getHighEntropyValues(["architecture", "bitness", "formFactors", "fullVersionList", "model", "platformVersion", "uaFullVersion", "wow64"]);
    out.uaData = { brands: navigator.userAgentData.brands, mobile: navigator.userAgentData.mobile, platform: navigator.userAgentData.platform, highEntropy: high };
  }
  out.identity = {
    userAgent: navigator.userAgent,
    platform: navigator.platform,
    language: navigator.language,
    languages: [...navigator.languages],
    hardwareConcurrency: navigator.hardwareConcurrency,
    deviceMemory: navigator.deviceMemory,
    screen: { width: screen.width, height: screen.height, availWidth: screen.availWidth, availHeight: screen.availHeight, availLeft: screen.availLeft, availTop: screen.availTop, colorDepth: screen.colorDepth },
    window: { innerWidth, innerHeight, outerWidth, outerHeight, devicePixelRatio },
  };
  return out;
})()`;

async function main() {
  const port = 9333 + Math.floor(Math.random() * 500);
  const flags = [
    `--remote-debugging-port=${port}`,
    `--user-data-dir=${join(tmpdir(), `profile-probe-${Date.now()}`)}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-blink-features=AutomationControlled",
    "--window-size=1331,939",
    "--lang=en-US",
  ];
  if (!HEADED) flags.unshift("--headless=new");
  flags.push("about:blank");
  const chrome = spawn(chromePath(), flags, { stdio: "ignore" });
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
  await new Promise((resolvePromise, reject) => { ws.addEventListener("open", resolvePromise); ws.addEventListener("error", reject); });
  let next = 1;
  const pending = new Map();
  ws.addEventListener("message", (event) => {
    const message = JSON.parse(event.data);
    if (message.id && pending.has(message.id)) {
      const entry = pending.get(message.id); pending.delete(message.id);
      if (message.error) entry.reject(new Error(JSON.stringify(message.error))); else entry.resolve(message.result ?? {});
    }
  });
  const send = (method, params = {}, session) => new Promise((resolvePromise, reject) => {
    const id = next++;
    pending.set(id, { resolve: resolvePromise, reject });
    ws.send(JSON.stringify(session ? { id, method, params, sessionId: session } : { id, method, params }));
  });
  const targets = await send("Target.getTargets");
  const page = targets.targetInfos.find((target) => target.type === "page");
  const { sessionId } = await send("Target.attachToTarget", { targetId: page.targetId, flatten: true });
  await send("Page.enable", {}, sessionId);
  await send("Runtime.enable", {}, sessionId);
  await send("Page.navigate", { url: "https://example.com/" }, sessionId);
  await sleep(2500);
  const result = await send("Runtime.evaluate", { expression: PROBE, awaitPromise: true, returnByValue: true }, sessionId);
  if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails).slice(0, 2000));
  writeFileSync(OUT, JSON.stringify(result.result.value, null, 1));
  console.log("wrote", OUT, "ua:", result.result.value?.identity?.userAgent);
  try { ws.close(); } catch {}
  try { chrome.kill("SIGKILL"); } catch {}
}

main().catch((error) => { console.error(error); process.exit(1); });
