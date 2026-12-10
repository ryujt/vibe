async function waitFor(selector) {
    const end = Date.now() + 6000;
    while (Date.now() < end) {
        const element = document.querySelector(selector);
        if (element) return element;
        await new Promise(resolve => setTimeout(resolve, 30));
    }
    throw new Error("화면 요소를 찾지 못했습니다: " + selector);
}
async function confirmScreen(id) {
    (await waitFor(`a[href="#/projects/${id}/delete"]`)).click();
    const form = await waitFor("#delete-project");
    if (form.elements.deleteFiles.checked) throw new Error("파일 삭제가 기본 선택되어 있습니다.");
    return form;
}
let form = await confirmScreen(keepId);
form.elements.deleteFiles.click();
form.querySelector("a").click();
form = await confirmScreen(keepId);
form.querySelector("button").click();
form = await confirmScreen(removeId);
form.elements.deleteFiles.click();
form.querySelector("button").click();
await waitFor(".empty");
return "취소, 파일 보존, 폴더 삭제 및 빈 목록 확인";
