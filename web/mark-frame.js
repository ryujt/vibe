// Runs before the preview markup, in an opaque sandbox. Only the workspace
// parent can connect, and the port only carries the current screen's marks.
(() => {
  document.currentScript.remove();
  const getBody = Object.getOwnPropertyDescriptor(Document.prototype, "body").get;
  const engine = window.createMarkLayer;
  let channel;
  let layer;
  let action;
  window.addEventListener("message", event => {
    if (event.source !== window.parent || event.data !== "vibe:marks" || !event.ports[0]) return;
    channel?.close();
    channel = event.ports[0];
    layer?.destroy();
    layer = engine(getBody.call(document), {
      onCreate: mark => channel.postMessage({ type: "created", action, mark }),
      onCancel: () => channel.postMessage({ type: "cancelled", action }),
    });
    channel.onmessage = ({ data }) => {
      if (data.type === "render") layer.render(data.marks);
      if (data.type === "start") {
        action = data.action;
        layer.start(data.kind);
      }
      if (data.type === "cancel") layer.cancel();
      if (data.type === "snapshot") {
        let snapshot = null;
        // Send the request without images if this document cannot be copied.
        try { snapshot = layer.snapshot(); } catch { /* the marks still describe the target */ }
        channel.postMessage({ type: "snapshot", snapshot });
      }
    };
    channel.postMessage({ type: "ready" });
  });
})();
