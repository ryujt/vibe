async function waitFor(test) {
    const end = Date.now() + 12000;
    do {
        const result = test();
        if (result) return result;
        await new Promise(resolve => setTimeout(resolve, 40));
    } while (Date.now() < end);
    throw new Error("화면 갱신 시간 초과 · " + document.body.innerText.slice(-600));
}
const composer = () => document.querySelector("#composer textarea:enabled");
const key = (field, options) => field.dispatchEvent(new KeyboardEvent("keydown", {
    key: "Enter", bubbles: true, cancelable: true, ...options
}));
const edit = (field, text) => {
    field.value = text;
    field.dispatchEvent(new Event("input", {bubbles:true}));
};
const visibleDraft = text => {
    const panel = document.querySelector("#live-draft:not([hidden]) pre");
    return panel?.textContent.includes(text) && !document.querySelector(".progress-panel").textContent.includes("fixture-private");
};
location.hash = chatRoute;
let field = await waitFor(composer);
const bounds = field.getBoundingClientRect();
edit(field, "composer progress fixture");
if (!key(field, {isComposing:true})) throw new Error("한글 조합 중 전송");
if (!key(field, {shiftKey:true})) throw new Error("줄바꿈 차단");
// Synthetic key events do not perform WebKit's native text insertion.
edit(field, field.value + "\n두 번째 줄");
if (field.getBoundingClientRect().height <= bounds.height) throw new Error("두 줄 입력창 높이");
const transfer = new DataTransfer();
for (const path of dropPaths) transfer.items.add(new File(["fixture payload"], path.split("/").pop()));
field.setSelectionRange(field.value.length, field.value.length);
const accepted = !field.dispatchEvent(new DragEvent("drop", {dataTransfer: transfer, bubbles: true, cancelable: true}));
if (!accepted) throw new Error("파일 드롭 처리 누락");
await waitFor(() => !document.querySelector("#composer button[type=submit]").disabled);
if (!field.value.normalize().endsWith(dropPaths.join("\n") + "\n")) throw new Error("Dropped paths: " + JSON.stringify(field.value) + " " + document.querySelector("#feedback").textContent);
if (key(field, {})) throw new Error("Enter 전송 누락");
await waitFor(() => document.querySelector("#progress-log")?.textContent.includes("공개 초안 대기"));
await waitFor(() => visibleDraft("server.mjs\nimport http"));
const answer = await waitFor(() => document.querySelector(".dialogue .answer"));
if (document.querySelector(".chat-history .progress-panel, .chat-history #local-run, .chat-history #build-result") ||
    document.querySelector(".chat-history").textContent.includes("최근 작업 과정")) throw new Error("완료 후 채팅에 작업 안내가 남아 있습니다.");
const history = document.querySelector(".chat-history").getBoundingClientRect();
if (answer.getBoundingClientRect().bottom <= history.top || answer.getBoundingClientRect().top >= history.bottom) {
    throw new Error("최근 답변이 화면에 보이지 않습니다.");
}
for (const url of externalURLs) {
    (await waitFor(() => answer.querySelector(`a[href="${url}"]`))).click();
}
document.querySelector('#sidebar a[href$="/run"]').click();
await waitFor(() => document.querySelector("#local-run")?.textContent.includes("npm test"));
location.hash = docRoute;
field = await waitFor(() => document.body.dataset.page === "document" && composer());
if (Math.abs(field.getBoundingClientRect().bottom - bounds.bottom) > 2 ||
    Math.abs(field.getBoundingClientRect().width - bounds.width) > 2) throw new Error("문서 입력창 배치");
edit(field, "composer progress fixture 문서");
key(field, {});
await waitFor(() => visibleDraft("# 수정 중인 문서"));
await waitFor(() => document.querySelector(".paper")?.textContent.includes("수정된 설계"));
return "실시간 채팅·문서 진행, 키 입력, 문서 하단 배치, 로컬 실행 안내 확인";
