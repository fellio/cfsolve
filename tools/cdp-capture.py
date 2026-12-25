"""Capture a real Chrome's Turnstile flow as an oracle (reference fo payloads + token).

Usage:
  $BLOWSER_PYTHON tools/cdp-capture.py <url> <outdir> [click_delay_seconds]

Writes into <outdir>:
  zc.json            the 128-byte session key (crypto.getRandomValues(128) inside the challenge iframe)
  fo-N-req.bin       raw POST bodies to /fo/ (N = 1, 2, 3)
  fo-N-resp.bin      response bodies
  ray.txt            the challenge ray id
  result.json        {"token": "..."} when the widget succeeds

Requires blowser (headless Chromium); set BLOWSER_PATH (default ~/Downloads/unch-browser).
The challenge iframe is auto-attached with waitForDebuggerOnStart; a breakpoint on
crypto.getRandomValues captures the session key, and Network events capture /fo/ traffic.
"""
import asyncio, json, os, sys, time, base64
sys.path.insert(0, os.path.expanduser(os.environ.get("BLOWSER_PATH", "~/Downloads/unch-browser")))
from blowser import aopen_browser

URL = sys.argv[1] if len(sys.argv) > 1 else "https://dashboard.nonecap.com/signup"
OUT = sys.argv[2] if len(sys.argv) > 2 else "/tmp/chrome-capture"
CLICK_DELAY = float(sys.argv[3]) if len(sys.argv) > 3 else 7.0
os.makedirs(OUT, exist_ok=True)

async def main():
    async with aopen_browser(profile="temp", headless=True) as b:
        conn = b.conn
        page = b.page
        sid = page.session_id
        scripts = {}
        captured = []
        armed = set()
        state = {"phase": 0}
        fo_reqs = {}
        fo_count = 0
        resp_count = 0
        ray = {"id": None}

        def on_script(session, params):
            url = params.get("url", "")
            scripts[(session, params["scriptId"])] = url
            if "/turnstile/f/av0/rch/" in url and session not in armed:
                armed.add(session)
                print("challenge script", session[:6], params["scriptId"], flush=True)
                async def arm():
                    try:
                        r = await conn.send("Runtime.evaluate", {"expression": "crypto.getRandomValues", "objectGroup": "zc"}, session=session)
                        oid = r.get("result", {}).get("objectId")
                        if oid:
                            bp = await conn.send("Debugger.setBreakpointOnFunctionCall", {"objectId": oid}, session=session)
                            print("armed breakpoint", bp, flush=True)
                    except Exception as e:
                        print("arm err", e, flush=True)
                asyncio.ensure_future(arm())

        async def find_array(session, frames):
            for fi, f in enumerate(frames):
                for scope in f.get("scopeChain", []):
                    obj = scope.get("object", {})
                    oid = obj.get("objectId")
                    if not oid:
                        continue
                    try:
                        props = await conn.send("Runtime.getProperties", {"objectId": oid, "ownProperties": True}, session=session)
                    except Exception:
                        continue
                    for prop in props.get("result", []):
                        val = prop.get("value", {})
                        desc = val.get("description", "")
                        if val.get("className") == "Uint8Array":
                            print("    u8", fi, scope.get("type"), prop.get("name"), desc[:40], flush=True)
                        if val.get("className") == "Uint8Array" and "128" in desc:
                            return fi, scope.get("type"), prop.get("name"), val.get("objectId")
            return None

        async def read_array(session, array_oid):
            props = await conn.send("Runtime.getProperties", {"objectId": array_oid, "ownProperties": True}, session=session)
            vals = {}
            for prop in props.get("result", []):
                name = prop.get("name", "")
                if name.isdigit():
                    vals[int(name)] = prop.get("value", {}).get("value")
            if len(vals) == 128:
                return [vals[i] for i in range(128)]
            return None

        async def on_paused(session, params):
            try:
                frames = params.get("callFrames", [])
                if state["phase"] == 0:
                    print("  pause0 frames", len(frames), [f.get("functionName") for f in frames[:4]], flush=True)
                    found = await find_array(session, frames)
                    if found:
                        print("  found array at first pause", found[:3], flush=True)
                        state["phase"] = 1
                        await conn.send("Debugger.stepOut", {}, session=session)
                        return
                    await conn.send("Debugger.resume", {}, session=session)
                    return
                if state["phase"] == 1:
                    found = await find_array(session, frames)
                    if found:
                        arr = await read_array(session, found[3])
                        if arr:
                            print("  captured 128 bytes at second pause!", flush=True)
                            with open(f"{OUT}/zc.json", "w") as f:
                                json.dump(arr, f)
                            captured.append(arr)
                            state["phase"] = 2
                    await conn.send("Debugger.resume", {}, session=session)
                    return
                await conn.send("Debugger.resume", {}, session=session)
            except Exception as e:
                print("paused err", e, flush=True)
                try:
                    await conn.send("Debugger.resume", {}, session=session)
                except Exception:
                    pass

        async def on_request(session, params):
            nonlocal fo_count
            req = params.get("request", {})
            url = req.get("url", "")
            if "/fo/" in url:
                fo_count += 1
                body = req.get("postData", "") or ""
                entries = req.get("postDataEntries") or []
                if entries and entries[0].get("bytes"):
                    raw = base64.b64decode(entries[0]["bytes"])
                else:
                    raw = body.encode("latin-1")
                with open(f"{OUT}/fo-{fo_count}-req.bin", "wb") as f:
                    f.write(raw)
                fo_reqs[(session, params.get("requestId"))] = fo_count
                parts = url.split("/fo/")[1].split("/")
                if len(parts) >= 2 and not ray["id"]:
                    ray["id"] = parts[1]
                    with open(f"{OUT}/ray.txt", "w") as f:
                        f.write(ray["id"])
                print(f"[fo {fo_count}] req {len(raw)} bytes ray={parts[1] if len(parts)>1 else '?'}", flush=True)

        async def on_finished(session, params):
            nonlocal resp_count
            key = (session, params.get("requestId"))
            if key in fo_reqs:
                try:
                    r = await conn.send("Network.getResponseBody", {"requestId": params["requestId"]}, session=session)
                    body = r.get("body", "")
                    if r.get("base64Encoded"):
                        raw = base64.b64decode(body)
                    else:
                        raw = body.encode("latin-1")
                    resp_count += 1
                    with open(f"{OUT}/fo-{fo_reqs[key]}-resp.bin", "wb") as f:
                        f.write(raw)
                    print(f"[fo {fo_reqs[key]}] resp {len(raw)} bytes", flush=True)
                except Exception as e:
                    print("resp err", e, flush=True)

        async def on_attached(params, session):
            child = params.get("sessionId")
            ti = params.get("targetInfo", {})
            if ti.get("type") == "iframe":
                print("attached iframe", ti.get("url", "")[:80], flush=True)
                conn.on("Debugger.scriptParsed", lambda p: on_script(child, p), session=child)
                conn.on("Debugger.paused", lambda p: asyncio.ensure_future(on_paused(child, p)), session=child)
                conn.on("Network.requestWillBeSent", lambda p: asyncio.ensure_future(on_request(child, p)), session=child)
                conn.on("Network.loadingFinished", lambda p: asyncio.ensure_future(on_finished(child, p)), session=child)
                async def setup():
                    try:
                        await conn.send("Debugger.enable", {}, session=child)
                        await conn.send("Runtime.enable", {}, session=child)
                        await conn.send("Network.enable", {"maxPostDataSize": 10_000_000, "maxResourceBufferSize": 50_000_000, "maxTotalBufferSize": 200_000_000}, session=child)
                    except Exception as e:
                        print("setup err", e, flush=True)
                asyncio.ensure_future(setup())

        conn.on("Target.attachedToTarget", lambda p: asyncio.ensure_future(on_attached(p, sid)), session=sid)

        print("goto:", await page.goto(URL), flush=True)
        await asyncio.sleep(1.0)
        for _ in range(20):
            r = await page.evaluate("""(() => {
                const b = document.querySelector('[class*="banner"]');
                if (!b) return 'none';
                const btn = [...b.querySelectorAll('button')].find(x => /accept/i.test(x.innerText));
                if (btn) { btn.click(); return 'clicked'; }
                return 'nobtn';
            })()""")
            if r == "clicked":
                print("banner accepted", flush=True)
                break
            await asyncio.sleep(0.3)

        token = None
        clicked = False
        last_click = 0
        t0 = time.time()
        while time.time() - t0 < 40:
            await asyncio.sleep(0.4)
            info = await page.evaluate("""(() => {
                const d = document.querySelector('.cf-turnstile');
                const inp = document.querySelector('input[name="cf-turnstile-response"]');
                if (!d) return JSON.stringify({d: null});
                const r = d.getBoundingClientRect();
                return JSON.stringify({d: [r.left, r.top, r.width, r.height], token: inp ? inp.value : null});
            })()""")
            try:
                j = json.loads(info)
            except Exception:
                continue
            if j.get("token"):
                token = j["token"]
                break
            if j.get("d") and j["d"][2] > 0 and (not clicked or time.time() - last_click > 1.6) and time.time() - t0 > CLICK_DELAY:
                left, top, w, h = j["d"]
                x = left + 93
                y = top + 32.5
                print(f"clicking at {x:.1f},{y:.1f} at {time.time()-t0:.1f}s", flush=True)
                await page.click(x=x, y=y)
                clicked = True
                last_click = time.time()
        print("token:", (token or "")[:40], len(token or ""), "captured", len(captured), flush=True)
        with open(f"{OUT}/result.json", "w") as f:
            json.dump({"token": token}, f)
        await asyncio.sleep(0.5)

asyncio.run(main())
