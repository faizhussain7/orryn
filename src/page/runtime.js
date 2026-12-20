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
    remove(key) {
      if (!stored.delete(name(key))) return false;
      if (!flushing) flushing = setTimeout(flush, 300);
      return true;
    }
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
