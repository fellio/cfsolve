(() => {
  const MAX = 20000;
  let count = 0;
  const round = (n) => Math.round(Number(n) * 1000) / 1000;
  const describe = (el) => {
    try {
      if (!el) return "null";
      const tag = el.tagName || el.nodeName || "?";
      const id = el.id ? "#" + el.id : "";
      const cls = (typeof el.className === "string" && el.className.trim()) ? "." + el.className.trim().split(/\s+/).slice(0, 3).join(".") : "";
      const text = el.textContent ? String(el.textContent).replace(/\s+/g, " ").slice(0, 60) : "";
      const style = typeof el.getAttribute === "function" ? (el.getAttribute("style") || "").slice(0, 180) : "";
      return tag + id + cls + (text ? "|text=" + text : "") + (style ? "|style=" + style : "");
    } catch { return "?"; }
  };
  const rect = (r) => [r.x, r.y, r.width, r.height, r.top, r.right, r.bottom, r.left].map(round);
  const emit = (r) => {
    try {
      if (count++ >= MAX) return;
      r.href = String(location.href).slice(0, 160);
      console.log("__CFLAY__" + JSON.stringify(r));
    } catch {}
  };
  try {
    const r = Element.prototype.getBoundingClientRect;
    if (typeof r === "function") {
      Element.prototype.getBoundingClientRect = function () {
        const v = r.call(this);
        emit({ api: "getBoundingClientRect", el: describe(this), rect: rect(v) });
        return v;
      };
    }
  } catch {}
  try {
    const r = Element.prototype.getClientRects;
    if (typeof r === "function") {
      Element.prototype.getClientRects = function () {
        const v = r.call(this);
        try { emit({ api: "getClientRects", el: describe(this), rects: Array.from(v, rect) }); } catch {}
        return v;
      };
    }
  } catch {}
  for (const [protoName, prop] of [
    ["HTMLElement", "offsetWidth"], ["HTMLElement", "offsetHeight"], ["HTMLElement", "offsetLeft"], ["HTMLElement", "offsetTop"],
    ["Element", "clientWidth"], ["Element", "clientHeight"], ["Element", "clientLeft"], ["Element", "clientTop"],
    ["Element", "scrollWidth"], ["Element", "scrollHeight"], ["Element", "scrollLeft"], ["Element", "scrollTop"],
  ]) {
    try {
      const Ctor = globalThis[protoName];
      const d = Ctor && Object.getOwnPropertyDescriptor(Ctor.prototype, prop);
      if (!d || !d.get || d.configurable === false) continue;
      Object.defineProperty(Ctor.prototype, prop, {
        configurable: true,
        enumerable: d.enumerable,
        get() {
          const v = d.get.call(this);
          emit({ api: prop, el: describe(this), value: v });
          return v;
        },
      });
    } catch {}
  }
  try {
    const r = Range.prototype.getBoundingClientRect;
    if (typeof r === "function") {
      Range.prototype.getBoundingClientRect = function () {
        const v = r.call(this);
        emit({ api: "Range.getBoundingClientRect", el: describe(this.startContainer && this.startContainer.parentElement), text: String(this.toString()).slice(0, 80), rect: rect(v) });
        return v;
      };
    }
  } catch {}
  try {
    const r = Range.prototype.getClientRects;
    if (typeof r === "function") {
      Range.prototype.getClientRects = function () {
        const v = r.call(this);
        try { emit({ api: "Range.getClientRects", text: String(this.toString()).slice(0, 80), rects: Array.from(v, rect) }); } catch {}
        return v;
      };
    }
  } catch {}
  try {
    const orig = window.getComputedStyle;
    const interesting = new Set([
      "display", "position", "width", "height", "font", "fontFamily", "fontSize", "lineHeight", "whiteSpace", "boxSizing",
      "transform", "zoom", "visibility", "overflow", "overflowX", "overflowY", "marginTop", "marginRight", "marginBottom",
      "marginLeft", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "borderTopWidth", "borderRightWidth",
      "borderBottomWidth", "borderLeftWidth", "inlineSize", "blockSize", "perspectiveOrigin", "transformOrigin",
    ]);
    if (typeof orig === "function") {
      window.getComputedStyle = function (el, pseudo) {
        const s = orig.call(this, el, pseudo);
        return new Proxy(s, {
          get(t, p) {
            const v = Reflect.get(t, p, t);
            if (typeof p === "string" && interesting.has(p)) {
              emit({ api: "computedStyle." + p, el: describe(el), value: String(v).slice(0, 200), pseudo: pseudo || null });
            }
            return typeof v === "function" ? v.bind(t) : v;
          },
        });
      };
    }
  } catch {}
  try {
    const proto = CSSStyleDeclaration && CSSStyleDeclaration.prototype;
    if (proto && typeof proto.getPropertyValue === "function") {
      const orig = proto.getPropertyValue;
      proto.getPropertyValue = function (name) {
        const v = orig.call(this, name);
        if (["display", "width", "height", "font", "font-family", "line-height", "white-space", "position", "content"].includes(String(name))) {
          emit({ api: "getPropertyValue", property: String(name), value: String(v).slice(0, 200) });
        }
        return v;
      };
    }
  } catch {}
  try {
    const orig = document.elementFromPoint;
    if (typeof orig === "function") {
      document.elementFromPoint = function (x, y) {
        const el = orig.call(this, x, y);
        emit({ api: "elementFromPoint", x, y, el: describe(el) });
        return el;
      };
    }
  } catch {}
})();
