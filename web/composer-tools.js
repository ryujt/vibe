import "./mark-layer.js";
import { pickAttachments } from "./attachments.js";
import { drawMarkImages } from "./mark-shots.js";
import { bindRecording, micButton, recordingPanel } from "./recording.js";
import { esc, status } from "./ui.js";

// Keep the unsent material beside its draft, never in storage or the document.
const states = new Map();
const kindNames = { arrow: "화살표", area: "영역" };
const markLimit = 32;
const blockButtons = ".smartmd-copy, .smartmd-expand";
const options = [
  ["file", "파일", "M5 3h9l5 5v13H5z M14 3v6h5 M9 13h6 M9 17h5"],
  ["folder", "폴더", "M3 6a2 2 0 0 1 2-2h5l3 3h6a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z M3 10h18"],
  ["arrow", "화살표", "M5 19 19 5 M7 5h12v12"],
  ["area", "영역", "M4 8V4h4 M11 4h2 M16 4h4v4 M20 11v2 M20 16v4h-4 M13 20h-2 M8 20H4v-4 M4 13v-2"],
];

export function toolsMarkup(disabled) {
  const menu = options.map(([kind, label, path]) => `<button type="button" data-add="${kind}">
    <svg viewBox="0 0 24 24" width="19" height="19" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${path}"/></svg>
    ${label} 추가</button>`).join("");
  return `<div class="composer-extras" hidden>
    <div class="reference-list"></div>
    <div class="tool-hint"><small role="status"></small><button type="button" data-cancel-mark hidden>그리기 취소</button></div>
  </div>
  ${recordingPanel}
  <div class="add-tools">
    <button id="add-button" type="button" title="추가하기" aria-label="추가하기" aria-controls="add-menu" aria-expanded="false" ${disabled ? "disabled" : ""}>+</button>
    ${micButton(disabled)}
    <div id="add-menu" role="group" aria-label="추가하기" hidden>${menu}</div>
  </div>`;
}

export const clearTools = key => states.delete(key);
export const toolsVersion = key => states.get(key)?.version;
// Draw the marked parts while the document is still on screen. A request must
// not wait long for them or fail without them.
export async function toolsPayload(key) {
  const payload = {};
  const state = states.get(key);
  if (state?.marks.length) {
    // DOM paths and rendering offsets are local to the current view.
    payload.marks = state.marks.map(({ number, kind, text, focus, selector, point, bounds, place }) =>
      ({ number, kind, text, focus, selector, point, bounds, place }));
    let timeout;
    const images = await Promise.race([
      state.draw().catch(() => []),
      new Promise(resolve => { timeout = setTimeout(resolve, 6000, []); }),
    ]);
    clearTimeout(timeout);
    if (images.length) payload.markImages = images;
  }
  if (state?.attachments.length) payload.attachments = state.attachments;
  if (state?.recording) {
    const { mimeType, durationMs, data } = state.recording;
    payload.recording = { mimeType, durationMs, data };
  }
  return payload;
}

// An opaque preview has no access to the workspace. Only its dedicated port
// receives marks, and never the contents of the text field or attachments.
function previewLayer(frame, callbacks, signal) {
  const { port1, port2 } = new MessageChannel();
  let ready = false, kind, action = 0, timeout, copied;
  const send = data => port1.postMessage(data);
  port1.onmessage = ({ data }) => {
    if (signal.aborted) return;
    if (data.type === "ready") {
      clearTimeout(timeout);
      ready = true;
      callbacks.onReady();
      return;
    }
    if (data.type === "snapshot") return copied?.(data.snapshot);
    // The user can switch tools before the previous cancellation returns.
    if (data.action !== action || !kind) return;
    if (data.type === "created" && data.mark?.kind === kind) {
      kind = null;
      callbacks.onCreate(data.mark);
    } else if (data.type === "cancelled") {
      kind = null;
      callbacks.onCancel();
    }
  };
  frame.addEventListener("load", () => {
    frame.contentWindow.postMessage("vibe:marks", "*", [port2]);
    timeout = setTimeout(() => {
      if (!ready) callbacks.onUnavailable();
    }, 4000);
  }, { signal, once: true });
  return {
    start(mode) { kind = mode; send({ type: "start", kind, action: ++action }); },
    cancel() { kind = null; if (ready) send({ type: "cancel" }); },
    render(marks) { if (ready) send({ type: "render", marks }); },
    snapshot() {
      if (!ready) return null;
      return new Promise(resolve => { copied = resolve; send({ type: "snapshot" }); });
    },
    destroy() { clearTimeout(timeout); port1.close(); port2.close(); },
  };
}

export function bindTools(form, key, signal, revision) {
  const field = form.elements.input;
  const add = form.querySelector("#add-button");
  const menu = form.querySelector("#add-menu");
  const extras = form.querySelector(".composer-extras");
  const list = extras.querySelector(".reference-list");
  const hint = extras.querySelector("[role=status]");
  const cancel = extras.querySelector("[data-cancel-mark]");
  const root = document.querySelector(".paper > .smartmd") || document.querySelector(".dialogue .smartmd")?.closest(".dialogue");
  const frame = document.querySelector(".screen-preview iframe");
  const state = states.get(key) || { marks: [], attachments: [], next: 1 };
  let drawing, layer, reading = false, recording = false, drawable = Boolean(root);

  function syncButtons() {
    for (const button of document.querySelectorAll("#add-button, #composer button[type=submit], #create-doc, #update-doc, #edit-doc, #screen-records")) {
      button.disabled = reading || recording;
    }
    if (!recording) form.querySelector("#mic-button").disabled = reading || Boolean(state.recording);
    form.querySelector("[data-remove-recording]").disabled = reading;
  }

  function changed() {
    state.version = crypto.randomUUID();
    states.set(key, state);
    render();
  }
  function showHint(text, failed = false) {
    status(hint, text, failed);
    cancel.hidden = !drawing;
    extras.hidden = !text && !list.children.length;
  }
  function render() {
    const marks = state.marks.map(({ number, kind, text }) => {
      const name = number + "번 " + kindNames[kind];
      return `<span class="reference mark">
        <button type="button" data-reference-number="${number}" title="${esc(text || name)}" aria-label="${name} 입력">${name}</button>
        <button type="button" data-remove-mark="${number}" aria-label="${name} 삭제">×</button>
      </span>`;
    });
    const files = state.attachments.map(({ path }, index) => `<span class="reference file">
        <span title="${esc(path)}">${esc(path)}</span>
        <button type="button" data-remove-attachment="${index}" aria-label="${esc(path)} 첨부 취소" ${reading ? "disabled" : ""}>×</button>
      </span>`);
    list.innerHTML = marks.concat(files).join("");
    layer?.render(state.marks);
    extras.hidden = !hint.textContent && !list.children.length;
    for (const button of menu.querySelectorAll("[data-add=arrow], [data-add=area]")) {
      button.disabled = !drawable || marks.length >= markLimit;
      button.title = !drawable ? (frame ? "미리보기 연결을 기다리고 있어요." : "표시할 내용이 없어요.") :
        button.disabled ? "표시는 최대 32개까지 추가할 수 있어요." : "";
    }
  }
  function stop() {
    drawing = null;
    showHint("");
  }
  function cancelDrawing() {
    if (!drawing) return;
    layer.cancel();
    stop();
  }
  const callbacks = {
    onReady() { drawable = true; render(); },
    onUnavailable() { showHint("미리보기에 연결하지 못했어요. 화면을 다시 열어 주세요.", true); },
    onCreate(mark) {
      if (!drawing || mark.kind !== drawing) return;
      state.marks.push({ ...mark, number: state.next++ });
      stop();
      changed();
      list.scrollTop = list.scrollHeight;
      field.focus({ preventScroll: true });
    },
    onCancel: stop,
  };
  if (frame) layer = previewLayer(frame, callbacks, signal);
  else if (root) layer = globalThis.createMarkLayer(root, { ...callbacks, ignore: blockButtons });
  state.draw = async () => {
    const snapshot = signal.aborted ? null : await layer?.snapshot();
    return snapshot ? drawMarkImages(snapshot, !frame) : [];
  };
  signal.addEventListener("abort", () => layer?.destroy(), { once: true });
  if (state.marks.length && state.revision !== revision) {
    state.marks = [];
    showHint("원문이 변경되어 이전 표시를 지웠어요. 수정할 곳을 다시 표시해 주세요.");
    changed();
  }
  state.revision = revision;
  render();

  function toggle(open) {
    menu.hidden = !open;
    add.setAttribute("aria-expanded", String(open));
    if (open) menu.querySelector("button").focus({ preventScroll: true });
  }
  add.onclick = () => toggle(menu.hidden);
  for (const type of ["pointerdown", "focusin"]) {
    document.addEventListener(type, event => {
      if (!menu.hidden && !add.parentElement.contains(event.target)) toggle(false);
    }, { signal });
  }
  window.addEventListener("blur", () => toggle(false), { signal });
  document.addEventListener("keydown", event => {
    if (event.key !== "Escape") return;
    if (!menu.hidden) { toggle(false); add.focus(); }
    else cancelDrawing();
  }, { signal });
  cancel.onclick = cancelDrawing;
  bindRecording(form, signal, {
    saved: state.recording,
    beforeStart() { toggle(false); cancelDrawing(); },
    onBusy(busy) { recording = busy; syncButtons(); },
    onStatus: showHint,
    onChange(value) { state.recording = value; changed(); },
  });
  menu.onclick = event => {
    const option = event.target.closest("button[data-add]");
    if (!option || option.disabled) return;
    toggle(false);
    cancelDrawing();
    const kind = option.dataset.add;
    if (kindNames[kind]) {
      drawing = kind;
      showHint(kind === "arrow" ? "드래그를 마친 곳을 화살표가 가리켜요." : "드래그해서 수정할 영역을 감싸세요.");
      layer.start(kind);
      return;
    }
    pickAttachments(kind, state.attachments, files => {
      state.attachments = files;
      changed();
      list.scrollTop = list.scrollHeight;
    }, showHint, signal, busy => {
      reading = busy;
      syncButtons();
      render();
    });
  };
  list.onclick = event => {
    const button = event.target.closest("button");
    if (!button || button.disabled) return;
    const { referenceNumber, removeMark, removeAttachment } = button.dataset;
    if (referenceNumber) {
      const mark = state.marks.find(item => item.number === Number(referenceNumber));
      const before = field.value.slice(0, field.selectionStart);
      const prefix = before && !/\s$/.test(before) ? " " : "";
      field.setRangeText(prefix + referenceNumber + "번 " + kindNames[mark.kind] + " ",
        field.selectionStart, field.selectionEnd, "end");
      field.dispatchEvent(new Event("input", { bubbles: true }));
      field.focus();
      return;
    }
    if (removeMark) state.marks = state.marks.filter(item => item.number !== Number(removeMark));
    if (removeAttachment !== undefined) state.attachments = state.attachments.filter((_, i) => i !== Number(removeAttachment));
    if (!drawing) showHint("");
    changed();
  };
  return input => {
    // Keep the user's prose intact when a chip is removed. A stale number
    // must not silently resolve to a different or more recent mark.
    if (state.next > 1) {
      for (const [label, number, name] of input.matchAll(/(\d+)\s*번\s*(화살표|영역)/g)) {
        if (state.marks.some(m => m.number === Number(number) && kindNames[m.kind] === name)) continue;
        showHint(label + " 표시가 없어요. 표시를 다시 그리거나 입력한 번호를 확인해 주세요.", true);
        field.focus();
        return false;
      }
    }
    return !reading && !recording && Boolean(input || state.recording);
  };
}
