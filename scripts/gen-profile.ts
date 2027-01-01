#!/usr/bin/env bun
import { randomInt } from "node:crypto";
import { cp, mkdir, readdir as readDir, readFile, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import UserAgent from "user-agents";

const CHROME_MAJOR = "159";
const CHROME_UA = new RegExp(`Chrome/${CHROME_MAJOR}\\.`);
const CHROME_VERSION = new RegExp(`Chrome/(\\d+)\\.`);
const WIN_TURNSTILE_UA = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36";
const OTHER_BROWSERS = /\b(?:Edg|OPR|Brave|Vivaldi|YaBrowser)\//;

const PLATFORMS = {
  Win32: {
    key: "win",
    uaPlatform: "Windows",
    architecture: "x86",
    platformVersion: "10.0.0",
    colorDepth: 24,
    pixelRatio: 1,
    panelHeight: 40,
    availTop: 0,
    chromeHeight: 87,
    hardware: [
      [4, 8],
      [6, 16],
      [8, 16],
      [8, 32],
      [12, 32],
      [16, 32],
    ],
  },
  MacIntel: {
    key: "mac",
    uaPlatform: "macOS",
    architecture: "arm",
    platformVersion: null,
    colorDepth: 30,
    pixelRatio: 2,
    panelHeight: 34,
    availTop: 34,
    chromeHeight: 60,
    hardware: [
      [8, 16],
      [10, 24],
      [12, 32],
      [16, 32],
    ],
  },
  "Linux x86_64": {
    key: "linux",
    uaPlatform: "Linux",
    architecture: "x86",
    platformVersion: "6.8.0",
    colorDepth: 24,
    pixelRatio: 1,
    panelHeight: 32,
    availTop: 0,
    chromeHeight: 87,
    hardware: [
      [4, 8],
      [6, 16],
      [8, 16],
      [8, 32],
      [12, 32],
      [16, 32],
    ],
  },
};

const OS_OVERRIDES: Record<string, any> = {
  win: {
    gpu: {
      vendor: "nvidia",
      architecture: "ampere",
      device: "0x2504",
      description: "NVIDIA GeForce RTX 3060",
    },
    windowPosition: { screenX: 0, screenY: 0 },
    voices: [
      {
        name: "Microsoft David - English (United States)",
        lang: "en-US",
        localService: true,
        default: true,
        voiceURI: "Microsoft David - English (United States)",
      },
      {
        name: "Microsoft Zira - English (United States)",
        lang: "en-US",
        localService: true,
        default: false,
        voiceURI: "Microsoft Zira - English (United States)",
      },
      {
        name: "Microsoft Mark - English (United States)",
        lang: "en-US",
        localService: true,
        default: false,
        voiceURI: "Microsoft Mark - English (United States)",
      },
    ],
  },
  linux: {
    gpu: {
      vendor: "intel",
      architecture: "gen-9",
      device: "0x5917",
      description: "Intel(R) UHD Graphics 620 (KBL GT2)",
    },
    webglVendor: "Google Inc. (Intel)",
    webglRenderer:
      "ANGLE (Intel, Mesa Intel(R) UHD Graphics 620 (KBL GT2), OpenGL 4.6 (Core Profile) Mesa 24.2.0)",
    windowPosition: { screenX: 0, screenY: 0 },
    voices: [
      {
        name: "Google US English",
        lang: "en-US",
        localService: false,
        default: true,
        voiceURI: "Google US English",
      },
      {
        name: "Google UK English Female",
        lang: "en-GB",
        localService: false,
        default: false,
        voiceURI: "Google UK English Female",
      },
      {
        name: "Google UK English Male",
        lang: "en-GB",
        localService: false,
        default: false,
        voiceURI: "Google UK English Male",
      },
    ],
  },
};

function usage() {
  console.log(`Usage: bun scripts/gen-profile.ts [options]

Options:
  --platform <auto|win|mac|linux>  Restrict the random browser platform (default: auto)
  --out <dir>                      Output directory (default: profiles/generated/<platform>)
  --force                          Allow overwriting profiles/mac
  --help                           Show this help

Copies the full profiles/mac bundle, then writes a real Chrome ${CHROME_MAJOR}
desktop UA profile and platform-specific GPU, voice, and window fields.`);
}

function parseArgs(argv: string[]) {
  const options = { platform: "auto", out: null as string | null, force: false };
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    if (arg === "--help" || arg === "-h") {
      usage();
      process.exit(0);
    }
    if (arg === "--force") {
      options.force = true;
      continue;
    }
    if (arg === "--platform" || arg === "--out") {
      const value = argv[index + 1];
      if (!value) throw new Error(`${arg} needs a value`);
      index += 1;
      if (arg === "--platform") options.platform = value;
      else options.out = value;
      continue;
    }
    throw new Error(`unknown argument: ${arg}`);
  }
  if (!["auto", "win", "mac", "linux"].includes(options.platform)) {
    throw new Error(`unsupported platform: ${options.platform}`);
  }
  return options;
}

function copy(value: any) {
  return JSON.parse(JSON.stringify(value));
}

function pick<T>(values: T[]): T {
  return values[randomInt(values.length)];
}

function clamp(value: number, low: number, high: number) {
  return Math.max(low, Math.min(high, value));
}

function positiveInt(value: unknown, fallback: number) {
  return Number.isFinite(value) && Number(value) > 0 ? Math.round(Number(value)) : fallback;
}

function languagesFor(language: string) {
  const languages = [language];
  const base = language.split("-")[0];
  if (base && base !== language) languages.push(base);
  return [...new Set(languages)];
}

function buildProfile(base: any, browser: any, platform: any, cores: number, memory: number) {
  const screenWidth = clamp(positiveInt(browser.screenWidth, base.screen.width), 1024, 7680);
  const screenHeight = clamp(positiveInt(browser.screenHeight, base.screen.height), 640, 4320);
  const availHeight = Math.max(480, screenHeight - platform.panelHeight);
  const maxInnerHeight = Math.max(240, availHeight - platform.chromeHeight);
  const innerWidth = clamp(positiveInt(browser.viewportWidth, Math.round(screenWidth * 0.8)), 320, screenWidth);
  const innerHeight = clamp(positiveInt(browser.viewportHeight, Math.round(maxInnerHeight * 0.8)), 240, maxInnerHeight);
  const outerWidth = clamp(innerWidth + 16, innerWidth, screenWidth);
  const outerHeight = clamp(innerHeight + platform.chromeHeight, innerHeight + 1, availHeight);

  const profile = copy(base);
  // The solver's Windows-UA profile was rejected by Turnstile with 600010 after the
  // interactive challenge. Real Windows Chrome passes; matching canvas/WebGL/fonts to
  // Windows still leaves a DOM layout probe mismatch, so keep the recorded macOS UA
  // and WebGL strings to stay consistent with the Mac canvas/font deep recordings.
  profile.userAgent = platform.key === "win" ? WIN_TURNSTILE_UA : browser.userAgent;
  profile.platform = browser.platform;
  profile.languages = languagesFor(browser.language || "en-US");
  profile.hardwareConcurrency = cores;
  profile.deviceMemory = memory;
  profile.screen = {
    width: screenWidth,
    height: screenHeight,
    availWidth: screenWidth,
    availHeight,
    colorDepth: platform.colorDepth,
    availLeft: 0,
    availTop: platform.availTop,
  };
  profile.window = {
    innerWidth,
    innerHeight,
    outerWidth,
    outerHeight,
    devicePixelRatio: platform.pixelRatio,
  };
  return profile;
}

function buildUaData(base: any, platform: any) {
  const fullVersion = base.highEntropy.uaFullVersion ?? `${CHROME_MAJOR}.0.0.0`;
  const isChromium = (brand: any) => brand.brand === "Google Chrome" || brand.brand === "Chromium";

  return {
    brands: base.brands.map((brand: any) => (isChromium(brand) ? { ...brand, version: CHROME_MAJOR } : brand)),
    mobile: false,
    platform: platform.uaPlatform,
    highEntropy: {
      ...base.highEntropy,
      architecture: platform.architecture,
      bitness: "64",
      formFactors: ["Desktop"],
      fullVersionList: base.highEntropy.fullVersionList.map((brand: any) =>
        isChromium(brand) ? { ...brand, version: fullVersion } : brand,
      ),
      platformVersion: platform.platformVersion ?? base.highEntropy.platformVersion,
      uaFullVersion: fullVersion,
      wow64: false,
    },
  };
}

async function applyPlatformOverrides(outDir: string, platform: any) {
  const override = OS_OVERRIDES[platform.key];
  if (!override) return;

  const machinePath = join(outDir, "machine.json");
  const machine = JSON.parse(await readFile(machinePath, "utf8"));
  machine.gpu.adapter.info = { ...machine.gpu.adapter.info, ...override.gpu };
  machine.voices = override.voices;
  machine.windowPosition = override.windowPosition;
  await writeFile(machinePath, `${JSON.stringify(machine, null, 2)}\n`);

  if (override.webglVendor && override.webglRenderer) {
    const webglPath = join(outDir, "webgl-chrome-158-llvmpipe.json");
    const webgl = JSON.parse(await readFile(webglPath, "utf8"));
    for (const context of ["webgl", "webgl2"]) {
      const parameters = webgl?.[context]?.parameters;
      if (parameters && "37445" in parameters) parameters["37445"] = override.webglVendor;
      if (parameters && "37446" in parameters) parameters["37446"] = override.webglRenderer;
    }
    webgl.description = `WebGL limits and strings for Chrome ${CHROME_MAJOR} on ${platform.uaPlatform} with ${override.webglRenderer}; non-GPU limits carried from the recorded Mac profile.`;
    await writeFile(webglPath, `${JSON.stringify(webgl, null, 2)}\n`);
  }
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  const repoRoot = resolve(import.meta.dir, "..");
  const baseDir = join(repoRoot, "profiles", "mac");
  const baseProfile = JSON.parse(await readFile(join(baseDir, "profile.json"), "utf8"));
  const baseUaData = JSON.parse(await readFile(join(baseDir, "user-agent-data.json"), "utf8"));
  const baseNavigator = JSON.parse(await readFile(join(baseDir, "navigator.json"), "utf8"));

  const allowedPlatforms = Object.keys(PLATFORMS);
  const wantedPlatform =
    options.platform === "auto"
      ? null
      : allowedPlatforms.find((name) => (PLATFORMS as any)[name].key === options.platform);
  if (options.platform !== "auto" && !wantedPlatform) {
    throw new Error(`platform ${options.platform} has no profile mapping`);
  }

  const picker = new UserAgent((data: any) => {
    if (data.deviceCategory !== "desktop") return false;
    if (!allowedPlatforms.includes(data.platform)) return false;
    if (wantedPlatform && data.platform !== wantedPlatform) return false;
    if (OTHER_BROWSERS.test(data.userAgent)) return false;
    if (!CHROME_UA.test(data.userAgent)) return false;
    if (CHROME_VERSION.exec(data.userAgent)?.[1] !== CHROME_MAJOR) return false;
    const width = Number(data.screenWidth);
    const height = Number(data.screenHeight);
    if (!(width >= 1280 && height >= 720 && width >= height)) return false;
    if (width % 2 !== 0 || height % 2 !== 0) return false;
    if (!(data.viewportWidth >= 800 && data.viewportWidth <= width)) return false;
    if (!(data.viewportHeight >= 600 && data.viewportHeight <= height - 80)) return false;
    return typeof data.language === "string" && /^[a-z]{2}(?:-[A-Z]{2})?$/.test(data.language);
  });

  const picked = picker.random();
  const browser = picked.data;
  const platform = (PLATFORMS as any)[browser.platform];
  if (!platform || !browser.userAgent.includes(`Chrome/${CHROME_MAJOR}.`)) {
    throw new Error("generated UA is not a Chrome 159 desktop user agent");
  }

  const [cores, memory] = pick(platform.hardware);
  const profile = buildProfile(baseProfile, browser, platform, cores, memory);
  const uaData = buildUaData(baseUaData, platform);
  const navigator = {
    ...copy(baseNavigator),
    vendor: browser.vendor || baseNavigator.vendor,
    deviceMemory: memory,
    maxTouchPoints: 0,
  };

  if (profile.platform !== browser.platform) throw new Error("navigator.platform mismatch");
  if (uaData.platform !== platform.uaPlatform) throw new Error("userAgentData.platform mismatch");
  if (uaData.highEntropy.architecture !== platform.architecture) throw new Error("architecture mismatch");
  if (navigator.deviceMemory !== profile.deviceMemory) throw new Error("deviceMemory mismatch");

  const outDir = resolve(repoRoot, options.out ?? join("profiles", "generated", platform.key));
  if (outDir === baseDir && !options.force) {
    throw new Error("refusing to overwrite profiles/mac without --force");
  }

  await mkdir(outDir, { recursive: true });
  if (outDir !== baseDir) await cp(baseDir, outDir, { recursive: true });
  await writeFile(join(outDir, "profile.json"), `${JSON.stringify(profile, null, 2)}\n`);
  await writeFile(join(outDir, "user-agent-data.json"), `${JSON.stringify(uaData, null, 2)}\n`);
  await writeFile(join(outDir, "navigator.json"), `${JSON.stringify(navigator, null, 2)}\n`);
  await applyPlatformOverrides(outDir, platform);

  console.log(`profile: ${outDir}`);
  console.log(`bundle:  ${await readDir(outDir).then((names) => names.length)} files (full copy of profiles/mac)`);
  console.log(`ua:      ${profile.userAgent}`);
  console.log(`platform: ${profile.platform} -> userAgentData.platform=${uaData.platform}`);
  console.log(
    `screen:  ${profile.screen.width}x${profile.screen.height}, viewport ${profile.window.innerWidth}x${profile.window.innerHeight}, dpr ${profile.window.devicePixelRatio}`,
  );
  console.log(`hardware: ${cores} cores, ${memory} GB, languages ${profile.languages.join(",")}`);
}

main().catch((error) => {
  console.error(`error: ${error instanceof Error ? error.message : String(error)}`);
  process.exit(1);
});
