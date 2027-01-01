  const tell = el => Object.assign(describe(el), { no: known(el), place: where(el) });
  const told = el => answer({ items: el ? [tell(el)] : [], doc: kept.doc });
  const textOf = ids => flat(ids).split(" ").filter(Boolean).map(id => (document.getElementById(id) || {}).textContent).map(flat).filter(Boolean).join(" ");

  const seek = () => {
    const plain = text => words(text).join(" ") || flat(text).toLowerCase();
    const want = plain(request.name);
    const usable = collect().found.filter(one => one.item.tap || one.item.edit);
    const ranks = [text => text === want, text => (text + " ").startsWith(want + " "), text => (" " + text + " ").includes(" " + want + " ")];
    for (const rank of ranks) {
      const hits = usable.filter(one => rank(plain(one.item.label)));
      if (hits.length) return answer({ items: hits.slice(0, 8).map(one => tell(one.el)), doc: kept.doc });
    }
    return answer({ items: [], doc: kept.doc });
  };

  const OFFERS = "[role=option], [role=menuitemradio], [role=menuitem], [role=treeitem], [role=listbox] li";
  const choose = () => {
    const want = flat(request.text).toLowerCase();
    const all = Array.from(document.querySelectorAll(OFFERS)).filter(el => seen(el) && box(el).height > 1);
    const says = el => flat(name(el) || el.textContent).toLowerCase();
    const hit = all.find(el => says(el) === want) || all.find(el => says(el).startsWith(want)) || all.find(el => says(el).includes(want));
    if (!hit) return answer({ found: false, offers: all.slice(0, 12).map(el => short(name(el) || el.textContent, 60)) });
    hit.scrollIntoView({ block: "nearest", behavior: "instant" });
    ring(hit);
    fire(hit, [[PointerEvent, "pointerover"], [MouseEvent, "mouseover"], [PointerEvent, "pointerdown"], [MouseEvent, "mousedown"], [PointerEvent, "pointerup"], [MouseEvent, "mouseup"]]);
    hit.click();
    return answer({ found: true });
  };
  const got = () => {
    const el = pick();
    const wrong = el.getAttribute("aria-invalid") === "true";
    const said = textOf(el.getAttribute("aria-errormessage") || (wrong ? el.getAttribute("aria-describedby") : ""));
    const own = el.validity && !el.validity.valid ? el.validationMessage : "";
    return answer({ value: describe(el).value, problem: short(own || said, 160) });
  };

  const searchbox = () => {
    const plain = new Set(["text", "search", ""]);
    const worth = ({ el, item }) => {
      if (item.kind !== "field" || !item.edit || el.tagName === "INPUT" && !plain.has(el.type)) return 0;
      const form = el.closest("form");
      if (el.type === "search" || role(el) === "searchbox" || el.closest("[role=search]")) return 4;
      const about = [el.name, el.id, el.getAttribute("class"), item.label, form && form.getAttribute("action"), form && form.getAttribute("class")].join(" ");
      if (["q", "s", "query"].includes(el.name) || /(^|[^a-z]|[a-z](?=S))search/i.test(about)) return 3;
      const alone = !form || form.querySelectorAll("input:not([type=hidden]):not([type=submit]), textarea, select").length === 1;
      return alone && el.closest("header, nav, [role=banner]") ? 2 : 0;
    };
    const all = collect().found.map(one => ({ el: one.el, worth: worth(one) }));
    const best = Math.max(0, ...all.map(one => one.worth));
    return told(best ? all.find(one => one.worth === best).el : null);
  };

  const entries = () => {
    const parts = divide(collect().found).filter(part => part.entries.size > 1);
    const weight = part => part.entries.size * Math.min(200, part.ones.reduce((sum, one) => sum + one.item.label.length, 0) / part.entries.size) / (part.root.closest("nav, header, footer, aside") ? 10 : 1);
    const key = flat(request.section).toUpperCase();
    const part = key && parts.find(one => letter(one.root) === key)
      || request.name && parts.find(one => called(one) === request.name)
      || parts.sort((a, b) => weight(b) - weight(a))[0];
    if (!part) throw new Error("There is no list on this page.");
    kept.list = part.root;
    const rows = unitsOf(part).filter(unit => unit.entry).map(unit => {
      const says = unit.ones.filter(one => one.item.kind !== "button").map(one => one.item.label + (one.item.value ? " = " + one.item.value : "")).filter(Boolean);
      const link = unit.ones.find(one => one.el.tagName === "A" && one.el.href);
      return { text: says.filter((text, at) => says.indexOf(text) === at).join(" | "), link: link ? link.el.href : "" };
    });
    return answer({ name: called(part), rows, url: location.href });
  };

  const follows = (el, list) => !list.contains(el) && !!(list.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING);
  const off = el => {
    const way = one => !!one && (one.disabled || one.getAttribute("aria-disabled") === "true" || /(^|[\s_-])disabled($|[\s_-])/.test(one.getAttribute("class") || ""));
    return way(el) || way(el.closest("li"));
  };
  const forward = list => {
    const all = Array.from(document.querySelectorAll("a[href], button, [role=button], [role=link]")).filter(el => seen(el) && !off(el) && !el.closest("form"));
    const marked = all.find(el => /(^|\s)next(\s|$)/i.test(el.rel || ""));
    if (marked) return marked;
    const number = el => (/^\d+$/.test(flat(el.textContent)) ? Number(flat(el.textContent)) : 0);
    const here = Array.from(document.querySelectorAll("[aria-current], .active, .current, .selected")).filter(el => seen(el) && number(el) && el.getAttribute("aria-current") !== "false").pop();
    if (here) {
      const one = all.find(el => number(el) === number(here) + 1 && (follows(el, here) || follows(el, list)));
      if (one) return one;
    }
    const about = el => [el.getAttribute("class"), el.id, el.getAttribute("aria-label"), el.title, el.getAttribute("data-testid"), flat(el.textContent).slice(0, 40)].join(" ");
    return all.filter(el => follows(el, list)).find(el => /(^|[^a-z])next([^a-z]|$)|(load|show|view|see)[\s_-]?more/i.test(about(el)) || /^[›»→>]$/.test(flat(el.textContent)));
  };
  const onward = () => {
    const list = kept.list;
    if (!list || !list.isConnected) throw new Error("The page changed. Read it again.");
    const el = forward(list);
    if (el) {
      el.scrollIntoView({ block: "center", behavior: "instant" });
      ring(el);
      stay(el);
      el.click();
      return answer({ pressed: true });
    }
    const last = list.lastElementChild;
    if (last) last.scrollIntoView({ block: "end", behavior: "instant" });
    window.scrollTo({ top: page().scrollHeight, behavior: "instant" });
    return answer({ pressed: false });
  };

  const use = () => {
    const tool = kept.tools.get(request.name);
    if (!tool) throw new Error("This page has no tool with that name.");
    const kinds = (tool.inputSchema || {}).properties || {};
    const given = {};
    for (const [key, text] of request.fields || []) {
      const kind = (kinds[key] || {}).type;
      const fits = ["number", "integer"].includes(kind) ? Number(text) : kind === "boolean" ? /^(true|yes|on|1)$/i.test(text) : text;
      if (!["array", "object"].includes(kind)) given[key] = fits;
      else try { given[key] = JSON.parse(text); } catch { given[key] = text; }
    }
    const turn = { over: false, text: "", error: "" };
    kept.used = turn;
    const ends = (text, error) => Object.assign(turn, { over: true, text, error });
    const written = value => (typeof value === "string" ? value : value && Array.isArray(value.content) ? value.content.map(one => one.text || "").join("\n") : value === undefined ? "Done." : JSON.stringify(value));
    Promise.resolve()
      .then(() => tool.execute(given, { signal: new AbortController().signal }))
      .then(value => ends(written(value).slice(0, 60000), ""), error => ends("", short(error && error.message || error, 200)));
    return answer({});
  };
  const used = () => answer(kept.used || { over: true, text: "", error: "The page changed." });
