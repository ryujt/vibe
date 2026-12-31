import purifier from "./vendor/purify.js";

// Only the CSS needed by diagrams and SmartMD tables crosses into the workspace.
const properties = new Set(("color fill fill-opacity stroke stroke-width stroke-dasharray stroke-linecap " +
  "stroke-linejoin opacity font-family font-size font-weight font-style text-anchor dominant-baseline " +
  "visibility display text-align width height max-width flex").split(" "));
const classes = /^(?:smart-(?:frontmatter|callout|callout-title|caption|figure|figure-caption)|info|success|warning|danger|mermaid|(?:jobflow|layout|navigation|state)-diagram|layout-(?:preview|container|component|vertical|horizontal|error)|hljs(?:-[\w-]+)?|language-[\w+-]+)$/;
const html = ("p div span h1 h2 h3 h4 h5 h6 strong b em i del s u sub sup ins kbd mark br hr blockquote ul ol li dl dt dd pre code " +
  "table thead tbody tfoot tr th td colgroup col caption a img details summary figure figcaption").split(" ");
const svg = ("svg g path rect circle ellipse line polygon polyline text tspan textPath defs marker clipPath pattern " +
  "linearGradient radialGradient stop use symbol title desc switch").split(" ");
const attrs = ("id class style href xlink:href alt title colspan rowspan start align open role aria-label aria-labelledby aria-describedby " +
  "data-vibe-table data-vibe-value data-vibe-image data-vibe-diagram data-vibe-code data-mark-label data-mark-edge viewBox preserveAspectRatio d transform points x y x1 x2 y1 y2 dx dy " +
  "width height cx cy rx ry r fill fill-opacity fill-rule stroke stroke-width stroke-linecap stroke-linejoin stroke-dasharray " +
  "stroke-dashoffset stroke-opacity opacity text-anchor dominant-baseline alignment-baseline font-size font-family font-weight " +
  "marker-end marker-mid marker-start markerWidth markerHeight markerUnits refX refY orient clip-path gradientUnits " +
  "gradientTransform offset stop-color stop-opacity patternUnits patternTransform").split(" ");
const localPaint = /^url\(\s*['"]?#[\w.:-]+['"]?\s*\)$/i;

purifier.addHook("uponSanitizeAttribute", (node, data) => {
  const name = data.attrName.toLowerCase();
  const value = data.attrValue.trim();
  if (name === "class") data.attrValue = value.split(/\s+/).filter(token => classes.test(token)).join(" ");
  if (name === "style") {
    data.attrValue = value.split(";").filter(declaration => {
      const colon = declaration.indexOf(":");
      const property = declaration.slice(0, colon).trim();
      const v = declaration.slice(colon + 1).trim();
      return properties.has(property) && (localPaint.test(v) ||
        /^[\w\s.,#%'"+-]+$/.test(v) || /^(?:rgb|rgba|hsl|hsla)\([\d.% ,+-]+\)$/i.test(v));
    }).join(";");
  } else if (name === "href" || name === "xlink:href") {
    const anchor = node.localName === "a" && node.namespaceURI !== "http://www.w3.org/2000/svg";
    data.keepAttr = value.startsWith("#") || (anchor && /^(?:https?:\/\/|mailto:)/i.test(value));
  } else if (/url\s*\(/i.test(value) && !localPaint.test(value)) data.keepAttr = false;
});

export function clean(markup, svgOnly = false) {
  // Template contents are inert; even a raw HTML image cannot fetch before its URL is checked.
  const template = document.createElement("template");
  template.innerHTML = markup;
  // Remove executable or fetch-triggering attributes while the nodes are still inert,
  // before the sanitizer clones them into its detached document.
  for (const el of template.content.querySelectorAll("*")) {
    for (const attr of [...el.attributes]) {
      if (/^on|^(src|srcset|srcdoc|poster|background|data|action|formaction)$/i.test(attr.name)) {
        el.removeAttributeNode(attr);
      }
    }
    if (["script", "style", "iframe", "object", "embed", "link", "base", "meta", "template"].includes(el.localName)) el.remove();
  }
  const fragment = purifier.sanitize(template.content, {
    RETURN_DOM_FRAGMENT: true, ALLOWED_TAGS: svgOnly ? svg : [...html, ...svg],
    ALLOWED_ATTR: attrs, ALLOW_DATA_ATTR: false, ALLOW_ARIA_ATTR: false,
  });
  const prefix = "md-" + crypto.randomUUID() + "-";
  const ids = new Map();
  const slugs = new Set();
  for (const heading of fragment.querySelectorAll("h1,h2,h3,h4,h5,h6")) {
    const base = heading.textContent.trim().toLowerCase().replace(/[^\p{L}\p{N}_ -]/gu, "").replace(/\s+/g, "-");
    if (heading.id || !base) continue;
    let slug = base;
    for (let i = 1; slugs.has(slug); i++) slug = base + "-" + i;
    slugs.add(slug);
    heading.id = slug;
  }
  for (const [index, node] of [...fragment.querySelectorAll("[id]")].entries()) {
    const old = node.id;
    node.id = prefix + index;
    if (!ids.has(old)) ids.set(old, node.id);
  }
  for (const node of fragment.querySelectorAll("*")) {
    for (const attr of [...node.attributes]) {
      if (attr.value.includes("url(")) {
        attr.value = attr.value.replace(/url\(\s*['"]?#([^)'"]+)['"]?\s*\)/g, (_, id) =>
          ids.has(id) ? "url(#" + ids.get(id) + ")" : "none");
      }
      if (["href", "xlink:href"].includes(attr.name) && attr.value.startsWith("#")) {
        let anchor = attr.value.slice(1);
        try { anchor = decodeURIComponent(anchor); } catch { /* Keep a literal fragment. */ }
        const target = ids.get(anchor);
        if (target) attr.value = "#" + target;
        else node.removeAttribute(attr.name);
      }
    }
    if (node.localName === "a" && node.hasAttribute("href") && !node.getAttribute("href").startsWith("#")) {
      node.setAttribute("target", "_blank");
      node.setAttribute("rel", "noopener noreferrer");
    }
  }
  return fragment;
}
