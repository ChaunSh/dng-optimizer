// Minimal CDP driver for the running WebView2 window.
// usage: node tools/cdp.mjs shot out.png
//        node tools/cdp.mjs eval "expression"
//        node tools/cdp.mjs click "#selector"
//        node tools/cdp.mjs wait 500
import fs from "node:fs";

const endpoint = process.env.CDP || "http://127.0.0.1:9222";

async function pageTarget() {
  const res = await fetch(`${endpoint}/json`);
  const list = await res.json();
  const page = list.find((t) => t.type === "page");
  if (!page) throw new Error("no page target");
  return page;
}

function connect(url) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(url);
    let id = 0;
    const pending = new Map();
    ws.addEventListener("open", () =>
      resolve({
        send(method, params = {}) {
          const msgId = ++id;
          ws.send(JSON.stringify({ id: msgId, method, params }));
          return new Promise((res, rej) => pending.set(msgId, { res, rej }));
        },
        close() {
          ws.close();
        },
      })
    );
    ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(ev.data);
      if (msg.id && pending.has(msg.id)) {
        const { res, rej } = pending.get(msg.id);
        pending.delete(msg.id);
        if (msg.error) rej(new Error(JSON.stringify(msg.error)));
        else res(msg.result);
      }
    });
    ws.addEventListener("error", (e) => reject(new Error("ws error")));
  });
}

const [cmd, ...args] = process.argv.slice(2);
const page = await pageTarget();
const cdp = await connect(page.webSocketDebuggerUrl);

try {
  if (cmd === "shot") {
    const out = args[0];
    const { data } = await cdp.send("Page.captureScreenshot", {
      format: "png",
      fromSurface: true,
    });
    fs.writeFileSync(out, Buffer.from(data, "base64"));
    console.log("saved", out);
  } else if (cmd === "eval") {
    const { result, exceptionDetails } = await cdp.send("Runtime.evaluate", {
      expression: args.join(" "),
      returnByValue: true,
      awaitPromise: true,
    });
    if (exceptionDetails) {
      console.error("EXCEPTION", JSON.stringify(exceptionDetails));
      process.exitCode = 2;
    } else {
      console.log(JSON.stringify(result.value, null, 2));
    }
  } else if (cmd === "click") {
    const sel = args[0];
    const expr = `(() => { const el = document.querySelector(${JSON.stringify(sel)}); if (!el) return 'missing'; el.click(); return 'clicked'; })()`;
    const { result } = await cdp.send("Runtime.evaluate", {
      expression: expr,
      returnByValue: true,
    });
    console.log(result.value);
  } else if (cmd === "wait") {
    await new Promise((r) => setTimeout(r, Number(args[0] || 500)));
  } else {
    console.error("unknown command");
    process.exitCode = 1;
  }
} finally {
  cdp.close();
}
