for (const name of ['localStorage', 'sessionStorage']) {
  try { if (window[name]) continue; } catch {}
  const kept = new Map();
  Object.defineProperty(window, name, { value: {
    getItem: key => kept.get(String(key)) ?? null,
    setItem: (key, value) => { kept.set(String(key), String(value)); },
    removeItem: key => { kept.delete(String(key)); },
    clear: () => kept.clear(),
    key: at => [...kept.keys()][at] ?? null,
    get length() { return kept.size; }
  } });
}
addEventListener('wheel', event => {
  if (event.defaultPrevented || event.ctrlKey || !event.deltaY) return;
  const down = event.deltaY > 0;
  for (let node = event.target; node instanceof Element; node = node.parentElement) {
    const root = node === document.documentElement;
    if (node === document.body || !root && !/auto|scroll/.test(getComputedStyle(node).overflowY)) continue;
    const top = root ? scrollY : node.scrollTop;
    const view = root ? innerHeight : node.clientHeight;
    if (down ? top + view < node.scrollHeight - 1 : top > 0) return;
  }
  parent.postMessage({ orrynWheel: event.deltaMode === 1 ? event.deltaY * 16 : event.deltaY }, '*');
}, { passive: true });
