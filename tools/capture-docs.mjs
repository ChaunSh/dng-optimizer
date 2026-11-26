// Drive the running app through the CDP endpoint and capture documentation shots.
import fs from "node:fs";

const endpoint = process.env.CDP || "http://127.0.0.1:9222";
const outDir = process.argv[2] || "docs";

const res = await fetch(`${endpoint}/json`);
const list = await res.json();
const page = list.find((t) => t.type === "page");
if (!page) throw new Error("no page target");

const ws = new WebSocket(page.webSocketDebuggerUrl);
let nextId = 0;
const pending = new Map();

await new Promise((resolve, reject) => {
  ws.addEventListener("open", resolve);
  ws.addEventListener("error", reject);
  ws.addEventListener("message", (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.id && pending.has(msg.id)) {
      const { resolve: r, reject: j } = pending.get(msg.id);
      pending.delete(msg.id);
      msg.error ? j(new Error(JSON.stringify(msg.error))) : r(msg.result);
    }
  });
});

const send = (method, params = {}) => {
  const id = ++nextId;
  ws.send(JSON.stringify({ id, method, params }));
  return new Promise((resolve, reject) => pending.set(id, { resolve, reject }));
};
const evalJs = async (expression) => {
  const r = await send("Runtime.evaluate", {
    expression,
    returnByValue: true,
    awaitPromise: true,
  });
  if (r.exceptionDetails) throw new Error(JSON.stringify(r.exceptionDetails));
  return r.result.value;
};
const shot = async (name) => {
  const { data } = await send("Page.captureScreenshot", { format: "png" });
  fs.writeFileSync(`${outDir}/${name}`, Buffer.from(data, "base64"));
  console.log("shot", name);
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const setTheme = async (theme) => {
  for (let i = 0; i < 4; i++) {
    const current = await evalJs("document.documentElement.dataset.theme");
    if (current === theme) return current;
    await evalJs(
      `(() => { const b = document.querySelector('[data-action="toggle-theme"]'); if (b) b.click(); return true; })()`
    );
    await sleep(250);
  }
  return evalJs("document.documentElement.dataset.theme");
};

await sleep(900);
await setTheme("light");
await sleep(400);
await shot("01-light.png");

await evalJs(
  `(() => { const rows = [...document.querySelectorAll('.row')]; const r = rows.find(x => (x.getAttribute('data-open')||'').includes('pair_match')); if (r) r.click(); return !!r; })()`
);
await sleep(1400);
await shot("02-detail.png");

await evalJs("(() => { const s = document.querySelector('#scrim'); if (s) s.click(); return true; })()");
await sleep(500);
await setTheme("dark");
await sleep(500);
await shot("03-dark.png");

await setTheme("light");
await sleep(400);
await evalJs(
  `(() => { const b = document.querySelector('[data-action="execute"]'); if (b) b.click(); return !!b; })()`
);
await sleep(9000);
await shot("04-done.png");

const summary = await evalJs(
  `JSON.stringify({
     stats: [...document.querySelectorAll('.stat')].map(s => s.innerText.replace(/\\n/g,' / ')),
     dockTitle: document.querySelector('.dock__title')?.textContent,
     dockMeta: document.querySelector('.dock__meta')?.textContent,
     doneBadges: document.querySelectorAll('.badge--done').length,
     snackbar: document.querySelector('#snackbar')?.innerText || null,
     straySnackbarVisible: (() => { const s = document.querySelector('#snackbar'); if (!s) return false; return getComputedStyle(s).display !== 'none' && !s.classList.contains('is-open'); })()
   })`
);
console.log(summary);
ws.close();
