(() => {
  if (window.__orrynAsked) return;
  const asked = { said: [], ready: null };
  const quiet = (name, value) => {
    try {
      Object.defineProperty(window, name, { value, configurable: false, writable: false });
    } catch {}
  };
  const hear = (kind, words, usual) => {
    const text = String(words === undefined ? "" : words).slice(0, 400);
    const ready = asked.ready;
    const fits = !!ready && ready.kind === kind && ready.text === text;
    if (fits) asked.ready = null;
    if (asked.said.length < 6) asked.said.push({ kind, text, answered: fits });
    return fits ? ready.value : usual;
  };
  quiet("__orrynAsked", asked);
  quiet("alert", text => void hear("alert", text));
  quiet("confirm", text => hear("confirm", text, false));
  quiet("prompt", text => hear("prompt", text, null));
  quiet("print", () => undefined);
})();
