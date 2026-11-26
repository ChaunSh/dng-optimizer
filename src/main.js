import "./styles/tokens.css";
import "./styles/layout.css";
import "./styles/components.css";
import "./styles/animations.css";

import { icon } from "./icons.js";
import { applyScheme, SEED_PRESETS } from "./color.js";
import * as api from "./api.js";

/* ------------------------------------------------------------------ */
/* state                                                               */
/* ------------------------------------------------------------------ */
const LS_KEY = "dng-optimizer.prefs.v1";

const loadPrefs = () => {
  try {
    return JSON.parse(localStorage.getItem(LS_KEY) || "{}");
  } catch {
    return {};
  }
};
const savePrefs = () => {
  localStorage.setItem(
    LS_KEY,
    JSON.stringify({
      themeMode: state.themeMode,
      seed: state.seed,
      folder: state.folder,
      options: state.options,
    })
  );
};

const prefs = loadPrefs();

const state = {
  folder: prefs.folder || "",
  options: { ...api.DEFAULT_OPTIONS, ...(prefs.options || {}) },
  themeMode: prefs.themeMode || "system",
  seed: prefs.seed || SEED_PRESETS[0].hex,
  analysis: null,
  scanning: false,
  scan: { done: 0, total: 0, current: "" },
  job: null,
  cancelling: false,
  filter: "all",
  selection: new Set(),
  doneIds: new Set(),
  failed: new Map(),
  detailId: null,
  detailThumbs: null,
  thumbs: new Map(),
  snackbar: null,
  popover: null,
  report: null,
  advancedOpen: false,
  error: null,
  limit: 400,
};

let snackbarTimer = null;
let thumbObserver = null;
let thumbQueue = [];
let thumbActive = 0;

/* ------------------------------------------------------------------ */
/* helpers                                                             */
/* ------------------------------------------------------------------ */
const $ = (sel, root = document) => root.querySelector(sel);
const esc = (s) =>
  String(s ?? "").replace(/[&<>"']/g, (c) => ({
    "&": "&amp;",
    "<": "&lt;",
    ">": "&gt;",
    '"': "&quot;",
    "'": "&#39;",
  }[c]));

function fmtBytes(n) {
  if (!n || n <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let v = n;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  return `${v >= 100 || i === 0 ? Math.round(v) : v.toFixed(1)} ${units[i]}`;
}

const fmtDims = (d) => (d && d.w ? `${d.w}×${d.h}` : "—");

function fmtClock(iso) {
  try {
    const d = new Date(iso);
    return d.toLocaleTimeString("zh-CN", { hour12: false });
  } catch {
    return "";
  }
}

const ACTION_META = {
  embed: { label: "删除 JPG · 写入预览", badge: "badge--both" },
  upscale: { label: "重建预览", badge: "badge--preview" },
  delete: { label: "仅删除 JPG", badge: "badge--delete" },
  skip: { label: "跳过", badge: "badge--skip" },
};

/** The action as the current options would carry it out. */
function effectiveAction(item) {
  if (!item) return "skip";
  if (item.action === "delete" && state.options.deleteMode === "keep") return "skip";
  return item.action;
}

function actionBadge(item) {
  if (state.doneIds.has(item.id)) {
    return `<span class="badge badge--done">${icon("check", 12)} 已完成</span>`;
  }
  if (state.failed.has(item.id)) {
    return `<span class="badge badge--warn">${icon("warning", 12)} 失败</span>`;
  }
  const act = effectiveAction(item);
  if (act === "embed" && state.options.deleteMode === "keep") {
    return `<span class="badge badge--preview">${icon("image", 11)} 写入预览</span>`;
  }
  const meta = ACTION_META[act] || ACTION_META.skip;
  if (act === "skip" && state.options.deleteMode === "keep" && item.action === "delete") {
    return `<span class="badge badge--skip">保留 JPG</span>`;
  }
  return `<span class="badge ${meta.badge}">${meta.label}</span>`;
}

const isActionable = (item) => effectiveAction(item) !== "skip";

function visibleItems() {
  const items = state.analysis?.items || [];
  if (state.filter === "todo") return items.filter((i) => isActionable(i));
  if (state.filter === "skip") return items.filter((i) => !isActionable(i));
  return items;
}

function selectedItems() {
  if (!state.analysis) return [];
  return state.analysis.items.filter(
    (i) =>
      state.selection.has(i.id) && isActionable(i) && !state.doneIds.has(i.id)
  );
}

function bytesToFree() {
  return selectedItems().reduce((n, i) => {
    const willDelete =
      !!i.jpgPath &&
      state.options.deleteMode !== "keep" &&
      (i.action === "embed" || i.action === "delete");
    return n + (willDelete ? i.jpgBytes || 0 : 0);
  }, 0);
}

function deleteCount(items) {
  if (state.options.deleteMode === "keep") return 0;
  return items.filter(
    (i) => i.jpgPath && (i.action === "embed" || i.action === "delete")
  ).length;
}

function rebuildCount(items) {
  return items.filter((i) => {
    const a = effectiveAction(i);
    return a === "embed" || a === "upscale";
  }).length;
}

/* ------------------------------------------------------------------ */
/* theme                                                               */
/* ------------------------------------------------------------------ */
const mediaDark = window.matchMedia("(prefers-color-scheme: dark)");

function isDark() {
  if (state.themeMode === "dark") return true;
  if (state.themeMode === "light") return false;
  return mediaDark.matches;
}

function applyTheme() {
  applyScheme(state.seed, isDark());
  const btn = $('[data-action="toggle-theme"] svg');
  if (btn) btn.outerHTML = isDark() ? icon("sun", 19) : icon("moon", 19);
}

mediaDark.addEventListener("change", () => {
  if (state.themeMode === "system") applyTheme();
});

/* ------------------------------------------------------------------ */
/* toast                                                               */
/* ------------------------------------------------------------------ */
function toast(text, { actionLabel, onAction, duration = 5200 } = {}) {
  const entry = { text, actionLabel, onAction, id: Math.random() };
  state.snackbar = entry;
  renderSnackbar();
  clearTimeout(snackbarTimer);
  snackbarTimer = setTimeout(() => {
    if (state.snackbar !== entry) return;
    state.snackbar = null;
    renderSnackbar();
  }, duration);
}

function renderSnackbar() {
  const el = $("#snackbar");
  if (!el) return;
  const sb = state.snackbar;
  if (!sb) {
    el.classList.remove("is-open");
    setTimeout(() => {
      if (!state.snackbar) el.innerHTML = "";
    }, 320);
    return;
  }
  el.innerHTML = `
    <div class="snackbar__text">${sb.text}</div>
    ${sb.actionLabel ? `<button class="snackbar__action" data-action="snackbar-action">${esc(sb.actionLabel)}</button>` : ""}
    <button class="icon-btn" data-action="close-snackbar" aria-label="关闭">${icon("close", 16)}</button>
  `;
  requestAnimationFrame(() => el.classList.add("is-open"));
}

/* ------------------------------------------------------------------ */
/* shell                                                               */
/* ------------------------------------------------------------------ */
function shellHtml() {
  const demoTag = api.IS_DESKTOP
    ? ""
    : `<span class="brand__tag" data-tip="浏览器预览模式：数据为演示内容">DEMO</span>`;
  const winControls = api.IS_DESKTOP
    ? `<div class="win-controls">
         <button class="win-btn" data-action="win-min" aria-label="最小化">${icon("minimize", 15)}</button>
         <button class="win-btn" data-action="win-max" aria-label="最大化">${icon("maximize", 13)}</button>
         <button class="win-btn win-btn--close" data-action="win-close" aria-label="关闭">${icon("close", 15)}</button>
       </div>`
    : "";

  return `
  <header class="titlebar">
    <div class="brand">
      <div class="brand__mark">${icon("aperture", 15)}</div>
      <span class="brand__name">DNG Optimizer</span>
      <span class="brand__tag">0.1</span>
    </div>
    <div class="titlebar__drag" data-tauri-drag-region></div>
    <div class="titlebar__tools">
      ${demoTag}
      <button class="icon-btn" data-action="toggle-theme" data-tip="深浅色">${icon(isDark() ? "sun" : "moon", 19)}</button>
      <button class="icon-btn" data-action="palette" data-tip="主题色">${icon("palette", 19)}</button>
      <div class="titlebar__divider"></div>
      ${winControls}
    </div>
  </header>

  <div class="workspace">
    <aside class="sidebar" id="sidebar"></aside>
    <main class="main">
      <div id="plan-head"></div>
      <div id="stats"></div>
      <div class="list-wrap" id="list-wrap"></div>
      <footer class="dock" id="dock"></footer>
    </main>
  </div>

  <div class="scrim" id="scrim"></div>
  <aside class="sheet" id="sheet" aria-hidden="true"></aside>
  <div class="snackbar" id="snackbar"></div>
  <div id="popover-root"></div>
  `;
}

/* ------------------------------------------------------------------ */
/* sidebar                                                             */
/* ------------------------------------------------------------------ */
function heroHtml() {
  return `
  <section class="hero anim-rise" style="--delay:20ms">
    <div class="hero__ring"></div>
    <div class="hero__eyebrow">RAW WORKFLOW</div>
    <h1 class="hero__title">清理重复，<br><em>重建预览。</em></h1>
    <p class="hero__sub">找出同名且 EXIF 一致的 JPG，并把它的全分辨率画面写回 DNG 内嵌预览。</p>
    <div class="hero__chip">${icon("shield", 13)} 原图可备份 · 预览可随时重建</div>
  </section>`;
}

function folderCardHtml() {
  const folder = state.folder;
  const counts = state.analysis?.summary;
  const placeholder = !folder
    ? `<div class="dropzone" data-action="pick-folder" id="dropzone">
         <div class="dropzone__icon">${icon("folderOpen", 21)}</div>
         <div class="dropzone__title">拖入文件夹，或点击选择</div>
         <div class="dropzone__hint">只扫描该文件夹中的 .dng 与同名 .jpg</div>
       </div>`
    : `<div class="folder-path" title="${esc(folder)}">
         <span style="color:var(--primary);display:grid;place-items:center">${icon("folder", 15)}</span>
         <span class="folder-path__text">${esc(folder)}</span>
       </div>
       <div class="folder-stats">
         <span class="mini-chip">${icon("layers", 12)} <b>${counts ? counts.dngCount : "—"}</b> DNG</span>
         <span class="mini-chip">${icon("image", 12)} <b>${counts ? counts.matched : "—"}</b> 匹配 JPG</span>
         <span class="mini-chip">${icon("clock", 12)} ${state.scanning ? "分析中" : counts ? "已分析" : "未分析"}</span>
       </div>`;
  return `
  <section class="card anim-rise" style="--delay:90ms">
    <div class="card__head">
      <div class="card__title">${icon("folderOpen", 16)} 工作文件夹</div>
      ${folder ? `<button class="btn btn--text btn--sm" data-action="pick-folder">更换</button>` : ""}
    </div>
    ${placeholder}
  </section>`;
}

function segGroup(name, options, value) {
  return `<div class="segmented" data-group="${name}" role="tablist">${options
    .map(
      (o) =>
        `<button role="tab" class="segmented__item" data-action="set-${name}" data-value="${o.value}" aria-selected="${value === o.value}">
           ${esc(o.label)}${o.count !== undefined ? `<span class="segmented__count">${o.count}</span>` : ""}
         </button>`
    )
    .join("")}</div>`;
}

function optionSwitch(key, name, hint) {
  return `
  <div class="opt-row">
    <div class="opt-label">
      <span class="opt-label__name">${name}</span>
      <span class="opt-label__hint">${hint}</span>
    </div>
    <button class="switch" role="switch" aria-checked="${!!state.options[key]}" data-action="toggle-opt" data-opt="${key}" aria-label="${name}">
      <span class="switch__thumb"></span>
    </button>
  </div>`;
}

function optionsCardHtml() {
  const o = state.options;
  return `
  <section class="card anim-rise" style="--delay:150ms">
    <div class="card__head">
      <div class="card__title">${icon("tune", 16)} 处理选项</div>
      <span class="card__hint">${o.deleteMode === "trash" ? "可撤销" : o.deleteMode === "permanent" ? "不可撤销" : "不删除"}</span>
    </div>

    <div class="opt-row opt-row--tight">
      <div class="opt-label">
        <span class="opt-label__name">JPG 清理</span>
        <span class="opt-label__hint">EXIF 一致时</span>
      </div>
      ${segGroup("deleteMode", [
        { value: "trash", label: "回收站" },
        { value: "permanent", label: "永久删除" },
        { value: "keep", label: "保留" },
      ], o.deleteMode)}
    </div>

    ${optionSwitch("backup", "备份 DNG 原图", "写入前复制到 .dngopt-backup")}
    ${optionSwitch("forceRebuild", "强制重建预览", "即使预览已是原始分辨率")}

    <details class="advanced" ${state.advancedOpen ? "open" : ""}>
      <summary>${icon("tune", 13)} 高级与扫描范围 ${icon("chevronDown", 15)}</summary>
      ${optionSwitch("recursive", "包含子文件夹", "递归扫描所有层级")}
      <div class="opt-row">
        <div class="opt-label">
          <span class="opt-label__name">EXIF 时间容差</span>
          <span class="opt-label__hint">拍摄时间允许的偏差</span>
        </div>
        <div class="stepper">
          <button class="stepper__btn" data-action="tolerance-dec" ${o.timeToleranceSec <= 0 ? "disabled" : ""} aria-label="减少">${icon("minus", 14)}</button>
          <span class="stepper__value numeric">${o.timeToleranceSec} s</span>
          <button class="stepper__btn" data-action="tolerance-inc" ${o.timeToleranceSec >= 10 ? "disabled" : ""} aria-label="增加">${icon("plus", 14)}</button>
        </div>
      </div>
      <div class="opt-row">
        <div class="opt-label">
          <span class="opt-label__name">预览质量</span>
          <span class="opt-label__hint">重新编码 JPEG 的质量</span>
        </div>
        <div class="slider">
          <input type="range" min="80" max="100" step="1" value="${o.jpegQuality}" data-input="quality" aria-label="预览质量" style="--fill:${((o.jpegQuality - 80) / 20) * 100}%" />
          <span class="slider__value">${o.jpegQuality}</span>
        </div>
      </div>
    </details>
  </section>`;
}

function sidebarHtml() {
  const scanning = state.scanning;
  return `
    <div class="sidebar__scroll">
      ${heroHtml()}
      ${folderCardHtml()}
      ${optionsCardHtml()}
    </div>
    <div class="sidebar__foot">
      <button class="btn btn--filled btn--xl btn--block" data-action="analyze" ${(!state.folder || scanning) ? "disabled" : ""}>
        ${scanning
          ? `<span class="loader-shape" style="width:18px;height:18px;border-radius:6px"></span> 正在分析…`
          : `${icon("scan", 20)} ${state.analysis ? "重新分析" : "开始分析"}`}
      </button>
      <p class="sidebar__foot-hint">分析只读取文件，不会修改任何内容</p>
    </div>`;
}

/* ------------------------------------------------------------------ */
/* plan head / stats                                                   */
/* ------------------------------------------------------------------ */
function planHeadHtml() {
  const a = state.analysis;
  const items = a?.items || [];
  const sub = state.scanning
    ? `正在读取 · ${state.scan.done}/${state.scan.total || "?"}`
    : a
      ? `${items.length} 个 DNG · 扫描于 ${fmtClock(a.scannedAt)}`
      : "选择文件夹并开始分析";
  return `
  <div class="plan-head">
    <div class="plan-head__title">
      <h2>处理计划</h2>
      <span class="plan-head__sub">${esc(sub)}</span>
    </div>
    <div class="plan-head__tools">
      ${segGroup("filter", [
        { value: "all", label: "全部", count: items.length },
        { value: "todo", label: "待处理", count: items.filter(isActionable).length },
        { value: "skip", label: "跳过", count: items.filter((i) => !isActionable(i)).length },
      ], state.filter)}
      <button class="icon-btn icon-btn--sm" data-action="select-all" data-tip="全选 / 全不选">${icon("selectAll", 18)}</button>
    </div>
  </div>`;
}

function statsHtml() {
  const items = state.analysis?.items || [];
  let tiles;
  if (state.report) {
    tiles = [
      { value: items.length, label: "DNG 文件", icon: "layers", accent: false },
      { value: state.doneIds.size, label: "处理完成", icon: "check", accent: true },
      { value: state.failed.size, label: "处理失败", icon: "warning", accent: false },
      { value: items.filter((i) => !isActionable(i)).length, label: "跳过 / 无操作", icon: "info", accent: false },
    ];
  } else {
    const dngCount = items.length;
    const matched = items.filter((i) => i.exif?.match).length;
    const rebuild = rebuildCount(items);
    const skip = items.filter((i) => !isActionable(i)).length;
    tiles = [
      { value: dngCount, label: "DNG 文件", icon: "layers", accent: false },
      { value: matched, label: "EXIF 匹配的 JPG", icon: "image", accent: true },
      { value: rebuild, label: "将重建预览", icon: "sparkle", accent: false },
      { value: skip, label: "跳过 / 无法处理", icon: "info", accent: false },
    ];
  }
  return `<div class="stats anim-rise" style="--delay:60ms">${tiles
    .map(
      (t, i) => `
      <div class="stat anim-rise ${t.accent ? "stat--accent" : ""}" style="--delay:${60 + i * 45}ms">
        <div class="stat__icon">${icon(t.icon, 15)}</div>
        <div class="stat__value numeric ${state.analysis ? "" : "stat__value--muted"}">${state.analysis ? t.value : "—"}</div>
        <div class="stat__label">${t.label}</div>
      </div>`
    )
    .join("")}</div>`;
}

/* ------------------------------------------------------------------ */
/* list                                                                */
/* ------------------------------------------------------------------ */
function skeletonHtml() {
  const rows = Array.from({ length: 5 })
    .map(
      () => `
      <div class="skeleton-row">
        <div class="sk" style="width:22px;height:22px;border-radius:7px"></div>
        <div class="sk" style="width:54px;height:54px;border-radius:14px"></div>
        <div style="display:flex;flex-direction:column;gap:8px">
          <div class="sk" style="width:42%;height:12px"></div>
          <div class="sk" style="width:66%;height:10px"></div>
          <div class="sk" style="width:30%;height:10px"></div>
        </div>
        <div class="sk" style="width:22px;height:22px;border-radius:50%"></div>
      </div>`
    )
    .join("");
  return rows;
}

function emptyHtml({ title, text, cta }) {
  return `
  <div class="empty anim-rise">
    <div class="empty__art">
      <div class="empty__blob"></div>
      ${icon("aperture", 40)}
    </div>
    <div class="empty__title">${esc(title)}</div>
    <p class="empty__text">${esc(text)}</p>
    ${cta ? `<button class="btn btn--tonal" data-action="${cta.action}">${cta.icon ? icon(cta.icon, 18) : ""}${esc(cta.label)}</button>` : ""}
  </div>`;
}

function exifChip(item) {
  if (!item.jpgPath) {
    return `<span class="chip chip--muted">${icon("info", 12)} 无同名 JPG</span>`;
  }
  if (item.exif?.match) {
    return `<span class="chip chip--ok">${icon("check", 12)} EXIF 一致</span>`;
  }
  return `<span class="chip chip--bad">${icon("warning", 12)} EXIF 不一致</span>`;
}

function rowHtml(item, index) {
  const selected = state.selection.has(item.id);
  const skipped = !isActionable(item);
  const prev = item.preview ? fmtDims(item.preview) : "无预览";
  const target = fmtDims(item.target);
  const cached = state.thumbs.get(item.dngPath);
  const thumb = cached
    ? `<img src="${cached}" alt="" loading="lazy" />`
    : `${icon("image", 18)}`;
  return `
  <article class="row ${selected ? "is-selected" : ""} ${skipped ? "is-skipped" : ""}" data-open="${esc(item.id)}" style="--i:${index}" tabindex="0" role="button" aria-label="${esc(item.dngName)} 详情">
    <button class="check" role="checkbox" aria-checked="${selected}" data-action="toggle-select" data-id="${esc(item.id)}" ${skipped || state.doneIds.has(item.id) ? "disabled" : ""} aria-label="选择 ${esc(item.dngName)}">${icon("check", 15)}</button>
    <div class="row__thumb" data-thumb="${esc(item.dngPath)}" data-jpg="${esc(item.jpgPath || "")}">${thumb}</div>
    <div class="row__body">
      <div class="row__line1">
        <span class="row__name">${esc(item.dngName)}</span>
        ${actionBadge(item)}
        ${item.warnings?.length ? `<span class="badge badge--warn" title="${esc(item.warnings.join("\n"))}">${icon("warning", 11)}</span>` : ""}
      </div>
      <div class="row__meta">
        <span>${fmtBytes(item.dngBytes)}</span>
        <i class="dot"></i>
        <span class="row__dims">${prev} <span class="arrow">→</span> <b>${target}</b></span>
        <i class="dot"></i>
        ${exifChip(item)}
        ${item.jpgBytes ? `<i class="dot"></i><span>JPG ${fmtBytes(item.jpgBytes)}</span>` : ""}
      </div>
    </div>
    <div class="row__chevron">${icon("chevronRight", 17)}</div>
  </article>`;
}

function listHtml() {
  if (state.scanning) {
    return `<div class="list">${skeletonHtml()}</div>`;
  }
  if (!state.analysis) {
    return emptyHtml({
      title: "还没有处理计划",
      text: "选择一个文件夹，程序会找出同名且 EXIF 一致的 JPG，并把它的全分辨率画面写回 DNG 内嵌预览。",
      cta: state.folder
        ? { action: "analyze", label: "开始分析", icon: "scan" }
        : { action: "pick-folder", label: "选择文件夹", icon: "folderOpen" },
    });
  }
  const items = visibleItems();
  if (!items.length) {
    return emptyHtml({
      title: state.filter === "skip" ? "没有被跳过的项目" : "当前筛选下没有项目",
      text:
        state.filter === "skip"
          ? "所有 DNG 都能处理。"
          : "试试切换到「全部」查看完整列表，或调整处理选项后重新分析。",
      cta: { action: "filter-all", label: "查看全部", icon: "grid" },
    });
  }
  const shown = items.slice(0, state.limit);
  const more = items.length - shown.length;
  return `
  <div class="list" id="list">
    ${shown.map((it, i) => rowHtml(it, i)).join("")}
    ${more > 0 ? `<div class="list__more">还有 ${more} 项未显示 · 使用筛选缩小范围</div>` : ""}
  </div>`;
}

/* ------------------------------------------------------------------ */
/* dock                                                                */
/* ------------------------------------------------------------------ */
function dockHtml() {
  const items = state.analysis?.items || [];
  const sel = selectedItems();
  let busy = false;
  let pct = 0;
  let title = "";
  let meta = "";
  let actions = "";

  if (state.scanning) {
    busy = true;
    pct = state.scan.total ? (state.scan.done / state.scan.total) * 100 : 8;
    title = `<span class="loader-shape" style="width:18px;height:18px;color:var(--primary);border-radius:6px"></span><span>正在分析文件夹…</span>`;
    meta = `<span>${state.scan.done} / ${state.scan.total || "?"} 个文件</span><i class="dot"></i><span>${esc(state.scan.current || "读取目录")}</span>`;
    actions = `<button class="btn btn--outlined" data-action="cancel">停止</button>`;
  } else if (state.job) {
    busy = true;
    pct = state.job.total ? (state.job.done / state.job.total) * 100 : 0;
    title = `<span class="loader-shape" style="width:18px;height:18px;color:var(--primary);border-radius:6px"></span><span>${state.cancelling ? "正在停止…" : esc(state.job.stage || "正在执行")}</span>`;
    meta = `<span>${state.job.done} / ${state.job.total}</span><i class="dot"></i><span>${esc(state.job.current || "")}</span>`;
    actions = `<button class="btn btn--outlined" data-action="cancel" ${state.cancelling ? "disabled" : ""}>停止</button>`;
  } else if (state.report && selectedItems().length === 0) {
    const r = state.report;
    title = `<span>${icon("check", 16)} 完成 · ${r.ok ?? 0} 项处理成功${r.failed ? `，${r.failed} 项失败` : ""}</span>`;
    meta = `<span>释放 <b>${fmtBytes(r.freed || 0)}</b></span><i class="dot"></i><span>用时 ${((r.durationMs || 0) / 1000).toFixed(1)} s</span>`;
    actions = `<button class="btn btn--text" data-action="analyze">重新分析</button>
      <button class="btn btn--filled btn--lg" data-action="open-folder">${icon("folderOpen", 18)} 打开文件夹</button>`;
  } else if (state.analysis) {
    const n = sel.length;
    const rebuilt = rebuildCount(sel);
    const del = deleteCount(sel);
    title = `<span>${n ? `已选择 ${n} 项` : "未选择任何项目"}</span>`;
    meta = `<span>将删除 <b>${del}</b> 个 JPG</span><i class="dot"></i><span>重建 <b>${rebuilt}</b> 个预览</span><i class="dot"></i><span>预计释放 <b>${fmtBytes(bytesToFree())}</b></span>`;
    actions = `${n ? `<button class="btn btn--text" data-action="clear-selection">清除</button>` : ""}
      <button class="btn btn--filled btn--lg" data-action="execute" ${n ? "" : "disabled"}>${icon("play", 18)} 执行选中项</button>`;
  } else {
    title = `<span>等待分析</span>`;
    meta = `<span>选择文件夹</span><i class="dot"></i><span>分析计划</span><i class="dot"></i><span>确认执行</span>`;
    actions = `<button class="btn btn--tonal btn--lg" data-action="pick-folder">${icon("folderOpen", 18)} 选择文件夹</button>`;
  }

  return `
  <div class="dock__bar"><div class="dock__bar-fill" style="width:${pct}%"></div></div>
  <div class="dock__info">
    <div class="dock__title">${title}</div>
    <div class="dock__meta">${meta}</div>
  </div>
  <div class="dock__actions">${actions}</div>`;
}

/* ------------------------------------------------------------------ */
/* detail sheet                                                        */
/* ------------------------------------------------------------------ */
function detailItem() {
  return state.analysis?.items.find((i) => i.id === state.detailId) || null;
}

function sheetHtml() {
  const item = detailItem();
  if (!item) return "";
  const t = state.detailThumbs;
  const thumbs = `
    <div class="thumb-pair">
      <div class="thumb-card">
        ${t?.dng ? `<img src="${t.dng}" alt="DNG 内嵌预览" />` : `<span class="spinner" style="color:var(--on-surface-variant)"></span>`}
        <span class="thumb-card__tag">DNG 预览</span>
        <span class="thumb-card__dims">${item.preview ? fmtDims(item.preview) : "无"}</span>
      </div>
      <div class="thumb-card">
        ${t?.jpg ? `<img src="${t.jpg}" alt="JPG" />` : item.jpgPath ? (t ? `<span class="thumb-empty">JPG 已删除<br>或不可读</span>` : `<span class="spinner" style="color:var(--on-surface-variant)"></span>`) : `<span class="thumb-empty">无同名 JPG</span>`}
        <span class="thumb-card__tag">同名 JPG</span>
        <span class="thumb-card__dims">${item.jpgBytes ? fmtBytes(item.jpgBytes) : "—"}</span>
      </div>
    </div>`;

  const exifRows = (item.exif?.fields || [])
    .map((f) => {
      const dot =
        f.status === "match" ? "ok" : f.status === "differ" ? "bad" : "na";
      const one = f.status === "missing";
      const values = one
        ? `<span class="exif-row__v">${esc(f.dng ?? f.jpg ?? "—")}</span><span class="exif-row__v exif-row__v--muted">仅${f.dng ? " DNG" : " JPG"} 存在</span>`
        : `<span class="exif-row__v">${esc(f.dng ?? "—")}</span>${
            f.status === "differ"
              ? `<span class="exif-row__v exif-row__v--muted">JPG ${esc(f.jpg ?? "—")}</span>`
              : ""
          }`;
      return `<div class="exif-row">
        <span class="exif-row__label"><i class="exif-row__dot exif-row__dot--${dot}"></i>${esc(f.name)}</span>
        <span class="exif-row__values">${values}</span>
      </div>`;
    })
    .join("");

  const exifBlock = item.exif
    ? `<div class="sheet__section">
         <div class="sheet__section-title">EXIF 对照</div>
         <div class="exif-table">${exifRows}</div>
       </div>`
    : `<div class="sheet__section">
         <div class="sheet__section-title">EXIF 对照</div>
         <div class="kv"><div class="kv__row"><span class="kv__key">同名 JPG</span><span class="kv__value">未找到</span></div></div>
       </div>`;

  const warnings = item.warnings?.length
    ? `<div class="sheet__section">
         <div class="sheet__section-title">提示</div>
         <div class="kv">${item.warnings
           .map(
             (w) =>
               `<div class="kv__row"><span class="kv__key" style="display:flex;gap:7px;align-items:center;white-space:normal">${icon("warning", 13)}${esc(w)}</span></div>`
           )
           .join("")}</div>
       </div>`
    : "";

  return `
  <div class="sheet__head">
    <div class="sheet__title">
      <span class="sheet__name">${esc(item.dngName)}</span>
      <span class="sheet__sub">${fmtBytes(item.dngBytes)} · ${fmtDims(item.raw)} · ${effectiveAction(item) === "skip" ? "跳过" : ACTION_META[effectiveAction(item)]?.label}</span>
    </div>
    <button class="icon-btn" data-action="close-sheet" aria-label="关闭">${icon("close", 18)}</button>
  </div>
  <div class="sheet__body">
    ${thumbs}
    ${state.doneIds.has(item.id) ? `<div class="chip chip--ok" style="align-self:flex-start">${icon("check", 13)} 已处理完成</div>` : ""}
    ${state.failed.has(item.id) ? `<div class="chip chip--bad" style="align-self:flex-start">${icon("warning", 13)} ${esc(state.failed.get(item.id))}</div>` : ""}
    <div class="sheet__section">
      <div class="sheet__section-title">处理摘要</div>
      <div class="kv">
        <div class="kv__row"><span class="kv__key">内嵌预览</span><span class="kv__value">${item.preview ? fmtDims(item.preview) : "无"}</span></div>
        <div class="kv__row"><span class="kv__key">目标分辨率</span><span class="kv__value">${fmtDims(item.target)}</span></div>
        <div class="kv__row"><span class="kv__key">写入来源</span><span class="kv__value">${item.action === "embed" ? "同名 JPG" : item.action === "upscale" ? "放大内嵌预览" : item.action === "delete" ? "无需写入" : "—"}</span></div>
        <div class="kv__row"><span class="kv__key">JPG 处理</span><span class="kv__value">${
          item.jpgPath
            ? state.options.deleteMode === "keep"
              ? "保留"
              : state.options.deleteMode === "trash"
                ? "移入回收站"
                : "永久删除"
            : "无"
        }</span></div>
        <div class="kv__row"><span class="kv__key">预计释放</span><span class="kv__value">${item.jpgPath && state.options.deleteMode !== "keep" ? fmtBytes(item.jpgBytes || 0) : "—"}</span></div>
      </div>
    </div>
    ${exifBlock}
    ${warnings}
    <div class="sheet__section">
      <div class="sheet__section-title">文件位置</div>
      <div class="path-box">
        <span class="path-box__text" title="${esc(item.dngPath)}">${esc(item.dngPath)}</span>
        <button class="icon-btn icon-btn--sm" data-action="copy" data-path="${esc(item.dngPath)}" data-tip="复制路径">${icon("copy", 15)}</button>
      </div>
      ${item.jpgPath ? `<div class="path-box">
        <span class="path-box__text" title="${esc(item.jpgPath)}">${esc(item.jpgPath)}</span>
        <button class="icon-btn icon-btn--sm" data-action="copy" data-path="${esc(item.jpgPath)}" data-tip="复制路径">${icon("copy", 15)}</button>
      </div>` : ""}
    </div>
  </div>
  <div class="sheet__foot">
    <button class="btn btn--tonal btn--block" data-action="reveal" data-path="${esc(item.dngPath)}">${icon("external", 17)} 在资源管理器中显示</button>
  </div>`;
}

function renderSheet() {
  const sheet = $("#sheet");
  const scrim = $("#scrim");
  if (!sheet || !scrim) return;
  const open = !!state.detailId && !!detailItem();
  if (open) {
    sheet.innerHTML = sheetHtml();
    sheet.classList.add("is-open");
    sheet.setAttribute("aria-hidden", "false");
    scrim.classList.add("is-open");
    loadThumbsFor(state.detailId);
  } else {
    sheet.classList.remove("is-open");
    sheet.setAttribute("aria-hidden", "true");
    scrim.classList.remove("is-open");
    state.detailThumbs = null;
  }
}

async function loadThumbsFor(id) {
  const item = state.analysis?.items.find((i) => i.id === id);
  if (!item || state.detailThumbs) return;
  if (state.thumbs.has(item.dngPath)) {
    state.detailThumbs = {
      dng: state.thumbs.get(item.dngPath),
      jpg: item.jpgPath ? state.thumbs.get(item.jpgPath) || null : null,
    };
  }
  try {
    const res = await api.loadThumbs(item.dngPath, item.jpgPath);
    if (state.detailId !== id) return;
    state.detailThumbs = res;
    renderSheet();
  } catch {
    /* thumbnails are decorative */
  }
}

/* ------------------------------------------------------------------ */
/* popover                                                             */
/* ------------------------------------------------------------------ */
function renderPopover() {
  const root = $("#popover-root");
  if (!root) return;
  if (state.popover !== "palette") {
    root.innerHTML = "";
    return;
  }
  root.innerHTML = `
  <div class="popover" style="top:48px;right:14px">
    <div>
      <div class="popover__label">主题色</div>
      <div class="swatches" style="margin-top:8px">
        ${SEED_PRESETS.map(
          (s) =>
            `<button class="swatch" data-action="seed" data-seed="${s.hex}" style="background:${s.hex}" aria-selected="${state.seed.toLowerCase() === s.hex.toLowerCase()}" title="${esc(s.name)}" aria-label="${esc(s.name)}"></button>`
        ).join("")}
      </div>
    </div>
    <div class="divider"></div>
    <div>
      <div class="popover__label">外观</div>
      <div class="theme-options" style="margin-top:8px">
        ${[
          ["light", "浅色", "sun"],
          ["dark", "深色", "moon"],
          ["system", "跟随系统", "clock"],
        ]
          .map(
            ([v, label, ic]) =>
              `<button class="theme-option" data-action="theme-mode" data-value="${v}" aria-selected="${state.themeMode === v}">${icon(ic, 18)}<span>${label}</span></button>`
          )
          .join("")}
      </div>
    </div>
  </div>`;
}

/* ------------------------------------------------------------------ */
/* render                                                              */
/* ------------------------------------------------------------------ */
function renderSidebar() {
  const el = $("#sidebar");
  if (!el) return;
  el.innerHTML = sidebarHtml();
}

function renderMain() {
  const head = $("#plan-head");
  const stats = $("#stats");
  const list = $("#list-wrap");
  const dock = $("#dock");
  if (head) head.innerHTML = planHeadHtml();
  if (stats) stats.innerHTML = statsHtml();
  if (list) {
    const prevList = $("#list");
    const scroll = prevList ? prevList.scrollTop : 0;
    list.innerHTML = listHtml();
    const nextList = $("#list");
    if (nextList) nextList.scrollTop = scroll;
    observeThumbs();
  }
  if (dock) renderDock(dock);
}

function renderDock(dock) {
  dock.innerHTML = dockHtml();
  dock.classList.toggle("is-busy", state.scanning || !!state.job);
}

function render() {
  renderSidebar();
  renderMain();
  renderSheet();
  renderSnackbar();
  renderPopover();
  applyThemeIfNeeded();
}

let lastDark = null;
function applyThemeIfNeeded() {
  if (lastDark !== isDark()) {
    lastDark = isDark();
    applyTheme();
  }
}

/* ------------------------------------------------------------------ */
/* thumbnails                                                          */
/* ------------------------------------------------------------------ */
function observeThumbs() {
  thumbObserver?.disconnect();
  const nodes = document.querySelectorAll(".row__thumb[data-thumb]");
  if (!nodes.length) return;
  thumbObserver = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        const el = entry.target;
        thumbObserver.unobserve(el);
        queueThumb(el);
      }
    },
    { root: $("#list"), rootMargin: "180px" }
  );
  nodes.forEach((n) => thumbObserver.observe(n));
}

function queueThumb(el) {
  thumbQueue.push(el);
  pumpThumbs();
}

async function pumpThumbs() {
  while (thumbActive < 2 && thumbQueue.length) {
    const el = thumbQueue.shift();
    const dng = el.dataset.thumb;
    const jpg = el.dataset.jpg || null;
    if (!dng) continue;
    if (state.thumbs.has(dng)) {
      el.innerHTML = `<img src="${state.thumbs.get(dng)}" alt="" loading="lazy" />`;
      continue;
    }
    thumbActive += 1;
    try {
      const res = await api.loadThumbs(dng, jpg);
      if (res?.dng) {
        state.thumbs.set(dng, res.dng);
        if (el.isConnected) el.innerHTML = `<img src="${res.dng}" alt="" loading="lazy" />`;
      }
      if (res?.jpg && jpg) state.thumbs.set(jpg, res.jpg);
    } catch {
      /* ignore */
    } finally {
      thumbActive -= 1;
      pumpThumbs();
    }
  }
}

/* ------------------------------------------------------------------ */
/* actions                                                             */
/* ------------------------------------------------------------------ */
async function pickFolder() {
  try {
    const folder = await api.pickFolder();
    if (!folder) return;
    state.folder = folder;
    state.analysis = null;
    state.selection.clear();
    state.doneIds.clear();
    state.failed.clear();
    state.thumbs.clear();
    state.report = null;
    savePrefs();
    render();
    runAnalyze();
  } catch (err) {
    toast(`无法选择文件夹：${esc(err)}`);
  }
}

async function runAnalyze() {
  if (!state.folder || state.scanning) return;
  state.scanning = true;
  state.analysis = null;
  state.report = null;
  state.selection.clear();
  state.doneIds.clear();
  state.failed.clear();
  state.thumbs.clear();
  state.scan = { done: 0, total: 0, current: "" };
  state.error = null;
  render();
  try {
    const res = await api.analyze(state.folder, state.options);
    state.analysis = res;
    state.selection = new Set(res.items.filter(isActionable).map((i) => i.id));
    state.scanning = false;
    render();
    const todo = res.items.filter(isActionable).length;
    toast(
      todo
        ? `分析完成：<b>${res.items.length}</b> 个 DNG，<b>${todo}</b> 项可处理`
        : `分析完成：没有发现可处理的 DNG`,
      { actionLabel: "查看跳过项", onAction: () => { state.filter = "skip"; render(); } }
    );
  } catch (err) {
    state.scanning = false;
    render();
    const message = String(err);
    if (message.includes("取消")) toast("已取消分析");
    else toast(`分析失败：${esc(message)}`, { duration: 8000 });
  }
}

async function runExecute() {
  const items = selectedItems();
  if (!items.length || state.job) return;
  state.job = { done: 0, total: items.length, current: "", stage: "准备中" };
  state.cancelling = false;
  state.report = null;
  state.snackbar = null;
  renderSnackbar();
  render();
  try {
    const report = await api.execute(items, state.options);
    state.job = null;
    for (const r of report.items || []) {
      if (r.ok) {
        state.doneIds.add(r.id);
        state.thumbs.delete(r.id);
      } else {
        state.failed.set(r.id, r.message || "失败");
      }
    }
    // successes are no longer selectable
    state.selection = new Set([...state.selection].filter((id) => !state.doneIds.has(id)));
    state.report = report;
    render();
    const ok = report.ok ?? 0;
    const failed = report.failed ?? 0;
    toast(
      `执行完成：<b>${ok}</b> 项成功${failed ? `，<b>${failed}</b> 项失败` : ""}${report.freed ? ` · 释放 <b>${fmtBytes(report.freed)}</b>` : ""}`,
      {
        actionLabel: state.folder ? "打开文件夹" : undefined,
        onAction: state.folder ? () => api.revealPath(state.folder) : undefined,
        duration: 8000,
      }
    );
  } catch (err) {
    state.job = null;
    render();
    toast(`执行失败：${esc(err)}`, { duration: 8000 });
  }
}

async function runCancel() {
  if (state.job) state.cancelling = true;
  render();
  try {
    await api.cancelCurrent();
  } catch {
    /* ignore */
  }
  if (!state.job) return;
  state.job = null;
  state.cancelling = false;
  render();
  toast("已停止");
}

function toggleSelect(id) {
  if (state.doneIds.has(id)) return;
  if (state.selection.has(id)) state.selection.delete(id);
  else state.selection.add(id);
  renderMain();
}

function toggleAll() {
  const items = visibleItems().filter(
    (i) => isActionable(i) && !state.doneIds.has(i.id)
  );
  const all = items.length > 0 && items.every((i) => state.selection.has(i.id));
  if (all) items.forEach((i) => state.selection.delete(i.id));
  else items.forEach((i) => state.selection.add(i.id));
  renderMain();
}

function setOption(key, value) {
  state.options[key] = value;
  savePrefs();
  render();
}

function openDetail(id) {
  state.detailId = id;
  state.detailThumbs = null;
  renderSheet();
}

function closeDetail() {
  state.detailId = null;
  renderSheet();
}

function openPalette(anchor) {
  state.popover = state.popover === "palette" ? null : "palette";
  renderPopover();
}

/* ------------------------------------------------------------------ */
/* global event wiring                                                 */
/* ------------------------------------------------------------------ */
function handleAction(action, el) {
  switch (action) {
    case "pick-folder":
      pickFolder();
      break;
    case "analyze":
      runAnalyze();
      break;
    case "execute":
      runExecute();
      break;
    case "cancel":
      runCancel();
      break;
    case "toggle-select": {
      const id = el.dataset.id;
      if (id) toggleSelect(id);
      break;
    }
    case "select-all":
      toggleAll();
      break;
    case "set-filter": {
      state.filter = el.dataset.value;
      renderMain();
      break;
    }
    case "filter-all":
      state.filter = "all";
      renderMain();
      break;
    case "set-deleteMode":
      setOption("deleteMode", el.dataset.value);
      break;
    case "toggle-opt":
      setOption(el.dataset.opt, !state.options[el.dataset.opt]);
      break;
    case "tolerance-inc":
      setOption("timeToleranceSec", Math.min(10, state.options.timeToleranceSec + 1));
      break;
    case "tolerance-dec":
      setOption("timeToleranceSec", Math.max(0, state.options.timeToleranceSec - 1));
      break;
    case "toggle-theme": {
      const order = ["light", "dark", "system"];
      state.themeMode = order[(order.indexOf(state.themeMode) + 1) % order.length];
      lastDark = null;
      savePrefs();
      render();
      break;
    }
    case "theme-mode":
      state.themeMode = el.dataset.value;
      lastDark = null;
      savePrefs();
      render();
      break;
    case "palette":
      openPalette(el);
      break;
    case "seed":
      state.seed = el.dataset.seed;
      lastDark = null;
      savePrefs();
      render();
      break;
    case "close-sheet":
      closeDetail();
      break;
    case "close-snackbar":
      state.snackbar = null;
      renderSnackbar();
      break;
    case "snackbar-action": {
      const fn = state.snackbar?.onAction;
      state.snackbar = null;
      renderSnackbar();
      fn?.();
      break;
    }
    case "copy":
      api.copyText(el.dataset.path || "").then(
        () => toast("路径已复制"),
        () => toast("复制失败")
      );
      break;
    case "reveal":
      api.revealPath(el.dataset.path || "");
      break;
    case "open-folder":
      if (state.folder) api.revealPath(state.folder);
      break;
    case "clear-selection":
      state.selection.clear();
      renderMain();
      break;
    case "win-min":
      api.windowAction("minimize");
      break;
    case "win-max":
      api.windowAction("toggle-maximize");
      break;
    case "win-close":
      api.windowAction("close");
      break;
    default:
      break;
  }
}

document.addEventListener("click", (e) => {
  const actionEl = e.target.closest("[data-action]");
  if (actionEl) {
    handleAction(actionEl.dataset.action, actionEl);
    if (actionEl.dataset.action === "palette") e.stopPropagation();
    return;
  }
  const row = e.target.closest(".row[data-open]");
  if (row) {
    openDetail(row.dataset.open);
    return;
  }
  if (state.popover && !e.target.closest(".popover")) {
    state.popover = null;
    renderPopover();
  }
  if (e.target.id === "scrim") closeDetail();
});

document.addEventListener("input", (e) => {
  const input = e.target;
  if (input.dataset.input === "quality") {
    const v = Number(input.value);
    state.options.jpegQuality = v;
    input.style.setProperty("--fill", `${((v - 80) / 20) * 100}%`);
    const label = input.parentElement.querySelector(".slider__value");
    if (label) label.textContent = String(v);
  }
});

document.addEventListener("change", () => savePrefs());

document.addEventListener(
  "toggle",
  (e) => {
    if (e.target instanceof HTMLElement && e.target.classList.contains("advanced")) {
      state.advancedOpen = e.target.open;
    }
  },
  true
);

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    if (state.detailId) closeDetail();
    else if (state.popover) {
      state.popover = null;
      renderPopover();
    }
  }
  if (e.key === "Enter") {
    const row = e.target.closest?.(".row[data-open]");
    if (row && !e.target.closest?.(".check")) {
      e.preventDefault();
      openDetail(row.dataset.open);
    }
  }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
    if (state.analysis) {
      e.preventDefault();
      toggleAll();
    }
  }
});

/* title bar double click to maximise */
document.addEventListener("dblclick", (e) => {
  if (e.target.closest(".titlebar__drag") || e.target.closest(".brand")) {
    api.windowAction("toggle-maximize");
  }
});

/* ------------------------------------------------------------------ */
/* boot                                                                */
/* ------------------------------------------------------------------ */
async function boot() {
  const params = new URLSearchParams(window.location.search);
  const themeParam = params.get("theme");
  if (themeParam === "dark" || themeParam === "light") state.themeMode = themeParam;

  const app = $("#app");
  app.innerHTML = shellHtml();
  applyTheme();
  lastDark = isDark();
  render();
  renderPopover();

  api.listen("scan:progress", (p) => {
    state.scan = p;
    if (state.scanning) {
      const dock = $("#dock");
      if (dock) {
        const wasBusy = true;
        dock.innerHTML = dockHtml();
        dock.classList.toggle("is-busy", true);
        wasBusy;
      }
      const sub = $(".plan-head__sub");
      if (sub) sub.textContent = `正在读取 · ${p.done}/${p.total || "?"}`;
    }
  });

  api.listen("job:progress", (p) => {
    if (!state.job) return;
    state.job = { ...state.job, ...p };
    const dock = $("#dock");
    if (dock) {
      dock.innerHTML = dockHtml();
      dock.classList.add("is-busy");
    }
    // live row feedback
    if (p.itemId) {
      const row = document.querySelector(`.row[data-open="${CSS.escape(p.itemId)}"]`);
      if (row) row.dataset.busy = "1";
    }
  });

  api.onDragDrop((evt) => {
    const dz = $("#dropzone");
    if (evt.type === "over") {
      dz?.classList.add("is-over");
      $(".sidebar")?.classList.add("is-dragover");
    } else if (evt.type === "leave") {
      dz?.classList.remove("is-over");
    } else if (evt.type === "drop") {
      dz?.classList.remove("is-over");
      const first = (evt.paths || []).find((p) => p && !p.includes(".")) || evt.paths?.[0];
      if (first) {
        state.folder = first;
        state.analysis = null;
        state.selection.clear();
        state.thumbs.clear();
        savePrefs();
        render();
        runAnalyze();
      }
    }
  });

  // preload demo so the interface is reviewable in a plain browser
  if (!api.IS_DESKTOP) {
    if (params.get("demo") !== "0") {
      if (!state.folder) state.folder = "D:\\Photos\\2026-05 京都";
      state.options.backup = true;
      render();
      await runAnalyze();
      const detail = params.get("detail");
      if (detail) openDetail(detail);
      if (params.get("run") === "1") runExecute();
    }
  } else {
    try {
      const folder = await api.initialFolder();
      if (folder) {
        state.folder = folder;
        savePrefs();
        render();
        await runAnalyze();
      }
    } catch {
      /* no startup folder */
    }
  }
}

boot();
