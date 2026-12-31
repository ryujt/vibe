const $ = selector => document.querySelector(selector);
const check = (pass, message) => { if (!pass) throw new Error(message); };
async function waitFor(message, test) {
    const end = Date.now() + 10000;
    while (Date.now() < end) {
        const result = test();
        if (result) return result;
        await new Promise(resolve => setTimeout(resolve, 50));
    }
    throw new Error(message + " · " + document.body.innerText.slice(-400));
}
const field = () => $("#composer textarea");
const reference = n => $('#composer [data-reference-number="' + n + '"]');
const mark = n => $('[data-mark-layer] [data-mark-number="' + n + '"]');
const resize = () => $(".sidebar-resizer").dispatchEvent(new KeyboardEvent("keydown", {key:"End"}));
function append(text) {
    field().value += text;
    field().dispatchEvent(new Event("input", {bubbles:true}));
}
async function add(kind) {
    $("#add-button").click();
    const choice = await waitFor("추가 메뉴 " + kind, () => {
        const button = $('#add-menu [data-add="' + kind + '"]');
        return button && !button.disabled && button.getClientRects().length && button;
    });
    const rect = choice.getBoundingClientRect();
    check(choice.contains(document.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2)),
        "추가 메뉴가 가려짐 " + kind);
    choice.click();
}

// Replace only the OS dialog, keeping the application's picker, file reads and change handler.
async function attach(kind, path, text) {
    const original = HTMLInputElement.prototype.click;
    let picked = false;
    HTMLInputElement.prototype.click = function () {
        check(this.type === "file" && this.multiple, "파일 선택기");
        check(this.hasAttribute("webkitdirectory") === (kind === "folder"), "폴더 선택기");
        const transfer = new DataTransfer();
        transfer.items.add(new File([text], path.split("/").pop(), {type:"text/plain"}));
        this.files = transfer.files;
        if (kind === "folder") Object.defineProperty(this.files[0], "webkitRelativePath", {value:path});
        picked = true;
        this.dispatchEvent(new Event("change", {bubbles:true}));
    };
    try {
        await add(kind);
        await waitFor("첨부 " + path, () => picked && $("#composer").textContent.includes(path));
    } finally {
        HTMLInputElement.prototype.click = original;
    }
}

async function drag(kind, target, number) {
    await add(kind);
    const r = target.getBoundingClientRect();
    const x = r.left + r.width / 2, y = r.top + r.height / 2;
    const [sx, sy, ex, ey] = kind === "arrow"
        ? [x + 110, y - 35, x, y] : [r.left - 2, r.top - 3, r.right + 3, r.bottom + 3];
    const layer = await waitFor("드래그 시작 " + kind, () => {
        const svg = $("[data-mark-layer]");
        return svg?.contains(document.elementFromPoint(sx, sy)) && svg;
    });
    for (const [type, clientX, clientY] of [["pointerdown", sx, sy], ["pointermove", ex, ey], ["pointerup", ex, ey]]) {
        layer.dispatchEvent(new PointerEvent(type, {
            bubbles:true, isPrimary:true, pointerId:1, pointerType:"mouse",
            button:0, buttons:type === "pointerup" ? 0 : 1, clientX, clientY
        }));
    }
    await waitFor("번호 " + number, () => mark(number) && reference(number));
    const label = mark(number).querySelector("text");
    check(label?.textContent === String(number) && label.getBoundingClientRect().width > 0, "마크 번호 누락");
    // The click that ends a drag is ignored for a moment.
    await new Promise(resolve => setTimeout(resolve, 80));
}
async function checkMarkdown() {
    const root = await waitFor("문서 표시", () => $(".paper .smartmd strong")?.closest(".smartmd"));
    const original = root.innerHTML;
    const [start, unused, end] = root.querySelectorAll("strong");
    const drawing = () => {
        const layer = $("[data-mark-layer]");
        return layer && getComputedStyle(layer).pointerEvents === "auto";
    };
    await add("area");
    await waitFor("영역 표시 시작", drawing);
    document.dispatchEvent(new KeyboardEvent("keydown", {key:"Escape", bubbles:true}));
    await waitFor("영역 표시 취소", () => !drawing() && !reference(1));
    await drag("arrow", start, 1);
    await drag("area", unused, 2);
    await drag("area", end, 3);
    reference(2).click();
    $('#composer [data-remove-mark="2"]').click();
    await waitFor("2번 삭제", () => !mark(2) && !reference(2) && reference(1) && reference(3));
    $('#composer button[type=submit]').click();
    check($("#composer [role=status]").textContent.includes("2번 영역"), "삭제된 번호 전송");
    field().value = "";
    field().dispatchEvent(new Event("input"));

    const aligned = () => {
        const arrow = mark(1)?.querySelector("line");
        const area = mark(3)?.querySelector("rect")?.getBoundingClientRect();
        const box = $("[data-mark-layer]").getBoundingClientRect();
        const a = start.getBoundingClientRect(), b = end.getBoundingClientRect();
        return arrow && area && Math.abs(box.left + arrow.x2.baseVal.value - a.left - a.width / 2) < 5
            && Math.abs(box.top + arrow.y2.baseVal.value - a.top - a.height / 2) < 5
            && Math.abs(area.left - b.left) < 8 && Math.abs(area.top - b.top) < 8
            && Math.abs(area.right - b.right) < 8 && Math.abs(area.bottom - b.bottom) < 8;
    };
    await waitFor("드래그 위치", aligned);
    const origin = start.getBoundingClientRect();
    $(".document-content").scrollTop += 90;
    await waitFor("스크롤 위치", () => start.getBoundingClientRect().top < origin.top - 70 && aligned());
    const scrolled = start.getBoundingClientRect();
    resize();
    await waitFor("줄바꿈 후 위치", () => start.getBoundingClientRect().left > scrolled.left + 100
        && start.getBoundingClientRect().top > scrolled.top + 10 && aligned());
    check(root.innerHTML === original, "마크가 원문 DOM을 변경함");

    reference(1).click();
    append("문구와 ");
    reference(3).click();
    append("색상을 바꿔 주세요.");
    await attach("file", "제외.txt", "제거할 파일");
    $("#composer [data-remove-attachment]").click();
    check(!$("#composer").textContent.includes("제외.txt"), "첨부 제거");
    await attach("file", "안내.txt", "출발 전에 확인");
    await attach("folder", "참고/색상.md", "# 녹색");
    const draft = field().value;
    location.hash = docRoute.replace(/goal$/, "events");
    await waitFor("다른 문서", () => $("#create-doc") && field());
    check(!field().value && !reference(1) && !$("#composer [data-remove-attachment]"), "다른 문서에 초안 노출");
    location.hash = docRoute;
    await waitFor("번호와 첨부 복원", () => $(".paper .smartmd strong") && mark(1) && mark(3)
        && reference(1) && reference(3) && $("#composer").textContent.includes("참고/색상.md"));
    check(field().value === draft, "요청 초안 누락");
}

async function checkPreview() {
    const frame = await waitFor("화면 표시", () => $(".screen-preview iframe"));
    check(frame.sandbox.contains("allow-scripts") && !frame.sandbox.contains("allow-same-origin"), "프레임 격리");
    let reply;
    window.addEventListener("message", event => {
        if (event.source === frame.contentWindow && event.origin === "null" && event.data?.testMarkReply) {
            reply = event.data;
        }
    });
    async function probe(action, ready) {
        return waitFor("화면 " + action, () => {
            if (reply?.testMarkReply === action && ready(reply)) return reply;
            frame.contentWindow.postMessage({testMark:action}, "*");
        });
    }
    await probe("ready", () => true);
    check(frame.contentDocument === null && !reply.inlineScriptRan, "화면 스크립트 실행 또는 원본 접근 허용");
    await add("area");
    // A delayed cancellation from the iframe must not end the next tool.
    await add("arrow");
    const first = await probe("draw", result => result.aligned && reference(1));
    await add("area");
    await probe("area", result => result.boxed && reference(2));
    await probe("scroll", result => result.y < first.y - 60 && result.aligned && result.boxed);
    resize();
    await probe("resize", result => result.x < first.x - 60 && result.aligned && result.boxed);
    $(".reading").style.width = "405px";
    await probe("narrow", result => result.viewportWidth < 405 && result.aligned && result.boxed && result.fits);
    await waitFor("좁은 입력창 줄바꿈", () => field().scrollHeight <= field().clientHeight + 1);
    $(".reading").style.width = "";
    $("#edit-doc").click();
    const html = await waitFor("HTML 원문", () => $("#screen-html").value);
    check(initial.content.includes(html) && html.includes("목적지변경"), "HTML 원문에 표시용 코드가 남음");
    $("#cancel-edit").click();
    reference(1).click();
    append("버튼 이름을 바꿔 주세요.");
}

async function editSibling() {
    const select = n => document.querySelectorAll(".screen-files a")[n].click();
    select(1);
    await waitFor("이웃 화면", () => $(".screen-preview iframe")?.title === "도움말 미리보기");
    check(!field().value && !reference(1) && !reference(2), "이웃 화면에 초안 노출");
    $("#edit-doc").click();
    await waitFor("도움말 원문", () => $("#screen-html").value.includes("도움말"));
    const previous = $(".screen-preview iframe").src;
    $("#screen-html").value = "<html><body>도움말 변경</body></html>";
    $("#screen-source .primary").click();
    await waitFor("이웃 화면 저장", () => $(".screen-preview iframe") && $(".screen-preview iframe").src !== previous);
    select(0);
    await waitFor("이웃 화면 수정 후 초안 유지", () => reference(1) && reference(2) && field().value.includes("버튼 이름"));
    const frame = $(".screen-preview iframe");
    let aligned;
    window.addEventListener("message", event => {
        if (event.source === frame.contentWindow && event.data?.testMarkReply === "restored") {
            aligned = event.data.aligned && event.data.boxed;
        }
    });
    await waitFor("원래 화면에 표시 복원", () => {
        frame.contentWindow.postMessage({testMark:"restored"}, "*");
        return aligned;
    });
}

location.hash = docRoute;
async function source() {
    const response = await fetch("/api" + docRoute);
    check(response.ok, "원문 조회 " + response.status);
    return response.json();
}
const initial = await source();
await waitFor("입력창", () => $("#composer #add-button") && field());
if (docRoute.endsWith("/screens")) await checkPreview();
else await checkMarkdown();
const before = await source();
check(initial.revision === before.revision && initial.content === before.content, "요청 전 원문 변경");
if (docRoute.endsWith("/screens")) await editSibling();
const preview = $(".screen-preview iframe")?.src;
let loaded = false;
if (preview) document.addEventListener("load", event => {
    if (event.target === $(".screen-preview iframe") && event.target.src !== preview) loaded = true;
}, true);
($("#update-doc") || $('#composer button[type="submit"]')).click();
await waitFor("수정 요청", () => $("#feedback")?.textContent.includes("반영") && field() && !field().disabled);
if (preview) await waitFor("수정한 HTML 표시", () => loaded);
check(!field().value && !reference(1) && !reference(2) && !mark(1) && !$("#composer [data-remove-attachment]"), "전송한 초안이 남음");
return docRoute + " · 번호 표시, 위치 유지, 참조 및 요청 완료";
