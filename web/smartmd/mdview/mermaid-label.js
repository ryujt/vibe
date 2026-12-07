// Mermaid label helpers shared by the generated navigation diagrams and the renderers
// that draw them.
//
const NAMED_ENTITIES = {
  amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ', middot: '·', bull: '•', hellip: '…', ndash: '–', mdash: '—',
  lsquo: '‘', rsquo: '’', ldquo: '“', rdquo: '”', laquo: '«', raquo: '»', times: '×', divide: '÷',
  deg: '°', plusmn: '±', copy: '©', reg: '®', trade: '™', euro: '€', yen: '¥', pound: '£', cent: '¢',
  sect: '§', para: '¶', larr: '←', rarr: '→', uarr: '↑', darr: '↓', harr: '↔', ne: '≠', le: '≤', ge: '≥',
};
const STYLE_LINE = /^\s*(?:style|classDef|linkStyle)\b/;
const XML_ESCAPES = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };

function decodeEntity(name) {
  if (/^\d+$/.test(name)) {
    const codePoint = Number(name);
    const valid = (codePoint >= 0x20 || codePoint === 0x09 || codePoint === 0x0a) && codePoint <= 0x10ffff
      && !(codePoint >= 0xd800 && codePoint <= 0xdfff) && !(codePoint >= 0x7f && codePoint < 0xa0);
    return valid ? String.fromCodePoint(codePoint) : undefined;
  }
  return Object.prototype.hasOwnProperty.call(NAMED_ENTITIES, name) ? NAMED_ENTITIES[name] : undefined;
}

/**
 * SVG labels show entity codes such as #quot; or #40; literally. Swap each decodable
 * code for a private-use placeholder that is absent from the code, then let restore()
 * put the real character, XML-escaped, into the rendered SVG markup. Style lines keep
 * their colours. #amp; #lt; #gt; are swapped too: Mermaid decodes them itself, but a label
 * such as <a href="javascript:...">x</a> then showed "& gt;".
 */
export function prepareSvgLabels(code) {
  const placeholders = new Map();
  let next = 0xe000;
  const allocate = () => {
    while (next <= 0xf8ff && code.includes(String.fromCharCode(next))) next += 1;
    return next <= 0xf8ff ? String.fromCharCode(next++) : null;
  };
  const prepared = code.split('\n').map(line => (STYLE_LINE.test(line) ? line : line.replace(/#(\w+);/g, (match, name) => {
    const character = decodeEntity(name);
    if (character === undefined) return match;
    let placeholder = placeholders.get(character);
    if (!placeholder) {
      placeholder = allocate();
      if (!placeholder) return match;
      placeholders.set(character, placeholder);
    }
    return placeholder;
  }))).join('\n');
  return {
    code: prepared,
    restore(svg) {
      let restored = svg;
      for (const [character, placeholder] of placeholders) {
        restored = restored.split(placeholder).join(character.replace(/[&<>"']/g, value => XML_ESCAPES[value]));
      }
      return restored;
    },
  };
}
