(request => {
  const kept = window.__orryn || (window.__orryn = { items: [], next: null });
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

  const SKIP = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "TEMPLATE", "SVG", "IFRAME", "CANVAS", "HEAD", "META", "LINK"]);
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
    const chosen = [];
    const add = (one, plain) => {
      const item = Object.assign({}, one.item, { label: short(one.item.label, plain ? 160 : longest) });
      items.push(item);
      chosen.push(one.el);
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
    kept.items = chosen;
    kept.next = next;
    const root = page();
    return answer({
      id: "web",
      name: location.hostname.replace(/^www\./, ""),
      url: location.href,
      title: short(document.title, 120),
      items,
      more: more || root.scrollTop + root.clientHeight * 1.2 < root.scrollHeight,
      missing: wanted.length > 0 && !best,
      at: root.scrollHeight > root.clientHeight ? Math.round(100 * root.scrollTop / Math.max(1, root.scrollHeight - root.clientHeight)) : 100,
    });
  };

  const pick = () => {
    const el = kept.items[request.item - 1];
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

  const acts = {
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
      const link = el.closest("a[target]");
      if (link) link.target = "_self";
      window.open = url => {
        if (url) location.href = new URL(url, location.href).href;
        return null;
      };
      const at = box(el);
      const point = { bubbles: true, cancelable: true, composed: true, view: window, button: 0, clientX: at.left + at.width / 2, clientY: at.top + at.height / 2 };
      for (const [Kind, type] of [[PointerEvent, "pointerover"], [MouseEvent, "mouseover"], [PointerEvent, "pointerdown"], [MouseEvent, "mousedown"], [PointerEvent, "pointerup"], [MouseEvent, "mouseup"]]) {
        el.dispatchEvent(new Kind(type, Object.assign({ pointerId: 1, isPrimary: true, pointerType: "mouse" }, point)));
      }
      if (el.focus) el.focus({ preventScroll: true });
      el.click();
      return answer({});
    },
    type: () => {
      const el = pick();
      const text = request.text;
      el.scrollIntoView({ block: "center", behavior: "instant" });
      el.focus({ preventScroll: true });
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
        document.getSelection().selectAllChildren(el);
        if (!document.execCommand("insertText", false, text)) el.textContent = text;
      }
      el.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, data: text, inputType: "insertText" }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      kept.field = el;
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
