const $ = selector => document.querySelector(selector);
const assert = (ok, message) => { if (!ok) throw new Error(message); };
const visible = selector => $(selector)?.getBoundingClientRect().width > 0;
async function waitFor(test) {
    const end = Date.now() + 10000;
    while (Date.now() < end) {
        if (test()) return;
        await new Promise(resolve => setTimeout(resolve, 40));
    }
    throw new Error("화면 갱신 시간 초과 · " + document.body.innerText.slice(-600));
}
async function openEditor(expected) {
    await waitFor(() => visible("#edit-doc"));
    $("#edit-doc").click();
    await waitFor(() => visible("textarea#doc-source"));
    assert($("#doc-source").value === expected, "편집창 원문 불일치");
}
function edit(text) {
    $("#doc-source").value = text;
    $("#doc-source").dispatchEvent(new Event("input", {bubbles: true}));
}
const read = async () => (await fetch("/api" + docRoute, {cache: "no-store"})).json();
location.hash = docRoute;
await waitFor(() => visible("#update-doc"));
assert($("#update-doc").nextElementSibling === $("#edit-doc"), "업데이트 옆 수정 버튼 누락");
await openEditor(original);
assert($("#save-doc").disabled, "변경 없는 문서 저장 가능");
await waitFor(() => $("#doc-preview .smartmd strong")?.textContent === "목표");
const source = () => $("#doc-source").getBoundingClientRect();
const preview = () => $("#doc-preview").getBoundingClientRect();
assert(source().right <= preview().left && preview().width > 0, "좌우 분할 배치 오류");
const snippet = 'if (x < 10 && ready) {\n\t\tlog("완료 &amp; 결과");  \n}\n';
const markdown = "# 입력 테스트\n\n```javascript\n" + snippet + "\n```\n";
edit(markdown);
await waitFor(() => $("#doc-preview pre code.hljs"));
for (const [selector, expected] of [["#doc-preview", snippet], [".doc-source-heading", markdown]]) {
    const copy = $(selector + " .smartmd-copy");
    copy.click();
    await waitFor(() => copy.dataset.copyState === "copied");
    const value = await window.webkit.messageHandlers.readTestPasteboard.postMessage(null);
    assert(value === expected, "복사한 내용의 들여쓰기, 줄바꿈 또는 특수문자 손실");
    assert($("#doc-source").value === markdown, "복사 중 원문 변경");
}
edit("```mermaid\ngraph LR\n A[시작] --> B[완료]\n```");
await waitFor(() => $("#doc-preview .mermaid svg"));
const expand = $("#doc-preview .smartmd-expand");
if (matchMedia("(hover: hover)").matches && !expand.parentElement.matches(":hover")) {
    assert(getComputedStyle(expand).opacity === "0", "평소에 확대 버튼이 내용을 가림");
}
expand.focus();
assert(document.activeElement === expand, "확대 버튼 포커스 오류");
// WebKit only applies :focus when the host window is active.
if (document.hasFocus()) assert(getComputedStyle(expand).opacity === "1", "선택한 확대 버튼이 보이지 않음");
const initialWidth = $("#doc-preview .mermaid svg").getBoundingClientRect().width;
// Open the previous render before the debounce timer applies the next edit.
edit("## 임시 제목");
expand.click();
const viewer = $("dialog[open]");
assert(viewer?.querySelector(".mermaid svg").getBoundingClientRect().width > initialWidth, "편집 중 다이어그램 확대 오류");
await new Promise(resolve => setTimeout(resolve, 250));
assert(viewer.isConnected && viewer.open, "미리보기 갱신 중 전체 화면 닫힘");
viewer.querySelector(".smartmd-close").click();
await waitFor(() => $("#doc-preview h2")?.textContent === "임시 제목");
assert($("#doc-source").value === "## 임시 제목" && !visible("dialog[open]"), "전체 화면 복귀 시 편집 내용 손실");
$("#swap-doc").click();
assert(preview().right <= source().left, "위치 바꾸기 오류");
$('[data-doc-view="source"]').click();
assert(visible("#doc-source") && !visible("#doc-preview") && $("#swap-doc").disabled, "편집창만 보기 오류");
const revised = "\n## 저장할 목표\n\n**산책**  \n기록하기\n";
edit(revised);
$('[data-doc-view="preview"]').click();
assert(!visible("#doc-source") && visible("#doc-preview"), "미리보기만 보기 오류");
await waitFor(() => $("#doc-preview strong")?.textContent === "산책");
$('[data-doc-view="split"]').click();
assert(visible("#doc-source") && visible("#doc-preview") && preview().right <= source().left &&
    $("#doc-source").value === revised, "양쪽 보기 복귀 시 배치 또는 편집 내용 손실");
$("#cancel-edit").click();
await waitFor(() => visible("#edit-doc"));
assert((await read()).content === original, "취소한 내용 저장됨");
await openEditor(original);
edit(revised);
$("#save-doc").click();
await waitFor(() => visible("#edit-doc") && $(".paper h2")?.textContent === "저장할 목표");
const saved = await read();
assert(saved.content === revised, "저장 시 공백이나 줄바꿈 손실");

await openEditor(revised);
edit(original);
$("#sidebar a[href$='/documents/features']").click();
await waitFor(() => visible("#create-doc"));
await openEditor("");
edit("  \n");
assert($("#save-doc").disabled, "빈 문서 저장 가능");
edit("# 새 기능");
$("#doc-source").dispatchEvent(new KeyboardEvent("keydown", {key: "s", metaKey: true, bubbles: true}));
await waitFor(() => visible("#update-doc") && $(".paper h1")?.textContent === "새 기능");
location.hash = docRoute;
await waitFor(() => visible("#doc-source"));
assert($("#doc-source").value === original, "문서 이동 중 초안 손실");
const response = await fetch("/api" + docRoute, {
    method: "PUT", headers: {"Content-Type": "application/json"},
    body: JSON.stringify({content: concurrent, revision: saved.revision}),
});
assert(response.ok, "동시 저장 준비 실패");
$("#save-doc").click();
await waitFor(() => visible(".error"));
assert(visible("#doc-source") && $("#doc-source").value === original, "충돌 시 초안 손실");
$("#cancel-edit").click();
await waitFor(() => $(".paper h1")?.textContent === concurrent.slice(2).trim());
assert($(".document-content details pre")?.textContent === original, "충돌 후 초안 원문 누락");
return "마크다운 실시간 미리보기, 보기 전환 및 교환, 취소, 원문 저장과 충돌 확인";
