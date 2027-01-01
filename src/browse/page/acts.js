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
      own();
      if (!request.still) el.scrollIntoView({ block: "center", inline: "nearest", behavior: "instant" });
      stay(el);
      if (!request.still) ring(el);
      const { x, y } = middle(el);
      listen(request.moves ? ["pointermove", "mousemove", "pointerover", "mouseover"] : ["pointerdown", "mousedown", "touchstart"]);
      return spot(x, y, !windowed(el) && within(topmost(x, y), el), { drags: !!el.closest("[draggable=true]") });
    },
    edge: () => {
      own();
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
      own();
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
      own();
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
      ring(el);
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
    piece: () => {
      if (request.first || !kept.pieces) kept.pieces = [];
      kept.pieces.push(Uint8Array.from(atob(request.data), c => c.charCodeAt(0)));
      return answer({});
    },
    upload: () => {
      const named = pick();
      const files = one => one && one.tagName === "INPUT" && one.type === "file";
      const el = [named, named.control, kept.chooser, named.querySelector("input[type=file]"), named.parentElement && named.parentElement.querySelector("input[type=file]")].find(files);
      if (!el || !el.isConnected) throw new Error("That item is not a file chooser.");
      const file = new File(kept.pieces || [], request.name, { type: request.mime || "application/octet-stream" });
      kept.pieces = null;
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
      ring(el);
      el.focus({ preventScroll: true });
      kept.field = el;
      const offers = role(el) === "combobox" || ["list", "both"].includes(el.getAttribute("aria-autocomplete")) || el.getAttribute("aria-haspopup") === "listbox";
      if (el.tagName !== "SELECT") {
        stroke(el, "keydown", text);
        const typed = insert(el, text);
        stroke(el, "keyup", text);
        if (typed) {
          el.dispatchEvent(new Event("change", { bubbles: true }));
          return answer({ offers });
        }
      }
      if (el.tagName === "SELECT") {
        const asked = flat(text).toLowerCase();
        const option = Array.from(el.options).find(one => flat(one.text).toLowerCase() === asked) ||
          Array.from(el.options).find(one => flat(one.text).toLowerCase().includes(asked));
        if (!option) throw new Error("That choice is not in the list. It has " + short(Array.from(el.options, one => flat(one.text)).filter(Boolean).join(", "), 160) + ".");
        el.value = option.value;
      } else if (el.tagName === "INPUT" || el.tagName === "TEXTAREA") {
        const set = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), "value");
        const put = value => (set && set.set ? set.set.call(el, value) : el.value = value);
        const shape = el.tagName === "INPUT" && SHAPES[el.type];
        put(text);
        if (shape && text && !el.value) {
          if (shape[0]()) put(shape[0]());
          if (!el.value) throw new Error("This field needs its value written like " + shape[1] + ".");
        }
      } else {
        el.textContent = text;
      }
      el.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, data: text, inputType: "insertText" }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return answer({ offers });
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
      if (!turn(true)) slide(1);
      return answer({});
    },
    scroll_up: () => {
      if (!turn(false)) slide(-1);
      return answer({});
    },
    tell: () => told(pick()),
    link: () => {
      const link = pick().closest("a[href]");
      return answer({ url: link ? link.href : "" });
    },
    focused: () => {
      const el = kept.field && kept.field.isConnected ? kept.field : document.activeElement;
      return told(el && describe(el).edit ? el : null);
    },
    seek,
    choose,
    got,
    searchbox,
    entries,
    onward,
    use,
    used,
  };
  try {
    return acts[request.op]();
  } catch (error) {
    return answer({ error: short(error && error.message || error, 200) });
  }
