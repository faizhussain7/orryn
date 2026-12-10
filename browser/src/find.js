((needle, step) => {
  let held = window.__orrynFind;
  const clear = () => {
    if (!held) return;
    for (const mark of held.marks) {
      const parent = mark.parentNode;
      if (!parent) continue;
      parent.replaceChild(document.createTextNode(mark.textContent), mark);
      parent.normalize();
    }
    window.__orrynFind = held = null;
  };
  if (!needle || !document.body) {
    clear();
    return "0/0";
  }
  if (!held || held.needle !== needle) {
    clear();
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    const nodes = [];
    while (walker.nextNode()) {
      const node = walker.currentNode;
      const tag = node.parentNode.nodeName;
      if (tag !== "SCRIPT" && tag !== "STYLE" && tag !== "NOSCRIPT" && node.nodeValue.toLowerCase().includes(needle)) nodes.push(node);
    }
    const marks = [];
    for (let node of nodes) {
      let at;
      while (marks.length < 500 && (at = node.nodeValue.toLowerCase().indexOf(needle)) >= 0) {
        const hit = node.splitText(at);
        node = hit.splitText(needle.length);
        const mark = document.createElement("mark");
        mark.textContent = hit.textContent;
        hit.parentNode.replaceChild(mark, hit);
        marks.push(mark);
      }
    }
    window.__orrynFind = held = { needle, marks, at: 0 };
  } else if (held.marks.length) {
    held.at = (held.at + step + held.marks.length) % held.marks.length;
  }
  held.marks.forEach((mark, i) => {
    mark.style.cssText = i === held.at ? "background:#ff9a1f;color:#000" : "background:#ffe37a;color:#000";
  });
  const current = held.marks[held.at];
  if (current) current.scrollIntoView({ block: "center" });
  return (held.marks.length ? held.at + 1 : 0) + "/" + held.marks.length;
})
