const $ = selector => document.querySelector(selector);
const check = (pass, message) => { if (!pass) throw new Error(message); };
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
async function waitFor(message, test, timeout = 6000) {
    const end = Date.now() + timeout;
    while (Date.now() < end) {
        const result = test();
        if (result) return result;
        await delay(40);
    }
    throw new Error(message + " · " + document.body.innerText.slice(-400));
}

// Supply a synthetic stream only. WebKit still performs the recording and decoding.
check(isSecureContext && navigator.mediaDevices && window.MediaRecorder, "WebKit 녹음 API");
const pending = [];
const devices = {
    getUserMedia: constraints => new Promise((resolve, reject) => pending.push({constraints, resolve, reject}))
};
Object.defineProperty(navigator, "mediaDevices", { value: devices });
let attempt = 0;
const failures = [];
window.addEventListener("unhandledrejection", event => failures.push(String(event.reason)));
window.addEventListener("error", event => failures.push(event.message));
const context = new AudioContext();
const source = context.createOscillator();
source.start();
const mic = () => $("#composer #mic-button");
const field = () => $("#composer textarea");
const submit = () => $("#composer button[type=submit]");
const header = () => $("#update-doc") || $("#create-doc");
const audio = () => $("#composer audio[controls]");
const remove = () => $("#composer [data-remove-recording]");
const pressed = () => mic().getAttribute("aria-pressed") === "true";
const idle = () => !mic().disabled && !pressed() && !submit().disabled && !header().disabled
    && !audio().getClientRects().length && !audio().hasAttribute("src") && !remove().getClientRects().length;
const escape = () => document.dispatchEvent(new KeyboardEvent("keydown", {key:"Escape", bubbles:true}));
function blocked(phase) {
    check(submit().disabled && header().disabled && $("#edit-doc").disabled, phase + " 전송·편집 가능");
}
async function ask() {
    check(navigator.mediaDevices === devices, "합성 음원 연결");
    mic().click();
    await delay(0);
    const call = await waitFor("마이크 권한 요청 " + (++attempt) + " " + failures.join(", "), () => pending.shift());
    check(call.constraints.audio && !call.constraints.video, "오디오 외 권한 요청");
    blocked("권한 대기 중");
    return call;
}
function grant(call) {
    const output = context.createMediaStreamDestination();
    source.connect(output); // No connection to speakers.
    call.resolve(output.stream);
    return output.stream.getAudioTracks()[0];
}
async function start() {
    const track = grant(await ask());
    await waitFor("녹음 시작", pressed);
    await context.resume();
    check(track.readyState === "live", "녹음 시작 시 트랙 중단");
    blocked("녹음 중");
    return track;
}
async function record() {
    const track = await start();
    await delay(850);
    mic().click();
    blocked("녹음 종료 처리 중");
    const player = await waitFor("녹음 첨부", () => !pressed() && !submit().disabled && !header().disabled
        && track.readyState === "ended" && remove().getClientRects().length && audio().hasAttribute("src") && audio());
    check(player.getBoundingClientRect().width > 0, "녹음 미리보기 숨김");
    player.preload = "metadata";
    player.load();
    await waitFor("녹음 미리보기 불러오기", () => player.readyState >= HTMLMediaElement.HAVE_METADATA || player.error);
    check(!player.error, "녹음 미리보기 재생 형식 오류");
}

location.hash = docRoute;
await waitFor("목표 문서", () => $("#update-doc") && mic());
const plus = $("#add-button").getBoundingClientRect(), button = mic().getBoundingClientRect();
check(mic().type === "button" && button.width > 0 && button.left >= plus.right - 1
    && button.left < plus.right + 24 && Math.abs(button.top - plus.top) < 8, "추가 버튼 옆 마이크");
field().value = request;
field().dispatchEvent(new Event("input", {bubbles:true}));

(await ask()).reject(new DOMException("denied", "NotAllowedError"));
await waitFor("마이크 권한 거부 안내", () => {
    const text = $(".tool-hint [role=status]").textContent;
    return idle() && text.includes("마이크") && text.includes("권한");
});
const late = await ask();
escape();
await waitFor("권한 대기 취소", idle);
const abandoned = grant(late);
await waitFor("늦게 도착한 트랙 중단", () => abandoned.readyState === "ended" && idle());

for (const cancel of [escape, () => $("#composer [data-cancel-recording]:not([hidden])").click()]) {
    const track = await start();
    cancel();
    await waitFor("녹음 취소", () => track.readyState === "ended" && idle());
}
await record();
remove().click();
await waitFor("녹음 삭제", idle);
check(field().value === request, "녹음 취소 또는 삭제 시 입력 누락");

location.hash = docRoute.replace(/goal$/, "events");
await waitFor("빈 문서", () => $("#create-doc") && mic());
const running = await start();
location.hash = docRoute;
await waitFor("화면 이동 시 트랙 정리", () => $("#update-doc") && mic() && running.readyState === "ended" && idle());
check(field().value === request, "문서 이동 시 입력 누락");
await record();
source.stop();
await context.close();

// The first CLI call intentionally fails. Resubmit the same recording and text.
submit().click();
await waitFor("전송 실패 후 재시도", () => $("#feedback.error") && field() && !submit().disabled, 25000);
check(field().value === request && audio().src && audio().getClientRects().length, "전송 실패 후 녹음 또는 문구 누락");
submit().click();
await waitFor("녹음 함께 전송", () => $("#feedback")?.textContent.includes("반영") && mic() && idle(), 25000);
check($("#feedback").textContent.includes("음성"), "음성 변환 결과 안내 누락");
check(!field().value && remove().hidden && !pending.length, "전송 후 초안 또는 권한 요청이 남음");
return "합성 녹음 · 권한 거부·지연, 취소, 삭제, 화면 이동, 실제 녹음 미리보기와 재전송";
