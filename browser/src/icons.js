(() => {
  if (window.orrynIcons) return;
  window.orrynIcons = true;
  const XLINK = "http://www.w3.org/1999/xlink";
  const painted = new WeakMap();

  const paint = svg => {
    if (svg.parentElement && svg.parentElement.closest("svg")) return;
    const color = getComputedStyle(svg).color;
    if (!color) return;
    let mine = painted.get(svg);
    if (!mine) {
      for (const use of svg.querySelectorAll("use")) {
        const link = use.getAttributeNS(XLINK, "href");
        if (link && !use.getAttribute("href")) use.setAttribute("href", link);
      }
      mine = {
        color: !svg.hasAttribute("color"),
        fill: !svg.hasAttribute("fill") && !svg.hasAttribute("stroke") &&
          !svg.querySelector("[fill],[stroke],[style],style,linearGradient,radialGradient")
      };
      painted.set(svg, mine);
    }
    if (mine.color && svg.getAttribute("color") !== color) svg.setAttribute("color", color);
    if (mine.fill && svg.getAttribute("fill") !== color) svg.setAttribute("fill", color);
  };

  let waiting = false;
  const scan = () => {
    waiting = false;
    for (const svg of document.querySelectorAll("svg")) paint(svg);
  };
  const soon = () => {
    if (waiting) return;
    waiting = true;
    setTimeout(scan, 250);
  };

  addEventListener("DOMContentLoaded", soon);
  addEventListener("load", soon);
  new MutationObserver(soon).observe(document, { childList: true, subtree: true });
  soon();
})();
