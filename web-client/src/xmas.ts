/* Holiday layer: slow snowfall, corner tree + gifts and nav lights. All
   festive styling is gated on the "xmas" class on <html>; this module only
   toggles that class and runs the animations. The choice lives in the
   "X-mas styling" control at the top of Appearance settings and persists in
   localStorage under "muorg-xmas" as "auto" | "on" | "off". "auto" (the
   default) shows the styling during the festive window (10 December -
   10 January); "on"/"off" force it either way and are remembered. The legacy
   "xmas-hidden" flag from the old floating button maps to "off". */

export const XMAS_STORAGE_KEY = "muorg-xmas";
export const XMAS_CHANGE_EVENT = "muorg:xmas-changed";
const LEGACY_HIDDEN_KEY = "xmas-hidden";

export type XmasMode = "auto" | "on" | "off";

/** Festive window: 10 December up to and including 10 January, every year. */
function inSeason(): boolean {
  const now = new Date();
  const month = now.getMonth(); // 0 = January, 11 = December
  const day = now.getDate();
  if (month === 11) return day >= 10;
  if (month === 0) return day <= 10;
  return false;
}

/** The persisted mode; "auto" when never chosen (legacy boolean flags migrate). */
export function getXmasMode(): XmasMode {
  try {
    const v = localStorage.getItem(XMAS_STORAGE_KEY);
    if (v === "on" || v === "off" || v === "auto") return v;
    if (v === "1") return "on";
    if (v === "0") return "off";
  } catch {
    /* storage unavailable */
  }
  return "auto";
}

/** Effective on/off: "on"/"off" win; "auto" means the festive window (unless the legacy hide flag is set). */
export function isXmasEnabled(): boolean {
  const mode = getXmasMode();
  if (mode === "on") return true;
  if (mode === "off") return false;
  try {
    if (localStorage.getItem(LEGACY_HIDDEN_KEY) === "1") return false;
  } catch {
    /* storage unavailable */
  }
  return inSeason();
}

/** Persist a new mode and broadcast it (same tab via custom event, other tabs via storage). */
export function setXmasMode(mode: XmasMode): void {
  try {
    localStorage.setItem(XMAS_STORAGE_KEY, mode);
  } catch {
    /* private mode: session-only choice */
  }
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent(XMAS_CHANGE_EVENT));
  }
}

(function () {
  "use strict";
  const root = document.documentElement;
  interface Flake {
    x: number;
    y: number;
    r: number;
    speed: number;
    drift: number;
    alpha: number;
  }
  let canvas: HTMLCanvasElement | null = null;
  let ctx: CanvasRenderingContext2D | null = null;
  let decor: HTMLDivElement | null = null;
  let flakes: Flake[] = [];
  let raf = 0;
  let running = false;

  function prefersReduced(): boolean {
    return typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  }

  function makeFlakes(): void {
    if (!canvas) return;
    const count = Math.min(120, Math.max(40, Math.round(window.innerWidth / 12)));
    flakes = [];
    for (let i = 0; i < count; i++) {
      flakes.push({
        x: Math.random() * canvas.width,
        y: Math.random() * canvas.height,
        r: 0.8 + Math.random() * 2.2,
        speed: 0.25 + Math.random() * 0.65,
        drift: Math.random() * Math.PI * 2,
        alpha: 0.35 + Math.random() * 0.55,
      });
    }
  }

  function resize(): void {
    if (!canvas) return;
    canvas.width = window.innerWidth;
    canvas.height = window.innerHeight;
    makeFlakes();
  }

  function tick(): void {
    if (!running || !ctx || !canvas) return;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.fillStyle = "#ffffff";
    for (let i = 0; i < flakes.length; i++) {
      const f = flakes[i];
      f.y += f.speed;
      f.drift += 0.01;
      f.x += Math.sin(f.drift) * 0.4;
      if (f.y > canvas.height + 4) {
        f.y = -4;
        f.x = Math.random() * canvas.width;
      }
      if (f.x > canvas.width + 4) f.x = -4;
      else if (f.x < -4) f.x = canvas.width + 4;
      ctx.globalAlpha = f.alpha;
      ctx.beginPath();
      ctx.arc(f.x, f.y, f.r, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.globalAlpha = 1;
    raf = requestAnimationFrame(tick);
  }

  function startSnow(): void {
    if (running || prefersReduced() || !canvas || !ctx) return;
    running = true;
    raf = requestAnimationFrame(tick);
  }

  function stopSnow(): void {
    running = false;
    if (raf) cancelAnimationFrame(raf);
    raf = 0;
    if (ctx && canvas) ctx.clearRect(0, 0, canvas.width, canvas.height);
  }

  function makeDecor(): HTMLDivElement {
    const el = document.createElement("div");
    el.className = "xmas-decor";
    const tree = document.createElement("div");
    tree.className = "xmas-tree";
    ["l3", "l2", "l1", "trunk", "star"].forEach(function (cls) {
      const layer = document.createElement("i");
      layer.className = cls;
      tree.appendChild(layer);
    });
    const bulbColors = ["#ff5252", "#ffd740", "#69f0ae", "#40c4ff"];
    for (let i = 0; i < 8; i++) {
      const bulb = document.createElement("i");
      bulb.className = "bulb";
      bulb.style.left = 18 + Math.random() * 64 + "%";
      bulb.style.bottom = 16 + Math.random() * 82 + "%";
      bulb.style.background = bulbColors[i % bulbColors.length];
      bulb.style.animationDelay = (Math.random() * 1.4).toFixed(2) + "s";
      tree.appendChild(bulb);
    }
    el.appendChild(tree);
    ["g1", "g2"].forEach(function (cls) {
      const gift = document.createElement("div");
      gift.className = "xmas-gift " + cls;
      el.appendChild(gift);
    });
    return el;
  }

  /** Build the snow canvas + corner decor once, when enabling. */
  function ensureDom(): void {
    if (canvas && decor) return;
    canvas = document.createElement("canvas");
    canvas.className = "xmas-snow";
    canvas.setAttribute("aria-hidden", "true");
    document.body.appendChild(canvas);
    ctx = canvas.getContext("2d");
    resize();
    decor = makeDecor();
    document.body.appendChild(decor);
  }

  function removeDom(): void {
    stopSnow();
    canvas?.remove();
    decor?.remove();
    canvas = null;
    ctx = null;
    decor = null;
  }

  function apply(): void {
    const on = isXmasEnabled();
    root.classList.toggle("xmas", on);
    if (on) {
      ensureDom();
      startSnow();
    } else {
      removeDom();
    }
  }

  function init(): void {
    window.addEventListener("resize", resize);
    window.addEventListener(XMAS_CHANGE_EVENT, apply);
    // Cross-tab: another window (e.g. the web client) changed the toggle.
    window.addEventListener("storage", function (e) {
      if (e.key === XMAS_STORAGE_KEY || e.key === LEGACY_HIDDEN_KEY) apply();
    });
    document.addEventListener("visibilitychange", function () {
      if (document.hidden) {
        stopSnow();
      } else if (isXmasEnabled()) {
        startSnow();
      }
    });
    apply();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
