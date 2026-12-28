// Executed within the same WKWebView page world as Vibe's bundled modules.
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
const assert = (ok, message) => { if (!ok) throw new Error(message); };
async function waitFor(label, predicate, timeout = 15000) {
    const end = Date.now() + timeout;
    do {
        const result = predicate();
        if (result) return result;
        await delay(75);
    } while (Date.now() < end);
    const frame = document.querySelector(".diagram-render-frame");
    const fallback = [...document.querySelectorAll(".smartmd pre")].map(el=>el.textContent.slice(0,60)).join("; ");
    throw new Error(label + " at " + location.hash + "; frame=" + (frame?.getAttribute("sandbox") || "none")
        + "; fallback=" + fallback.slice(0,300) + "; page=" + document.body.innerText.slice(0,280));
}
const diagramSelectors = [
    [".jobflow-diagram svg", "submit"],
    [".state-diagram svg", "Waiting"],
    [".navigation-diagram svg", "Login"],
    [".layout-diagram .layout-preview", "Header"],
    [".mermaid svg", "Review"],
];
async function checkSmartMD(scopeSelector, assetPath, imageWidth) {
    const root = await waitFor("SmartMD content missing", () =>
        [...document.querySelectorAll(scopeSelector)].find(el =>
            el.querySelector(".smart-frontmatter") && el.textContent.includes("Atlas fixture")));
    assert(root.querySelector(".smart-frontmatter").textContent.includes("Atlas SmartMD"), "metadata lost");
    assert(root.querySelector(".smart-callout.warning strong")?.textContent === "Fixture emphasis", "callout lost emphasis");
    assert(root.querySelector(".smart-caption")?.textContent.includes("Atlas outcome"), "caption missing");
    assert(root.querySelector("table tbody td:last-child")?.textContent.trim() === "Ready", "table content missing");
    const headings = root.querySelectorAll("th");
    assert(headings[0]?.textContent.trim() === "Stage" && headings[1]?.textContent.trim() === "Outcome",
        "table spec did not replace source header text");
    assert(headings[0].style.width === "40%" && getComputedStyle(root.querySelector("td:last-child")).textAlign === "right",
        "table spec widths or alignment lost");
    const image = await waitFor("relative project image did not load: " + assetPath, () => {
        const img = root.querySelector(".smart-figure img[alt='Atlas marker']");
        img?.scrollIntoView({block:"center"});
        return img?.complete && img.naturalWidth === imageWidth ? img : null;
    });
    const imageURL = new URL(image.currentSrc);
    assert(imageURL.origin === location.origin && imageURL.pathname.endsWith("/image")
        && imageURL.searchParams.get("path") === assetPath, "image used incorrect document/project base");
    assert(root.querySelector(".smart-figure-caption")?.textContent === "Atlas marker caption", "figure caption missing");
    const targets = [image];
    for (const [selector, expected] of diagramSelectors) {
        const diagram = await waitFor("diagram missing: " + selector, () => [...root.querySelectorAll(selector)].find(el =>
            el.textContent.includes(expected)));
        targets.push(diagram);
        const rect = diagram.getBoundingClientRect();
        assert(rect.width > 0 && rect.height > 0, "empty diagram: " + selector);
        const visibleLabel=[...diagram.querySelectorAll("text,tspan,.layout-component")].some(node=>{
            const bounds=node.getBoundingClientRect(), style=getComputedStyle(node);
            return node.textContent.includes(expected) && bounds.width>0 && bounds.height>0
                && style.visibility==="visible" && style.display!=="none" && style.opacity!=="0";
        });
        assert(visibleLabel,"no painted diagram label: "+selector);
    }
    const literal = [...root.querySelectorAll("pre")].find(pre =>
        pre.querySelector("code")?.textContent.includes("```jobflow") && pre.textContent.includes("Scope: LiteralExample"));
    assert(literal, "nested fenced example did not remain literal");
    assert(root.querySelectorAll(".jobflow-diagram svg").length === 1, "literal example became a diagram");
    assert(!root.querySelector("img[alt='Outside fixture'][src]"), "reference outside the project became an image URL");
    const frame=document.querySelector(".diagram-render-frame");
    assert(frame?.sandbox.contains("allow-scripts") && !frame.sandbox.contains("allow-same-origin")
        && frame.contentDocument===null, "diagram renderer shares the workspace document origin");
    assert(!root.querySelector("script,iframe[title='inert frame'],[onclick],a[href^='javascript:' i]"), "active raw markup or URL survived");
    return [...targets, literal];
}
async function checkCopy(host, expected) {
    const buttons = host.querySelectorAll("button.smartmd-copy");
    if (expected === null) {
        assert(!buttons.length, "unexpected image copy button");
        return;
    }
    assert(buttons.length === 1 && (host.matches("dialog") || buttons[0].parentNode === host),
        "missing or duplicate source copy button");
    const button = buttons[0];
    button.click();
    await waitFor("source copy failed", () => button.dataset.copyState === "copied");
    const actual = await window.webkit.messageHandlers.readTestPasteboard.postMessage(null);
    assert(actual === expected, "clipboard source mismatch: " + JSON.stringify({expected, actual}));
}
async function checkFullscreen(target, expected) {
    const block = target.closest(".smartmd-block");
    const expand = block?.querySelector(":scope > button.smartmd-expand");
    assert(expand?.title.includes("전체 화면"), "fullscreen control missing on " + target.tagName);
    assert(!block.parentElement.closest(".smartmd-block") && block.querySelectorAll(".smartmd-expand").length === 1,
        "nested or duplicate fullscreen controls");
    const parent = block.parentNode, next = block.nextSibling, text = target.textContent;
    expand.click();
    const dialog = await waitFor("fullscreen did not open", () => document.querySelector("dialog.smartmd-fullscreen[open]"));
    const bounds = dialog.getBoundingClientRect();
    assert(Math.abs(bounds.width - innerWidth) < 2 && Math.abs(bounds.height - innerHeight) < 2,
        "fullscreen dialog does not cover the viewport");
    const rect = target.getBoundingClientRect();
    assert(dialog.contains(target) && rect.width > 0 && rect.height > 0 && getComputedStyle(target).visibility === "visible",
        "original content not visible in fullscreen");
    await checkCopy(dialog, expected);
    dialog.querySelector("button.smartmd-close").click();
    await waitFor("fullscreen did not restore content", () => !dialog.isConnected && block.contains(target) && parent.contains(block));
    assert(block.nextSibling === next && target.textContent === text, "fullscreen changed document order or content");
}
location.hash = chatRoute;
await checkSmartMD(".dialogue .smartmd", "assets/marker.svg", 11);
const user = [...document.querySelectorAll(".dialogue .smartmd")].find(el=>el.textContent.includes("Reader request"));
assert(user?.querySelector("strong")?.textContent === "Atlas", "user message lost Markdown");
const titles = ["목표", "기능 목록", "이벤트 목록", "네비게이션 다이어그램", "Job Flow", "화면 설계"];
const links = [...document.querySelectorAll("#sidebar details:first-of-type a")];
assert(links.map(a => a.textContent.split(" · ")[0]).join("|") === titles.join("|"), "design document order");
links[4].click();
await waitFor("empty Job Flow document", () => document.querySelector("main h1")?.textContent === "Job Flow"
    && document.querySelector("#create-doc"));
location.hash = docRoute;
const targets = await checkSmartMD(".paper.smartmd,.paper .smartmd", "docs/assets/marker.svg", 17);
const { content } = await (await fetch("/api" + docRoute)).json();
// The image precedes the five diagrams and literal example in this fixture.
const sources = [null, ...Array.from(content.matchAll(/^(`{3,})\w+\n([\s\S]*?)\n\1$/gm), m => m[2])];
assert(sources.length === targets.length, "fixture fence count mismatch");
for (const [i, target] of targets.entries()) await checkCopy(target.closest(".smartmd-block"), sources[i]);
for (const [i, target] of targets.entries()) await checkFullscreen(target, sources[i]);
location.hash = legacyRoute;
const legacy = await waitFor("legacy document missing", () =>
    [...document.querySelectorAll(".paper.smartmd,.paper .smartmd")].find(el => el.textContent.includes("Archive fixture")));
assert([...legacy.querySelectorAll("h1,h2,h3")].some(el=>el.textContent.trim()==="Archive fixture"), "legacy heading missing");
assert(legacy.querySelector("strong")?.textContent === "original", "legacy bold missing");
assert(legacy.querySelectorAll("li").length===2, "legacy list missing");
assert(legacy.querySelector("pre code")?.textContent.includes("a < b"), "legacy code missing");
return "chat + document, ten visible diagrams, source copy, fullscreen and restoration, relative images, table specs, isolated diagram origin, safe markup, literal fence and legacy Markdown";
