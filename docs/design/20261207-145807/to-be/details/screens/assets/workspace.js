// Local design fixtures. Only navigation and the sample text change.
const page = document.body.dataset.page;
const app = document.querySelector("#app");
const query = new URLSearchParams(location.search);
const isFreshProject = query.get("fresh") === "yes";
const hasRequirements = query.has("requirement") || !isFreshProject;
const project = query.get("project") || "동네 산책 지도";
const emptyExample = "주말 독서 기록";
const mapExample = "동네 산책 지도";
const agent = query.get("agent") || "Codex";
const docTitle = query.get("doc") || "서비스 설계";
const defaults = {
  setup: "choose",
  projects: "list",
  chat: "history",
  document: "read",
};
const escapeText = (value) =>
  String(value).replace(
    /[&<>"']/g,
    (character) =>
      ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[
        character
      ],
  );
function url(target, scene, options = {}) {
  const switchedProject =
    options.project && (options.project !== project || options.fresh === "yes");
  const params = switchedProject
    ? new URLSearchParams({ agent })
    : new URLSearchParams(query);
  for (const [key, value] of Object.entries(options)) {
    if (value == null) params.delete(key);
    else params.set(key, value);
  }
  if (!switchedProject && page === "chat" && branch() === "built")
    params.set("build", "ready");
  if (
    !switchedProject &&
    ((page === "projects" && branch() === "stale") ||
      (target === "projects" && scene === "stale"))
  )
    params.set("build", "stale");
  const search = params.toString();
  return (
    target + ".html" + (search ? "?" + search : "") + (scene ? "#" + scene : "")
  );
}
function link(text, target, scene, options = {}, style = "button") {
  return (
    '<a class="' +
    style +
    '" href="' +
    escapeText(url(target, scene, options)) +
    '">' +
    escapeText(text) +
    "</a>"
  );
}
function button(label, scene, primary = false) {
  return link(label, page, scene, {}, primary ? "button primary" : "button");
}
function route(target, scene, options) {
  location.href = url(target, scene, options);
}
function branch() {
  return location.hash.slice(1) || defaults[page];
}
function safe(value) {
  return escapeText(value);
}
const brand = '<span class="brand">vibe</span>';
const bar = (label) =>
  '<header class="bar">' +
  brand +
  '<span class="mute">' +
  safe(label) +
  "</span></header>";
const note = (title, body, actions = "") =>
  '<div class="notice" role="status"><b>' +
  safe(title) +
  "</b><p>" +
  safe(body) +
  '</p><div class="row">' +
  actions +
  "</div></div>";
function setup(state) {
  const noAgent =
    state === "none" ||
    (state === "builtin" && query.get("available") === "no");
  let body = "";
  if (["choose", "none", "unavailable", "all"].includes(state)) {
    const rows = ["Claude", "Codex", "Gemini"]
      .map((name, i) => {
        const installed =
          !noAgent &&
          (state === "all" || state === "unavailable" || i < 2) &&
          (state !== "unavailable" || i === 2);
        const status = installed
          ? "연결 가능 · 로그인은 첫 요청에서 확인"
          : state === "unavailable"
            ? i === 0
              ? "인증 필요 · 제공자에서 로그인하세요"
              : i === 1
                ? "현재 버전과 호환되지 않음"
                : "미설치"
            : "이 컴퓨터에서 찾지 못함";
        const action = installed
          ? link(
              "선택",
              page,
              "installing",
              { agent: name, available: null },
              "button primary",
            )
          : "<button disabled>" +
            (state === "unavailable" && i < 2 ? "연결 필요" : "미설치") +
            "</button>";
        return (
          '<div class="item"><div class="row"><span class="disk ' +
          ["tan", "", "blue"][i] +
          '">' +
          name[0] +
          "</span><div><b>" +
          name +
          "</b><small>" +
          status +
          "</small></div></div>" +
          action +
          "</div>"
        );
      })
      .join("");
    body =
      (noAgent
        ? note(
            "설치된 에이전트를 찾지 못했어요",
            "로컬 에이전트를 설치한 뒤 다시 확인할 수 있어요.",
            button("다시 확인", "choose"),
          )
        : "") +
      '<div class="list">' +
      rows +
      '<div class="item"><div><b>내장 에이전트</b><small>준비 중</small></div>' +
      link("선택", page, "builtin", { available: noAgent ? "no" : "yes" }) +
      "</div></div>";
  } else if (state === "builtin") {
    body = note(
      "내장 에이전트는 준비 중이에요",
      "현재 버전에서는 이 컴퓨터에 설치된 Claude, Codex, Gemini로 프로젝트를 진행할 수 있어요.",
      button("선택으로 돌아가기", noAgent ? "none" : "choose"),
    );
  } else if (state === "installing") {
    body = note(
      "워크플로우 스킬을 설치하고 있어요",
      "선택한 에이전트에서 사용할 제공 스킬 6개를 확인하고 있어요.",
    );
    setTimeout(() => {
      if (branch() === "installing") location.replace(url(page, "skills"));
    }, 1100);
  } else if (state === "skill-error") {
    body = note(
      "일부 스킬 설치를 마치지 못했어요",
      "스킬 저장 위치에 쓸 수 있는지 확인한 뒤 다시 시도해 주세요.",
      button("설치 다시 시도", "installing", true) +
        button("다른 에이전트 선택", "choose"),
    );
  } else {
    body = note(
      "워크플로우 스킬 설치를 마쳤어요",
      agent +
        "에서 시작과 프로젝트, 대화와 다음 행동, 요구사항 정리, 설계 문서, 개발과 빌드·실행, 개발 도구 설치까지 스킬 6개를 사용할 수 있어요.",
      link("프로젝트 보기", "projects", "empty", {}, "button primary"),
    );
  }
  return (
    bar("시작 설정") +
    '<main class="place"><div class="intro"><h1>함께 작업할 에이전트</h1><p class="mute">이 컴퓨터에서 프로젝트를 만들고 고칠 도구를 선택하세요. 대화와 작업에 필요한 파일 내용이 선택한 도구의 모델 서비스로 전달될 수 있어요.</p><small>첫 실행 때 Vibe의 스킬 6개를 이 컴퓨터에 자동 설치하고, 선택한 에이전트에서 읽을 수 있는지 확인해요.</small></div><div class="scene">' +
    body +
    "</div></main>"
  );
}
function projectRow(name, status, canRun, reason) {
  const openEmptyExample = name === emptyExample && name !== project;
  const rowOptions = openEmptyExample
    ? { project: name, fresh: "yes", fixture: "examples", build: "none" }
    : { project: name, input: null };
  const run = canRun
    ? link("▷ 실행", page, "running", { project: name }, "button")
    : '<button disabled aria-label="' + safe(reason) + '">▷ 실행</button>';
  return (
    '<div class="item"><div class="row"><span class="disk">▤</span><div>' +
    link(
      name,
      "chat",
      openEmptyExample ||
        (name === project && isFreshProject && !hasRequirements)
        ? "new"
        : "history",
      rowOptions,
      "project-name",
    ) +
    "<small>" +
    safe(status) +
    "</small></div></div>" +
    run +
    "</div>"
  );
}
function projects(state) {
  let body;
  const create = button("새 프로젝트 만들기", "create", true);
  const connect = button("기존 폴더 연결", "connect");
  if (state === "empty") {
    body =
      '<div class="card empty"><h2>첫 프로젝트를 시작하세요</h2><p class="mute">만들고 싶은 것에 이름을 붙이면 대화를 시작할 수 있어요.</p>' +
      '<div class="row" style="justify-content:center">' +
      create +
      connect +
      "</div></div>";
  } else if (state === "connect") {
    body =
      '<div class="card stack"><h2>기존 폴더 연결</h2><p class="mute">연결할 폴더를 선택하세요.</p><div class="row">' +
      link(
        "산책 지도 초안",
        "chat",
        "history",
        { project: "산책 지도 초안", input: null, fresh: null, build: "none" },
        "button primary",
      ) +
      button("취소", query.get("from") === "list" ? "list" : "empty") +
      "</div></div>";
  } else if (state === "create") {
    body =
      '<form id="create-project" class="card stack"><h2>새 프로젝트 만들기</h2><label class="field">프로젝트 이름<input name="name" maxlength="64" required placeholder="예: 동네 산책 지도"></label><div class="row"><button class="primary">만들고 대화 시작</button>' +
      button("취소", query.get("from") === "list" ? "list" : "empty") +
      "</div></form>";
  } else {
    let feedback = "";
    if (state === "running")
      feedback = note(
        project + " 실행 중",
        "현재 빌드 결과로 프로그램을 시작했어요.",
        button("목록으로", "list"),
      );
    if (state === "stale")
      feedback = note(
        "다시 빌드해 주세요",
        "소스가 바뀌어 이전 빌드 결과를 실행할 수 없어요.",
        link("대화에서 빌드하기", "chat", "history", { project: project }),
      );
    const ready = query.has("build")
      ? query.get("build") === "ready"
      : !isFreshProject;
    const stale = state === "stale" || query.get("build") === "stale";
    const status = stale
      ? "변경됨 · 다시 빌드 필요"
      : state === "running"
        ? "프로그램 실행 중"
        : ready
          ? "빌드 완료"
          : "빌드 전 · 대화에서 빌드하세요";
    const another = isFreshProject
      ? query.get("fixture") === "examples"
        ? projectRow(mapExample, "빌드 완료", true, "")
        : ""
      : projectRow(
          emptyExample,
          "빌드 전 · 대화에서 빌드하세요",
          false,
          "먼저 빌드해 주세요",
        );
    body =
      feedback +
      '<div class="list">' +
      projectRow(
        project,
        status,
        ready && !stale && state !== "running",
        "현재 실행할 수 없음",
      ) +
      another +
      "</div>";
  }
  return (
    bar(agent + " 연결됨") +
    '<main class="place"><div class="intro row spread"><div><h1>내 프로젝트</h1><p class="mute">이어서 만들 프로젝트를 선택하세요.</p></div>' +
    (!["create", "empty", "connect"].includes(state)
      ? '<div class="row">' +
        link(
          "새 프로젝트 만들기",
          page,
          "create",
          { from: "list" },
          "button primary",
        ) +
        link("기존 폴더 연결", page, "connect", { from: "list" }) +
        "</div>"
      : "") +
    '</div><div class="scene">' +
    body +
    "</div></main>"
  );
}
function sidebar() {
  const docLinks = ["서비스 설계", "요구사항", "화면 설계"]
    .map((name) => {
      const exists =
        query.has("saved-" + name) ||
        (!isFreshProject && name === "서비스 설계");
      const scene = exists ? "read" : hasRequirements ? "empty-known" : "empty";
      return link(
        name + (exists ? "" : " · 비어 있음"),
        "document",
        scene,
        { doc: name, input: null },
        "",
      );
    })
    .join("");
  const history = hasRequirements
    ? link("산책 장소 목록 만들기", "chat", "history", { input: null }, "")
    : "<small>첫 대화를 기다리는 중</small>";
  return (
    '<aside class="side">' +
    brand +
    link("← 프로젝트 목록", "projects", "list", {}, "") +
    '<div class="stack"><strong>' +
    safe(project) +
    "</strong>" +
    link("＋ 새 채팅", "chat", "new", { input: null }) +
    "</div>" +
    '<div><p class="caption">대화 이력</p><nav>' +
    history +
    "</nav></div>" +
    '<div><p class="caption">설계 문서</p><details open><summary>프로젝트 설계</summary>' +
    docLinks +
    '</details></div><small class="last">' +
    safe(agent) +
    " 연결됨</small></aside>"
  );
}
function shell(content, section) {
  return (
    '<div class="shell">' +
    sidebar() +
    '<main class="workspace"><div class="top"><button type="button" id="menu" class="mobile-menu" aria-expanded="false">메뉴</button>' +
    safe(project) +
    "　/　" +
    safe(section) +
    '</div><div class="reading">' +
    content +
    "</div></main></div>"
  );
}
function recs(labels) {
  const direct = {
    빌드하기: ["chat", "install", {}],
    "요구사항 문서 만들기": ["document", "empty-known", { doc: "요구사항" }],
    "만든 프로그램 실행하기": ["projects", "running", {}],
    "설치 다시 요청": ["chat", "install", {}],
  };
  const choices = labels.map((label) => {
    if (direct[label]) {
      const [target, scene, options] = direct[label];
      return link(label, target, scene, options);
    }
    return (
      '<button type="button" data-fill="' +
      safe(label) +
      '">' +
      safe(label) +
      "</button>"
    );
  });
  return (
    '<section class="actions" aria-label="다음에 할 수 있는 일"><h3>다음에 할 수 있는 일</h3><div class="row">' +
    choices.join("") +
    "</div></section>"
  );
}
function composer(label, placeholder) {
  return (
    '<form class="composer" id="message"><textarea required rows="2" maxlength="3000" name="input" aria-label="' +
    safe(label) +
    '" placeholder="' +
    safe(placeholder) +
    '"></textarea><div class="row"><button class="primary">보내기 ↑</button></div></form>'
  );
}
const reply = (text) =>
  '<div class="answer"><b>' +
  safe(agent) +
  "</b><p>" +
  safe(text) +
  "</p></div>";
const bubble = (text) => '<p class="bubble">' + safe(text) + "</p>";
function chat(state) {
  const input = query.get("input");
  let response, labels;
  if (state === "working") {
    response = note(
      "답변 작성 중",
      "프로젝트 요구사항을 확인하고 있어요.",
      button("작업 취소", "cancelled"),
    );
    labels = [];
    setTimeout(() => {
      if (branch() === "working") location.replace(url(page, "history"));
    }, 1100);
  } else if (state === "failed" || state === "cancelled") {
    response = reply(
      state === "cancelled"
        ? "작업을 취소했어요. 이 대화에서 이어갈 수 있어요."
        : "에이전트에 연결할 수 없어요. 제공자 로그인 상태를 확인한 뒤 다시 시도해 주세요.",
    );
    labels = ["이전 작업을 다시 시도해 주세요", "요구사항부터 확인해 주세요"];
  } else if (state === "new") {
    response =
      '<div class="card"><h2>무엇을 만들고 싶나요?</h2><p class="mute">사용할 사람과 필요한 기능을 한 문장으로 알려주세요.</p></div>';
    labels = [
      "산책 장소를 모아 보는 앱을 만들고 싶어요",
      "무엇부터 정하면 좋을까요?",
    ];
  } else if (state === "install") {
    response = note(
      "빌드하려면 Node.js가 필요해요",
      "이 프로젝트의 웹 화면을 빌드하는 데 필요해요. 예시 버전은 22.14.0이며 설치 위치는 내 사용자 폴더의 Vibe 도구 디렉터리예요. 예시 배포처는 nodejs.org이며 사용자 권한으로 설치해요. 설치 후 버전을 확인하고 이 빌드를 이어갈까요?",
      button("설치하고 계속", "built", true) +
        button("지금은 건너뛰기", "declined"),
    );
    labels = ["Node.js가 왜 필요한가요?"];
  } else if (state === "declined" || state === "install-error") {
    response = reply(
      state === "declined"
        ? "설치를 건너뛰었어요. 빌드는 대기 중이에요."
        : "설치를 끝내지 못했어요. 설치 권한을 확인한 뒤 다시 요청해 주세요.",
    );
    labels = ["설치 다시 요청", "설계 내용을 먼저 정리해 주세요"];
  } else if (state === "built") {
    response = note(
      "빌드가 끝났어요",
      "Node.js 설치를 확인하고 중단했던 빌드를 완료했어요.",
      link("프로젝트 목록에서 실행", "projects", "list"),
    );
    labels = [
      "만든 프로그램 실행하기",
      "수정하고 싶은 내용이 있나요?",
      "설계 문서를 업데이트해 주세요",
    ];
  } else {
    response =
      bubble(input || "산책할 장소를 목록으로 보여 주세요.") +
      reply("장소 이름과 걸리는 시간을 한눈에 볼 수 있는 목록을 준비했어요.");
    labels = [
      "빌드하기",
      "요구사항 문서 만들기",
      "수정하고 싶은 내용이 있나요?",
    ];
  }
  return shell(
    "<header><h1>" +
      (state === "new" ? "새 채팅" : "산책 장소 목록 만들기") +
      '</h1></header><section class="dialogue">' +
      response +
      "</section>" +
      (labels.length ? recs(labels) : "") +
      composer(
        "프로젝트에 보낼 메시지",
        "만들거나 수정하고 싶은 내용을 적으세요.",
      ),
    "프로젝트 대화",
  );
}
function documentScreen(state) {
  const empty = ["empty", "empty-known", "requirements"].includes(state);
  const heading =
    "<header><h1>" +
    safe(docTitle) +
    "</h1>" +
    (!empty
      ? link("업데이트", page, "updated", {
          ["saved-" + docTitle]:
            Number(query.get("saved-" + docTitle) || 1) + 1,
          ["text-" + docTitle]:
            "최근 반영된 장소 목록에 예상 소요 시간을 표시한다.",
        })
      : "") +
    "</header>";
  let body, choices;
  if (state === "empty" || state === "empty-known") {
    body = note(
      "아직 작성된 내용이 없어요",
      "이 문서를 생성할까요?",
      link(
        "문서 생성",
        page,
        state === "empty-known" ? "created" : "requirements",
        state === "empty-known" ? { ["saved-" + docTitle]: 1 } : {},
        "button primary",
      ) + link("돌아가기", "chat", hasRequirements ? "history" : "new"),
    );
    choices = [];
  } else if (state === "requirements") {
    body = reply(
      "무엇을 만들까요? 누가 어떤 상황에서 쓸지 알려주시면 첫 문서를 작성할게요.",
    );
    choices = ["산책할 곳을 고르는 동네 지도를 만들고 싶어요"];
  } else {
    const key = "saved-" + docTitle;
    const revisionNumber = Number(
      query.get(key) ||
        (state === "created"
          ? 1
          : state === "updated" || state === "edited"
            ? 2
            : 1),
    );
    const revision = "개정 " + revisionNumber;
    const extra =
      state === "updated"
        ? "최근 반영된 장소 목록에 예상 소요 시간을 표시한다."
        : state === "edited"
          ? query.get("input") || "장소 카드에 예상 소요 시간을 표시한다."
          : query.get("text-" + docTitle) || "장소별 이름과 메모를 보여준다.";
    body =
      '<article class="paper"><small>' +
      revision +
      "</small><h2>" +
      safe(project) +
      "</h2><h3>사용 목적</h3><p>" +
      safe(
        query.get("requirement") ||
          "동네에서 산책할 곳을 찾고 마음에 드는 장소를 기록한다.",
      ) +
      "</p><h3>첫 화면</h3><ul><li>최근 등록한 장소를 목록으로 본다.</li><li>" +
      safe(extra) +
      "</li></ul></article>";
    if (state === "conflict")
      body += note(
        "다른 곳에서 문서가 바뀌었어요",
        "변경 내용을 보존했어요. 최신 문서를 다시 읽은 뒤 요청을 적용하세요.",
        button("최신 문서 보기", "read"),
      );
    if (state === "updated" || state === "edited" || state === "created")
      body += reply(
        state === "updated"
          ? "프로젝트의 현재 상태를 문서에 반영했어요."
          : state === "created"
            ? "알려주신 요구사항으로 문서를 만들었어요."
            : "요청하신 내용을 문서에 반영했어요.",
      );
    choices = [
      "첫 화면의 표시 항목을 더 자세히 써 주세요",
      "수정할 내용을 함께 확인해 주세요",
    ];
  }
  return shell(
    heading +
      body +
      (choices.length ? recs(choices) : "") +
      (state === "empty" || state === "empty-known"
        ? '<div class="composer"><textarea disabled aria-label="문서 입력" placeholder="문서를 생성하면 여기서 대화할 수 있어요."></textarea></div>'
        : composer(
            "문서에 보낼 메시지",
            state === "requirements"
              ? "만들고 싶은 것을 알려주세요."
              : "이 문서에서 수정할 내용을 적으세요.",
          )),
    "설계 문서",
  );
}
function draw() {
  const state = branch();
  app.innerHTML = { setup, projects, chat, document: documentScreen }[page](
    state,
  );
  document.querySelector("#menu")?.addEventListener("click", (event) => {
    const open = document.querySelector(".shell").classList.toggle("open");
    event.currentTarget.setAttribute("aria-expanded", String(open));
  });
  document.querySelectorAll("[data-fill]").forEach((chip) =>
    chip.addEventListener("click", () => {
      const input = document.querySelector("textarea");
      input.value = chip.dataset.fill;
      input.focus();
    }),
  );
  document
    .querySelector("#create-project")
    ?.addEventListener("submit", (event) => {
      event.preventDefault();
      const name = event.target.elements.name.value.trim();
      if (name) {
        const target = new URL("chat.html", location.href);
        target.search = new URLSearchParams({
          project: name,
          agent,
          fresh: "yes",
          build: "none",
        }).toString();
        target.hash = "new";
        location.href = target.href;
      }
    });
  document.querySelector("#message")?.addEventListener("submit", (event) => {
    event.preventDefault();
    const input = event.target.elements.input.value.trim();
    if (!input) return;
    if (page === "document") {
      const key = "saved-" + docTitle;
      const options =
        state === "requirements"
          ? { input, requirement: input, [key]: 1 }
          : {
              input,
              [key]: Number(query.get(key) || 1) + 1,
              ["text-" + docTitle]: input,
            };
      route(page, state === "requirements" ? "created" : "edited", options);
    } else if (/설계 문서/.test(input))
      route("document", "read", { input: null });
    else if (/빌드|설치 다시/.test(input)) route(page, "install", { input });
    else
      route(page, "working", {
        input,
        requirement: query.get("requirement") || input,
        build: "stale",
      });
  });
}
// Render same-page scene links before the next interaction can begin.
app.addEventListener("click", (event) => {
  const anchor = event.target.closest("a");
  if (
    !anchor ||
    event.defaultPrevented ||
    event.metaKey ||
    event.ctrlKey ||
    event.shiftKey ||
    event.altKey
  )
    return;
  const target = new URL(anchor.href);
  if (
    target.pathname === location.pathname &&
    target.search === location.search &&
    target.hash
  ) {
    event.preventDefault();
    history.pushState(null, "", target);
    draw();
  }
});
window.addEventListener("hashchange", draw);
window.addEventListener("popstate", draw);
draw();
