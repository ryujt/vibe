// Shared by the workspace and the sandboxed HTML preview. Keep the SVG outside
// the source subtree so text extraction, copying and re-rendering stay intact.
(() => {
  const accent = "#c63326";
  const FLAT_AREA = 8;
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
  const excerpt = (text, limit) => text.replace(/[\x00-\x08\x0e-\x1f\x7f]/g, "").trim().replace(/\s+/g, " ").slice(0, limit).replace(/[\uD800-\uDFFF]/gu, "");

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
      // Say so when the path stops at an ancestor of the actual target.
      if (result.length + part.length > 490) return { path: result, clipped: true };
      result += part;
    }
    return { path: result, clipped: false };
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

  function follow(root, path) {
    let node = root;
    for (const i of path) node = node && children(node)[i];
    return node;
  }

  function textBox(root, fragments) {
    let bounds;
    for (const { path, start, end } of fragments) {
      const node = follow(root, path);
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
        // Enough to tell repeated words apart without copying the paragraph.
        const before = node.data.slice(Math.max(0, i - 120), i);
        const after = node.data.slice(i, i + 130);
        const word = before.slice(-80).split(/\s/).at(-1) + after.slice(0, 80).split(/\s/)[0];
        return { node, text: before + after, focus: excerpt(word, 160), fragments: [fragment(root, node, i, i + 1)] };
      }
    }
  }

  // Only split text crossing an edge. This also handles a rectangle covering
  // parts of several wrapped lines without selecting the intervening words.
  function block(node) {
    let el = parent(node);
    while (parent(el) && getComputedStyle(el).display === "inline") el = parent(el);
    return el;
  }

  // Padding of inline boxes (such as code) between a text node and its block.
  function padding(node, side) {
    let sum = 0;
    for (let el = parent(node), end = block(node); el && el !== end; el = parent(el)) {
      const style = getComputedStyle(el);
      sum += (parseFloat(style["padding" + side]) || 0) + (parseFloat(style["border" + side + "Width"]) || 0);
    }
    return sum;
  }

  // Neighbours on one line with nothing but inline padding between them.
  function touching(last, node, r) {
    const p = rangeRect(last.node, last.end - 1, last.end);
    return Math.min(p.bottom, r.bottom) > Math.max(p.top, r.top) &&
      Math.abs(r.left - p.right) <= padding(last.node, "Right") + padding(node, "Left") + 1;
  }

  function areaText(root, area, ignore) {
    const walker = dom.createTreeWalker.call(document, root, NodeFilter.SHOW_TEXT);
    const fragments = [];
    let text = "";
    let gap = false; // whitespace-only nodes separate inline neighbours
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
        const joined = last && !gap && last.node !== node && last.end === last.node.length &&
          start === 0 && block(last.node) === block(node) && touching(last, node, r);
        fragments.push({ node, start, end });
        if (text && !joined) text += " ";
      }
      gap = false;
      text += node.data.slice(start, end);
    }
    while (text.length < 1000 && walker.nextNode()) {
      const node = walker.currentNode;
      if (!node.data.trim()) { gap = true; continue; }
      if (getComputedStyle(parent(node)).visibility !== "visible") continue;
      if (ignore && Element.prototype.closest.call(parent(node), ignore)) continue;
      include(node, 0, node.length);
    }
    return { text, fragments: fragments.map(f => fragment(root, f.node, f.start, f.end)) };
  }

  // An SVG diagram or an image is one DOM element, so the element alone does not
  // say which part was marked. Record the named shapes near the mark, or the
  // position in the image's own pixels. Neither depends on the window size.
  const HIT_DISTANCE = 8;
  const MIN_DIAGRAM_SIZE = 64; // smaller SVGs are icons
  const plain = text => excerpt(text || "", 200);
  const boxGap = (r, p) => Math.hypot(Math.max(r.left - p.x, 0, p.x - r.right), Math.max(r.top - p.y, 0, p.y - r.bottom));
  const overlap = (a, b) => Math.max(0, Math.min(a.right, b.right) - Math.max(a.left, b.left)) *
    Math.max(0, Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top));

  function diagramParts(svgRoot) {
    const named = [...svgRoot.querySelectorAll("[data-mark-label]")];
    if (named.length) return named.map(el => ({ el, label: plain(attr(el, "data-mark-label")), edge: el.hasAttribute("data-mark-edge") }));
    const parts = [];
    for (const el of svgRoot.querySelectorAll(".node, .edgeLabel, text, foreignObject")) {
      const label = plain(el.textContent);
      if (label && !parts.some(part => part.el.contains(el))) parts.push({ el, label });
    }
    return parts;
  }

  function edgePoints(part) {
    const line = part.edge && part.el.querySelector("path, line");
    const matrix = line && line.getScreenCTM();
    if (!matrix) return null;
    const length = line.getTotalLength();
    return Array.from({ length: 61 }, (_, i) => line.getPointAtLength(length * i / 60).matrixTransform(matrix));
  }

  function partGap(part, point) {
    const points = edgePoints(part);
    return points ? Math.min(...points.map(p => Math.hypot(p.x - point.x, p.y - point.y))) : boxGap(rect(part.el), point);
  }

  function partInside(part, area) {
    const points = edgePoints(part);
    if (points) return points.some(p => boxGap(area, p) === 0);
    return overlap(rect(part.el), area) > 0;
  }

  const nearestParts = (svgRoot, point) => diagramParts(svgRoot)
    .map(part => ({ ...part, gap: partGap(part, point) })).sort((a, b) => a.gap - b.gap);

  function findMedia(root, point, area, ignore) {
    const usable = el => {
      const r = rect(el);
      const name = Reflect.get(Element.prototype, "localName", el);
      return (name === "img" || r.width >= MIN_DIAGRAM_SIZE && r.height >= MIN_DIAGRAM_SIZE) &&
        !(ignore && Element.prototype.closest.call(el, ignore)) && !(name === "svg" && el.ownerSVGElement);
    };
    let found = null;
    let best = area ? area.width * area.height / 2 : 0;
    for (const el of root.querySelectorAll("img, svg")) {
      const r = rect(el);
      if (area) {
        // An area belongs to the picture that fills at least half of it.
        const size = overlap(r, area);
        if (size > 0 && size >= best && usable(el)) { found = el; best = size; }
      } else if (r.width && boxGap(r, point) === 0 && usable(el)) found = el;
    }
    if (!found || area) return found;
    // Something else may cover the picture, except the viewer's own buttons.
    const top = dom.elementFromPoint.call(document, point.x, point.y);
    return !top || found.contains(top) || top.contains(found) || ignore && Element.prototype.closest.call(top, ignore) ? found : null;
  }

  // Where the picture itself is drawn, without padding or object-fit margins.
  function imageBox(img) {
    const r = rect(img);
    const style = getComputedStyle(img);
    const px = name => parseFloat(style[name]) || 0;
    const left = r.left + px("borderLeftWidth") + px("paddingLeft"), top = r.top + px("borderTopWidth") + px("paddingTop");
    const width = r.right - px("borderRightWidth") - px("paddingRight") - left;
    const height = r.bottom - px("borderBottomWidth") - px("paddingBottom") - top;
    const { naturalWidth: nw, naturalHeight: nh } = img;
    const contain = Math.min(width / nw, height / nh);
    const scale = { contain, cover: Math.max(width / nw, height / nh), none: 1, "scale-down": Math.min(1, contain) }[style.objectFit];
    if (!nw || !nh || !scale) return box(left, top, left + width, top + height);
    const [ax, ay] = style.objectPosition.split(" ").map(v => v.endsWith("%") ? parseFloat(v) / 100 : .5);
    const x = left + (width - nw * scale) * ax, y = top + (height - nh * scale) * (ay ?? .5);
    return box(x, y, x + nw * scale, y + nh * scale);
  }

  function imageSource(img) {
    const src = img.currentSrc || img.src;
    if (!/^https?:/i.test(src)) return "";
    return (new URL(src).searchParams.get("path") || "").slice(0, 500);
  }

  function describePlace(media, point, area) {
    const image = Reflect.get(Element.prototype, "localName", media) === "img";
    const frame = image ? imageBox(media) : rect(media);
    const clip = n => clamp(n, 0, 1);
    const at = p => { const r = relative(p, frame); return { x: clip(r.x), y: clip(r.y) }; };
    const place = { type: image ? "image" : "diagram", ...at(point), near: [] };
    if (area) {
      const a = at({ x: area.left, y: area.top }), b = at({ x: area.right, y: area.bottom });
      Object.assign(place, a, { width: b.x - a.x, height: b.y - a.y });
    }
    if (image) return { ...place, src: imageSource(media), pixelWidth: media.naturalWidth, pixelHeight: media.naturalHeight };
    const parts = nearestParts(media, point);
    const hits = area ? parts.filter(part => partInside(part, area)) : parts.filter(part => part.gap <= HIT_DISTANCE).slice(0, 1);
    const names = list => [...new Set(list.map(part => part.label))];
    place.labels = names(hits).slice(0, 20);
    if (!hits.length) place.near = names(parts).slice(0, 3);
    return place;
  }

  // Text beside the tip, for an arrow that stopped just short of it.
  function nearbyText(root, point) {
    const caret = dom.caretPositionFromPoint?.call(document, point.x, point.y) || dom.caretRangeFromPoint?.call(document, point.x, point.y);
    const node = caret?.offsetNode || caret?.startContainer;
    if (!(node instanceof Text) || !root.contains(node) || !node.length) return "";
    const i = Math.min(caret.offset ?? caret.startOffset, node.length - 1);
    if (boxGap(rangeRect(node, i, i + 1), point) > 40) return "";
    return excerpt(node.data.slice(0, i).slice(-60).split(/\n/).at(-1) + node.data.slice(i, i + 60).split(/\n/)[0], 120);
  }

  function createMark(root, page, kind, a, b, ignore) {
    const area = kind === "area" && between(a, b);
    const point = area ? { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 } : b;
    const hit = dom.elementFromPoint.call(document, point.x, point.y);
    const selection = area ? areaText(root, area, ignore) : arrowText(root, point);
    const media = findMedia(root, point, area, ignore);
    const target = selection?.node ? parent(selection.node) : !selection?.text && media || (root.contains(hit) ? hit : root);
    const fragments = selection?.fragments || [];
    const anchor = textBox(root, fragments) || (target === root ? page : rect(target));
    const label = attr(target, "aria-label") || attr(target, "alt") || attr(target, "placeholder") || attr(target, "title");
    const text = selection?.text || label || (target !== root && target instanceof HTMLElement &&
      Reflect.get(HTMLElement.prototype, "innerText", target)) || "";
    const { path, clipped } = selector(root, target);
    const mark = { kind, selector: path, clipped, text: excerpt(text, 1000),
      point: relative(point, page), fragments, anchor: relative(point, anchor) };
    if (selection?.focus) mark.focus = selection.focus;
    if (media) mark.place = describePlace(media, point, area);
    else if (!area && !selection) {
      const near = nearbyText(root, point);
      if (near) mark.place = { type: "text", near: [near] };
    }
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
      const whole = mark.selector === ":scope" || mark.selector === "body";
      const el = whole ? root : root.querySelector(mark.selector);
      if (whole && !mark.fragments.length) anchor = page;
      else if (el && el !== root && !mark.fragments.length && !mark.clipped) anchor = rect(el);
      else {
        // The original target is not rendered (for example a diagram still being
        // drawn). Its anchor offsets do not apply, so use page coordinates.
        if (mark.kind === "arrow") {
          const tip = absolute(mark.point, page);
          return [{ x: tip.x + mark.tail.x, y: tip.y + mark.tail.y }, tip];
        }
        const { x, y, width, height } = mark.bounds;
        return [absolute({ x, y }, page), absolute({ x: x + width, y: y + height }, page)];
      }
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

  // A copy of the document that can be drawn as an image: no scripts, current
  // form and canvas contents, and every image listed for the workspace to fetch.
  const SHOT_MARGIN = 120;
  const SHOT_MIN_HEIGHT = 400;
  const SHOT_GROUP_HEIGHT = 1000;
  const BLANK = "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";

  function copyDocument(source, regions, ignore) {
    const copy = Reflect.apply(Node.prototype.cloneNode, source, [true]);
    const all = el => [el, ...Element.prototype.querySelectorAll.call(el, "*")];
    const originals = all(source), copies = all(copy);
    const images = [];
    const visible = el => {
      const r = rect(el);
      return r.width > 0 && r.height > 0 && regions.some(({ top, bottom }) => r.bottom >= top && r.top <= bottom);
    };
    const fixSize = (from, to) => {
      const { width, height } = getComputedStyle(from);
      to.style.setProperty("width", width, "important");
      to.style.setProperty("height", height, "important");
    };
    originals.forEach((from, i) => {
      let to = copies[i];
      const name = Reflect.get(Element.prototype, "localName", from);
      // Keep the elements themselves so that :nth-child rules still match.
      if (/^(script|noscript|template|iframe|object|embed|video|audio)$/.test(name)) {
        to.textContent = "";
        for (const key of ["src", "srcdoc", "data", "poster"]) to.removeAttribute(key);
      } else if (name === "img") {
        const src = from.currentSrc || from.src;
        for (const key of ["srcset", "sizes", "loading"]) to.removeAttribute(key);
        fixSize(from, to);
        if (src && visible(from)) to.setAttribute("src", "vibe-image:" + (images.push(src) - 1));
        else to.setAttribute("src", BLANK);
      } else if (name === "canvas") {
        const picture = dom.createElement.call(document, "img");
        for (const key of ["id", "class", "style"]) if (from.hasAttribute(key)) picture.setAttribute(key, attr(from, key));
        fixSize(from, picture);
        let src = BLANK;
        // Reading a canvas that holds another site's picture throws.
        try { if (visible(from)) src = from.toDataURL("image/webp", .92); } catch { /* leave it blank */ }
        picture.setAttribute("src", src);
        to.replaceWith(picture);
        to = picture;
      } else if (name === "input") {
        if (from.type === "password" || from.type === "file") to.removeAttribute("value");
        else to.setAttribute("value", from.value);
        if (from.checked) to.setAttribute("checked", ""); else to.removeAttribute("checked");
      } else if (name === "textarea") to.textContent = from.value;
      else if (name === "option") {
        if (from.selected) to.setAttribute("selected", ""); else to.removeAttribute("selected");
      } else if (name === "style") to.textContent = ""; // documentStyles() lists every rule
      else if (name === "source" || name === "link") for (const key of ["src", "srcset", "href"]) to.removeAttribute(key);
      if (ignore && Element.prototype.matches.call(from, ignore)) to.style.setProperty("visibility", "hidden", "important");
      // XML rejects attribute names such as @click and undeclared prefixes.
      for (const { name: key, namespaceURI } of [...Reflect.get(Element.prototype, "attributes", to)]) {
        if (/^on/i.test(key) || !/^[A-Za-z_][\w.-]*(:[\w.-]+)?$/.test(key) || !namespaceURI && key.includes(":")) to.removeAttribute(key);
      }
      if (i && (from.scrollTop || from.scrollLeft)) {
        for (const child of Reflect.get(Element.prototype, "children", to)) {
          child.style.setProperty("transform", "translate(" + -from.scrollLeft + "px, " + -from.scrollTop + "px)");
        }
      }
    });
    for (const overlay of copy.querySelectorAll("[data-mark-layer]")) overlay.remove();
    return { copy, images };
  }

  // The first block's margin collapses out of the root in the page, but stays
  // inside the separate box that holds the copy. Return it so it can be undone.
  function collapsedMargin(root) {
    let most = 0, least = 0;
    const add = value => { const n = parseFloat(value) || 0; most = Math.max(most, n); least = Math.min(least, n); };
    // Returns true once something stops the margins from collapsing further.
    const visit = el => {
      for (const node of el.childNodes) {
        if (node instanceof Text) { if (node.data.trim()) return true; continue; }
        if (!(node instanceof Element)) continue;
        const style = getComputedStyle(node);
        if (style.display === "none" || /absolute|fixed/.test(style.position) || style.float !== "none") continue;
        if (!/^(block|list-item|table|flex|grid|flow-root)$/.test(style.display)) return true;
        add(style.marginTop);
        if (!/^(block|list-item)$/.test(style.display) || style.overflow !== "visible" ||
            parseFloat(style.paddingTop) || parseFloat(style.borderTopWidth) || visit(node)) return true;
        if (rect(node).height) return true;
        add(style.marginBottom); // an empty block: its neighbour collapses with it
      }
      return false;
    };
    const own = getComputedStyle(root);
    if (parseFloat(own.paddingTop) || parseFloat(own.borderTopWidth) || own.overflow !== "visible" || own.display !== "block") return 0;
    visit(root);
    return most + least;
  }

  function documentStyles() {
    return [...Reflect.get(Document.prototype, "styleSheets", document)].filter(sheet => !sheet.disabled).map(sheet => {
      const css = [...sheet.cssRules].map(rule => rule.cssText).join("\n");
      return sheet.media.mediaText ? "@media " + sheet.media.mediaText + "{" + css + "}" : css;
    }).join("\n");
  }

  globalThis.createMarkLayer = (root, { onCreate, onCancel, ignore }) => {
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
    // The parts of the document around the marks, for the workspace to turn into
    // images. Marks close together share a picture. Everything else is left out.
    function snapshot() {
      const page = pageBox();
      const placed = marks.map(mark => { const [a, b] = geometry(root, page, mark); return { number: mark.number, kind: mark.kind, a, b }; });
      const spans = [];
      for (const { a, b } of [...placed].sort((m, n) => Math.min(m.a.y, m.b.y) - Math.min(n.a.y, n.b.y))) {
        let top = Math.max(page.top, Math.min(a.y, b.y) - SHOT_MARGIN), bottom = Math.min(page.bottom, Math.max(a.y, b.y) + SHOT_MARGIN);
        const lack = SHOT_MIN_HEIGHT - (bottom - top);
        if (lack > 0) { top = Math.max(page.top, top - lack / 2); bottom = Math.min(page.bottom, top + SHOT_MIN_HEIGHT); }
        const last = spans.at(-1);
        if (last && (bottom <= last.bottom || top < last.bottom && bottom - last.top <= SHOT_GROUP_HEIGHT)) last.bottom = Math.max(last.bottom, bottom);
        else if (bottom > top) spans.push({ top, bottom });
      }
      if (!spans.length) return null;
      const left = preview ? 0 : Math.floor(page.left), right = preview ? innerWidth : Math.ceil(page.right);
      const boxes = spans.map(({ top, bottom }) => box(left, Math.floor(top), right, Math.ceil(bottom)));
      const { copy, images } = copyDocument(preview ? host : root, boxes, ignore);
      if (!preview) {
        for (const [key, value] of Object.entries({ width: page.width + "px", height: page.height + "px", margin: "0", "box-sizing": "border-box" })) copy.style.setProperty(key, value, "important");
      }
      // Rules such as ".paper p" and inherited fonts need the ancestors, but not their boxes.
      let tree = copy;
      for (let el = preview ? null : parent(root); el; el = parent(el)) {
        const shell = Reflect.apply(Node.prototype.cloneNode, el, [false]);
        shell.style.setProperty("display", "contents", "important");
        shell.append(tree);
        tree = shell;
      }
      const serialize = node => new XMLSerializer().serializeToString(node);
      const regions = boxes.map(region => {
        const shift = p => ({ x: p.x - region.left, y: p.y - region.top });
        const shown = placed.filter(({ a, b }) => Math.max(a.y, b.y) >= region.top && Math.min(a.y, b.y) <= region.bottom);
        return {
          x: region.left, y: region.top, width: region.width, height: region.height,
          shapes: shown.map(({ number, kind, a, b }) => serialize(draw(kind, number, a, b, region, page))).join(""),
          marks: shown.map(mark => ({ ...mark, a: shift(mark.a), b: shift(mark.b) })),
        };
      });
      const colors = [];
      for (let el = preview ? Reflect.get(Document.prototype, "body", document) : root; el; el = parent(el)) colors.push(getComputedStyle(el).backgroundColor);
      return {
        markup: serialize(tree), images, styles: documentStyles(), regions,
        view: { width: innerWidth, height: preview ? innerHeight : SHOT_GROUP_HEIGHT },
        origin: { x: page.left, y: page.top - (preview ? 0 : collapsedMargin(root)), width: preview ? innerWidth : page.width, height: preview ? innerHeight : page.height },
        rootFont: getComputedStyle(Reflect.get(Document.prototype, "documentElement", document)).fontSize,
        background: colors.find(color => color && color !== "rgba(0, 0, 0, 0)") || "white",
      };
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
    // The click that ends a drag must not reach the document underneath, where
    // it would follow a link or be recorded as a separate interaction.
    function swallowClick() {
      const ended = new AbortController();
      const swallow = event => { event.preventDefault(); event.stopImmediatePropagation(); };
      for (const type of ["mouseup", "click"]) {
        window.addEventListener(type, swallow, { capture: true, signal: ended.signal });
      }
      window.addEventListener("pointerdown", () => ended.abort(), { capture: true, once: true, signal: ended.signal });
      setTimeout(() => ended.abort(), 50);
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
      const start = kind === "arrow" ? { x: event.clientX, y: event.clientY } : end;
      drag = { id: event.pointerId, start: relative(start, page), end };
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
      if (Math.hypot(width, height) < 4) {
        // A click or a slip, not a mark. Keep the tool on for another try.
        start(mode);
        return swallowClick();
      }
      // Dragging along one line gives a nearly flat rectangle. Keep it visible.
      if (mode === "area") {
        for (const [axis, size] of [["x", width], ["y", height]]) {
          const pad = (FLAT_AREA - size) / 2;
          if (pad <= 0) continue;
          const low = a[axis] <= b[axis] ? a : b;
          low[axis] -= pad;
          (low === a ? b : a)[axis] += pad;
        }
      }
      start(null); // Restore hit testing before looking up the target.
      swallowClick();
      onCreate(createMark(root, page, mode, a, b, ignore), mode === "area" ? between(a, b) : between(b, b));
    };
    layer.onpointercancel = layer.onlostpointercapture = event => {
      if (drag?.id === event.pointerId) cancel();
    };
    const events = new AbortController();
    const options = { capture: true, signal: events.signal };
    window.addEventListener("keydown", event => { if (event.key === "Escape" && !event.isComposing) cancel(); }, options);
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
    changes.observe(root, { childList: true, subtree: true, attributes: true, characterData: true });
    start(null);
    return {
      start, cancel, snapshot,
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
