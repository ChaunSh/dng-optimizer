/* Dynamic colour — Material 3 style tonal palettes built in OKLCH.
   The app stores only a seed hue/chroma; every role is derived from it so
   light and dark stay in gamut and keep readable contrast. */

const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

const srgbToLinear = (c) =>
  c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
const linearToSrgb = (c) =>
  c <= 0.0031308 ? 12.92 * c : 1.055 * Math.pow(c, 1 / 2.4) - 0.055;

function hexToRgb(hex) {
  let h = hex.replace("#", "").trim();
  if (h.length === 3) h = h.split("").map((c) => c + c).join("");
  const n = parseInt(h, 16);
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

function rgbToOklch([r, g, b]) {
  const lr = srgbToLinear(r);
  const lg = srgbToLinear(g);
  const lb = srgbToLinear(b);

  const l = 0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb;
  const m = 0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb;
  const s = 0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb;

  const l_ = Math.cbrt(l);
  const m_ = Math.cbrt(m);
  const s_ = Math.cbrt(s);

  const L = 0.2104542553 * l_ + 0.793617785 * m_ - 0.0040720468 * s_;
  const A = 1.9779984951 * l_ - 2.428592205 * m_ + 0.4505937099 * s_;
  const B = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.808675766 * s_;

  const C = Math.hypot(A, B);
  let H = (Math.atan2(B, A) * 180) / Math.PI;
  if (H < 0) H += 360;
  return { L, C, H };
}

function oklchToRgb(L, C, H) {
  const hRad = (H * Math.PI) / 180;
  const A = C * Math.cos(hRad);
  const B = C * Math.sin(hRad);

  const l_ = L + 0.3963377774 * A + 0.2158037573 * B;
  const m_ = L - 0.1055613458 * A - 0.0638541728 * B;
  const s_ = L - 0.0894841775 * A - 1.291485548 * B;

  const l = l_ * l_ * l_;
  const m = m_ * m_ * m_;
  const s = s_ * s_ * s_;

  const lr = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
  const lg = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
  const lb = -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s;

  return [linearToSrgb(lr), linearToSrgb(lg), linearToSrgb(lb)];
}

const inGamut = (rgb) => rgb.every((c) => c >= -0.0015 && c <= 1.0015);

/** Largest chroma that stays inside sRGB for a given lightness and hue. */
function maxChroma(L, H) {
  if (L <= 0 || L >= 1) return 0;
  let lo = 0;
  let hi = 0.4;
  for (let i = 0; i < 22; i++) {
    const mid = (lo + hi) / 2;
    if (inGamut(oklchToRgb(L, mid, H))) lo = mid;
    else hi = mid;
  }
  return lo;
}

function tone(L, C, H) {
  const safeL = clamp(L, 0.02, 1);
  const cap = maxChroma(safeL, H) * 0.94;
  const safeC = clamp(C, 0, Math.max(0, cap));
  return `oklch(${safeL.toFixed(4)} ${safeC.toFixed(4)} ${H.toFixed(2)})`;
}

/** Turn a seed hex into a hue + chroma pair. */
export function seedToHct(hex) {
  const { C, H } = rgbToOklch(hexToRgb(hex));
  return { C: clamp(C, 0.06, 0.24), H };
}

export function buildScheme(seedHex, dark = false) {
  const { C: Cseed, H } = seedToHct(seedHex);
  const Hp = H;
  const Hs = (H + 6) % 360;
  const Ht = (H + 58) % 360;

  const Cp = clamp(Cseed * 1.02, 0.09, 0.23);
  const Cs = Math.max(0.035, Cseed * 0.34);
  const Ct = Math.max(0.075, Cseed * 0.9);
  const Cn = 0.008; // neutral surfaces keep a whisper of the seed hue

  const v = {};

  if (!dark) {
    v["primary"] = tone(0.46, Cp, Hp);
    v["on-primary"] = tone(0.99, 0.01, Hp);
    v["primary-container"] = tone(0.905, Cp * 0.55, Hp);
    v["on-primary-container"] = tone(0.16, Cp * 0.5, Hp);

    v["secondary"] = tone(0.47, Cs, Hs);
    v["on-secondary"] = tone(0.99, 0.01, Hs);
    v["secondary-container"] = tone(0.915, Cs * 0.62, Hs);
    v["on-secondary-container"] = tone(0.19, Cs * 0.75, Hs);

    v["tertiary"] = tone(0.45, Ct, Ht);
    v["on-tertiary"] = tone(0.99, 0.01, Ht);
    v["tertiary-container"] = tone(0.905, Ct * 0.5, Ht);
    v["on-tertiary-container"] = tone(0.16, Ct * 0.5, Ht);

    v["error"] = "oklch(0.505 0.19 27.5)";
    v["on-error"] = "oklch(0.99 0.01 27.5)";
    v["error-container"] = "oklch(0.92 0.055 27.5)";
    v["on-error-container"] = "oklch(0.3 0.12 27.5)";

    // semantic success (green) — M3 has no success role, so keep it fixed
    v["success"] = "oklch(0.47 0.105 158)";
    v["on-success"] = "oklch(0.99 0.01 158)";
    v["success-container"] = "oklch(0.925 0.045 158)";
    v["on-success-container"] = "oklch(0.28 0.07 158)";

    v["surface"] = tone(0.985, Cn, Hp);
    v["surface-dim"] = tone(0.86, Cn * 1.5, Hp);
    v["surface-bright"] = tone(0.995, Cn, Hp);
    v["surface-container-lowest"] = tone(1, Cn * 0.4, Hp);
    v["surface-container-low"] = tone(0.962, Cn * 1.1, Hp);
    v["surface-container"] = tone(0.936, Cn * 1.2, Hp);
    v["surface-container-high"] = tone(0.908, Cn * 1.4, Hp);
    v["surface-container-highest"] = tone(0.878, Cn * 1.6, Hp);

    v["on-surface"] = tone(0.185, Cn * 2.2, Hp);
    v["on-surface-variant"] = tone(0.44, Cn * 4.2, Hp);
    v["outline"] = tone(0.585, Cn * 3.2, Hp);
    v["outline-variant"] = tone(0.835, Cn * 2.1, Hp);
    v["inverse-surface"] = tone(0.255, Cn * 2.4, Hp);
    v["inverse-on-surface"] = tone(0.945, Cn * 1.1, Hp);
    v["surface-tint"] = v["primary"];
    v["scrim"] = "oklch(0 0 0)";
    v["shadow"] = "oklch(0 0 0)";
  } else {
    v["primary"] = tone(0.815, Cp * 0.72, Hp);
    v["on-primary"] = tone(0.24, Cp * 0.6, Hp);
    v["primary-container"] = tone(0.34, Cp * 0.78, Hp);
    v["on-primary-container"] = tone(0.92, Cp * 0.42, Hp);

    v["secondary"] = tone(0.82, Cs * 0.6, Hs);
    v["on-secondary"] = tone(0.26, Cs * 0.9, Hs);
    v["secondary-container"] = tone(0.38, Cs * 0.85, Hs);
    v["on-secondary-container"] = tone(0.92, Cs * 0.5, Hs);

    v["tertiary"] = tone(0.84, Ct * 0.7, Ht);
    v["on-tertiary"] = tone(0.26, Ct * 0.6, Ht);
    v["tertiary-container"] = tone(0.36, Ct * 0.75, Ht);
    v["on-tertiary-container"] = tone(0.93, Ct * 0.45, Ht);

    v["error"] = "oklch(0.78 0.13 27.5)";
    v["on-error"] = "oklch(0.26 0.11 27.5)";
    v["error-container"] = "oklch(0.38 0.14 27.5)";
    v["on-error-container"] = "oklch(0.92 0.05 27.5)";

    v["success"] = "oklch(0.82 0.09 158)";
    v["on-success"] = "oklch(0.24 0.06 158)";
    v["success-container"] = "oklch(0.34 0.06 158)";
    v["on-success-container"] = "oklch(0.9 0.045 158)";

    v["surface"] = tone(0.115, Cn * 1.4, Hp);
    v["surface-dim"] = tone(0.115, Cn * 1.4, Hp);
    v["surface-bright"] = tone(0.29, Cn * 1.6, Hp);
    v["surface-container-lowest"] = tone(0.075, Cn * 1.2, Hp);
    v["surface-container-low"] = tone(0.138, Cn * 1.7, Hp);
    v["surface-container"] = tone(0.168, Cn * 1.8, Hp);
    v["surface-container-high"] = tone(0.205, Cn * 2, Hp);
    v["surface-container-highest"] = tone(0.245, Cn * 2.2, Hp);

    v["on-surface"] = tone(0.92, Cn * 2, Hp);
    v["on-surface-variant"] = tone(0.795, Cn * 4.4, Hp);
    v["outline"] = tone(0.62, Cn * 3.6, Hp);
    v["outline-variant"] = tone(0.36, Cn * 2.6, Hp);
    v["inverse-surface"] = tone(0.92, Cn * 1.6, Hp);
    v["inverse-on-surface"] = tone(0.22, Cn * 2.2, Hp);
    v["surface-tint"] = v["primary"];
    v["scrim"] = "oklch(0 0 0)";
    v["shadow"] = "oklch(0 0 0)";
  }

  return v;
}

export function applyScheme(seedHex, dark) {
  const scheme = buildScheme(seedHex, dark);
  const root = document.documentElement;
  for (const [key, value] of Object.entries(scheme)) {
    root.style.setProperty(`--${key}`, value);
  }
  root.style.setProperty("color-scheme", dark ? "dark" : "light");
  root.dataset.theme = dark ? "dark" : "light";
  // used by JS-driven inline styles
  return scheme;
}

export const SEED_PRESETS = [
  { name: "靛蓝", hex: "#4C53E0" },
  { name: "莓果", hex: "#C13C74" },
  { name: "苔绿", hex: "#4E7A3C" },
  { name: "琥珀", hex: "#C06A18" },
  { name: "青碧", hex: "#127C8E" },
  { name: "紫晶", hex: "#7B4BD1" },
  { name: "石墨", hex: "#5A6270" },
  { name: "珊瑚", hex: "#D2543F" },
  { name: "柠檬", hex: "#A08A00" },
  { name: "湖蓝", hex: "#2C6FD8" },
];
