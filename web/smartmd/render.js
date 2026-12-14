import { Marked } from "./vendor/marked.js";
import { preprocessSmartMd, applySmartTableSpecs } from "./mdview/smartmd.js";
import { findTextFenceClose } from "./mdview/block-parser.js";
import { fixCjkEmphasis } from "./mdview/cjk-emphasis.js";
import JobFlow from "./mdview/jobflow.js";
import Layout from "./mdview/layout.js";
import { navigationToMermaid } from "./mdview/navigation.js";
import { stateToMermaid } from "./mdview/state.js";
import { clean } from "./sanitize.js";
import { enableBlockActions } from "./block-actions.js";
import { esc } from "../ui.js";

const parser = new Marked({ gfm: true });
parser.use({ tokenizer: {
  fences(src) {
    if (!/^(`{3,}|~{3,})[ \t]*text[ \t]*(\n|$)/i.test(src)) return false;
    const lines = src.split("\n");
    const end = findTextFenceClose(lines, 0);
    if (end < 0) return false;
    return { type: "code", lang: "text", raw: lines.slice(0, end + 1).join("\n"), text: lines.slice(1, end).join("\n") };
  },
} });

function imagePath(source, folder) {
  if (!source || /^[\/\\#?]|^[a-z][a-z\d+.-]*:/i.test(source)) return null;
  let decoded;
  try { decoded = decodeURIComponent(source.split(/[?#]/)[0]); } catch { return null; }
  if (/^[\/\\]|[\\\x00-\x1f]/.test(decoded)) return null;
  const parts = folder ? [folder] : [];
  for (const part of decoded.split("/")) {
    if (part === "" || part === ".") continue;
    if (part === "..") {
      if (!parts.length) return null;
      parts.pop();
    } else parts.push(part);
  }
  return parts.length ? parts.join("/") : null;
}

function layoutMarkup(code) {
  // A valid shared subtree can expand exponentially as HTML. Check its expanded size first.
  const { rootName, containers } = Layout.parseLayoutDSL(code);
  let remaining = 3000;
  function visit(name, depth) {
    if (--remaining < 0 || depth > 64) throw new Error("레이아웃이 너무 복잡합니다.");
    for (const child of containers.get(name)?.children || []) visit(child.name, depth + 1);
  }
  visit(rootName, 0);
  return Layout.generateHTML(code);
}

function preserveFences(source, transform, tabToken) {
  const lines = source.split("\n");
  const fences = [];
  const token = "VIBEFENCE" + crypto.randomUUID().replace(/-/g, "") + "X";
  const masked = [];
  for (let i = 0; i < lines.length; i++) {
    const opener = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(lines[i]);
    if (!opener) { masked.push(lines[i]); continue; }
    let end = i + 1;
    if (opener[2].trim().toLowerCase() === "text") {
      end = findTextFenceClose(lines, i);
      if (end < 0) end = lines.length - 1;
    } else {
      const close = new RegExp("^ {0,3}" + opener[1][0] + "{" + opener[1].length + ",}[ \\t]*$");
      while (end < lines.length && !close.test(lines[end])) end++;
    }
    masked.push(token + fences.length + "X");
    // Marked expands leading tabs before it parses fences. Preserve them for copying.
    fences.push(lines.slice(i, end + 1).join("\n").replace(/^( *)\t/gm, "$1" + tabToken));
    i = end;
  }
  const pattern = new RegExp(token + "(\\d+)X", "g");
  const restore = text => text.replace(pattern, (_, number) => fences[Number(number)]);
  return restore(transform(masked.join("\n"), restore));
}

export async function render(target, source, base, folder) {
  const renderer = new parser.Renderer();
  const plainCode = renderer.code.bind(renderer);
  const images = [];
  const diagrams = [];
  const sources = new Map();
  const tabToken = "VIBETAB" + crypto.randomUUID();
  renderer.image = (src, title, alt) => {
    const path = imagePath(src, folder);
    if (!path) return esc(alt || "이미지");
    const index = images.push(path) - 1;
    return `<img data-vibe-image="${index}" alt="${esc(alt)}" title="${esc(title)}">`;
  };
  renderer.checkbox = checked => checked ? "☑ " : "☐ ";
  renderer.code = (code, language = "") => {
    code = code.replaceAll(tabToken, "\t");
    const key = crypto.randomUUID();
    sources.set(key, code);
    // Keep the original code out of HTML, including for diagrams converted to Mermaid.
    return codeMarkup(code, language).replace(/^<(pre|div)\b/, `<$1 data-vibe-code="${key}"`);
  };
  function codeMarkup(code, language) {
    const lang = language.trim().split(/\s/)[0].toLowerCase();
    if (code.length > 50000) return plainCode(code, language);
    try {
      if (lang === "jobflow") return '<div class="jobflow-diagram">' + JobFlow.generateSVG(code) + "</div>";
      if (lang === "layout") return '<div class="layout-diagram">' + layoutMarkup(code) + "</div>";
      if (["mermaid", "navigation", "state"].includes(lang)) {
        const diagram = lang === "navigation" ? navigationToMermaid(code) : lang === "state" ? stateToMermaid(code) : code;
        const index = diagrams.push(diagram) - 1;
        const cls = lang === "mermaid" ? "mermaid" : lang + "-diagram mermaid";
        return `<div class="${cls}" data-vibe-diagram="${index}"><pre><code>${esc(code)}</code></pre></div>`;
      }
    } catch { return plainCode(code, language); }
    return plainCode(code, language);
  }
  const parse = content => parser.parse(content, { renderer });
  const transformed = preserveFences(source.replace(/\r\n?/g, "\n"), (masked, restore) =>
    fixCjkEmphasis(preprocessSmartMd(masked, inner => parse(restore(inner)))), tabToken);
  const html = parse(transformed).replaceAll(tabToken, "\t").replace(/<!--SMART_TABLE_(SPEC|ALIGN):([\s\S]*?)-->/g, (_, kind, value) =>
    `<span data-vibe-table="${kind}" data-vibe-value="${esc(value)}"></span>`);
  const result = clean(html);
  for (const marker of result.querySelectorAll("[data-vibe-table]")) {
    const kind = marker.dataset.vibeTable;
    const value = marker.dataset.vibeValue || "";
    marker.removeAttribute("data-vibe-value");
    if (kind === "ALIGN" && /^(left|right|center)$/.test(value)) {
      marker.replaceWith(document.createComment("SMART_TABLE_ALIGN:" + value));
    } else if (kind === "SPEC") {
      try {
        const specs = JSON.parse(decodeURIComponent(value));
        if (!Array.isArray(specs) || specs.some(s => !s || typeof s !== "object")) throw new Error();
        const safe = specs.map(s => ({
          title: typeof s.title === "string" ? s.title : "",
          width: /^[\d.]+%?$/.test(s.width) ? s.width : "",
          align: /^(left|right|center)$/.test(s.align) ? s.align : "",
        }));
        marker.replaceWith(document.createComment("SMART_TABLE_SPEC:" + encodeURIComponent(JSON.stringify(safe))));
      } catch { marker.remove(); }
    } else marker.remove();
  }
  applySmartTableSpecs(result);
  for (const image of result.querySelectorAll("img")) {
    const path = images[Number(image.dataset.vibeImage)];
    if (!path) { image.replaceWith(document.createTextNode(image.alt)); continue; }
    image.src = "/api" + base + "/image?path=" + encodeURIComponent(path);
    image.loading = "lazy";
    image.removeAttribute("data-vibe-image");
  }
  enableBlockActions(result, sources);
  target.replaceChildren(result);
  target.classList.remove("smartmd-source");
  target.onclick = event => {
    const anchor = event.target.closest("a[href^='#']");
    if (anchor && target.contains(anchor)) {
      event.preventDefault();
      document.getElementById(anchor.getAttribute("href").slice(1))?.scrollIntoView({ block: "start" });
    }
  };
  const codes = [...target.querySelectorAll("pre code[class*='language-']")].filter(node => !node.closest(".mermaid"));
  if (codes.length) {
    const { default: highlighter } = await import("./vendor/highlight.js");
    for (const code of codes) {
      const lang = [...code.classList].find(c => c.startsWith("language-"))?.slice(9);
      if (!lang || !highlighter.getLanguage(lang) || code.textContent.length > 50000) continue;
      const highlighted = highlighter.highlight(code.textContent, { language: lang }).value;
      code.replaceChildren(clean(highlighted));
      code.classList.add("hljs");
    }
  }
  for (const node of target.querySelectorAll("[data-vibe-diagram]")) {
    if (!target.isConnected) return;
    const diagram = diagrams[Number(node.dataset.vibeDiagram)];
    node.removeAttribute("data-vibe-diagram");
    try {
      const { diagramSvg } = await import("./diagrams.js");
      const svg = clean(await diagramSvg(diagram), true);
      if (svg.querySelector("svg")) node.replaceChildren(svg);
    } catch { /* Keep the original fenced source when a diagram cannot be drawn. */ }
  }
}
