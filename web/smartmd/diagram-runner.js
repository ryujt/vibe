// Executed only in the opaque-origin diagram frame. This page has no network permissions.
mermaid.initialize({
  startOnLoad: false, securityLevel: "strict", suppressErrorRendering: true,
  htmlLabels: false, flowchart: { htmlLabels: false }, maxTextSize: 50000, maxEdges: 500,
  secure: ["securityLevel", "startOnLoad", "suppressErrorRendering", "htmlLabels", "flowchart", "maxTextSize", "maxEdges"],
});

const paint = ["fill", "fill-opacity", "stroke", "stroke-width", "stroke-dasharray", "stroke-linecap",
  "stroke-linejoin", "opacity", "color", "font-family", "font-size", "font-weight", "font-style",
  "text-anchor", "dominant-baseline", "visibility", "display"];
let sequence = 0;
let queue = Promise.resolve();
addEventListener("message", event => {
  if (event.source !== parent || !event.ports[0] || typeof event.data !== "string") return;
  const port = event.ports[0];
  const code = event.data;
  queue = queue.then(async () => {
    const holder = document.createElement("div");
    document.body.append(holder);
    try {
      const result = await mermaid.render("vibediagram" + (++sequence), code);
      holder.innerHTML = result.svg;
      // Materialize Mermaid's scoped theme before removing stylesheets from the result.
      for (const node of holder.querySelectorAll("svg, svg *")) {
        if (node.tagName === "style") continue;
        const style = getComputedStyle(node);
        const values = paint.map(key => [key, style.getPropertyValue(key)]);
        for (const [key, value] of values) node.style.setProperty(key, value);
      }
      holder.querySelectorAll("style").forEach(node => node.remove());
      port.postMessage({ svg: holder.innerHTML });
    } catch {
      port.postMessage({ error: true });
    } finally {
      holder.remove();
      port.close();
    }
  });
});
parent.postMessage("vibe-diagram-ready", "*");
