/* Bridge to the Tauri backend, with a faithful in-browser demo so the
   interface can be reviewed (and screenshotted) without the native shell. */

export const IS_DESKTOP = Boolean(window.__TAURI_INTERNALS__);
const DEMO = !IS_DESKTOP;

export const DEFAULT_OPTIONS = {
  timeToleranceSec: 0,
  deleteMode: "trash", // trash | permanent | keep
  backup: true,
  forceRebuild: false,
  recursive: false,
  jpegQuality: 92,
};

/* ---------------------------------------------------------------- */
/* native calls                                                      */
/* ---------------------------------------------------------------- */
async function core() {
  const mod = await import("@tauri-apps/api/core");
  return mod;
}

async function eventApi() {
  return import("@tauri-apps/api/event");
}

export async function pickFolder() {
  if (DEMO) {
    await sleep(160);
    return "D:\\Photos\\2026-05 京都";
  }
  const { open } = await import("@tauri-apps/plugin-dialog");
  const selected = await open({
    directory: true,
    multiple: false,
    title: "选择包含 DNG 文件的文件夹",
  });
  return typeof selected === "string" ? selected : null;
}

export async function analyze(folder, options) {
  if (DEMO) return demoAnalyze(folder, options);
  const { invoke } = await core();
  return invoke("analyze_folder", { folder, options });
}

export async function execute(items, options) {
  if (DEMO) return demoExecute(items, options);
  const { invoke } = await core();
  return invoke("execute_plan", {
    items: items.map((it) => ({
      id: it.id,
      dngPath: it.dngPath,
      jpgPath: it.jpgPath,
      action: it.action,
    })),
    options,
  });
}

export async function cancelCurrent() {
  if (DEMO) return;
  const { invoke } = await core();
  return invoke("cancel_current");
}

export async function loadThumbs(dngPath, jpgPath) {
  if (DEMO) return demoThumbs(dngPath, jpgPath);
  const { invoke } = await core();
  return invoke("load_thumbnails", { dngPath, jpgPath });
}

export async function revealPath(path) {
  if (DEMO) return;
  const { invoke } = await core();
  return invoke("reveal_path", { path });
}

export async function copyText(text) {
  if (DEMO) {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      /* clipboard is decorative in the demo */
    }
    return;
  }
  const { writeText } = await import("@tauri-apps/plugin-clipboard-manager");
  await writeText(text);
}

export async function initialFolder() {
  if (DEMO) return null;
  const { invoke } = await core();
  return invoke("initial_folder");
}

export async function listen(name, handler) {
  if (DEMO) return () => {};
  const { listen: l } = await eventApi();
  return l(name, (e) => handler(e.payload));
}

export async function onDragDrop(handler) {
  if (DEMO) return () => {};
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  return getCurrentWebview().onDragDropEvent((event) => {
    const p = event.payload;
    if (p.type === "over") handler({ type: "over" });
    else if (p.type === "drop") handler({ type: "drop", paths: p.paths || [] });
    else handler({ type: "leave" });
  });
}

export async function windowAction(action) {
  if (DEMO) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const win = getCurrentWindow();
  if (action === "minimize") await win.minimize();
  else if (action === "toggle-maximize") await win.toggleMaximize();
  else if (action === "close") await win.close();
}

/* ---------------------------------------------------------------- */
/* demo fixtures                                                     */
/* ---------------------------------------------------------------- */
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const EXIF_OK = (model, lens, when, iso, shutter, aperture, focal) => ({
  match: true,
  matched: 8,
  compared: 8,
  model,
  shotAt: when,
  fields: [
    { name: "拍摄时间", dng: when, jpg: when, status: "match" },
    { name: "相机型号", dng: model, jpg: model, status: "match" },
    { name: "镜头", dng: lens, jpg: lens, status: "match" },
    { name: "曝光时间", dng: shutter, jpg: shutter, status: "match" },
    { name: "光圈", dng: aperture, jpg: aperture, status: "match" },
    { name: "ISO", dng: iso, jpg: iso, status: "match" },
    { name: "焦距", dng: focal, jpg: focal, status: "match" },
    {
      name: "镜头序列号",
      dng: "2018A3F1",
      jpg: null,
      status: "missing",
    },
  ],
});

function demoItem(overrides) {
  return {
    id: "",
    stem: "",
    dngPath: "",
    dngName: "",
    dngBytes: 0,
    jpgPath: null,
    jpgName: null,
    jpgBytes: null,
    raw: { w: 0, h: 0 },
    preview: null,
    target: { w: 0, h: 0 },
    action: "skip",
    skipReason: null,
    warnings: [],
    exif: null,
    thumb: null,
    ...overrides,
  };
}

const FIXTURES = [
  demoItem({
    id: "img_2481",
    stem: "IMG_2481",
    dngName: "IMG_2481.DNG",
    dngBytes: 48_320_512,
    jpgName: "IMG_2481.JPG",
    jpgBytes: 6_910_720,
    raw: { w: 6048, h: 8064 },
    preview: { w: 1620, h: 2160, format: "jpeg" },
    target: { w: 6048, h: 8064 },
    action: "embed",
    exif: EXIF_OK(
      "iPhone 16 Pro",
      "iPhone 16 Pro back camera 6.765mm f/1.78",
      "2026:05:03 09:14:22",
      "64",
      "1/125",
      "f/1.78",
      "6.8 mm"
    ),
    warnings: [],
  }),
  demoItem({
    id: "img_2482",
    stem: "IMG_2482",
    dngName: "IMG_2482.DNG",
    dngBytes: 47_815_168,
    jpgName: "IMG_2482.JPG",
    jpgBytes: 4_194_304,
    raw: { w: 6048, h: 8064 },
    preview: { w: 1620, h: 2160, format: "jpeg" },
    target: { w: 6048, h: 8064 },
    action: "embed",
    exif: EXIF_OK(
      "iPhone 16 Pro",
      "iPhone 16 Pro back camera 6.765mm f/1.78",
      "2026:05:03 09:15:07",
      "100",
      "1/60",
      "f/1.78",
      "6.8 mm"
    ),
    warnings: ["同名 JPG 分辨率低于原始尺寸，将放大后写入"],
  }),
  demoItem({
    id: "dsc_0420",
    stem: "DSC_0420",
    dngName: "DSC_0420.DNG",
    dngBytes: 64_487_424,
    raw: { w: 7008, h: 4672 },
    preview: { w: 1920, h: 1280, format: "jpeg" },
    target: { w: 7008, h: 4672 },
    action: "upscale",
    exif: null,
    warnings: [],
  }),
  demoItem({
    id: "dsc_0421",
    stem: "DSC_0421",
    dngName: "DSC_0421.DNG",
    dngBytes: 63_176_704,
    raw: { w: 7008, h: 4672 },
    preview: { w: 1920, h: 1280, format: "jpeg" },
    target: { w: 7008, h: 4672 },
    action: "upscale",
    exif: null,
    warnings: [],
  }),
  demoItem({
    id: "img_2490",
    stem: "IMG_2490",
    dngName: "IMG_2490.DNG",
    dngBytes: 49_283_072,
    jpgName: "IMG_2490.JPG",
    jpgBytes: 7_340_032,
    raw: { w: 6048, h: 8064 },
    preview: { w: 1620, h: 2160, format: "jpeg" },
    target: { w: 6048, h: 8064 },
    action: "upscale",
    exif: {
      match: false,
      matched: 5,
      compared: 7,
      model: "iPhone 16 Pro",
      shotAt: "2026:05:03 09:41:55",
      fields: [
        { name: "拍摄时间", dng: "2026:05:03 09:41:55", jpg: "2026:05:03 09:41:55", status: "match" },
        { name: "相机型号", dng: "iPhone 16 Pro", jpg: "iPhone 16 Pro", status: "match" },
        { name: "镜头", dng: "iPhone 16 Pro back camera 6.765mm f/1.78", jpg: "iPhone 16 Pro back camera 6.765mm f/1.78", status: "match" },
        { name: "曝光时间", dng: "1/125", jpg: "1/250", status: "differ" },
        { name: "光圈", dng: "f/1.78", jpg: "f/1.78", status: "match" },
        { name: "ISO", dng: "64", jpg: "64", status: "match" },
        { name: "焦距", dng: "6.8 mm", jpg: "6.9 mm", status: "differ" },
      ],
    },
    warnings: ["同名 JPG 的 EXIF 与 DNG 不一致，不会删除该 JPG"],
    skipReason: null,
  }),
  demoItem({
    id: "img_2491",
    stem: "IMG_2491",
    dngName: "IMG_2491.DNG",
    dngBytes: 50_331_648,
    jpgName: "IMG_2491.JPG",
    jpgBytes: 7_077_888,
    raw: { w: 6048, h: 8064 },
    preview: { w: 6048, h: 8064, format: "jpeg" },
    target: { w: 6048, h: 8064 },
    action: "delete",
    exif: EXIF_OK(
      "iPhone 16 Pro",
      "iPhone 16 Pro back camera 6.765mm f/1.78",
      "2026:05:03 10:02:11",
      "80",
      "1/200",
      "f/1.78",
      "6.8 mm"
    ),
    warnings: ["内嵌预览已是原始分辨率，仅清理 JPG"],
  }),
  demoItem({
    id: "pano_01",
    stem: "PANO_01",
    dngName: "PANO_01.DNG",
    dngBytes: 88_080_384,
    raw: { w: 12032, h: 4512 },
    preview: null,
    target: { w: 12032, h: 4512 },
    action: "skip",
    skipReason: "未找到可写入的内嵌预览（SubIFD）",
    exif: null,
  }),
  demoItem({
    id: "img_2502",
    stem: "IMG_2502",
    dngName: "IMG_2502.DNG",
    dngBytes: 46_137_344,
    jpgName: "IMG_2502.JPG",
    jpgBytes: 5_767_168,
    raw: { w: 4032, h: 3024 },
    preview: { w: 1008, h: 756, format: "jpeg" },
    target: { w: 4032, h: 3024 },
    action: "embed",
    exif: EXIF_OK(
      "LEICA Q3",
      "Summilux 1:1.7/28 ASPH.",
      "2026:05:02 17:48:03",
      "200",
      "1/320",
      "f/1.7",
      "28 mm"
    ),
    warnings: [],
  }),
];

function demoAnalyzeProgress(items) {
  // fake but plausible scan pacing
  const total = items.length;
  let done = 0;
  return new Promise((resolve) => {
    const tick = () => {
      done += 1;
      DEMO_HANDLERS.scan?.({
        done,
        total,
        current: items[Math.min(done - 1, total - 1)]?.dngName ?? "",
      });
      if (done >= total) resolve();
      else setTimeout(tick, 140 + Math.random() * 180);
    };
    setTimeout(tick, 220);
  });
}

export const DEMO_HANDLERS = { scan: null, job: null };

async function demoAnalyze(folder, options) {
  const items = FIXTURES.map((it) => ({
    ...it,
    dngPath: `${folder}\\${it.dngName}`,
    jpgPath: it.jpgName ? `${folder}\\${it.jpgName}` : null,
  })).filter((it) => (options?.includeSkipped === false ? it.action !== "skip" : true));

  await demoAnalyzeProgress(items);
  return {
    folder,
    scannedAt: new Date().toISOString(),
    items,
    summary: {
      dngCount: items.length,
      matched: items.filter((i) => i.exif?.match).length,
      rebuild: items.filter((i) => i.action === "embed" || i.action === "upscale").length,
      skip: items.filter((i) => i.action === "skip").length,
      bytesFreed: items.reduce((n, i) => n + (i.jpgBytes || 0), 0),
    },
  };
}

async function demoExecute(items, options) {
  const total = items.length;
  let ok = 0;
  let failed = 0;
  let freed = 0;
  const results = [];
  for (let i = 0; i < total; i++) {
    const it = items[i];
    await sleep(260 + Math.random() * 240);
    DEMO_HANDLERS.job?.({
      done: i,
      total,
      current: it.dngName,
      stage: it.action === "embed" ? "写入 JPG 预览" : it.action === "upscale" ? "放大预览图" : "清理 JPG",
      itemId: it.id,
    });
    const success = it.action !== "skip";
    if (success) {
      ok += 1;
      if (it.jpgPath && options?.deleteMode !== "keep") freed += it.jpgBytes || 0;
    } else failed += 1;
    results.push({
      id: it.id,
      ok: success,
      message: success ? "完成" : it.skipReason || "跳过",
      freed: it.jpgBytes || 0,
    });
    await sleep(120);
  }
  DEMO_HANDLERS.job?.({ done: total, total, current: "", stage: "done" });
  return {
    ok,
    failed,
    skipped: failed,
    freed,
    items: results,
    durationMs: Math.round(total * 420),
  };
}

/* demo thumbnails – abstract gradients so the sheet looks alive */
const SCENES = [
  ["#2b3a67", "#8aa7c9", "#e8d3a3"],
  ["#3d2b1f", "#9c6b4a", "#f0c987"],
  ["#12302e", "#3f7366", "#cfe3d4"],
  ["#40203a", "#8f5578", "#f2c6c2"],
  ["#1f2a44", "#5d7fa3", "#dbe6f0"],
  ["#3a2f1b", "#a08a4c", "#eadfb8"],
  ["#2a1f33", "#6d4d8c", "#dcc8ee"],
  ["#1b2b23", "#4e7a5c", "#cfe0c3"],
];

function demoThumb(seed, label) {
  const s = SCENES[Math.abs(hash(seed)) % SCENES.length];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">
    <defs>
      <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="${s[0]}"/><stop offset="1" stop-color="${s[1]}"/>
      </linearGradient>
      <linearGradient id="hill" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="${s[2]}"/><stop offset="1" stop-color="${s[1]}"/>
      </linearGradient>
    </defs>
    <rect width="400" height="300" fill="url(#sky)"/>
    <circle cx="292" cy="96" r="34" fill="${s[2]}" opacity=".9"/>
    <path d="M0 208 C90 168 150 214 224 190 C300 165 344 196 400 176 L400 300 L0 300Z" fill="url(#hill)" opacity=".82"/>
    <path d="M0 244 C76 214 152 252 236 232 C310 214 356 238 400 226 L400 300 L0 300Z" fill="${s[0]}" opacity=".55"/>
    <text x="16" y="284" font-family="Segoe UI, sans-serif" font-size="13" fill="#ffffff" opacity=".8">${label}</text>
  </svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

function hash(str) {
  let h = 0;
  for (let i = 0; i < str.length; i++) h = (h << 5) - h + str.charCodeAt(i);
  return h;
}

function demoThumbs(dngPath, jpgPath) {
  const name = (dngPath || "").split(/[\\/]/).pop() || "DNG";
  return {
    dng: demoThumb(dngPath || name, "DNG PREVIEW"),
    jpg: jpgPath ? demoThumb(jpgPath, "JPG") : null,
  };
}
