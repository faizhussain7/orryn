(() => {
  if (window.__orryn) return;
  const now = () => Date.now();
  const line = (text, most) => String(text === undefined || text === null ? "" : text).replace(/\s+/g, " ").trim().slice(0, most);
  const kept = {
    items: new Map(),
    ids: new WeakMap(),
    letters: new WeakMap(),
    doc: Math.random().toString(36).slice(2) + now().toString(36),
    count: 0,
    sections: 0,
    hashes: new Map(),
    view: [],
    log: [],
    net: [],
    failed: [],
    said: [],
    busy: 0,
    last: now(),
    moved: now(),
    going: 0,
    user: 0,
    own: 0,
    tools: new Map(),
    used: null,
  };
  Object.defineProperty(window, "__orryn", { value: kept, enumerable: false });

  const log = (kind, text) => {
    if (kept.log.length < 60) kept.log.push(kind + ": " + line(text, 220));
  };
  for (const kind of ["error", "warn"]) {
    const old = console[kind];
    console[kind] = function (...args) {
      log(kind, args.map(String).join(" "));
      return old.apply(this, args);
    };
  }
  addEventListener("error", event => event.message && log("error", event.message));
  addEventListener("unhandledrejection", event => log("error", String(event.reason)));

  const site = host => host.split(".").slice(-2).join(".");
  const start = () => {
    kept.busy += 1;
    kept.last = now();
  };
  const stop = () => {
    kept.busy = Math.max(0, kept.busy - 1);
    kept.last = now();
  };
  const note = (method, url, status, problem) => {
    const good = status >= 200 && status < 400;
    const about = [status || "", method, line(url, 160), problem ? "(" + line(problem, 60) + ")" : ""].filter(Boolean).join(" ");
    if (kept.net.length < 80) kept.net.push((good ? "" : "FAILED ") + about);
    try {
      const at = new URL(url, location.href);
      if (!good && site(at.hostname) === site(location.hostname)) kept.failed.push((status ? "error " + status : "no answer") + " from " + line(at.pathname, 80));
    } catch {}
    if (kept.failed.length > 6) kept.failed.shift();
  };
  const fetched = window.fetch;
  if (fetched) {
    window.fetch = function (...args) {
      const from = args[0];
      const url = String((from && from.url) || from);
      const method = String((args[1] && args[1].method) || (from && from.method) || "GET").toUpperCase();
      start();
      return fetched.apply(this, args).then(
        reply => {
          stop();
          note(method, url, reply.status);
          return reply;
        },
        error => {
          stop();
          if (!error || error.name !== "AbortError") note(method, url, 0, error && error.message);
          throw error;
        }
      );
    };
  }
  const open = XMLHttpRequest.prototype.open;
  const send = XMLHttpRequest.prototype.send;
  const asked = new WeakMap();
  XMLHttpRequest.prototype.open = function (method, url, ...rest) {
    asked.set(this, [String(method).toUpperCase(), String(url)]);
    return open.call(this, method, url, ...rest);
  };
  XMLHttpRequest.prototype.send = function (...args) {
    const about = asked.get(this);
    if (about) {
      let gone = false;
      this.addEventListener("abort", () => (gone = true));
      this.addEventListener("loadend", () => {
        stop();
        if (!gone) note(about[0], about[1], this.status);
      });
      start();
    }
    return send.apply(this, args);
  };

  const LIVE = "[role=alert], [role=status], [aria-live=polite], [aria-live=assertive], output";
  const hear = el => {
    const text = line(el.textContent, 300);
    if (text.length < 2) return;
    const known = kept.said.find(one => text.startsWith(one.text) || one.text.startsWith(text));
    if (known) known.text = text.length > known.text.length ? text : known.text;
    else kept.said.push({ text });
    if (kept.said.length > 8) kept.said.shift();
  };
  const ours = node => node.nodeType === 1 && node.hasAttribute("data-orryn");
  new MutationObserver(changes => {
    let looks = 40;
    for (const change of changes) {
      const el = change.target.nodeType === 1 ? change.target : change.target.parentElement;
      const nodes = Array.from(change.addedNodes);
      if (el && ours(el) || nodes.length && nodes.every(ours) || change.removedNodes.length && Array.from(change.removedNodes).every(ours)) continue;
      kept.moved = now();
      const region = el && el.closest(LIVE);
      if (region) {
        hear(region);
        continue;
      }
      for (const node of nodes) {
        if (node.nodeType !== 1 || looks <= 0) continue;
        looks -= 1;
        const spoken = node.matches(LIVE) ? node : node.querySelector(LIVE);
        if (spoken) hear(spoken);
        else if (node.textContent.length < 300 && node.isConnected && getComputedStyle(node).position === "fixed") hear(node);
      }
    }
  }).observe(document, { subtree: true, childList: true, characterData: true });

  for (const type of ["pointerdown", "touchstart", "keydown"]) {
    addEventListener(type, event => {
      if (event.isTrusted && now() > kept.own) kept.user = now();
    }, { capture: true, passive: true });
  }
  const offers = new EventTarget();
  const offer = (tool, more) => {
    if (!tool || typeof tool.name !== "string" || typeof tool.execute !== "function") throw new TypeError("A tool needs a name and a function.");
    kept.tools.set(tool.name, tool);
    kept.moved = now();
    const signal = more && more.signal;
    if (signal) signal.addEventListener("abort", () => kept.tools.get(tool.name) === tool && kept.tools.delete(tool.name));
  };
  offers.registerTool = async (tool, more) => offer(tool, more);
  offers.unregisterTool = name => void kept.tools.delete(name);
  offers.provideContext = all => {
    kept.tools.clear();
    for (const tool of (all && all.tools) || []) offer(tool);
  };
  offers.clearContext = () => kept.tools.clear();
  for (const place of window === window.top ? [document, navigator] : []) {
    try {
      if (!place.modelContext) Object.defineProperty(place, "modelContext", { value: offers, configurable: true });
    } catch {}
  }

  addEventListener("beforeunload", () => (kept.going = now()));
  addEventListener("pageshow", event => {
    if (!event.persisted) return;
    kept.going = 0;
    kept.left = false;
  });
})();
