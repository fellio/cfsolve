#!/usr/bin/env node
import { spawn } from "node:child_process";
import { existsSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const OUT = process.argv[2] ?? "cand-probe.json";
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
const port = 9500 + Math.floor(Math.random() * 300);
const chrome = spawn(chromePath(), [
  "--headless=new",
  `--remote-debugging-port=${port}`,
  `--user-data-dir=${join(tmpdir(), `cand-probe-${Date.now()}`)}`,
  "--no-first-run", "--no-default-browser-check", "--disable-background-networking", "--window-size=1028,768", "--lang=en-US", "about:blank",
], { stdio: "ignore" });
const cleanup = () => { try { chrome.kill("SIGKILL"); } catch {} };
process.on("exit", cleanup);
async function getJson(path) { for (let i = 0; i < 80; i += 1) { try { const r = await fetch(`http://127.0.0.1:${port}${path}`); return await r.json(); } catch { await sleep(200); } } throw new Error("chrome not ready"); }
const list = await getJson("/json/list");
const page = list.find((t) => t.type === "page");
const ws = new WebSocket(page.webSocketDebuggerUrl);
let id = 0; const pending = new Map();
function send(method, params = {}) { return new Promise((resolve, reject) => { const i = ++id; pending.set(i, { resolve, reject }); ws.send(JSON.stringify({ id: i, method, params })); }); }
ws.onmessage = (ev) => { const m = JSON.parse(ev.data); if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); if (m.error) p.reject(new Error(JSON.stringify(m.error))); else p.resolve(m.result ?? {}); } };
await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
await send("Runtime.enable");
const expr = `(() => {
  const blocks = [[128,16],[1536,16],[1648,16],[1744,16],[1952,16],[2064,16]];
  const cps = [];
  for (const [start, len] of blocks) for (let i = 0; i < len; i += 1) cps.push(start + i);
  const fonts = ["sans-serif","serif","monospace","Arial","Segoe UI","Tahoma","Times New Roman","Courier New","Verdana","Georgia","Trebuchet MS","Impact","Segoe UI Emoji","Segoe Fluent Icons","Nirmala UI","Leelawadee UI","HoloLens MDL2 Assets","Bahnschrift","Aldhabi","Gadugi","Myanmar Text","Javanese Text","Ink Free","Cambria Math","Lucida Console","Apple Symbols","Skia","Geneva","Luminari","PingFang HK Light","Galvji","InaiMathi Bold","Arimo","Ubuntu","Ubuntu Sans","Ubuntu Sans Mono","Cousine","Tinos","DejaVu Sans","Liberation Sans","Cantarell","Adwaita Sans","Adwaita Mono","Droid Sans Mono","Cutive Mono","Dancing Script","MS Outlook","ZWAdobeF","Liberation Mono","OpenSymbol","Source Code Pro","FreeMono","FreeSans","FreeSerif","IPAGothic","KacstOne","Loma","Unifont","WenQuanYi Zen Hei","Noto Color Emoji","Noto Sans","Noto Serif","Noto Sans Mono","Jomolhari","Caladea","Carlito","Helvetica"];
  const canvas = document.createElement("canvas");
  const ctx = canvas.getContext("2d");
  const tofu = ctx.measureText;
  const result = { ua: navigator.userAgent, platform: navigator.platform, uad: navigator.userAgentData ? navigator.userAgentData.platform : null, fonts: {}, check: {}, svg: {} };
  const metricsOf = (m) => [m.width, m.actualBoundingBoxLeft, m.actualBoundingBoxRight, m.actualBoundingBoxAscent, m.actualBoundingBoxDescent];
  for (const font of fonts) {
    ctx.font = "16px " + (font.includes(" ") ? '"' + font + '"' : font);
    const tofuW = ctx.measureText("\\u{10FFFF}").width;
    const tofuMetrics = metricsOf(ctx.measureText("\\u{10FFFF}"));
    const row = { tofu: tofuW, tofuMetrics, w: {}, m: {} };
    for (const cp of cps) {
      const ch = String.fromCharCode(cp);
      const m = ctx.measureText(ch);
      row.w[cp] = m.width;
      row.m[cp] = metricsOf(m);
    }
    result.fonts[font] = row;
  }
  for (const font of fonts) {
    const spec = "16px " + (font.includes(" ") ? '"' + font + '"' : font);
    const row = {};
    for (const cp of cps) {
      try { row[cp] = document.fonts.check(spec, String.fromCharCode(cp)); } catch (e) { row[cp] = "ERR:" + e.message; }
    }
    result.check[font] = row;
  }
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("width", "500"); svg.setAttribute("height", "100");
  document.body.appendChild(svg);
  for (const font of ["16px sans-serif","16px serif","16px monospace","16px Arial","16px \\"Segoe UI\\"","16px Tahoma"]) {
    const row = {};
    for (const cp of cps) {
      const t = document.createElementNS("http://www.w3.org/2000/svg", "text");
      t.setAttribute("font", font);
      t.setAttribute("x", "10"); t.setAttribute("y", "50");
      t.textContent = String.fromCharCode(cp);
      svg.appendChild(t);
      try { const len = t.getComputedTextLength(); const ext = t.getExtentOfChar(0); const box = t.getBBox(); row[cp] = { len, ext: [ext.x, ext.y, ext.width, ext.height], box: [box.x, box.y, box.width, box.height] }; } catch (e) { row[cp] = { err: e.message }; }
      svg.removeChild(t);
    }
    result.svg[font] = row;
  }
  return JSON.stringify(result);
})()`;
const res = await send("Runtime.evaluate", { expression: expr, returnByValue: true, awaitPromise: true });
if (res.exceptionDetails) { console.error("eval error", JSON.stringify(res.exceptionDetails).slice(0, 1000)); process.exit(1); }
const data = res.result.value;
writeFileSync(OUT, data);
console.log("wrote", OUT, "bytes", data.length);
ws.close(); chrome.kill(); process.exit(0);
