(() => {
  const quiet = (name, value) => {
    try {
      Object.defineProperty(window, name, { value, configurable: false, writable: false });
    } catch {}
  };
  quiet("alert", () => undefined);
  quiet("confirm", () => false);
  quiet("prompt", () => null);
  quiet("print", () => undefined);
})();
