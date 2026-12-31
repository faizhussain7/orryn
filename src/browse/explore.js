(request => {
  const kept = window.__orryn || (window.__orryn = {
    items: new Map(),
    ids: new WeakMap(),
    count: 0,
    doc: Math.random().toString(36).slice(2) + Date.now().toString(36),
    next: null,
  });
  const main = window === window.top;
  const flat = text => String(text || "").replace(/\s+/g, " ").trim();
  const short = (text, most) => {
    const line = flat(text);
    return line.length > most ? line.slice(0, most) + "…" : line;
  };
  const words = text => flat(text).toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(word => word.length > 1);
  const page = () => document.scrollingElement || document.documentElement;
  const answer = value => JSON.stringify(value);
  const state = () => answer({
    url: location.href,
    title: short(document.title, 120),
    ready: document.readyState,
    left: !!kept.left,
    size: document.body ? document.body.getElementsByTagName("*").length + document.body.textContent.length : 0,
  });

  if (!kept.log) {
    kept.log = [];
    kept.net = [];
    const add = (kind, text) => {
      if (kept.log.length < 60) kept.log.push(kind + ": " + short(text, 220));
    };
    for (const kind of ["error", "warn"]) {
      const old = console[kind];
      console[kind] = function (...args) {
        add(kind, args.map(String).join(" "));
        return old.apply(this, args);
      };
    }
    addEventListener("error", event => add("error", event.message));
    addEventListener("unhandledrejection", event => add("error", String(event.reason)));
    kept.busy = 0;
    kept.last = Date.now();
    const note = text => {
      if (kept.net.length < 80) kept.net.push(text);
    };
    const start = () => {
      kept.busy += 1;
      kept.last = Date.now();
    };
    const stop = () => {
      kept.busy = Math.max(0, kept.busy - 1);
      kept.last = Date.now();
    };
    const fetched = window.fetch;
    if (fetched) {
      window.fetch = function (...args) {
        const url = String((args[0] && args[0].url) || args[0]);
        start();
        return fetched.apply(this, args).then(
          reply => {
            stop();
            note((reply.ok ? "" : "FAILED ") + reply.status + " " + short(url, 160));
            return reply;
          },
          error => {
            stop();
            note("FAILED " + short(url, 160) + " (" + short(error && error.message, 60) + ")");
            throw error;
          }
        );
      };
    }
    const open = XMLHttpRequest.prototype.open;
    XMLHttpRequest.prototype.open = function (method, url, ...rest) {
      start();
      this.addEventListener("loadend", () => stop());
      this.addEventListener("loadend", () => note((this.status >= 200 && this.status < 400 ? "" : "FAILED ") + this.status + " " + method + " " + short(String(url), 160)));
      return open.call(this, method, url, ...rest);
    };
  }

  const SKIP = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "TEMPLATE", "SVG", "CANVAS", "HEAD", "META", "LINK"]);
  const INLINE = new Set(["A", "ABBR", "B", "BDI", "BDO", "CITE", "CODE", "EM", "FONT", "I", "KBD", "MARK", "Q", "S", "SMALL", "SPAN", "STRONG", "SUB", "SUP", "TIME", "U", "VAR"]);
  const ROLES = new Set(["button", "link", "tab", "menuitem", "checkbox", "radio", "switch", "option", "combobox", "textbox", "searchbox"]);
  const TYPED = new Set(["text", "search", "email", "tel", "url", "number", "password", "date", "time", "datetime-local", "month", "week", ""]);

  const seen = el => {
    if (el.checkVisibility && !el.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false;
    return getComputedStyle(el).visibility !== "hidden";
  };
  const box = el => el.getBoundingClientRect();
  const role = el => (el.getAttribute("role") || "").toLowerCase();
  const control = el => {
    const tag = el.tagName;
    if (tag === "A") return el.hasAttribute("href") || role(el) === "button" || el.onclick;
    if (tag === "INPUT") return el.type !== "hidden";
    if (tag === "BUTTON" || tag === "SELECT" || tag === "TEXTAREA" || tag === "SUMMARY") return true;
    return ROLES.has(role(el)) || el.hasAttribute("onclick") || el.isContentEditable && !(el.parentElement && el.parentElement.isContentEditable);
  };
  const name = el => {
    const by = (el.getAttribute("aria-labelledby") || "").split(/\s+/).filter(Boolean)
      .map(id => (document.getElementById(id) || {}).textContent).join(" ");
    const labels = el.labels && el.labels.length ? Array.from(el.labels, label => label.innerText).join(" ") : "";
    const picture = el.querySelector && el.querySelector("img[alt], [aria-label], svg title");
    const written = ["INPUT", "SELECT", "TEXTAREA"].includes(el.tagName) || el.isContentEditable ? "" : el.innerText;
    const pressed = el.tagName === "INPUT" && ["submit", "button", "reset"].includes(el.type) ? el.value : "";
    return [el.getAttribute("aria-label"), by, labels, written, pressed, el.placeholder, el.title, el.alt,
      picture && (picture.alt || picture.getAttribute("aria-label") || picture.textContent)].map(flat).find(Boolean) || "";
  };
  const describe = el => {
    const tag = el.tagName;
    const as = role(el);
    const type = (el.type || "").toLowerCase();
    const searching = !!el.closest("[role=search], form[action*=search]");
    const pressed = type === "submit" && (!el.form || searching);
    const about = [pressed ? "" : type, el.name, el.id, el.autocomplete].filter(value => typeof value === "string").join(" ");
    const secret = type === "password" || /(^|\s)(cc-|one-time-code|current-password|new-password)/.test(about) ||
      /card.?num|cvv|cvc|security.?code|\botp\b|\bpin\b/i.test(about + " " + (el.placeholder || ""));
    const writes = tag === "TEXTAREA" || tag === "INPUT" && TYPED.has(type) || el.isContentEditable || as === "textbox" || as === "searchbox";
    const item = { kind: "button", label: short(name(el), 160), value: "", tap: true, edit: false, tag: short(about, 80) };
    if (writes) {
      item.kind = secret ? "password" : "field";
      item.edit = !el.readOnly && !el.disabled;
      item.value = secret ? "" : short(el.isContentEditable ? el.innerText : el.value, 160);
      if (type === "search" || as === "searchbox" || el.name === "q" || searching) item.tag += " search";
    } else if (tag === "SELECT") {
      item.kind = "choice";
      item.edit = !el.disabled;
      item.value = short(el.selectedOptions[0] && el.selectedOptions[0].text, 80);
      item.label += " (" + short(Array.from(el.options, option => flat(option.text)).join(" / "), 160) + ")";
    } else if (["checkbox", "radio"].includes(type) || ["checkbox", "radio", "switch"].includes(as)) {
      item.kind = type === "radio" || as === "radio" ? "radio" : "checkbox";
      item.value = el.checked || el.getAttribute("aria-checked") === "true" ? "on" : "off";
    } else if (tag === "A" && as !== "button") {
      item.kind = "link";
    } else if (as === "tab") {
      item.kind = "tab";
    }
    if (el.disabled || el.getAttribute("aria-disabled") === "true") {
      item.tap = false;
      item.edit = false;
      item.label += " (off)";
    }
    if (/^(accept|allow|agree|reject|decline|deny|ok|got it|only necessary|necessary only)( to)?( all)?( the)?( optional)?( cookies)?$/i.test(item.label)) {
      for (let up = el.parentElement, steps = 0; up && steps < 8; up = up.parentElement, steps += 1) {
        if (up === document.body) break;
        if (/cookie|consent/i.test(up.id + " " + up.className + " " + up.textContent.slice(0, 600))) {
          item.tag += " cookies";
          break;
        }
      }
    }
    return item;
  };
  const CHECKS = /recaptcha|hcaptcha|challenges\.cloudflare\.com/;
  const ADS = /doubleclick|googlesyndication|amazon-adsystem|adservice\.google|taboola|outbrain|criteo/;
  const inner = el => {
    for (let at = 0; at < window.length; at += 1) {
      if (window[at] === el.contentWindow) return at;
    }
    return -1;
  };
  const embedded = el => {
    const size = box(el);
    const from = el.getAttribute("src") || "";
    if (size.width < 60 || size.height < 24 || CHECKS.test(from) || ADS.test(from)) return null;
    const at = inner(el);
    return at < 0 ? null : { kind: "frame", label: short(el.title || el.getAttribute("aria-label") || el.name, 80), value: "", tap: false, edit: false, tag: String(at) };
  };
  const block = el => {
    while (el && INLINE.has(el.tagName)) el = el.parentElement;
    return el;
  };
  const prose = el => {
    if (el.tagName !== "A") return false;
    const around = block(el.parentElement);
    if (!around || around.closest("nav, header, footer, aside, [role=navigation]")) return false;
    const all = flat(around.textContent).length;
    return all > 80 && all > flat(el.textContent).length * 2 && all < 4000 && !around.querySelector("button, input, select");
  };

  const collect = () => {
    const wanted = words(request.find);
    const matches = text => {
      if (!wanted.length) return 0;
      const has = new Set(words(text));
      return wanted.filter(word => has.has(word)).length;
    };
    const found = [];
    let text = "";
    let holder = null;
    let nodes = 0;
    const flush = () => {
      const line = flat(text);
      if (line && holder && line.length > 1) {
        const title = /^H[1-6]$/.test(holder.tagName);
        found.push({ el: holder, item: { kind: title ? "heading" : "text", label: line, value: "", tap: false, edit: false, tag: "" } });
      }
      text = "";
      holder = null;
    };
    const visit = node => {
      nodes += 1;
      if (nodes > 30000) return;
      if (node.nodeType === Node.TEXT_NODE) {
        if (node.data.trim()) {
          holder = holder || block(node.parentElement);
          text += node.data;
        } else if (text) {
          text += " ";
        }
        return;
      }
      if (node.nodeType !== Node.ELEMENT_NODE && node.nodeType !== Node.DOCUMENT_FRAGMENT_NODE) return;
      if (node.nodeType === Node.ELEMENT_NODE) {
        if (SKIP.has(node.tagName.toUpperCase()) || node.getAttribute("aria-hidden") === "true" && !node.contains(document.activeElement)) return;
        if (getComputedStyle(node).display !== "contents" && !seen(node)) return;
        if (node.tagName === "IFRAME" || node.tagName === "FRAME") {
          const item = embedded(node);
          flush();
          if (item) found.push({ el: node, item });
          return;
        }
        if (control(node)) {
          if (prose(node)) {
            text += node.textContent;
            holder = holder || block(node);
            if (matches(node.textContent)) found.push({ el: node, item: describe(node) });
            return;
          }
          const size = box(node);
          if (size.width > 1 && size.height > 1 || ["checkbox", "radio"].includes(node.type)) {
            flush();
            found.push({ el: node, item: describe(node) });
          }
          return;
        }
        if (node.tagName === "IMG" && flat(node.alt).length > 3) text += " [picture: " + short(node.alt, 80) + "] ";
      }
      const splits = node.nodeType === Node.ELEMENT_NODE && !INLINE.has(node.tagName);
      if (splits) flush();
      if (node.tagName === "TD" || node.tagName === "TH") text += " ";
      for (const child of node.tagName === "SLOT" ? (node.assignedNodes().length ? node.assignedNodes() : node.childNodes) : (node.shadowRoot || node).childNodes) visit(child);
      if (splits) flush();
    };
    const dialog = Array.from(document.querySelectorAll("dialog[open], [role=dialog], [aria-modal=true]"))
      .filter(el => seen(el) && box(el).height > 40).pop();
    if (dialog) {
      visit(dialog);
      flush();
    }
    const front = found.length;
    if (document.body) {
      for (const child of (document.body.shadowRoot || document.body).childNodes) {
        if (child !== dialog) visit(child);
      }
    }
    flush();
    return { found, front, matches, wanted };
  };

  const look = () => {
    const { found, front, matches, wanted } = collect();
    const most = request.most || 60;
    let left = request.chars || 5000;
    const longest = request.longest || 500;
    const items = [];
    const gone = [];
    for (const [id, el] of kept.items) {
      if (el.isConnected) continue;
      kept.items.delete(id);
      gone.push(id);
    }
    const add = (one, plain) => {
      const item = Object.assign({}, one.item, { label: short(one.item.label, plain ? 160 : longest) });
      if (item.tap || item.edit) item.no = known(one.el);
      item.place = where(one.el);
      items.push(item);
      left -= item.label.length + item.value.length + 12;
    };
    let best = null;
    if (wanted.length) {
      const scored = found.map((one, at) => ({ one, at, score: matches(one.item.label) })).filter(entry => entry.score > 0);
      const top = scored.reduce((most, entry) => Math.max(most, entry.score), 0);
      const good = scored.filter(entry => entry.score === top);
      best = good.find(entry => !entry.one.item.tap) || good[0] || null;
      if (best && request.op === "open") {
        best.one.el.scrollIntoView({ block: "start", behavior: "instant" });
        window.scrollBy({ top: -80, behavior: "instant" });
      }
    }
    const high = window.innerHeight || 800;
    const from = -20;
    const to = high * (request.screens || 2);
    const counts = new Map();
    let more = false;
    let next = null;
    const used = new Set();
    for (let at = 0; at < found.length; at += 1) {
      const one = found[at];
      if (used.has(one.el) && one.item.tap) continue;
      const at_ = box(one.el);
      const inside = at < front || at_.bottom > from && at_.top < to;
      if (!inside) {
        if (at_.top >= to) {
          more = true;
          next = next === null ? at_.top : Math.min(next, at_.top);
        }
        continue;
      }
      const side = one.el.closest("nav, header, footer, aside, [role=navigation], [role=banner], [role=contentinfo]");
      if (side && !one.item.edit && !matches(one.item.label)) {
        const count = counts.get(side) || 0;
        if (count >= 8) continue;
        counts.set(side, count + 1);
      }
      if (items.length >= most || left <= 0) {
        more = true;
        if (at_.top > 40) next = next === null ? at_.top : Math.min(next, at_.top);
        break;
      }
      used.add(one.el);
      add(one, one.item.tap);
    }
    kept.next = next;
    const root = page();
    const asked = window.__orrynAsked;
    return answer({
      id: "web",
      name: location.hostname.replace(/^www\./, ""),
      url: location.href,
      title: short(document.title, 120),
      items,
      more: more || root.scrollTop + root.clientHeight * 1.2 < root.scrollHeight,
      missing: wanted.length > 0 && !best,
      challenge: main && challenged(),
      paper: document.contentType === "application/pdf" || !!document.querySelector("body > embed[type='application/pdf']"),
      doc: kept.doc,
      gone,
      asked: asked ? asked.said.splice(0) : [],
      at: root.scrollHeight > root.clientHeight ? Math.round(100 * root.scrollTop / Math.max(1, root.scrollHeight - root.clientHeight)) : 100,
    });
  };

  const known = el => {
    let id = kept.ids.get(el);
    if (!id) {
      kept.count += 1;
      id = kept.count;
      kept.ids.set(el, id);
    }
    kept.items.set(id, el);
    return id;
  };
  const where = el => {
    const at = box(el);
    const wide = window.innerWidth || 1;
    const high = window.innerHeight || 1;
    if (at.width < 1 || at.height < 1 || at.bottom < 0 || at.top > high || at.right < 0 || at.left > wide) return null;
    return [at.left / wide, at.top / high, at.width / wide, at.height / high].map(part => Math.round(part * 1000));
  };
  const pick = (id = request.item) => {
    const el = kept.items.get(id);
    if (!el || !el.isConnected) throw new Error("The page changed. Read it again.");
    return el;
  };
  const keys = (el, key) => {
    const code = { key, code: key, keyCode: 13, which: 13, bubbles: true, cancelable: true, composed: true };
    const free = el.dispatchEvent(new KeyboardEvent("keydown", code));
    el.dispatchEvent(new KeyboardEvent("keypress", code));
    el.dispatchEvent(new KeyboardEvent("keyup", code));
    return free;
  };

  const challenged = () => !!document.querySelector('iframe[src*="recaptcha"], iframe[src*="hcaptcha"], iframe[src*="challenges.cloudflare.com"], .g-recaptcha, .h-captcha, .cf-turnstile, #challenge-form') ||
    /verify (that )?you are (a )?human|are you a robot|unusual traffic from your|press (&|and) hold/i.test(short(document.body && document.body.innerText, 3000));
  const found = ask => {
    if (ask.selector) {
      try {
        return !!document.querySelector(ask.selector);
      } catch {
        return false;
      }
    }
    const want = flat(ask.text).toLowerCase();
    return !!want && flat(document.body && document.body.innerText).toLowerCase().includes(want);
  };
  const lines = (list, most) => list.filter(Boolean).slice(0, most).join("\n");
  const section = (name, scope) => {
    const heads = Array.from(scope.querySelectorAll("h1, h2, h3, h4, h5, h6"));
    const want = flat(name).toLowerCase();
    const start = heads.find(head => flat(head.innerText).toLowerCase().includes(want));
    if (!start) throw new Error("No heading on the page contains that.");
    const level = Number(start.tagName[1]);
    const parts = [flat(start.innerText)];
    for (let next = start.nextElementSibling; next; next = next.nextElementSibling) {
      if (/^H[1-6]$/.test(next.tagName) && Number(next.tagName[1]) <= level) break;
      parts.push(flat(next.innerText));
    }
    return parts.filter(Boolean).join("\n");
  };
  const extract = () => {
    const scope = request.selector ? document.querySelector(request.selector) : document.body;
    if (!scope) throw new Error("Nothing on the page matches that.");
    const kind = String(request.kind || (request.selector ? "text" : "text")).toLowerCase();
    let text;
    if (kind === "links") {
      text = lines(Array.from(scope.querySelectorAll("a[href]")).filter(seen)
        .map(a => short(a.innerText || a.title || a.getAttribute("aria-label"), 100) + " -> " + a.href), 80);
    } else if (kind === "table") {
      text = lines(Array.from(scope.querySelectorAll("table")).slice(0, 4).map(table =>
        Array.from(table.rows).slice(0, 60).map(row => Array.from(row.cells, cell => short(cell.innerText, 80)).join(" | ")).join("\n")), 4);
    } else if (kind === "list") {
      text = lines(Array.from(scope.querySelectorAll("li")).filter(seen).map(li => "- " + short(li.innerText, 200)), 80);
    } else if (kind === "headings") {
      text = lines(Array.from(scope.querySelectorAll("h1, h2, h3, h4, h5, h6")).filter(seen)
        .map(h => "#".repeat(Number(h.tagName[1])) + " " + short(h.innerText, 160)), 80);
    } else if (kind.startsWith("section:")) {
      text = section(kind.slice(8), scope);
    } else {
      text = String(scope.innerText || scope.textContent || "").split("\n").map(flat).filter(Boolean).join("\n");
    }
    return answer({ text: (text || "").slice(0, request.chars || 6000) });
  };
  const at = el => {
    const where = box(el);
    return { bubbles: true, cancelable: true, composed: true, view: window, button: 0, clientX: where.left + where.width / 2, clientY: where.top + where.height / 2 };
  };
  const fire = (el, types, extra) => {
    for (const [Kind, type] of types) {
      el.dispatchEvent(new Kind(type, Object.assign({ pointerId: 1, isPrimary: true, pointerType: "mouse" }, at(el), extra || {})));
    }
  };

  const OWN = new Set(["file", "date", "time", "datetime-local", "month", "week", "color"]);
  const windowed = el => el.tagName === "SELECT" || el.tagName === "INPUT" && OWN.has(el.type);
  const stay = el => {
    if (el.tagName === "INPUT" && el.type === "file") throw new Error("That opens a file chooser. Use upload with this item and the file's path.");
    kept.until = Date.now() + 4000;
    if (!kept.files) {
      kept.files = true;
      const click = HTMLInputElement.prototype.click;
      HTMLInputElement.prototype.click = function () {
        if (this.type !== "file" || Date.now() > kept.until) return click.call(this);
        kept.chooser = this;
        if (window.__orrynAsked) window.__orrynAsked.said.push({ kind: "file", text: "" });
      };
    }
    const link = el.closest("a[target]");
    if (link) link.target = "_self";
    window.open = url => {
      if (url) location.href = new URL(url, location.href).href;
      return null;
    };
  };
  const topmost = (x, y) => {
    let hit = document.elementFromPoint(x, y);
    while (hit && hit.shadowRoot) {
      const deeper = hit.shadowRoot.elementFromPoint(x, y);
      if (!deeper || deeper === hit) break;
      hit = deeper;
    }
    return hit;
  };
  const within = (el, whole) => {
    for (let up = el; up; up = up.parentNode || up.host) {
      if (up === whole) return true;
    }
    return false;
  };
  const middle = el => {
    const boxes = Array.from(el.getClientRects()).filter(one => one.width > 1 && one.height > 1);
    const at = boxes[0] || box(el);
    return { x: at.left + at.width / 2, y: at.top + at.height / 2 };
  };
  const spot = (x, y, clear, more) => {
    const view = window.visualViewport;
    const scale = main && view ? view.scale : 1;
    const from = main && view ? [view.offsetLeft, view.offsetTop] : [0, 0];
    return answer(Object.assign({ x: (x - from[0]) * scale, y: (y - from[1]) * scale, dots: window.devicePixelRatio || 1, clear }, more || {}));
  };
  const listen = types => {
    if (kept.unlisten) kept.unlisten();
    kept.hit = false;
    const hear = event => {
      if (event.isTrusted) kept.hit = true;
    };
    for (const type of types) addEventListener(type, hear, true);
    kept.unlisten = () => {
      for (const type of types) removeEventListener(type, hear, true);
      kept.unlisten = null;
    };
  };
  const PLAIN = new Set(["text", "search", "email", "tel", "url", "number", ""]);
  const written = el => (el.isContentEditable ? el.innerText : el.value);
  const insert = (el, text) => {
    const plain = el.tagName === "TEXTAREA" || el.tagName === "INPUT" && PLAIN.has(el.type);
    if (!plain && !el.isContentEditable) return false;
    const before = written(el);
    if (plain) el.select();
    else document.getSelection().selectAllChildren(el);
    if (!text && !flat(before)) return true;
    const done = text ? document.execCommand("insertText", false, text) : document.execCommand("delete");
    const now = written(el);
    return done && (text ? !!flat(now) && (now !== before || flat(now) === flat(text)) : !flat(now));
  };
  const stroke = (el, type, text) => {
    const key = Array.from(text).pop() || "Backspace";
    el.dispatchEvent(new KeyboardEvent(type, { key, bubbles: true, cancelable: true, composed: true }));
  };

  const acts = {
    where: () => {
      const path = [];
      for (let from = window; from !== from.parent; from = from.parent) {
        let at = 0;
        while (at < from.parent.length && from.parent[at] !== from) at += 1;
        path.unshift(at);
      }
      return answer({ path, doc: kept.doc, url: location.href });
    },
    aim: () => {
      const el = pick();
      if (!request.still) el.scrollIntoView({ block: "center", inline: "nearest", behavior: "instant" });
      stay(el);
      const { x, y } = middle(el);
      listen(request.moves ? ["pointermove", "mousemove", "pointerover", "mouseover"] : ["pointerdown", "mousedown", "touchstart"]);
      return spot(x, y, !windowed(el) && within(topmost(x, y), el), { drags: !!el.closest("[draggable=true]") });
    },
    edge: () => {
      const el = Array.from(document.querySelectorAll("iframe, frame")).find(one => one.contentWindow === window[request.frame]);
      if (!el) throw new Error("That part of the page is gone.");
      const style = getComputedStyle(el);
      const place = () => {
        const at = box(el);
        const grow = el.offsetWidth ? at.width / el.offsetWidth : 1;
        return [
          at.left + (el.clientLeft + parseFloat(style.paddingLeft) + request.x) * grow,
          at.top + (el.clientTop + parseFloat(style.paddingTop) + request.y) * grow,
        ];
      };
      const shown = place();
      if (shown[0] < 8 || shown[0] > window.innerWidth - 8 || shown[1] < 8 || shown[1] > window.innerHeight - 8) {
        window.scrollBy({ left: Math.min(0, shown[0] - 8) || Math.max(0, shown[0] - window.innerWidth + 8), top: shown[1] - window.innerHeight / 2, behavior: "instant" });
      }
      const [x, y] = place();
      return spot(x, y, topmost(x, y) === el);
    },
    point: () => {
      const x = request.x / 1000 * window.innerWidth;
      const y = request.y / 1000 * window.innerHeight;
      const hit = topmost(x, y);
      if (hit) stay(hit);
      listen(["pointerdown", "mousedown", "touchstart"]);
      return spot(x, y, !!hit);
    },
    poke: () => {
      const hit = topmost(request.x / 1000 * window.innerWidth, request.y / 1000 * window.innerHeight);
      if (!hit) throw new Error("There is nothing at that place.");
      fire(hit, [[PointerEvent, "pointerdown"], [MouseEvent, "mousedown"], [PointerEvent, "pointerup"], [MouseEvent, "mouseup"]]);
      if (hit.click) hit.click();
      return answer({});
    },
    keyed: () => {
      const el = kept.field && kept.field.isConnected ? kept.field : document.activeElement;
      if (el && el.focus) el.focus({ preventScroll: true });
      listen(["keydown"]);
      return answer({ clear: !!el && el !== document.body, doc: kept.doc });
    },
    landed: () => {
      const hit = !!kept.hit;
      if (hit && kept.unlisten) kept.unlisten();
      return answer({ hit, doc: kept.doc });
    },
    unlisten: () => {
      if (kept.unlisten) kept.unlisten();
      return answer({});
    },
    ready: () => {
      if (!window.__orrynAsked) throw new Error("The question cannot be answered on this page.");
      window.__orrynAsked.ready = { kind: request.kind, text: request.text, value: request.value };
      return answer({});
    },
    exists: () => answer({ found: found(request) }),
    idle: () => answer({ idle: document.readyState === "complete" && kept.busy === 0 && Date.now() - kept.last > 700 }),
    storage: () => {
      const names = store => {
        try {
          return Object.keys(store).map(key => key + " (" + String(store.getItem(key)).length + " chars)");
        } catch {
          return [];
        }
      };
      const cookies = document.cookie ? document.cookie.split("; ").map(c => c.split("=")[0] + " (" + c.length + " chars)") : [];
      return answer({
        text: "Cookies the page can read:\n" + lines(cookies, 40) + "\nlocalStorage:\n" + lines(names(localStorage), 40) +
          "\nsessionStorage:\n" + lines(names(sessionStorage), 40) + "\n(Values are hidden on purpose. Cookies the page cannot read, such as login cookies marked HttpOnly, are not listed.)",
      });
    },
    extract,
    console: () => answer({ text: lines(kept.log, 60) }),
    network: () => {
      const loaded = performance.getEntriesByType("resource").slice(-40)
        .map(entry => Math.round(entry.duration) + "ms " + short(entry.name, 140));
      return answer({ text: lines(kept.net, 60) + (loaded.length ? "\nLoaded:\n" + lines(loaded, 40) : "") });
    },
    check: () => {
      const el = pick();
      el.scrollIntoView({ block: "center", behavior: "instant" });
      const want = request.on !== false;
      const state = () => el.checked === true || el.getAttribute("aria-checked") === "true";
      if (!("checked" in el) && !el.hasAttribute("aria-checked")) throw new Error("That item is not a check box or switch.");
      if (state() !== want) el.click();
      return answer({});
    },
    hover: () => {
      const el = pick();
      el.scrollIntoView({ block: "center", behavior: "instant" });
      fire(el, [[PointerEvent, "pointerover"], [PointerEvent, "pointerenter"], [MouseEvent, "mouseover"], [MouseEvent, "mouseenter"], [PointerEvent, "pointermove"], [MouseEvent, "mousemove"]]);
      return answer({});
    },
    drag: () => {
      const from = pick();
      const to = pick(request.to);
      from.scrollIntoView({ block: "center", behavior: "instant" });
      const data = typeof DataTransfer === "function" ? new DataTransfer() : null;
      fire(from, [[PointerEvent, "pointerdown"], [MouseEvent, "mousedown"]]);
      fire(from, [[DragEvent, "dragstart"]], { dataTransfer: data });
      fire(to, [[PointerEvent, "pointermove"], [MouseEvent, "mousemove"], [DragEvent, "dragenter"], [DragEvent, "dragover"]], { dataTransfer: data });
      fire(to, [[DragEvent, "drop"], [DragEvent, "dragend"], [PointerEvent, "pointerup"], [MouseEvent, "mouseup"]], { dataTransfer: data });
      return answer({});
    },
    upload: () => {
      const named = pick();
      const files = one => one && one.tagName === "INPUT" && one.type === "file";
      const el = [named, named.control, kept.chooser, named.querySelector("input[type=file]"), named.parentElement && named.parentElement.querySelector("input[type=file]")].find(files);
      if (!el || !el.isConnected) throw new Error("That item is not a file chooser.");
      const bytes = Uint8Array.from(atob(request.data), c => c.charCodeAt(0));
      const file = new File([bytes], request.name, { type: request.mime || "application/octet-stream" });
      const list = new DataTransfer();
      list.items.add(file);
      el.files = list.files;
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return answer({});
    },
    state,
    look,
    open: look,
    leave: () => {
      kept.left = true;
      return answer({});
    },
    tap: () => {
      const el = pick();
      el.scrollIntoView({ block: "center", behavior: "instant" });
      stay(el);
      fire(el, [[PointerEvent, "pointerover"], [MouseEvent, "mouseover"], [PointerEvent, "pointerdown"], [MouseEvent, "mousedown"], [PointerEvent, "pointerup"], [MouseEvent, "mouseup"]]);
      if (el.focus) el.focus({ preventScroll: true });
      el.click();
      return answer({});
    },
    type: () => {
      const el = pick();
      const text = request.text;
      if (el.tagName === "INPUT" && el.type === "file") throw new Error("That is a file chooser. Use upload with the file's path.");
      el.scrollIntoView({ block: "center", behavior: "instant" });
      el.focus({ preventScroll: true });
      kept.field = el;
      if (el.tagName !== "SELECT") {
        stroke(el, "keydown", text);
        const typed = insert(el, text);
        stroke(el, "keyup", text);
        if (typed) {
          el.dispatchEvent(new Event("change", { bubbles: true }));
          return answer({});
        }
      }
      if (el.tagName === "SELECT") {
        const asked = flat(text).toLowerCase();
        const option = Array.from(el.options).find(one => flat(one.text).toLowerCase() === asked) ||
          Array.from(el.options).find(one => flat(one.text).toLowerCase().includes(asked));
        if (!option) throw new Error("That choice is not in the list.");
        el.value = option.value;
      } else if (el.tagName === "INPUT" || el.tagName === "TEXTAREA") {
        const set = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), "value");
        if (set && set.set) set.set.call(el, text);
        else el.value = text;
      } else {
        el.textContent = text;
      }
      el.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, data: text, inputType: "insertText" }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return answer({});
    },
    enter: () => {
      const el = kept.field && kept.field.isConnected ? kept.field : document.activeElement || document.body;
      const form = el.form || el.closest && el.closest("form");
      if (keys(el, "Enter") && form && el.tagName !== "TEXTAREA") {
        if (form.requestSubmit) form.requestSubmit();
        else form.submit();
      }
      return answer({});
    },
    back: () => {
      history.back();
      return answer({});
    },
    scroll_down: () => {
      const root = page();
      const by = kept.next && kept.next > 60 ? kept.next - 20 : window.innerHeight * 0.9;
      const was = root.scrollTop;
      window.scrollBy({ top: by, behavior: "instant" });
      if (root.scrollTop === was) {
        const inner = Array.from(document.querySelectorAll("main, [role=main], div, section"))
          .filter(el => el.scrollHeight > el.clientHeight + 40 && el.clientHeight > window.innerHeight * 0.4 && /auto|scroll/.test(getComputedStyle(el).overflowY))
          .sort((a, b) => b.clientWidth * b.clientHeight - a.clientWidth * a.clientHeight)[0];
        if (inner) inner.scrollBy({ top: inner.clientHeight * 0.9, behavior: "instant" });
      }
      return answer({});
    },
    scroll_up: () => {
      window.scrollBy({ top: -window.innerHeight * (request.screens || 2) * 0.9, behavior: "instant" });
      return answer({});
    },
  };
  try {
    return acts[request.op]();
  } catch (error) {
    return answer({ error: short(error && error.message || error, 200) });
  }
})
