#!/usr/bin/env python3
"""Build a machine profile directory from a tools/profile-probe.mjs recording.

Usage: tools/profile-apply.py <probe.json> <outdir> [--base profiles/mac] [--timezone America/New_York]

Copies the base bundle (default profiles/mac) for the Chrome-version shapes that do not
depend on the OS, then replaces every recorded, OS-dependent file with the values measured
by tools/profile-probe.mjs on the target machine.
"""
import argparse
import hashlib
import json
import os
import shutil

parser = argparse.ArgumentParser()
parser.add_argument("probe")
parser.add_argument("outdir")
parser.add_argument("--base", default="profiles/mac")
parser.add_argument("--timezone", default="America/New_York")
parser.add_argument("--ua-version", default=None)
parser.add_argument("--screen", default="1920x1080")
parser.add_argument("--cores", type=int, default=None)
parser.add_argument("--memory", type=int, default=None)
parser.add_argument("--voices", default=None)
parser.add_argument("--cpu-performance", type=int, default=2)
parser.add_argument("--drop-gpu", action="store_true")
args = parser.parse_args()

probe = json.load(open(args.probe))
base = args.base
out = args.outdir
if os.path.exists(out):
    shutil.rmtree(out)
shutil.copytree(base, out)


def load(name):
    return json.load(open(os.path.join(base, name)))


def save(name, value):
    with open(os.path.join(out, name), "w") as handle:
        json.dump(value, handle, indent=1, ensure_ascii=False)
        handle.write("\n")


# fonts-chrome-159.json: recorded faces and optical advances for this machine
base_fonts = load("fonts-chrome-159.json")
fonts = {
    "size": 2048,
    "names": {key: key for key in probe["faces"]},
    "faces": probe["faces"],
    "optical": probe["optical"],
}
save("fonts-chrome-159.json", fonts)

# font-metrics-linux.json: outline fallback + emoji strike
font_metrics = {
    "outline": probe["fontMetrics"]["outline"],
    "emoji": probe["fontMetrics"]["emoji"],
}
save("font-metrics-linux.json", font_metrics)

# canvas-chrome-158-linux.json: replace the recorded measureText table, keep GPU reads/shaders
canvas = load("canvas-chrome-158-linux.json")
canvas["text"] = probe["canvasText"]
save("canvas-chrome-158-linux.json", canvas)

# computed-style-chrome-158.json: same property list, values from this machine
computed_base = load("computed-style-chrome-158.json")
values = [[name, probe["computed"].get(name, old)] for name, old in computed_base["values"]]
save("computed-style-chrome-158.json", {"properties": computed_base["properties"], "values": values})

# webgl-chrome-158-llvmpipe.json: recorded limits, extensions and strings
webgl1 = probe["webgl1"]
webgl2 = probe["webgl2"]
webgl = {
    "description": "WebGL limits and strings recorded by tools/profile-probe.mjs on the target machine.",
    "defaultPowerPreference": "low-power",
    "webgl": {
        "version": webgl1["version"],
        "shadingLanguageVersion": webgl1["shadingLanguageVersion"],
        "extensions": webgl1["extensions"],
        "parameters": webgl1["parameters"],
        "extensionParameters": webgl1["extensionParameters"],
        "precision": webgl1["precision"],
    },
    "webgl2": {
        "version": webgl2["version"],
        "shadingLanguageVersion": webgl2["shadingLanguageVersion"],
        "extensions": webgl2["extensions"],
        "parameters": webgl2["parameters"],
        "extensionParameters": webgl2["extensionParameters"],
        "precision": webgl2["precision"],
        "renderbufferSamples": webgl2.get("renderbufferSamples", {}),
    },
    "extraExtensionConstants": {},
    "astcProfiles": webgl1.get("astcProfiles") or [],
}
for key in ("EXT_disjoint_timer_query", "EXT_disjoint_timer_query_webgl2"):
    for source in (webgl1, webgl2):
        if key in source.get("extraExtensionConstants", {}):
            webgl["extraExtensionConstants"][key] = source["extraExtensionConstants"][key]
save("webgl-chrome-158-llvmpipe.json", webgl)

# webrtc-chrome-158.json
webrtc_probe = probe["webrtc"]
webrtc = {
    "audioCodecs": webrtc_probe["audioCodecs"],
    "videoCodecs": webrtc_probe["videoCodecs"],
    "audioHeaderExtensions": webrtc_probe["audioHeaderExtensions"],
    "videoHeaderExtensions": webrtc_probe["videoHeaderExtensions"],
    "offer": webrtc_probe["offer"],
}
save("webrtc-chrome-158.json", webrtc)

# fonts-linux.json: local families are the ones whose measured width differs from the monospace fallback
canvas_text = probe["canvasText"]
monospace_width = canvas_text.get("32px monospace|Hwmqxli", [None])[0]
local_fonts = []
for key, values in canvas_text.items():
    if not key.endswith("|Hwmqxli"):
        continue
    font = key.split("|", 1)[0]
    if not font.startswith("32px "):
        continue
    family = font.split("px ", 1)[1].strip().strip('"').split(",")[0].strip('"')
    width = values[0]
    if monospace_width is not None and width is not None and abs(width - monospace_width) > 0.01 and family not in local_fonts:
        local_fonts.append(family)
local_fonts.sort()
save("fonts-linux.json", {
    "description": "Font families that Chrome resolves through local() on the collected machine.",
    "local": local_fonts,
    "monospaceAdvance": round(monospace_width / 7 / 32, 4) if monospace_width else 0.6021,
})

# keyboard-layout-us.json
if probe.get("keyboard"):
    save("keyboard-layout-us.json", probe["keyboard"])

# plugins.json
if probe.get("plugins") and probe.get("mimeTypes"):
    save("plugins.json", {"mimeTypes": probe["mimeTypes"], "plugins": probe["plugins"]})

# machine.json constants
machine = load("machine.json")
features = probe["mediaFeatures"]
machine["mediaFeatures"] = {
    "prefers-color-scheme": "dark" if features.get("(prefers-color-scheme: dark)") else "light",
    "color-gamut": "p3" if features.get("(color-gamut: p3)") else "srgb",
    "dynamic-range": "high" if features.get("(dynamic-range: high)") else "standard",
}
machine["decodingInfo"] = {
    key: {field: value[field] for field in ("powerEfficient", "smooth", "supported") if field in value}
    for key, value in probe["decodingInfo"].items()
    if isinstance(value, dict)
}
machine["mediaSourceTypes"] = probe["mediaSourceTypes"]
machine["canPlayType"] = probe["canPlayType"]
machine["audioContext"] = probe["audioContext"]
if probe.get("voices"):
    machine["voices"] = probe["voices"]
elif args.voices:
    machine["voices"] = json.load(open(args.voices))
if probe.get("permissionStates"):
    machine["permissionStates"] = probe["permissionStates"]
if probe.get("mediaDevices"):
    machine["mediaDevices"] = probe["mediaDevices"]
if probe.get("battery"):
    machine["battery"] = probe["battery"]
if probe.get("memory"):
    machine["jsHeapSizeLimit"] = probe["memory"]["jsHeapSizeLimit"]
if probe.get("storage") and probe["storage"].get("quota"):
    machine["storageQuota"] = probe["storage"]["quota"]
machine["emojiColors"] = probe["emojiColors"]
machine["emojiStrike"] = probe["emojiStrike"]
machine["timeZone"] = args.timezone
machine["windowPosition"] = {"screenX": 0, "screenY": 0}
if args.drop_gpu or ("webgpu" in probe and probe["webgpu"] is None):
    machine.pop("gpu", None)
elif probe.get("webgpu") is not None:
    machine["gpu"] = probe["webgpu"]

# identity files
identity = probe["identity"]
width, height = (int(part) for part in args.screen.split("x"))
panel = 40
chrome = 87
avail_height = height - panel
inner_width = width
inner_height = avail_height - chrome
cores = args.cores or identity["hardwareConcurrency"]
memory = args.memory or identity["deviceMemory"]
ua_data = probe.get("uaData") or {}
high = ua_data.get("highEntropy", {})
version = args.ua_version or high.get("uaFullVersion") or "159.0.8154.113"
major = version.split(".")[0]
ua = f"Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36"

profile = {
    "userAgent": ua,
    "platform": "Win32",
    "languages": ["en-US", "en"],
    "hardwareConcurrency": cores,
    "deviceMemory": memory,
    "screen": {
        "width": width,
        "height": height,
        "availWidth": width,
        "availHeight": avail_height,
        "colorDepth": 24,
        "availLeft": 0,
        "availTop": 0,
    },
    "window": {
        "innerWidth": inner_width,
        "innerHeight": inner_height,
        "outerWidth": width,
        "outerHeight": avail_height,
        "devicePixelRatio": 1,
    },
}
save("profile.json", profile)

base_navigator = load("navigator.json")
navigator = {
    **base_navigator,
    "vendor": "Google Inc.",
    "deviceMemory": memory,
    "cpuPerformance": args.cpu_performance,
    "maxTouchPoints": 0,
}
save("navigator.json", navigator)

brands = ua_data.get("brands") or [
    {"brand": "Google Chrome", "version": major},
    {"brand": "Not/A)Brand", "version": "8"},
    {"brand": "Chromium", "version": major},
]
full_version_list = [
    {"brand": brand["brand"], "version": version if brand["brand"] in ("Google Chrome", "Chromium") else brand["version"]}
    for brand in brands
]
ua_data_out = {
    "brands": brands,
    "mobile": False,
    "platform": "Windows",
    "highEntropy": {
        "architecture": "x86",
        "bitness": "64",
        "formFactors": ["Desktop"],
        "fullVersionList": full_version_list,
        "model": "",
        "platformVersion": high.get("platformVersion") or "19.0.0",
        "uaFullVersion": version,
        "wow64": False,
    },
}
save("user-agent-data.json", ua_data_out)

# shape-chrome-159.json: drop globals that this platform's Chrome does not expose
if probe.get("missingGlobals"):
    shape = load("shape-chrome-159.json")
    for section in shape.values():
        drop = set(probe["missingGlobals"])
        if "order" in section:
            section["order"] = [name for name in section["order"] if name not in drop]
        if "globals" in section:
            section["globals"] = [entry for entry in section["globals"] if entry[0] not in drop]
        for name in list(section.get("interfaces", {})):
            if name in drop:
                del section["interfaces"][name]
    save("shape-chrome-159.json", shape)

# source metadata: describe how this bundle was collected
digest = hashlib.sha256()
for name in sorted(os.listdir(out)):
    if name.endswith(".json"):
        digest.update(name.encode())
        digest.update(open(os.path.join(out, name), "rb").read())
machine["source"] = {
    "collector": 3,
    "manifest": digest.hexdigest()[:16],
    "collectedAt": "2026-12-29",
    "userAgent": identity["userAgent"],
}
save("machine.json", machine)

print("profile written to", out)
print("ua:", ua)
print("cores/memory:", cores, memory, "screen:", args.screen, "timezone:", args.timezone)
print("fonts faces:", len(fonts["faces"]), "canvas text:", len(canvas["text"]), "computed:", len(values))
