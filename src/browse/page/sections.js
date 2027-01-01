  const HELD = "dialog, [role=dialog], [aria-modal=true], form, [role=search], [role=form], table, [role=grid], nav, header, footer, aside, [role=navigation], [role=banner], [role=contentinfo], [role=complementary]";
  const ROW = new Set(["LI", "TR", "DIV", "SECTION", "ARTICLE", "DL", "FIGURE", "DETAILS", "TBODY"]);
  const SIDE = new Set(["nav", "header", "footer"]);
  const FEWEST = 4;
  const ENTRY = 900;

  const held = el => {
    const tag = el.tagName;
    const as = role(el);
    if (tag === "DIALOG" || as === "dialog" || el.getAttribute("aria-modal") === "true") return "dialog";
    if (tag === "FORM" || as === "search" || as === "form") return "form";
    if (tag === "TABLE" || as === "grid") return "table";
    if (tag === "NAV" || as === "navigation") return "nav";
    if (tag === "HEADER" || as === "banner") return "header";
    if (tag === "FOOTER" || as === "contentinfo") return "footer";
    return "aside";
  };

  const divide = found => {
    const kinds = new WeakMap();
    const fit = new WeakMap();
    const shape = el => el.tagName + "." + (el.classList[0] || "") + "." + role(el);
    const alike = el => {
      const parent = el.parentElement;
      if (!kinds.has(parent)) {
        const count = new Map();
        for (const child of parent.children) count.set(shape(child), (count.get(shape(child)) || 0) + 1);
        kinds.set(parent, count);
      }
      return kinds.get(parent).get(shape(el)) || 0;
    };
    const entryLike = el => {
      if (!ROW.has(el.tagName) && !["listitem", "row", "article", "option"].includes(role(el))) return false;
      if (!fit.has(el)) {
        const long = el.textContent.length;
        fit.set(el, long > 1 && long < ENTRY && (el.tagName === "TR" || !!el.querySelector("a[href], button, input, h1, h2, h3, h4, h5, h6, [role=button], [role=link], [role=heading]")));
      }
      return fit.get(el);
    };
    const entryOf = el => {
      let best = null;
      for (let up = el; up && up.parentElement && up !== document.body; up = up.parentElement) {
        if (alike(up) >= FEWEST && entryLike(up)) best = up;
      }
      return best;
    };
    const inside = new Map();
    for (const one of found) {
      for (let up = one.el.closest("form"); up; up = up.parentElement && up.parentElement.closest("form")) inside.set(up, (inside.get(up) || 0) + 1);
    }
    const wide = el => el.tagName === "FORM" && found.length > 40 && inside.get(el) * 2 > found.length;
    const groupOf = el => {
      for (let up = el.closest(HELD); up; up = up.parentElement && up.parentElement.closest(HELD)) {
        if (!wide(up)) return up;
      }
      return null;
    };
    const home = el => {
      const entry = entryOf(el);
      const group = groupOf(el);
      if (entry && (!group || entry.contains(group))) return { root: entry.parentElement, kind: "list", entry };
      if (!group) return null;
      const kind = held(group);
      if (kind !== "table") return { root: group, kind };
      const row = el.closest("tr, [role=row]");
      return row && group.contains(row) ? { root: group, kind, entry: row } : { root: group, kind };
    };

    const all = [];
    const known = new Map();
    let run = null;
    let title = "";
    for (const one of found) {
      const at = home(one.el);
      if (at) {
        let part = known.get(at.root);
        if (!part) {
          part = { root: at.root, kind: at.kind, title, ones: [], entries: new Map() };
          known.set(at.root, part);
          all.push(part);
        }
        if (at.entry) {
          if (!part.entries.has(at.entry)) part.entries.set(at.entry, part.entries.size + 1);
          one.entry = part.entries.get(at.entry);
        }
        part.ones.push(one);
        run = null;
        continue;
      }
      const head = one.item.kind === "heading";
      if (head) title = one.item.label;
      const bare = run && run.ones.every(other => other.item.kind === "heading");
      if (!run || head && !bare) {
        run = { root: one.el, kind: "text", title, ones: [], entries: new Map() };
        all.push(run);
      } else if (head) {
        run.title = short(run.title + ": " + one.item.label, 90);
      }
      run.ones.push(one);
    }
    return all.filter((part, at) => {
      const next = all[at + 1];
      const size = part.ones.reduce((sum, one) => sum + one.item.label.length, 0);
      const plain = part.kind === "text" && size < 160 && part.ones.every(one => !one.item.tap && !one.item.edit);
      if (!plain || !next || !["list", "table", "form"].includes(next.kind)) return true;
      next.ones.unshift(...part.ones);
      next.title = part.title;
      return false;
    });
  };

  const letter = root => {
    if (!kept.letters.has(root)) {
      let at = kept.sections++;
      let name = "";
      do {
        name = String.fromCharCode(65 + at % 26) + name;
        at = Math.floor(at / 26) - 1;
      } while (at >= 0);
      kept.letters.set(root, name);
    }
    return kept.letters.get(root);
  };
  const USUAL = { nav: "Navigation", header: "Top of the page", footer: "Bottom of the page", aside: "Beside the text", dialog: "Window in front", form: "Form", table: "Table", list: "List", text: "Text" };
  const called = part => {
    const root = part.root;
    if (part.kind !== "text") {
      const by = (root.getAttribute("aria-labelledby") || "").split(/\s+/).filter(Boolean).map(id => (document.getElementById(id) || {}).textContent).join(" ");
      const own = flat(root.getAttribute("aria-label")) || flat(by) || flat((root.querySelector("caption, legend") || {}).textContent) || flat(root.getAttribute("tooldescription"));
      if (own) return short(own, 70);
      const head = part.ones.find(one => one.item.kind === "heading" && !one.entry);
      if (head) return short(head.item.label, 70);
    }
    if (SIDE.has(part.kind)) return USUAL[part.kind];
    if (part.title) return short(part.title, 70);
    const first = part.ones.find(one => one.item.label);
    return part.kind === "text" && first ? short(first.item.label, 50) : USUAL[part.kind];
  };
  const many = (count, one, more) => (count ? count + " " + (count === 1 ? one : more || one + "s") : "");
  const about = part => {
    const count = test => part.ones.filter(one => test(one.item)).length;
    const links = part.ones.filter(one => one.item.kind === "link");
    const text = part.ones.reduce((sum, one) => sum + (one.item.tap || one.item.edit ? 0 : one.item.label.length), 0);
    const counts = [
      many(count(item => item.kind === "field" || item.kind === "password"), "field"),
      many(count(item => item.kind === "choice"), "list to choose from", "lists to choose from"),
      many(count(item => item.kind === "checkbox" || item.kind === "radio"), "tick box", "tick boxes"),
      many(count(item => item.kind === "button" || item.kind === "tab"), "button"),
    ].filter(Boolean);
    if (part.kind === "list") return many(part.entries.size, "entry", "entries");
    if (part.kind === "table") return "table with " + many(part.entries.size, "row");
    if (links.length) counts.push(many(links.length, "link") + (SIDE.has(part.kind) ? ": " + short(links.map(one => one.item.label).filter(Boolean).join(", "), 90) : ""));
    if (text > 200) counts.push(text + " letters of text");
    return (part.kind === "form" ? "form, " : "") + (counts.join(", ") || "a few words");
  };
  const mixed = part => {
    let sum = 7;
    for (const one of part.ones) {
      const text = one.item.label + "\n" + one.item.value;
      for (let at = 0; at < text.length; at += 1) sum = (sum * 31 + text.charCodeAt(at)) | 0;
    }
    return sum;
  };

  const unitsOf = part => {
    const units = [];
    const rows = new Map();
    for (const one of part.ones) {
      if (!one.entry) {
        units.push({ ones: [one], entry: 0 });
      } else if (rows.has(one.entry)) {
        rows.get(one.entry).ones.push(one);
      } else {
        const unit = { ones: [one], entry: one.entry };
        rows.set(one.entry, unit);
        units.push(unit);
      }
    }
    return units;
  };
  const ranked = (units, wanted) => {
    const rows = units.filter(unit => unit.entry);
    const asked = wanted.filter(word => !/^\p{N}+$/u.test(word));
    if (rows.length < 12 || !asked.length) return null;
    const has = rows.map(unit => new Set(words(unit.ones.map(one => one.item.label).join(" "))));
    const weight = new Map(asked.map(word => {
      const count = has.filter(set => set.has(word)).length;
      return [word, count ? Math.log(rows.length / count) : 0];
    }));
    const score = has.map(set => asked.reduce((sum, word) => sum + (set.has(word) ? weight.get(word) : 0), 0));
    const top = Math.max(...score);
    if (top < 0.5) return null;
    const good = rows.filter((_, at) => score[at] * 2 > top);
    return good.length < rows.length ? good : null;
  };

  const offered = () => Array.from(kept.tools.values()).slice(0, 30).map(tool => {
    const schema = tool.inputSchema || {};
    const needed = new Set(schema.required || []);
    const takes = Object.entries(schema.properties || {}).slice(0, 12).map(([key, about]) => {
      const values = about && Array.isArray(about.enum) ? " (" + short(about.enum.join(" / "), 120) + ")" : "";
      return key + (needed.has(key) ? "" : "?") + values;
    });
    return { name: short(tool.name, 80), about: short(tool.description, 200), takes, reads: !!(tool.annotations && tool.annotations.readOnlyHint) };
  });
  const look = () => {
    const gone = [];
    for (const [id, el] of kept.items) {
      if (el.isConnected) continue;
      kept.items.delete(id);
      gone.push(id);
    }
    const { found, front, matches, wanted } = collect();
    const fresh = request.op === "open" || !kept.hashes.size;
    const parts = divide(found);
    const ahead = new Set(found.slice(0, front));
    const info = parts.map(part => {
      const hash = mixed(part);
      const old = kept.hashes.get(part.root);
      const score = wanted.length ? new Set(part.ones.flatMap(one => words(one.item.label)).concat(words(called(part)))) : null;
      return {
        part,
        hash,
        key: letter(part.root),
        changed: !fresh && old !== hash,
        ahead: part.ones.some(one => ahead.has(one)),
        score: score ? wanted.filter(word => score.has(word)).length : 0,
      };
    });
    kept.hashes = new Map(info.map(one => [one.part.root, one.hash]));

    let best = null;
    if (wanted.length) {
      const scored = found.map(one => ({ one, score: matches(one.item.label) })).filter(entry => entry.score > 0);
      const top = scored.reduce((most, entry) => Math.max(most, entry.score), 0);
      const good = scored.filter(entry => entry.score === top);
      best = (good.find(entry => !entry.one.item.tap) || good[0] || {}).one || null;
    }

    const order = [];
    const take = (one, from, picked) => {
      if (!order.some(other => other.one === one)) order.push({ one, from: from || 1, picked });
    };
    const mapped = info.filter(one => one.ahead);
    mapped.forEach(one => take(one));
    if (request.section) {
      const want = String(request.section).toUpperCase();
      const one = info.find(one => one.key === want);
      if (!one) throw new Error("There is no section " + want + " on this page now.");
      order.length = 0;
      take(one, request.from, request.find ? wanted : null);
    } else if (!fresh && kept.view.length && !wanted.length) {
      for (const seen of kept.view) {
        const one = info.find(one => one.part.root === seen.root);
        if (one) take(one, seen.from, seen.picked);
      }
      info.filter(one => one.changed).forEach(one => take(one));
    }
    if (!request.section) {
      const main = info.filter(one => !SIDE.has(one.part.kind));
      const top = Math.max(0, ...info.map(one => one.score));
      if (top > 0) main.concat(info).filter(one => one.score === top).forEach(one => take(one, 1, wanted));
      main.forEach(one => take(one));
      info.forEach(one => take(one));
    }

    const most = request.most || 60;
    const longest = request.longest || 500;
    let left = request.chars || 5000;
    let count = 0;
    const shown = [];
    for (const { one, from, picked } of order) {
      if (shown.length && (left < 240 || count >= most)) continue;
      const all = unitsOf(one.part);
      const fits = picked && ranked(all, picked);
      const units = fits || all;
      let at = Math.min(units.length, Math.max(1, from)) - 1;
      if (!fits && picked && best && at === 0 && one.part.kind === "text") {
        const hit = units.findIndex(unit => unit.ones.includes(best));
        const before = units.slice(0, hit).reduce((sum, unit) => sum + unit.ones[0].item.label.length, 0);
        if (hit > 1 && before > left / 2) at = hit - 1;
      }
      const first = at;
      const lines = [];
      for (; at < units.length; at += 1) {
        const size = units[at].ones.reduce((sum, { item }) => sum + Math.min(item.label.length, longest) + item.value.length + 12, 0);
        if (lines.length && (size > left || count >= most)) break;
        left -= size;
        count += units[at].ones.length;
        lines.push(units[at]);
      }
      shown.push({ one, lines, from: first + 1, to: at, total: units.length, all: all.length, fits: !!fits, picked: fits ? picked : null });
    }
    kept.view = shown.map(({ one, from, picked }) => ({ root: one.part.root, from, picked }));
    const whole = shown.length === info.length && shown.every(part => part.from === 1 && part.to === part.total && !part.fits);
    const place = info.map(one => one.part);
    shown.sort((a, b) => b.one.ahead - a.one.ahead || place.indexOf(a.one.part) - place.indexOf(b.one.part));
    kept.end = whole ? null : shown[shown.length - 1];
    kept.parts = place;

    const items = [];
    const used = new Set();
    for (const { one, lines } of shown) {
      for (const unit of lines) {
        for (const { el, item: plain } of unit.ones) {
          if (used.has(el) && plain.tap) continue;
          used.add(el);
          const item = Object.assign({}, plain, { label: short(plain.label, plain.tap ? 160 : longest), section: one.key, entry: unit.entry });
          if (item.tap || item.edit) item.no = known(el);
          item.place = where(el);
          items.push(item);
        }
      }
    }
    const start = request.section ? shown[0] && shown[0].lines[0] && shown[0].lines[0].ones[0].el : request.find && best && best.el;
    if (start) reveal(start);
    const root = page();
    const asked = window.__orrynAsked;
    const entry = performance.getEntriesByType("navigation")[0];
    const status = request.op === "open" && entry && entry.responseStatus >= 400 ? entry.responseStatus : 0;
    return answer({
      id: "web",
      name: location.hostname.replace(/^www\./, ""),
      url: location.href,
      title: short(document.title, 120),
      items,
      sections: info.map(one => {
        const open = shown.find(part => part.one === one);
        return {
          key: one.key,
          name: called(one.part),
          about: about(one.part),
          changed: one.changed,
          open: open ? { from: open.from, to: open.to, total: open.total, all: open.all, fits: open.fits } : null,
        };
      }),
      whole,
      more: !whole,
      missing: wanted.length > 0 && !best && !request.section,
      challenge: main && challenged(),
      paper: document.contentType === "application/pdf" || !!document.querySelector("body > embed[type='application/pdf']"),
      tools: offered(),
      doc: kept.doc,
      gone,
      status,
      said: fresh ? (kept.said.splice(0), []) : kept.said.splice(0).map(one => one.text),
      failed: fresh ? (kept.failed.splice(0), []) : kept.failed.splice(0),
      asked: asked ? asked.said.splice(0) : [],
      at: root.scrollHeight > root.clientHeight ? Math.round(100 * root.scrollTop / Math.max(1, root.scrollHeight - root.clientHeight)) : 100,
    });
  };

  const reveal = el => {
    el.scrollIntoView({ block: "start", behavior: "instant" });
    window.scrollBy({ top: -80, behavior: "instant" });
  };
  const turn = down => {
    const end = kept.end;
    const parts = kept.parts;
    if (!end || !parts) return false;
    const go = (part, from, picked) => {
      kept.view = [{ root: part.root, from, picked }];
      const all = unitsOf(part);
      const unit = (picked && ranked(all, picked) || all)[from - 1];
      if (unit && unit.ones[0].el.isConnected) reveal(unit.ones[0].el);
      return true;
    };
    if (down) {
      if (end.to < end.total) return go(end.one.part, end.to + 1, end.picked);
      const next = parts[parts.indexOf(end.one.part) + 1];
      return !!next && go(next, 1);
    }
    const first = kept.view[0];
    const at = parts.findIndex(part => first && part.root === first.root);
    if (at >= 0 && first.from > 1) return go(parts[at], 1);
    return at > 0 && go(parts[at - 1], 1);
  };
  const slide = way => {
    const root = page();
    const was = root.scrollTop;
    window.scrollBy({ top: way * window.innerHeight * 0.9, behavior: "instant" });
    if (root.scrollTop !== was) return;
    const inner = Array.from(document.querySelectorAll("main, [role=main], div, section"))
      .filter(el => el.scrollHeight > el.clientHeight + 40 && el.clientHeight > window.innerHeight * 0.4 && /auto|scroll/.test(getComputedStyle(el).overflowY))
      .sort((a, b) => b.clientWidth * b.clientHeight - a.clientWidth * a.clientHeight)[0];
    if (inner) inner.scrollBy({ top: way * inner.clientHeight * 0.9, behavior: "instant" });
  };
