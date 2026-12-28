(call, write, given) => {
  "use strict";
  const plain = (one) => one !== null && typeof one === "object" && !Array.isArray(one);
  const shown = (one) => {
    if (typeof one === "string") return one;
    if (one instanceof Error) return `${one.name}: ${one.message}`;
    if (one instanceof Map || one instanceof Set) return shown([...one]);
    try {
      return JSON.stringify(one, null, 1) ?? String(one);
    } catch {
      return String(one);
    }
  };
  const print = (...parts) => write(parts.map(shown).join(" "));
  const tools = {};
  for (const { name, fields } of JSON.parse(given)) {
    tools[name] = (...parts) => {
      const named = parts.length === 1 && plain(parts[0]);
      const wanted = named ? parts[0] : Object.fromEntries(parts.slice(0, fields.length).map((one, at) => [fields[at], one]));
      const { value, problem } = JSON.parse(call(name, JSON.stringify(wanted)));
      if (problem !== undefined) throw new Error(problem);
      return value;
    };
  }
  const console = { log: print, info: print, warn: print, error: print, debug: print, table: print };
  Object.assign(globalThis, tools, { tools, print, console });
}
