import { $, api, errorText, esc, link, refresh, status } from "./ui.js";
import { copyButton } from "./smartmd/block-actions.js";

export const screenPath = (key, file) => key + "/" + encodeURIComponent(file);

function bindSource(key, doc, name, previewURL, saved) {
  const dialog = $("#screen-source");
  const form = dialog.querySelector("form");
  const source = form.elements.html;
  const save = form.querySelector(".primary");
  const feedback = dialog.querySelector("[role=status]");
  const copy = copyButton(() => source.value, "HTML 복사");
  $(".doc-source-heading").append(copy);
  $("#edit-doc").onclick = async () => {
    status(feedback, "");
    dialog.showModal();
    if (!name || source.value) return;
    source.readOnly = save.disabled = copy.disabled = true;
    try {
      const response = await fetch(previewURL, { cache: "no-store" });
      if (!response.ok) throw new Error("화면 파일을 다시 열어 주세요.");
      source.value = await response.text();
      source.readOnly = save.disabled = copy.disabled = false;
      source.focus();
    } catch (error) {
      status(feedback, errorText(error), true);
    }
  };
  $("#cancel-edit").onclick = () => dialog.close();
  dialog.onclose = () => form.reset();
  dialog.onkeydown = event => {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s") {
      event.preventDefault();
      if (!event.repeat) save.click();
    }
  };
  form.onsubmit = async event => {
    event.preventDefault();
    if (save.disabled) return;
    save.disabled = source.readOnly = $("#cancel-edit").disabled = true;
    dialog.oncancel = event => event.preventDefault();
    status(feedback, "저장 중…");
    try {
      const result = await api(key, { method: "PUT", data: {
        screen: name || "", name: form.elements.title?.value, content: source.value,
        revision: doc.revision, requestId: crypto.randomUUID(),
      } });
      if (!dialog.isConnected) return;
      dialog.close();
      saved(result);
      refresh();
    } catch (error) {
      status(feedback, errorText(error), true);
      save.disabled = source.readOnly = $("#cancel-edit").disabled = false;
      dialog.oncancel = null;
    }
  };
}

export function screenDesign({ key, view, file, doc, ask, busy, generate, generateDefault, bindComposer, composer, records, progress, feedback }) {
  const files = doc.screenFiles || [];
  const initial = !files.length;
  const adding = file === "new";
  const index = file ? files.indexOf(file) : 0;
  const name = doc.screens?.[index];
  const disabled = busy ? "disabled" : "";
  const previewURL = `/api${key}/${doc.revision}/${index}/screen-preview`;
  const problem = doc.screenError || (file && !adding && !name ? "목록에서 화면 파일을 다시 선택해 주세요." : "");
  let preview;
  if (problem) {
    preview = `<div class="empty error">${esc(problem)}</div>`;
  } else if (name) {
    preview = `<header><h2>${esc(files[index])}</h2><small>HTML 미리보기</small></header>
      <iframe title="${esc(name)} 미리보기" sandbox="allow-scripts" src="${esc(previewURL)}?marks"></iframe>`;
  } else {
    preview = `<div class="empty stack">
      <h2>${initial ? "첫 화면 설계 만들기" : "새 화면 추가"}</h2>
      <p class="mute">${initial && !ask ? "프로젝트 설계와 대화에서 화면을 구성하거나 아래에 원하는 화면을 적어 주세요." : "아래에 화면 이름과 필요한 기능을 적어 주세요."}</p>
      ${initial && !ask ? `<div><button id="create-doc" class="primary" ${disabled}>프로젝트에서 화면 생성</button></div>` : ""}
    </div>`;
  }
  const placeholder = name ? `${name} 화면에서 수정할 내용을 적어 주세요.` : "예) 이메일과 비밀번호를 입력하는 로그인 화면";
  $(".reading").innerHTML = `<section class="screen-design">
    <header class="row spread">
      <h1>화면 설계</h1>
      <div class="row">
        ${records ? '<button id="screen-records">요청 이력</button>' : ""}
        ${problem ? "" : `<button id="edit-doc" ${disabled}>${name ? "원문 수정" : "직접 작성"}</button>`}
        ${!initial && !adding ? `<a id="add-screen" class="button" href="#${esc(key)}/new">＋ 화면 추가</a>` : ""}
        ${adding ? link("취소", key) : ""}
      </div>
    </header>
    <section class="screen-detail">
      <div class="screen-preview">${preview}</div>
      ${progress}${feedback}
      ${problem ? "" : composer(esc((name || "새 화면") + " 요구사항"), esc(placeholder), busy)}
    </section>
    ${records ? `<dialog id="screen-history" aria-label="화면 설계 이력"><form method="dialog"><button>닫기</button></form>${records}</dialog>` : ""}
    <dialog id="screen-source" aria-label="화면 HTML 편집">
      <form class="stack">
        ${name ? `<h2>${esc(files[index])}</h2>` : '<label class="field">화면 이름<input name="title" required placeholder="예) 홈"></label>'}
        <div class="doc-source-heading"><label for="screen-html">HTML 원문</label></div>
        <textarea id="screen-html" name="html" spellcheck="false" required placeholder="&lt;!doctype html&gt;&#10;&lt;html&gt;&lt;body&gt;화면 내용&lt;/body&gt;&lt;/html&gt;"></textarea>
        <div role="status"></div>
        <div class="row"><button type="button" id="cancel-edit">취소</button><button class="primary">저장</button></div>
      </form>
    </dialog>
  </section>`;
  if (records) {
    const history = $("#screen-history");
    history.querySelector("details").open = true;
    $("#screen-records").onclick = () => history.showModal();
  }
  if (problem) return;
  bindSource(key, doc, name, previewURL, result => {
    if (adding && location.hash === "#" + view) {
      history.replaceState(null, "", "#" + screenPath(key, result.screenFiles.at(-1)));
    }
  });
  if ($("#create-doc")) $("#create-doc").onclick = () => generateDefault("");
  $("#composer button[type=submit]").textContent = name ? "수정 요청" : initial ? "화면 생성" : "화면 추가";
  const draftKey = name ? screenPath(key, files[index]) : view;
  bindComposer(draftKey, input => generate(input, {
    screen: initial ? undefined : name || "", draftKey,
    onSuccess(result, added) {
      if (result.history?.[0]?.status === "unchanged") return "화면에 변경된 내용이 없어요.";
      if (name && added.length) return `새 화면을 추가했어요. ${added.join(", ")}`;
      return name ? `‘${name}’에 요청을 반영했어요.` : "화면을 생성했어요.";
    },
  }), doc.screenRevisions?.[index]);
  if (adding) $("#composer textarea").focus();
}
