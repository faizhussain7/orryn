(() => {
  const draft = __DRAFT__, offset = __OFFSET__;
  const host = window.ipc ? m => window.ipc.postMessage(m)
    : window.OrrynHost ? m => window.OrrynHost.post(m) : () => {};
  const post = (t, v) => host(JSON.stringify({ t, v }));
  for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'WebTransport'])
    try { Object.defineProperty(window, name, { value: undefined }); } catch {}
  for (const name of ['localStorage', 'sessionStorage']) {
    let works = false;
    try { works = !!window[name]; } catch {}
    if (works) continue;
    const kept = new Map();
    try {
      Object.defineProperty(window, name, { value: {
        getItem: k => kept.has(String(k)) ? kept.get(String(k)) : null,
        setItem: (k, v) => { kept.set(String(k), String(v)); },
        removeItem: k => { kept.delete(String(k)); },
        clear: () => kept.clear(),
        key: i => [...kept.keys()][i] ?? null,
        get length() { return kept.size; }
      } });
    } catch {}
  }
  const stored = new Map(Object.entries(__SAVED__));
  let flushing = 0;
  const flush = () => {
    clearTimeout(flushing);
    flushing = 0;
    if (!draft) post('save', JSON.stringify(Object.fromEntries(stored)));
  };
  const name = key => String(key).slice(0, 80);
  const waiting = new Map();
  let asked = 0;
  Object.defineProperty(window, '__orrynReply', { value: (id, ok, text) => {
    const call = waiting.get(id);
    if (!call) return;
    waiting.delete(id);
    clearTimeout(call.timer);
    if (ok) call.resolve(String(text)); else call.reject(new Error(String(text)));
  } });
  const orryn = {
    send(text) {
      if (navigator.userActivation && !navigator.userActivation.isActive) return false;
      post('send', String(text).slice(0, 2000));
      return true;
    },
    save(key, value) {
      let text;
      try { text = JSON.stringify(value); } catch { return false; }
      if (text === undefined) return false;
      const next = new Map(stored).set(name(key), text);
      if (JSON.stringify(Object.fromEntries(next)).length > 60000) return false;
      stored.set(name(key), text);
      if (!flushing) flushing = setTimeout(flush, 300);
      return true;
    },
    load(key, fallback) {
      const text = stored.get(name(key));
      if (text === undefined) return fallback;
      try { return JSON.parse(text); } catch { return fallback; }
    },
    tool(tool, args) {
      return new Promise((resolve, reject) => {
        if (draft) return reject(new Error('Tools are not available while the page is being written'));
        if (asked >= 20) return reject(new Error('This page has used all its tool calls'));
        if (waiting.size >= 3) return reject(new Error('Wait for the other tool calls to finish'));
        const id = ++asked;
        const timer = setTimeout(() => {
          if (waiting.delete(id)) reject(new Error('The tool took too long'));
        }, 45000);
        waiting.set(id, { resolve, reject, timer });
        post('tool', JSON.stringify({ id, tool: String(tool).slice(0, 40), args: args ?? {} }));
      });
    },
    async device() {
      const text = await orryn.tool('device_status');
      const found = {};
      for (const part of text.matchAll(/(\w+)=([^,]+?)(?:,|$)/g)) found[part[1]] = part[2].trim();
      return { battery: found.battery, network: found.network, freeStorage: found.free_storage, ram: found.ram, device: found.device, text };
    },
    async calendar(days) {
      const text = await orryn.tool('calendar', { days: days || 7 });
      const events = [...text.matchAll(/^- (.+) \((.*)\)$/gm)].map(part => ({ title: part[1], when: part[2] }));
      return { events, text };
    },
    remove(key) {
      if (!stored.delete(name(key))) return false;
      if (!flushing) flushing = setTimeout(flush, 300);
      return true;
    }
  };
  const root = document.documentElement;
  const unit = value => (Number(value) || 0) + 'px';
  let ui = null, shadow = null, bar = null, picking = null, form = null, note = null, fullNow = false;
  const css = `
    :host { all: initial; }
    * { box-sizing: border-box; font: 600 14px/1.2 system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif; }
    .bar { position: fixed; z-index: 2147483646; top: calc(var(--safe-top, 0px) + 10px); right: calc(var(--safe-right, 0px) + 12px); display: flex; gap: 8px; }
    button { min-width: 44px; min-height: 44px; padding: 0 16px; border: 1px solid rgba(128,128,128,.35); border-radius: 22px; background: rgba(24,24,26,.82); color: #f4f4f2; backdrop-filter: blur(12px); -webkit-backdrop-filter: blur(12px); cursor: pointer; }
    button.on { background: #e5a446; color: #1a1306; border-color: transparent; }
    .veil { position: fixed; inset: 0; z-index: 2147483645; cursor: crosshair; touch-action: none; background: rgba(0,0,0,.08); }
    .box { position: fixed; z-index: 2147483646; border: 2px solid #e5a446; background: rgba(229,164,70,.18); border-radius: 6px; pointer-events: none; }
    .hint { position: fixed; z-index: 2147483646; left: 50%; transform: translateX(-50%); top: calc(var(--safe-top, 0px) + 64px); padding: 8px 14px; border-radius: 16px; background: rgba(24,24,26,.86); color: #f4f4f2; pointer-events: none; }
    .ask { position: fixed; z-index: 2147483647; left: calc(var(--safe-left, 0px) + 12px); right: calc(var(--safe-right, 0px) + 12px); bottom: calc(var(--safe-bottom, 0px) + 12px); padding: 12px; display: flex; flex-direction: column; gap: 10px; border: 1px solid rgba(128,128,128,.35); border-radius: 20px; background: rgba(24,24,26,.94); color: #f4f4f2; max-width: 640px; margin: 0 auto; }
    .ask .what { font-weight: 500; opacity: .75; max-height: 3.6em; overflow: hidden; }
    .ask .chips { display: flex; gap: 6px; flex-wrap: wrap; }
    .ask .chips button { min-height: 36px; min-width: 0; padding: 0 12px; font-weight: 500; }
    .ask .line { display: flex; gap: 8px; }
    textarea { flex: 1; min-height: 44px; max-height: 120px; resize: none; padding: 10px 12px; border-radius: 14px; border: 1px solid rgba(128,128,128,.4); background: rgba(255,255,255,.08); color: #f4f4f2; font-weight: 500; }
    .status { position: fixed; z-index: 2147483647; left: 50%; transform: translateX(-50%); bottom: calc(var(--safe-bottom, 0px) + 18px); padding: 10px 18px; border-radius: 18px; background: rgba(24,24,26,.92); color: #f4f4f2; }
  `;
  const make = (tag, props, ...kids) => {
    const node = document.createElement(tag);
    Object.assign(node, props || {});
    node.append(...kids);
    return node;
  };
  const place = () => {
    if (!ui) {
      ui = document.createElement('div');
      ui.id = 'orryn-ui';
      shadow = ui.attachShadow({ mode: 'closed' });
      shadow.append(make('style', { textContent: css }));
      root.append(ui);
    }
  };
  const describe = el => {
    const path = [];
    for (let node = el; node && node.nodeType === 1 && node !== document.body && path.length < 5; node = node.parentElement) {
      let part = node.tagName.toLowerCase();
      if (node.id) { path.unshift(part + '#' + CSS.escape(node.id)); break; }
      const same = [...(node.parentElement?.children || [])].filter(other => other.tagName === node.tagName);
      if (same.length > 1) part += ':nth-of-type(' + (same.indexOf(node) + 1) + ')';
      path.unshift(part);
    }
    const html = el.outerHTML.replace(/\s+/g, ' ').slice(0, 1200);
    const text = (el.innerText || '').replace(/\s+/g, ' ').trim().slice(0, 160);
    return { selector: path.join(' > '), html, text };
  };
  const pick = (x1, y1, x2, y2) => {
    const left = Math.min(x1, x2), right = Math.max(x1, x2), top = Math.min(y1, y2), bottom = Math.max(y1, y2);
    const small = right - left < 8 && bottom - top < 8;
    const cover = el => {
      const r = el.getBoundingClientRect();
      return r.width > 0 && r.height > 0 && r.left < right && r.right > left && r.top < bottom && r.bottom > top;
    };
    let target;
    if (small) {
      picking.hidden = true;
      target = document.elementFromPoint(x1, y1);
      picking.hidden = false;
    } else {
      const inside = [...document.body.querySelectorAll('*')].filter(el => {
        if (el === ui || !cover(el)) return false;
        const r = el.getBoundingClientRect();
        return r.left >= left - 6 && r.right <= right + 6 && r.top >= top - 6 && r.bottom <= bottom + 6;
      });
      const whole = inside.filter(el => !inside.includes(el.parentElement));
      target = whole.length === 1 ? whole[0] : (whole[0] ? whole[0].parentElement : document.elementFromPoint((left + right) / 2, (top + bottom) / 2));
    }
    if (!target || target === document.documentElement) target = document.body;
    return { target, ...describe(target) };
  };
  const finish = () => {
    picking?.remove(); picking = null;
    form?.remove(); form = null;
    bar?.querySelector('.improve')?.classList.remove('on');
  };
  const ask = chosen => {
    form?.remove();
    const box = make('textarea', { placeholder: 'What should change here?', rows: 1 });
    const send = () => {
      const text = box.value.trim();
      if (!text) return;
      post('improve', JSON.stringify({ ask: text.slice(0, 600), selector: chosen.selector, html: chosen.html, text: chosen.text }));
      finish();
    };
    const quick = { 'Bigger': 'bigger', 'Smaller': 'smaller', 'More space': 'space', 'Remove this': 'hide' };
    const chips = ['Bigger', 'Smaller', 'More space', 'Remove this', 'Change the colour'].map(label =>
      make('button', { textContent: label, onclick: () => {
        if (quick[label]) {
          post('tweak', JSON.stringify({ selector: chosen.selector, op: quick[label] }));
          finish();
        } else {
          box.value = label + '.';
          send();
        }
      } }));
    form = make('div', { className: 'ask', role: 'dialog', ariaLabel: 'Change the selected part' },
      make('div', { className: 'what', textContent: chosen.text ? 'Selected: ' + chosen.text : 'Selected: ' + chosen.selector }),
      make('div', { className: 'chips' }, ...chips),
      make('div', { className: 'line' }, box,
        make('button', { textContent: 'Ask', className: 'on', onclick: send }),
        make('button', { textContent: 'Cancel', onclick: finish })));
    shadow.append(form);
    box.focus();
  };
  const select = () => {
    if (picking) return finish();
    bar.querySelector('.improve').classList.add('on');
    let start = null, frame = null;
    picking = make('div', { className: 'veil', role: 'application', ariaLabel: 'Drag over the part to change' });
    const hint = make('div', { className: 'hint', textContent: 'Drag over the part to change, or tap it' });
    picking.append(hint);
    picking.addEventListener('pointerdown', event => {
      event.preventDefault();
      picking.setPointerCapture(event.pointerId);
      start = [event.clientX, event.clientY];
      hint.remove();
      frame = make('div', { className: 'box' });
      picking.append(frame);
    });
    picking.addEventListener('pointermove', event => {
      if (!start) return;
      const [x, y] = start;
      Object.assign(frame.style, { left: Math.min(x, event.clientX) + 'px', top: Math.min(y, event.clientY) + 'px', width: Math.abs(event.clientX - x) + 'px', height: Math.abs(event.clientY - y) + 'px' });
    });
    picking.addEventListener('pointerup', event => {
      if (!start) return;
      const chosen = pick(start[0], start[1], event.clientX, event.clientY);
      start = null;
      const r = chosen.target.getBoundingClientRect();
      Object.assign(frame.style, { left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px' });
      ask(chosen);
    });
    shadow.append(picking);
  };
  window.__orrynTweak = css => {
    let sheet = document.getElementById('orryn-tweaks');
    if (!sheet) {
      sheet = document.createElement('style');
      sheet.id = 'orryn-tweaks';
      document.head.append(sheet);
    }
    sheet.textContent = String(css || '');
  };
  window.__orrynStatus = text => {
    if (!ui) return;
    shadow.querySelector('.status')?.remove();
    if (text) shadow.append(make('div', { className: 'status', textContent: String(text).slice(0, 80) }));
  };
  window.__orrynMode = (full, insets) => {
    const [top, right, bottom, left] = insets || [0, 0, 0, 0];
    for (const [name, value] of [['top', top], ['right', right], ['bottom', bottom], ['left', left]])
      root.style.setProperty('--safe-' + name, unit(value));
    fullNow = !!full;
    if (draft) return;
    place();
    bar?.remove(); bar = null; finish();
    if (!fullNow) return;
    bar = make('div', { className: 'bar', role: 'toolbar', ariaLabel: 'Page tools' },
      make('button', { className: 'improve', textContent: 'Improve', ariaLabel: 'Improve a part of this page', onclick: select }),
      make('button', { textContent: 'Undo', ariaLabel: 'Undo the last change', onclick: () => post('undo', 1) }),
      make('button', { textContent: 'Keep', ariaLabel: 'Keep this page in saved pages', onclick: () => post('keep', 1) }),
      make('button', { textContent: 'Done', onclick: () => post('close', 1) }));
    shadow.append(bar);
  };
  addEventListener('pagehide', () => { if (flushing) flush(); });
  addEventListener('visibilitychange', () => { if (flushing && document.hidden) flush(); });
  if (draft) orryn.draft = html => { if (document.body) document.body.innerHTML = html; };
  Object.defineProperty(window, 'orryn', { value: Object.freeze(orryn) });

  const told = new Set();
  const fail = text => {
    if (draft || told.size > 2 || told.has(text) || /ResizeObserver/.test(text)) return;
    told.add(text);
    post('error', text.slice(0, 400));
  };
  addEventListener('error', e => {
    if (e.message) fail(e.message + (e.lineno > offset ? ` (line ${e.lineno - offset})` : ''));
  });
  addEventListener('unhandledrejection', e => fail(String(e.reason?.message ?? e.reason)));
  addEventListener('securitypolicyviolation', e => {
    if (/^(script|style|connect)/.test(e.effectiveDirective))
      fail(`${e.blockedURI} could not load because pages have no internet. Write that code inside the page instead.`);
  });

  const luminance = color => {
    const part = color.match(/[\d.]+/g)?.map(Number);
    if (!part || part[3] === 0) return null;
    const [r, g, b] = part.map(c => (c / 255) ** 2.2);
    return .2126 * r + .7152 * g + .0722 * b;
  };
  const readable = () => {
    const style = getComputedStyle(document.body);
    const back = luminance(style.backgroundColor), ink = luminance(style.color);
    if (back === null || ink === null) return;
    const contrast = (Math.max(back, ink) + .05) / (Math.min(back, ink) + .05);
    if (contrast < 2) document.body.style.color = back > .4 ? '#141415' : '#f2f2f0';
  };

  let last = 0, over = 0, repeats = 0, queued = false;
  const measure = () => {
    queued = false;
    const root = document.documentElement;
    if (!document.body) return;
    const extra = root.scrollHeight - innerHeight;
    let height = root.getBoundingClientRect().height;
    if (extra > 0) {
      repeats = extra === over ? repeats + 1 : 0;
      over = extra;
      if (repeats > 2) return;
      height = root.scrollHeight;
    } else if (height < 80) {
      return;
    }
    height = Math.ceil(height);
    if (Math.abs(height - last) > 1) {
      last = height;
      post('height', height);
    }
  };
  const remeasure = () => {
    if (queued) return;
    queued = true;
    requestAnimationFrame(measure);
  };
  addEventListener('DOMContentLoaded', () => {
    const watch = new ResizeObserver(remeasure);
    watch.observe(document.documentElement);
    watch.observe(document.body);
    if (!draft) readable();
    remeasure();
  });
  addEventListener('load', () => {
    remeasure();
    setTimeout(() => {
      const drawn = document.body && (document.body.innerText.trim()
        || document.querySelector('canvas,svg,img,input,button,video,select,textarea'));
      if (!drawn) fail('The page is empty: nothing is visible after it loads.');
      else if (!draft && !told.size) post('ready', 1);
    }, 1500);
  });

  addEventListener('wheel', e => {
    if (e.defaultPrevented || e.ctrlKey || !e.deltaY) return;
    const down = e.deltaY > 0;
    for (let node = e.target; node instanceof Element; node = node.parentElement) {
      const root = node === document.documentElement;
      if (node === document.body) continue;
      if (!root && !/auto|scroll/.test(getComputedStyle(node).overflowY)) continue;
      const top = root ? scrollY : node.scrollTop;
      const view = root ? innerHeight : node.clientHeight;
      if (down ? top + view < node.scrollHeight - 1 : top > 0) return;
    }
    post('wheel', e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY);
  }, { passive: true });
})();
