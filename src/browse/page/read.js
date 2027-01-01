  const main = window === window.top;
  const flat = text => String(text || "").replace(/\s+/g, " ").trim();
  const short = (text, most) => {
    const line = flat(text);
    return line.length > most ? line.slice(0, most) + "…" : line;
  };
  const words = text => flat(text).toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(word => word.length > 1);
  const page = () => document.scrollingElement || document.documentElement;
  const answer = value => JSON.stringify(value);
  const state = () => {
    const now = Date.now();
    const count = document.getElementsByTagName("*").length;
    return answer({
      url: location.href,
      title: short(document.title, 120),
      ready: document.readyState,
      left: !!kept.left,
      size: count + (document.body ? document.body.textContent.length : 0),
      thin: count < 25,
      busy: kept.busy,
      quiet: now - Math.max(kept.last, kept.moved),
      going: kept.going > 0 && now - kept.going < 8000,
      user: kept.user ? now - kept.user : null,
    });
  };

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
  const caption = label => {
    if (!label.querySelector("select, textarea, button")) return label.innerText;
    const only = label.cloneNode(true);
    only.querySelectorAll("select, textarea, button").forEach(field => field.remove());
    return only.textContent;
  };
  const name = el => {
    const by = (el.getAttribute("aria-labelledby") || "").split(/\s+/).filter(Boolean)
      .map(id => (document.getElementById(id) || {}).textContent).join(" ");
    const labels = el.labels && el.labels.length ? Array.from(el.labels, caption).join(" ") : "";
    const picture = el.querySelector && el.querySelector("img[alt], [aria-label], svg title");
    const written = ["INPUT", "SELECT", "TEXTAREA"].includes(el.tagName) || el.isContentEditable ? "" : el.innerText;
    const pressed = el.tagName === "INPUT" && ["submit", "button", "reset"].includes(el.type) ? el.value : "";
    return [el.getAttribute("aria-label"), by, labels, written, pressed, el.placeholder, el.title, el.alt,
      picture && (picture.alt || picture.getAttribute("aria-label") || picture.textContent)].map(flat).find(Boolean) || "";
  };
  const refused = el => {
    try {
      return !!el.validationMessage && el.matches(":user-invalid");
    } catch {
      return false;
    }
  };
  const abroad = () => {
    const lang = (document.documentElement.lang || "").toLowerCase();
    return !!lang && !lang.startsWith("en");
  };
  const unfolds = el => ["aria-expanded", "aria-haspopup", "aria-pressed", "aria-controls"].some(key => el.hasAttribute(key));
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
    if (item.kind === "button" && abroad() && !unfolds(el) && !el.closest("nav, [role=navigation]")) item.tag += " foreign";
    if (refused(el)) item.label += " (not accepted: " + short(el.validationMessage, 120) + ")";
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
        if (SKIP.has(node.tagName.toUpperCase()) || node.hasAttribute("data-orryn") || node.getAttribute("aria-hidden") === "true" && !node.contains(document.activeElement)) return;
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
