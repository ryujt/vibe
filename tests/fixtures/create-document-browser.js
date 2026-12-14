async function waitFor(test) {
    const end = Date.now() + 10000;
    while (Date.now() < end) {
        const result = test();
        if (result) return result;
        await new Promise(resolve => setTimeout(resolve, 40));
    }
    throw new Error("문서 생성 화면 확인 실패 · " + document.body.innerText.slice(-500));
}
location.hash = docRoute;
const create = await waitFor(() => document.querySelector("#create-doc:enabled"));
create.click();
if (empty) {
    await waitFor(() => document.querySelector(".document-content")?.innerText.includes("무엇을 만들까요?")
        && document.querySelector("#composer textarea:enabled"));
    return "빈 프로젝트에서 요구사항 입력 안내 확인";
}
await waitFor(() => document.querySelector(".paper h1")?.textContent === "공원과 호수");
return "기존 대화가 있는 프로젝트에서 문서 생성 확인";
