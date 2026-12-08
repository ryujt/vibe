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
    for (const [selector, expected] of diagramSelectors) {
        const diagram = await waitFor("diagram missing: " + selector, () => [...root.querySelectorAll(selector)].find(el =>
            el.textContent.includes(expected)));
        const rect = diagram.getBoundingClientRect();
        assert(rect.width > 0 && rect.height > 0, "empty diagram: " + selector);
        const visibleLabel=[...diagram.querySelectorAll("text,tspan,.layout-component")].some(node=>{
            const bounds=node.getBoundingClientRect(), style=getComputedStyle(node);
            return node.textContent.includes(expected) && bounds.width>0 && bounds.height>0
                && style.visibility==="visible" && style.display!=="none" && style.opacity!=="0";
        });
        assert(visibleLabel,"no painted diagram label: "+selector);
    }
    assert([...root.querySelectorAll("pre code")].some(code =>
        code.textContent.includes("```jobflow") && code.textContent.includes("Scope: LiteralExample")),
        "nested fenced example did not remain literal");
    assert(root.querySelectorAll(".jobflow-diagram svg").length === 1, "literal example became a diagram");
    assert(!root.querySelector("img[alt='Outside fixture'][src]"), "reference outside the project became an image URL");
    const frame=document.querySelector(".diagram-render-frame");
    assert(frame?.sandbox.contains("allow-scripts") && !frame.sandbox.contains("allow-same-origin")
        && frame.contentDocument===null, "diagram renderer shares the workspace document origin");
    assert(!root.querySelector("script,iframe[title='inert frame'],[onclick],a[href^='javascript:' i]"), "active raw markup or URL survived");
}
location.hash = chatRoute;
await checkSmartMD(".dialogue .smartmd", "assets/marker.svg", 11);
const user = [...document.querySelectorAll(".dialogue .smartmd")].find(el=>el.textContent.includes("Reader request"));
assert(user?.querySelector("strong")?.textContent === "Atlas", "user message lost Markdown");
const titles = ["목표", "기능 목록", "이벤트 목록", "네비게이션 다이어그램", "Job Flow"];
const links = [...document.querySelectorAll("#sidebar details:first-of-type a")];
assert(links.map(a => a.textContent.split(" · ")[0]).join("|") === titles.join("|"), "design document order");
links[4].click();
await waitFor("empty Job Flow document", () => document.querySelector("main h1")?.textContent === "Job Flow"
    && document.querySelector("#create-doc"));
location.hash = docRoute;
await checkSmartMD(".paper.smartmd,.paper .smartmd", "docs/assets/marker.svg", 17);
location.hash = legacyRoute;
const legacy = await waitFor("legacy document missing", () =>
    [...document.querySelectorAll(".paper.smartmd,.paper .smartmd")].find(el => el.textContent.includes("Archive fixture")));
assert([...legacy.querySelectorAll("h1,h2,h3")].some(el=>el.textContent.trim()==="Archive fixture"), "legacy heading missing");
assert(legacy.querySelector("strong")?.textContent === "original", "legacy bold missing");
assert(legacy.querySelectorAll("li").length===2, "legacy list missing");
assert(legacy.querySelector("pre code")?.textContent.includes("a < b"), "legacy code missing");
return "chat + document, ten visible diagrams, relative images, table specs, isolated diagram origin, safe markup, literal fence and legacy Markdown";
