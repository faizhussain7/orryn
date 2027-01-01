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
  const own = () => {
    kept.own = Date.now() + 1500;
  };
  const ring = el => {
    const at = box(el);
    if (at.width < 1 || at.height < 1) return;
    const mark = document.createElement("div");
    mark.setAttribute("data-orryn", "");
    mark.setAttribute("aria-hidden", "true");
    const round = Math.min(14, (parseFloat(getComputedStyle(el).borderTopLeftRadius) || 4) + 4);
    Object.assign(mark.style, {
      position: "fixed", left: at.left - 5 + "px", top: at.top - 5 + "px", width: at.width + 10 + "px", height: at.height + 10 + "px",
      boxSizing: "border-box", border: "2px solid #e8a33d", borderRadius: round + "px", background: "rgba(232,163,61,.12)",
      pointerEvents: "none", zIndex: "2147483647", margin: "0", padding: "0",
    });
    document.documentElement.append(mark);
    if (mark.animate) mark.animate([{ opacity: 0, transform: "scale(1.06)" }, { opacity: 1, transform: "none", offset: 0.25 }, { opacity: 1, offset: 0.7 }, { opacity: 0 }], { duration: 800, easing: "ease-out" });
    setTimeout(() => mark.remove(), 800);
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
        .map(a => short(a.innerText || a.title || a.getAttribute("aria-label"), 100) + " -> " + a.href));
    } else if (kind === "table") {
      text = lines(Array.from(scope.querySelectorAll("table")).map(table =>
        Array.from(table.rows, row => Array.from(row.cells, cell => flat(cell.innerText)).join(" | ")).join("\n")));
    } else if (kind === "list") {
      text = lines(Array.from(scope.querySelectorAll("li")).filter(seen).map(li => "- " + flat(li.innerText)));
    } else if (kind === "headings") {
      text = lines(Array.from(scope.querySelectorAll("h1, h2, h3, h4, h5, h6")).filter(seen)
        .map(h => "#".repeat(Number(h.tagName[1])) + " " + flat(h.innerText)));
    } else if (kind.startsWith("section:")) {
      text = section(kind.slice(8), scope);
    } else {
      text = String(scope.innerText || scope.textContent || "").split("\n").map(flat).filter(Boolean).join("\n");
    }
    return answer({ text: text || "" });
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
  const SHAPES = {
    date: [() => request.day, "2027-01-31"],
    month: [() => request.day && request.day.slice(0, 7), "2027-01"],
    time: [() => request.clock, "18:30"],
    "datetime-local": [() => request.day && request.clock && request.day + "T" + request.clock, "2027-01-31T18:30"],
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
