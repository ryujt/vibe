const $ = selector => document.querySelector(selector);
const check = (condition, message) => { if (!condition) throw new Error(message); };
async function waitFor(test) {
    const end = Date.now() + 12000;
    while (Date.now() < end) {
        if (test()) return;
        await new Promise(resolve => setTimeout(resolve, 50));
    }
    throw new Error("시간 초과 · " + document.body.innerText.slice(-500));
}
location.hash = docRoute;
await waitFor(() => $(".screen-preview"));
const frame = () => $(".screen-preview iframe");
const field = () => $("#composer textarea");
const links = () => [...document.querySelectorAll("#sidebar .screen-files a")];
async function select(index) {
    const target = links()[index];
    const previous = frame();
    target.click();
    await waitFor(() => frame() && frame() !== previous && $(".screen-files .active")?.textContent === target.textContent);
}
async function loaded() {
    await new Promise(resolve => {
        frame().addEventListener("load", resolve, {once:true});
        setTimeout(resolve, 400);
    });
}
function type(value) {
    field().value = value;
    field().dispatchEvent(new Event("input"));
}
if (step === 0) {
    $("#create-doc").click();
    await waitFor(() => !$("#create-doc") && field() && !field().disabled);
    type("홈 화면");
    $("#composer button[type=submit]").click();
    await waitFor(() => frame()?.title === "홈 미리보기");
    return "빈 프로젝트의 요구사항으로 첫 화면 생성";
}
if (step === 1) {
    $("#add-screen").click();
    await waitFor(() => !frame() && field());
    type("지도 화면");
    $("#composer button[type=submit]").click();
    await waitFor(() => frame()?.title === "지도 미리보기");
    return "화면 추가 후 새 화면 선택";
}
if (step === 3) {
    $("#add-screen").click();
    await waitFor(() => !frame() && field());
    $("#edit-doc").click();
    $("#screen-source input").value = "알림";
    $("#screen-html").value = "<html><body>초안</body></html>";
    $("#screen-source .primary").click();
    await waitFor(() => frame()?.title === "알림 미리보기");
    check(links()[2].textContent === "03-알림.html", "new file");
    $("#edit-doc").click();
    await waitFor(() => $("#screen-html").value.includes("초안"));
    $("#screen-html").value = "<html><body>알림 내용</body></html>";
    const before = frame().src;
    $("#screen-source .primary").click();
    await waitFor(() => frame() && frame().src !== before);
    await loaded();
    return "화면별 HTML 직접 작성 및 수정";
}
if (step === 5) {
    await select(1);
    const count = links().length;
    type("설정 화면을 추가해줘");
    $("#composer button[type=submit]").click();
    await waitFor(() => frame()?.title === "설정 미리보기" && !field().disabled);
    check(links().length === count + 1 && $(".screen-files .active").textContent === "04-설정.html", "added file in the sidebar");
    check($("#feedback").textContent.includes("새 화면을 추가"), "added notice");
    await loaded();
    return "열린 화면의 입력창에서 새 화면 추가";
}
check($("#sidebar .screen-files").previousElementSibling.textContent === "화면 설계", "menu");
check(links().map(a => a.textContent).join("|") === "01-홈.html|02-지도.html", "numbered filenames");
check(!$(".reading .screen-list"), "duplicate list");
if (step === 4) {
    location.hash = docRoute.replace(/screens$/, "goal");
    await waitFor(() => $(".document-content") && links().length === 2);
    await select(1);
    await loaded();
    return "기존 문서를 파일로 변환하고 다른 설계 문서에서 바로 열기";
}
check(frame().title === "홈 미리보기", "default selection");
const rect = node => node.getBoundingClientRect();
check(rect($("#sidebar .screen-files")).right <= rect(frame()).left && rect(frame()).height > 200, "split view");
check(rect(field()).top >= rect(frame()).bottom && rect(field()).bottom <= innerHeight, "composer below frame");
$(".reading").style.width = "390px";
check(rect(frame()).width <= 390, "narrow layout");
$(".reading").style.width = "";
type("홈 초안");
await select(1);
check(frame().title === "지도 미리보기" && !field().value, "switch");
type("경로 표시");
await select(0);
check(field().value === "홈 초안", "home draft");
await select(1);
check(field().value === "경로 표시", "map draft");
const old = frame().src;
$("#composer button[type=submit]").click();
await waitFor(() => frame()?.src !== old && field() && !field().disabled && $("#feedback").textContent.includes("반영"));
check(frame().title === "지도 미리보기" && !field().value, "edited selection");
const html = await fetch(frame().src);
check(html.ok && (await html.text()).includes("산책 경로 표시"), "preview HTML");
await waitFor(() => frame().contentDocument === null);
check(frame().getAttribute("sandbox") === "allow-scripts" && !frame().sandbox.contains("allow-same-origin"), "frame sandbox");
$("#screen-records").click();
check($("dialog[open]").innerText.includes("[지도] 경로 표시"), "history");
$("dialog button").click();
await select(0);
check(field().value === "홈 초안", "preserve other draft");
await select(1);
await loaded();
return "화면 설계 목록, 미리보기, 개별 초안, 수정 및 이력 확인";
