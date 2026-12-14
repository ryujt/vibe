import { $, api, errorText, esc, refresh, status } from "./ui.js";
import { copyButton } from "./smartmd/block-actions.js";

// Keep the original revision with unsaved text across in-app navigation.
const edits = new Map();
export const hasDocumentEdit = key => edits.has(key);

function editorMarkup(name) {
  return `<section class="doc-editor">
    <header>
      <h1>${esc(name)}</h1>
      <div class="doc-tools">
        <div class="doc-views" role="group" aria-label="문서 보기 방식">
          <button data-doc-view="source">편집창만</button>
          <button data-doc-view="split">양쪽 보기</button>
          <button data-doc-view="preview">미리보기만</button>
        </div>
        <button id="swap-doc"><svg aria-hidden="true" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h14l-4-4M17 14H3l4 4"/></svg>위치 바꾸기</button>
      </div>
      <div class="row"><button id="cancel-edit">취소</button><button id="save-doc" class="primary" aria-keyshortcuts="Meta+S Control+S">저장</button></div>
    </header>
    <div id="feedback" role="status" class="feedback plain"></div>
    <div class="doc-panes">
      <div class="doc-pane">
        <div class="doc-source-heading"><label for="doc-source">Markdown 원문</label></div>
        <textarea id="doc-source" spellcheck="false" autocapitalize="off" autocorrect="off" placeholder="Markdown으로 내용을 입력하세요."></textarea>
      </div>
      <section class="doc-pane" aria-labelledby="preview-label">
        <h2 id="preview-label">미리보기</h2>
        <article id="doc-preview" class="paper" tabindex="0"></article>
      </section>
    </div>
  </section>`;
}

function bindPreview(ctx, draft, source) {
  const preview = $("#doc-preview");
  const swap = $("#swap-doc");
  const buttons = document.querySelectorAll("[data-doc-view]");
  let timer;
  let rendered;
  async function draw() {
    clearTimeout(timer);
    if (draft.view === "source" || rendered === draft.text || preview.querySelector("dialog[open]")) return;
    const text = draft.text;
    // Each render owns its target, including any diagrams still being drawn.
    const slot = document.createElement("div");
    slot.className = "smartmd";
    try {
      const { render } = await import("./smartmd/render.js");
      if (!ctx.current() || draft.text !== text || draft.view === "source") return;
      rendered = text;
      preview.replaceChildren(slot);
      await render(slot, text, ctx.base, "docs");
    } catch {
      if (!ctx.current() || draft.text !== text) return;
      slot.classList.add("smartmd-source");
      slot.textContent = text;
      preview.replaceChildren(slot);
    }
  }
  function setView(view) {
    draft.view = view;
    source.parentElement.hidden = view === "preview";
    preview.parentElement.hidden = view === "source";
    swap.disabled = view !== "split";
    for (const button of buttons) button.setAttribute("aria-pressed", button.dataset.docView === view);
    draw();
  }
  for (const button of buttons) button.onclick = () => setView(button.dataset.docView);
  const panes = $(".doc-panes");
  panes.classList.toggle("swapped", draft.swapped);
  swap.onclick = () => { draft.swapped = panes.classList.toggle("swapped"); };
  setView(draft.view);
  // Resume a pending preview update if the viewer opened during the input delay.
  preview.addEventListener("close", draw, true);
  ctx.signal.addEventListener("abort", () => clearTimeout(timer), { once: true });
  source.addEventListener("input", () => {
    clearTimeout(timer);
    if (draft.view !== "source") timer = setTimeout(draw, 150);
  });
}

export function editDocument(ctx, key, doc, onSaved) {
  const original = doc.content.replace(/\r\n?/g, "\n");
  const draft = edits.get(key) || {
    original, text: original, revision: doc.revision, crlf: doc.content.includes("\r\n"),
    view: "split", swapped: false, saving: false,
  };
  $(".reading").innerHTML = editorMarkup(doc.name);
  const source = $("#doc-source");
  const save = $("#save-doc");
  const cancel = $("#cancel-edit");
  const feedback = $("#feedback");
  source.value = draft.text;
  const copy = copyButton(() => source.value, "원문 복사");
  $(".doc-source-heading").append(copy);
  function update() {
    const changed = draft.text !== draft.original;
    const blank = !draft.text.trim();
    copy.disabled = !draft.text;
    save.disabled = draft.saving || !changed || blank;
    cancel.disabled = draft.saving;
    source.readOnly = draft.saving;
    save.textContent = draft.saving ? "저장 중…" : "저장";
    status(feedback, draft.error || (changed && blank ? "내용을 입력한 뒤 저장해 주세요." : ""), Boolean(draft.error));
  }
  source.oninput = () => {
    draft.text = source.value;
    draft.error = "";
    draft.requestId = null;
    if (draft.text === draft.original) edits.delete(key);
    else edits.set(key, draft);
    update();
  };
  cancel.onclick = () => {
    edits.delete(key);
    refresh();
  };
  save.onclick = async () => {
    draft.saving = true;
    draft.error = "";
    update();
    const content = draft.crlf ? draft.text.replaceAll("\n", "\r\n") : draft.text;
    draft.requestId ??= crypto.randomUUID();
    try {
      await api(key, { method: "PUT", data: { content, revision: draft.revision, requestId: draft.requestId } });
      edits.delete(key);
      onSaved();
    } catch (error) {
      draft.saving = false;
      draft.error = errorText(error);
      if (error.status === 409 && draft.error.includes("문서가 변경")) {
        draft.error = "다른 곳에서 문서가 변경되어 저장하지 못했어요. 취소를 누르면 최신 문서와 보존된 초안 원문을 확인할 수 있어요.";
      }
      if (ctx.current()) update();
      else if (location.hash === "#" + key) refresh();
    }
  };
  window.addEventListener("keydown", event => {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s" && !event.isComposing) {
      event.preventDefault();
      if (!event.repeat && !$("#doc-preview dialog[open]")) save.click();
    }
  }, { signal: ctx.signal });
  bindPreview(ctx, draft, source);
  update();
  if (draft.view !== "preview") {
    source.focus();
    source.setSelectionRange(0, 0);
  }
}
