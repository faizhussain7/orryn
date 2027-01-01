(() => {
  const port = window.orrynPart;
  if (!port || window === window.top || port.onmessage) return;
  const explore = EXPLORE;
  port.onmessage = event => {
    const cut = event.data.indexOf(" ");
    port.postMessage(event.data.slice(0, cut) + " " + explore(JSON.parse(event.data.slice(cut + 1))));
  };
  port.postMessage("0 {}");
})();
