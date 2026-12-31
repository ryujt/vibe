const $ = selector => document.querySelector(selector);
const check = (pass, message) => { if (!pass) throw new Error(message); };
async function waitFor(message, test) {
    const end = Date.now() + 10000;
    while (Date.now() < end) {
        const result = await test();
        if (result) return result;
        await new Promise(resolve => setTimeout(resolve, 50));
    }
    throw new Error(message + " · " + document.body.innerText.slice(-400));
}
const layer = () => $("[data-mark-layer]");
const reference = n => $('#composer [data-reference-number="' + n + '"]');
// The click that ends a drag is ignored for a moment.
const settle = () => new Promise(resolve => setTimeout(resolve, 80));
const active = () => layer() && getComputedStyle(layer()).pointerEvents === "auto";
async function choose(kind) {
    await settle();
    $("#add-button").click();
    (await waitFor("추가 메뉴 " + kind, () => $('#add-menu [data-add="' + kind + '"]:not(:disabled)'))).click();
}
function send(type, x, y) {
    layer().dispatchEvent(new PointerEvent(type, { bubbles: true, isPrimary: true, pointerId: 1, pointerType: "mouse",
        button: 0, buttons: type === "pointerup" ? 0 : 1, clientX: x, clientY: y }));
}
async function drag(kind, number, from, to, during = () => {}) {
    await choose(kind);
    await waitFor("그리기 시작", active);
    send("pointerdown", ...from());
    await during();
    send("pointermove", ...to());
    send("pointerup", ...to());
    await waitFor("번호 " + number, () => reference(number));
}

// Read the posted pictures and compare their pixels with the known targets.
let sent;
const originalFetch = window.fetch;
window.fetch = (url, options) => {
    if (options?.method === "POST" && String(url).endsWith("/generate")) sent = JSON.parse(options.body);
    return originalFetch(url, options);
};
async function pixels(image) {
    const picture = new Image();
    picture.src = "data:image/png;base64," + image.data;
    await picture.decode();
    check(picture.naturalWidth === image.width && picture.naturalHeight === image.height, "이미지 크기");
    const canvas = document.createElement("canvas");
    canvas.width = image.width;
    canvas.height = image.height;
    const paint = canvas.getContext("2d");
    paint.drawImage(picture, 0, 0);
    return (x, y) => [...paint.getImageData(x, y, 1, 1).data].slice(0, 3);
}
const near = (a, b, limit = 40) => a.every((n, i) => Math.abs(n - b[i]) <= limit);
const markIn = (image, number) => image.marks.find(mark => mark.number === number);

async function documentMarks() {
    const scroller = await waitFor("문서", () => $(".document-content"));
    const picture = await waitFor("그림", () => { const img = $(".paper img"); return img?.naturalWidth && img; });
    await waitFor("다이어그램", () => $(".jobflow-diagram svg [data-mark-label]"));
    const center = (el, fx = .5, fy = .5) => () => {
        const r = el.getBoundingClientRect();
        return [r.left + r.width * fx, r.top + r.height * fy];
    };
    picture.scrollIntoView({ block: "center" });
    // A plain click keeps the tool ready instead of silently cancelling it.
    await choose("arrow");
    await waitFor("화살표 도구", active);
    const [cx, cy] = center(picture)();
    send("pointerdown", cx, cy);
    send("pointerup", cx, cy);
    await new Promise(resolve => setTimeout(resolve, 60));
    check(active() && !reference(1), "클릭 후 도구 유지");
    send("pointerdown", ...center(picture, .1, .1)());
    send("pointerup", ...center(picture, .75, .5)());
    await waitFor("그림 표시", () => reference(1));

    const shape = [...document.querySelectorAll('.jobflow-diagram [data-mark-label="결제.승인"]')].at(-1);
    check(shape, "도형 이름");
    shape.scrollIntoView({ block: "center" });
    await drag("arrow", 2, () => { const [x, y] = center(shape)(); return [x + 90, y + 70]; }, center(shape));

    const paragraphs = [...document.querySelectorAll(".paper p")].filter(p => p.textContent.startsWith("긴 영역"));
    paragraphs[0].scrollIntoView({ block: "center" });
    const last = paragraphs.at(-1);
    await drag("area", 3, () => { const r = paragraphs[0].getBoundingClientRect(); return [r.left - 4, r.top - 4]; },
        () => { const r = last.getBoundingClientRect(); return [r.right, r.bottom + 4]; },
        async () => { last.scrollIntoView({ block: "center" }); await new Promise(resolve => setTimeout(resolve, 50)); });
}

const red = ([r, g, b]) => r > 150 && g < 110 && b < 110;
// The red shapes themselves must be in the picture, not only their positions.
function drawn(at, mark) {
    if (!mark.width) {
        return [-3, -2, -1, 0, 1, 2, 3].some(dx => [-3, -2, -1, 0, 1, 2, 3].some(dy => red(at(Math.max(0, mark.x + dx), Math.max(0, mark.y + dy)))));
    }
    const y = mark.y + Math.round(mark.height / 2);
    return [-2, -1, 0, 1, 2].some(dx => red(at(Math.max(0, mark.x + dx), y)));
}

async function documentImages() {
    const first = sent.markImages.find(image => markIn(image, 1));
    const at = await pixels(first), tip = markIn(first, 1);
    // The tip is inside a magenta circle with a radius of 30 image pixels.
    for (const [dx, dy] of [[0, -20], [0, 20], [20, 0]]) {
        check(near(at(tip.x + dx, tip.y + dy), [208, 32, 208]), "그림 속 화살표 끝 " + at(tip.x + dx, tip.y + dy));
    }
    check(near(at(tip.x + 34, tip.y), [255, 255, 255]), "그림 속 원의 경계 " + at(tip.x + 34, tip.y));
    check(!near(at(tip.x + 26, tip.y), [255, 255, 255]), "그림 속 원의 안쪽 " + at(tip.x + 26, tip.y));
    const parts = sent.markImages.filter(image => markIn(image, 3));
    check(parts.every(image => image.height <= 1000), "이미지 높이");
}

async function previewMarks() {
    const frame = await waitFor("화면", () => $(".screen-preview iframe"));
    let reply;
    window.addEventListener("message", event => {
        if (event.source === frame.contentWindow && event.data?.testMarkReply) reply = event.data;
    });
    const probe = (action, ready) => waitFor("화면 " + action, () => {
        if (reply?.testMarkReply === action && ready(reply)) return reply;
        frame.contentWindow.postMessage({ testMark: action }, "*");
    });
    await probe("ready", () => true);
    await probe("scroll", () => true);
    await choose("arrow");
    await probe("draw", () => reference(1));
    await choose("area");
    await probe("area", () => reference(2));
}

async function previewImages() {
    check(sent.markImages.length === 1, "화면 이미지 수");
    const [image] = sent.markImages;
    const at = await pixels(image), area = markIn(image, 2), tip = markIn(image, 1);
    check(Math.abs(area.width - 200) < 5 && Math.abs(area.height - 60) < 5, "영역 크기 " + JSON.stringify(area));
    check(Math.abs(tip.x - area.x - 100) < 4 && Math.abs(tip.y - area.y - 30) < 4, "화살표 끝 " + JSON.stringify(tip));
    // Just inside and outside every edge of the blue button.
    const { x, y, width, height } = area;
    for (const [px, py] of [[x + 40, y + 5], [x + 40, y + height - 5], [x + 5, y + 40], [x + width - 5, y + 45]]) {
        const [r, , b] = at(px, py);
        check(b > 150 && r < 80, "버튼 안쪽 " + [px, py, at(px, py)]);
    }
    for (const [px, py] of [[x + 40, y - 6], [x + 40, y + height + 6], [x - 6, y + 40], [x + width + 6, y + 45]]) {
        check(near(at(px, py), [255, 255, 255], 10), "버튼 바깥 " + [px, py, at(px, py)]);
    }
}

location.hash = docRoute;
await waitFor("입력창", () => $("#composer #add-button") && $("#composer textarea"));
const preview = docRoute.endsWith("/screens");
await (preview ? previewMarks() : documentMarks());
$("#composer textarea").value = "1번 화살표를 확인해 주세요.";
$("#composer textarea").dispatchEvent(new Event("input", { bubbles: true }));
await settle();
const started = performance.now();
$("#composer button[type=submit]").click();
await waitFor("요청 전송", () => sent);
const elapsed = Math.round(performance.now() - started);
check(sent.markImages?.length, "이미지가 전송되지 않음");
for (const image of sent.markImages) {
    const at = await pixels(image);
    for (const mark of image.marks) check(drawn(at, mark), "이미지에 표시가 없음 " + JSON.stringify(mark));
}
await (preview ? previewImages() : documentImages());
await waitFor("반영", () => $("#feedback")?.textContent.includes("반영"));
return `${docRoute} · 이미지 ${sent.markImages.length}장 ${elapsed}ms · ` + JSON.stringify(sent.markImages.map(({ data, ...rest }) => ({ kb: Math.round(data.length * .75 / 1024), ...rest })));
