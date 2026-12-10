// Observe the unmodified launch URL; changing the hash would hide a startup redirect.
const end=Date.now()+6000;
while (Date.now()<end && !["projects","setup"].includes(document.body.dataset.page)) {
    await new Promise(resolve=>setTimeout(resolve,50));
}
const apiPaths=performance.getEntriesByType("resource").map(entry=>new URL(entry.name).pathname);
const inventoryRequested=apiPaths.includes("/api/agents");
if(scenario==="fresh"){
    if(document.body.dataset.page!=="setup" || location.hash!=="#/setup" ||
        !document.querySelector("#agent-form") || !inventoryRequested){
        throw new Error("first launch did not open agent setup and scan CLI availability");
    }
    const access = document.querySelector("#full-access");
    if (!access || access.checked) throw new Error("기본 권한 설정 오류");
    access.click();
    while (access.disabled && Date.now()<end) await new Promise(resolve=>setTimeout(resolve,40));
    if (!(await (await fetch("/api/settings")).json()).fullAccess) throw new Error("권한 저장 실패");
    return "first launch opened setup and scanned CLI availability";
}
if (document.body.dataset.page!=="projects" || location.hash!=="#/projects" ||
    document.querySelector("h1")?.textContent.trim()!=="내 프로젝트") {
    throw new Error(scenario+" opened "+location.hash+" / "+document.body.dataset.page);
}
if (!document.querySelector("a[href='#/projects/create']") || !document.querySelector("a[href='#/setup']")) {
    throw new Error(scenario+" is missing project or settings navigation");
}
if (hasProject && ![...document.querySelectorAll(".project-name")].some(el=>el.textContent==="Startup fixture")){
    throw new Error(scenario+" did not restore the project list");
}
if(inventoryRequested) throw new Error(scenario+" probed the CLI inventory while opening projects");
if (scenario === "manual skill reinstall") {
    document.querySelector("a[href='#/setup']").click();
    const button = () => document.querySelector("#reinstall-skills:not([hidden])");
    while (!button() && Date.now() < end) await new Promise(resolve => setTimeout(resolve, 40));
    if (!button()) throw new Error("재설치 버튼 누락");
    button().click();
    const message = document.querySelector("#skill-panel .feedback");
    while (!message.textContent.includes("다시 설치했어요") && Date.now() < end) {
        await new Promise(resolve => setTimeout(resolve, 40));
    }
    if (!message.textContent.includes("다시 설치했어요") || location.hash !== "#/setup") {
        throw new Error("스킬 재설치 실패 · " + message.textContent);
    }
    return "설정에서 동봉 스킬 재설치 확인";
}
return scenario+" opened the projects screen without a CLI scan";
