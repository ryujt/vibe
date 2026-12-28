// Shared by the workspace and the sandboxed HTML preview. Keep the SVG outside
// the source subtree so text extraction, copying and re-rendering stay intact.
(() => {
  const accent = "#c63326";
  const clamp = (n, min, max) => Math.max(min, Math.min(n, max));
  const box = (left, top, right, bottom) => ({ left, top, right, bottom, width: right - left, height: bottom - top });
  const between = (a, b) => box(Math.min(a.x, b.x), Math.min(a.y, b.y), Math.max(a.x, b.x), Math.max(a.y, b.y));
  const relative = (p, r) => ({ x: (p.x - r.left) / (r.width || 1), y: (p.y - r.top) / (r.height || 1) });
  const absolute = (p, r) => ({ x: r.left + p.x * r.width, y: r.top + p.y * r.height });

  // In an HTML preview a named form can shadow document methods, and a form
  // control can shadow its parent form's properties. Use the native APIs.
  const dom = Document.prototype;
  const parent = node => Reflect.get(Node.prototype, "parentElement", node);
  const children = node => Reflect.get(Node.prototype, "childNodes", node);
  const rect = el => Element.prototype.getBoundingClientRect.call(el);
  const attr = (el, key) => Element.prototype.getAttribute.call(el, key);
  const index = (list, item) => Array.prototype.indexOf.call(list, item);
  // A clipped range (or the length limit) may bisect an emoji. In Unicode
  // mode the following character class matches only unpaired surrogates.
  const excerpt = (text, limit) => text.trim().replace(/\s+/g, " ").slice(0, limit).replace(/[\uD800-\uDFFF]/gu, "");

  function svg(name, attrs, paint) {
    const node = dom.createElementNS.call(document, "http://www.w3.org/2000/svg", name);
    for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
    // Preview styles intended for icons and charts can also match these shapes.
    if (paint) {
      const style = { display: "inline", opacity: 1, visibility: "visible", transform: "none",
        "pointer-events": "none", stroke: "none", "stroke-dasharray": "none", "fill-opacity": 1, ...paint };
      for (const [key, value] of Object.entries(style)) node.style.setProperty(key, value, "important");
    }
    return node;
  }

  function selector(root, target) {
    let result = root instanceof HTMLBodyElement ? "body" : ":scope";
    const parts = [];
    for (let el = target; el && el !== root; el = parent(el)) {
      const tag = CSS.escape(Reflect.get(Element.prototype, "localName", el));
      const position = index(Reflect.get(Element.prototype, "children", parent(el)), el) + 1;
      parts.unshift(" > " + tag + ":nth-child(" + position + ")");
    }
    for (const part of parts) {
      if (result.length + part.length > 500) break;
      result += part;
    }
    return result;
  }

  function rangeRect(node, start, end) {
    const range = new Range();
    range.setStart(node, start);
    range.setEnd(node, end);
    return range.getBoundingClientRect();
  }

  // Store text offsets and child indexes, never live nodes. Unsent marks can
  // then be restored into a freshly rendered document or another frame.
  function fragment(root, node, start, end) {
    const path = [];
    for (let n = node; n !== root; n = parent(n)) path.unshift(index(children(parent(n)), n));
    return { path, start, end };
  }

  function textBox(root, fragments) {
    let bounds;
    for (const { path, start, end } of fragments) {
      let node = root;
      for (const i of path) node = node && children(node)[i];
      if (!(node instanceof Text) || end > node.length) return;
      const r = rangeRect(node, start, end);
      if (!r.height) return;
      bounds = bounds ? box(Math.min(bounds.left, r.left), Math.min(bounds.top, r.top),
        Math.max(bounds.right, r.right), Math.max(bounds.bottom, r.bottom)) : r;
    }
    return bounds;
  }

  function arrowText(root, point) {
    const { x, y } = point;
    const caret = dom.caretPositionFromPoint?.call(document, x, y) || dom.caretRangeFromPoint?.call(document, x, y);
    const node = caret?.offsetNode || caret?.startContainer;
    if (!(node instanceof Text) || !root.contains(node)) return;
    const offset = caret.offset ?? caret.startOffset;
    for (const i of [offset, offset - 1]) {
      if (i < 0 || i >= node.length) continue;
      const r = rangeRect(node, i, i + 1);
      if (r.width && r.left <= x && x <= r.right && r.top <= y && y <= r.bottom) {
        const before = node.data.slice(Math.max(0, i - 450), i);
        const after = node.data.slice(i, i + 550);
        const word = before.slice(-80).split(/\s/).at(-1) + after.slice(0, 80).split(/\s/)[0];
        return { node, text: before + after, focus: excerpt(word, 160), fragments: [fragment(root, node, i, i + 1)] };
      }
    }
  }

  // Only split text crossing an edge. This also handles a rectangle covering
  // parts of several wrapped lines without selecting the intervening words.
  function areaText(root, area) {
    const walker = dom.createTreeWalker.call(document, root, NodeFilter.SHOW_TEXT);
    const fragments = [];
    let text = "";
    function include(node, start, end) {
      if (text.length >= 1000) return;
      const r = rangeRect(node, start, end);
      if (!r.width || !r.height || r.right <= area.left || r.bottom <= area.top ||
          r.left >= area.right || r.top >= area.bottom) return;
      if (end - start > 1 && (r.left < area.left || r.right > area.right ||
          r.top < area.top || r.bottom > area.bottom)) {
        const mid = (start + end) >> 1;
        include(node, start, mid);
        include(node, mid, end);
        return;
      }
      const last = fragments.at(-1);
      if (last && last.node === node && last.end === start) last.end = end;
      else {
        fragments.push({ node, start, end });
        if (text) text += " ";
      }
      text += node.data.slice(start, end);
    }
    while (text.length < 1000 && walker.nextNode()) {
      const node = walker.currentNode;
      if (!node.data.trim() || getComputedStyle(parent(node)).visibility !== "visible") continue;
      include(node, 0, node.length);
    }
    return { text, fragments: fragments.map(f => fragment(root, f.node, f.start, f.end)) };
  }

  function createMark(root, page, kind, a, b) {
    const area = kind === "area" && between(a, b);
    const point = area ? { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 } : b;
    const hit = dom.elementFromPoint.call(document, point.x, point.y);
    const selection = area ? areaText(root, area) : arrowText(root, point);
    const target = selection?.node ? parent(selection.node) : root.contains(hit) ? hit : root;
    const fragments = selection?.fragments || [];
    const anchor = textBox(root, fragments) || (target === root ? page : rect(target));
    const label = attr(target, "aria-label") || attr(target, "alt") || attr(target, "placeholder") || attr(target, "title");
    const text = selection?.text || label || (target !== root && target instanceof HTMLElement &&
      Reflect.get(HTMLElement.prototype, "innerText", target)) || "";
    const mark = { kind, selector: selector(root, target), text: excerpt(text, 1000),
      point: relative(point, page), fragments, anchor: relative(point, anchor) };
    if (selection?.focus) mark.focus = selection.focus;
    if (area) {
      mark.bounds = { ...relative({ x: area.left, y: area.top }, page), width: area.width / page.width, height: area.height / page.height };
      if (fragments.length) {
        // Preserve the drawn padding around text when it wraps onto another line.
        mark.edges = [area.left - anchor.left, area.top - anchor.top, area.right - anchor.right, area.bottom - anchor.bottom];
      } else mark.corners = [relative(a, anchor), relative(b, anchor)];
    } else mark.tail = { x: a.x - b.x, y: a.y - b.y };
    return mark;
  }

  function geometry(root, page, mark) {
    let anchor = textBox(root, mark.fragments);
    if (!anchor) {
      const el = mark.selector === ":scope" || mark.selector === "body" ? root : root.querySelector(mark.selector);
      anchor = el && el !== root ? rect(el) : page;
    }
    const b = absolute(mark.anchor, anchor);
    if (mark.kind === "arrow") return [{ x: b.x + mark.tail.x, y: b.y + mark.tail.y }, b];
    if (mark.corners) return mark.corners.map(corner => absolute(corner, anchor));
    const [l, t, r, d] = mark.edges;
    return [{ x: anchor.left + l, y: anchor.top + t }, { x: anchor.right + r, y: anchor.bottom + d }];
  }

  function draw(kind, number, a, b, view, page) {
    const group = svg("g", number ? { "data-mark-number": number } : {}, { opacity: number ? 1 : .8 });
    const r = number > 99 ? 15 : 12;
    // A layout change can push the tail beyond a narrow viewport. Fit the
    // badge and the start of the line while keeping the tip on its target.
    if (number && kind === "arrow" && b.x >= view.left && b.x <= view.right && b.y >= view.top && b.y <= view.bottom) {
      a = {
        x: clamp(a.x, view.left + r + 2, view.right - r - 2),
        y: clamp(a.y, view.top + r + 2, view.bottom - r - 2),
      };
    }
    const x = a.x - view.left, y = a.y - view.top;
    const dx = b.x - a.x, dy = b.y - a.y;
    const area = kind === "area";
    if (area) {
      group.append(svg("rect", { x: x + Math.min(0, dx), y: y + Math.min(0, dy),
        width: Math.abs(dx), height: Math.abs(dy), rx: 4 }, {
        stroke: accent, "stroke-width": 2.5, fill: accent, "fill-opacity": .09 }));
    } else {
      group.append(svg("line", { x1: x, y1: y, x2: x + dx, y2: y + dy }, { stroke: accent, "stroke-width": 3 }),
        svg("path", { d: "M0 0 L-13 -6 L-10 0 L-13 6 Z" }, { fill: accent,
          transform: "translate(" + (x + dx) + "px, " + (y + dy) + "px) rotate(" + Math.atan2(dy, dx) + "rad)" }));
    }
    if (number) {
      // Use the margin beside the first letter instead of covering it. Keep
      // badges attached to their marks even while they scroll out of view.
      const cx = clamp(a.x + (area ? Math.min(dx, 0) - 4 : 0),
        Math.min(page.left, view.left) + r, Math.max(page.right, view.right) - r) - view.left;
      const cy = clamp(a.y + (area ? Math.min(dy, 0) - 4 : 0),
        Math.min(page.top, view.top) + r, Math.max(page.bottom, view.bottom) - r) - view.top;
      const label = svg("text", { x: cx, y: cy + 4.5 },
        { "text-anchor": "middle", fill: "white", font: "bold 13px system-ui, sans-serif" });
      label.textContent = number;
      group.append(svg("circle", { cx, cy, r }, { fill: accent, stroke: "white", "stroke-width": 2 }), label);
    }
    return group;
  }

  globalThis.createMarkLayer = (root, { onCreate, onCancel }) => {
    const preview = root instanceof HTMLBodyElement;
    const host = preview ? parent(root) : root.closest(".document-content, .chat-history") || parent(root);
    const layer = svg("svg", { "data-mark-layer": "", "aria-hidden": "true" });
    layer.style.cssText = "all:initial!important;position:fixed!important;display:block!important;overflow:hidden!important;" +
      "z-index:2147483647!important;touch-action:none!important;user-select:none!important;cursor:crosshair!important";
    host.append(layer);
    let kind, drag, frame;
    let marks = [];
    const pageBox = () => preview ? box(-scrollX, -scrollY, host.scrollWidth - scrollX, host.scrollHeight - scrollY) : rect(root);
    const point = (event, page) => ({ x: clamp(event.clientX, page.left, page.right), y: clamp(event.clientY, page.top, page.bottom) });

    function paint() {
      clearTimeout(frame);
      frame = 0;
      const page = pageBox();
      const limit = rect(host);
      // Leave room to begin a rectangle just outside the first or last letter.
      const view = preview ? box(0, 0, host.clientWidth, host.clientHeight) :
        box(Math.max(0, page.left - 14, limit.left), Math.max(0, page.top - 14, limit.top),
          Math.min(innerWidth, page.right + 14, limit.left + host.clientWidth),
          Math.min(innerHeight, page.bottom + 14, limit.top + host.clientHeight));
      for (const key of ["left", "top", "width", "height"]) {
        layer.style.setProperty(key, Math.max(0, view[key]) + "px", "important");
      }
      layer.style.setProperty("pointer-events", kind ? "auto" : "none", "important");
      layer.style.setProperty("outline", kind ? "2px dashed #167d6f" : "none", "important");
      const shapes = marks.map(mark => draw(mark.kind, mark.number, ...geometry(root, page, mark), view, page));
      if (drag) shapes.push(draw(kind, null, absolute(drag.start, page), drag.end, view, page));
      layer.replaceChildren(...shapes);
    }
    function schedule() {
      // WKWebView can suppress animation frames while a window is occluded.
      if (!frame && (kind || marks.length)) frame = setTimeout(paint, 16);
    }
    function start(mode) {
      kind = mode;
      drag = null;
      paint();
    }
    function cancel() {
      if (!kind) return;
      start(null);
      onCancel();
    }
    layer.onpointerdown = event => {
      if (!kind || drag || event.button !== 0) return;
      event.preventDefault();
      if (event.isTrusted) layer.setPointerCapture(event.pointerId);
      const page = pageBox();
      const end = point(event, page);
      drag = { id: event.pointerId, start: relative(end, page), end };
    };
    layer.onpointermove = event => {
      if (drag?.id !== event.pointerId) return;
      drag.end = point(event, pageBox());
      schedule();
    };
    layer.onpointerup = event => {
      if (drag?.id !== event.pointerId) return;
      const mode = kind;
      const page = pageBox();
      const a = absolute(drag.start, page), b = point(event, page);
      const { width, height } = between(a, b);
      if (mode === "area" ? Math.min(width, height) < 4 : Math.hypot(width, height) < 4) return cancel();
      start(null); // Restore hit testing before looking up the target.
      onCreate(createMark(root, page, mode, a, b));
    };
    layer.onpointercancel = layer.onlostpointercapture = event => {
      if (drag?.id === event.pointerId) cancel();
    };
    const events = new AbortController();
    const options = { capture: true, signal: events.signal };
    window.addEventListener("keydown", event => { if (event.key === "Escape") cancel(); }, options);
    window.addEventListener("blur", () => { if (drag) cancel(); }, { signal: events.signal });
    window.addEventListener("scroll", schedule, options);
    window.addEventListener("resize", schedule, options);
    const resize = new ResizeObserver(schedule);
    resize.observe(root);
    resize.observe(host);
    const changes = new MutationObserver(records => {
      if (!kind && !marks.length) return;
      // WebKit serializes CSSOM changes lazily. Read a changed inline style
      // so a subsequent removeAttribute("style") also triggers an update.
      for (const record of records) if (record.attributeName === "style") attr(record.target, "style");
      schedule();
    });
    changes.observe(root, { childList: true, subtree: true, attributes: true });
    start(null);
    return {
      start, cancel,
      render(next) { marks = next; paint(); },
      destroy() {
        events.abort();
        resize.disconnect();
        changes.disconnect();
        clearTimeout(frame);
        layer.remove();
      },
    };
  };
})();
