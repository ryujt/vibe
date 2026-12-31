import { $, action, api, esc, errorText, link, mount, post, refresh, status } from "./ui.js";
import { bindTools, clearTools, toolsMarkup, toolsPayload, toolsVersion } from "./composer-tools.js";
import { screenDesign, screenPath } from "./screen-design.js";
import { editDocument, hasDocumentEdit } from "./document-editor.js";

const drafts = new Map();
const turns = new Map();
const retryRequests = new Map();
const notices = new Map();
const rememberedChat = new Map();
const preparing = new Set();
const pendingDocuments = new Map();
let preferredSidebarWidth;

const composer = (label, hint, disabled = false) => `<form id="composer" class="composer">${toolsMarkup(disabled)}<textarea name="input" required rows="1" aria-label="${label}" placeholder="${hint}" ${disabled ? "disabled" : ""}></textarea><div class="row"><button type="submit" class="primary" ${disabled ? "disabled" : ""}>보내기 ↑</button></div></form>`;
const written = doc => Boolean(doc.content.trim());
const feedback = '<div class="feedback plain" id="feedback" role="status"></div>';
const chip = text => `<button type="button" data-fill="${esc(text)}">${esc(text)}</button>`;
const suggestions = buttons => `<section class="actions" aria-label="다음에 할 수 있는 일"><h3>다음에 할 수 있는 일</h3><div class="row">${buttons}</div></section>`;

function shell(ctx, content, title) {
  const { base, project, chats, docs, section, id, agent } = ctx;
  const activeLink = (label, path, selected, title = "") => `<a href="#${esc(path)}"${title ? ` title="${esc(title)}"` : ""}${selected ? ' class="active" aria-current="page"' : ""}>${esc(label)}</a>`;
  const history = chats.map(chat => activeLink(chat.name || "새 채팅", base + "/chats/" + encodeURIComponent(chat.id), section === "chats" && id === chat.id)).join("");
  const documentLinks = entries => entries.map(doc => {
    const path = base + "/documents/" + doc.id;
    const active = section === "documents" && doc.id === id;
    const files = doc.screenFiles || [];
    const selected = ctx.file || files[0];
    const parent = activeLink(doc.name + (doc.written ? "" : " · 비어 있음"), path, active && !files.includes(selected));
    if (!files.length) return parent;
    const children = files.map(file => activeLink(file, screenPath(path, file), active && file === selected, file)).join("");
    return `${parent}<nav class="screen-files" aria-label="화면 파일">${children}</nav>`;
  }).join("");
  const tree = documentLinks(docs.filter(doc => !doc.legacy));
  const legacy = docs.filter(doc => doc.legacy);
  const archive = legacy.length ? `<details${legacy.some(doc => doc.id === id) ? " open" : ""}><summary>기존 문서</summary>${documentLinks(legacy)}</details>` : "";
  const page = section === "run" ? "run" : section === "documents" ? "document" : "chat";
  const sectionTitle = { run: "실행 및 테스트", document: "설계 문서", chat: "프로젝트 대화" }[page];
  mount(page, title, `<div class="shell"><aside class="side" id="sidebar"><span class="brand">vibe</span>${link("← 프로젝트 목록", "/projects", "")}<div class="stack"><strong>${esc(project.name)}</strong><button id="new-chat">＋ 새 채팅</button><small id="chat-status" role="status"></small></div>
  <div><p class="caption">대화 이력</p><nav aria-label="대화 이력">${history || "<small>첫 대화를 기다리는 중</small>"}</nav></div><div><p class="caption">설계 문서</p><details open><summary>프로젝트 설계</summary>${tree}</details>${archive}</div><nav aria-label="프로젝트 도구">${activeLink("실행 및 테스트", base + "/run", section === "run")}</nav><div class="last stack">${link("설정", "/setup", "")}<small>선택한 에이전트 · ${esc(agent.name)}</small></div></aside>
  <div class="sidebar-resizer" role="separator" tabindex="0" aria-label="사이드바 너비" aria-orientation="vertical" aria-controls="sidebar"></div>
  <main class="workspace"><div class="top"><button type="button" id="menu" class="mobile-menu" aria-controls="sidebar" aria-expanded="false">메뉴</button><span>${esc(project.name)}　/　${sectionTitle}</span></div><div class="reading">${content}</div></main></div>`);
  bindSidebarResize(ctx.signal);
  $(".screen-files .active")?.scrollIntoView({ block: "nearest" });
  $("#menu").onclick = event => {
    const open = $(".shell").classList.toggle("open");
    event.currentTarget.setAttribute("aria-expanded", String(open));
    if (open) $("#sidebar a").focus();
  };
  $("#new-chat").onclick = event => action(event.currentTarget, $("#chat-status"), "새 채팅 여는 중…", async () => {
    const chat = await post(base + "/chats");
    if (ctx.current()) location.hash = base + "/chats/" + encodeURIComponent(chat.id);
  });
}
function bindSidebarResize(signal) {
  const shell = $(".shell");
  const handle = $(".sidebar-resizer");
  const minimum = 144;
  const preferredMinimum = $(".screen-files") ? 224 : minimum;
  const maximum = () => Math.min(480, Math.floor(shell.clientWidth / 2));
  const clamp = width => Math.max(minimum, Math.min(maximum(), Math.round(width)));
  function update() {
    const width = clamp(preferredSidebarWidth ?? Math.max(preferredMinimum, Math.min(shell.clientWidth * 0.15, 252)));
    shell.style.setProperty("--sidebar-width", width + "px");
    handle.setAttribute("aria-valuenow", width);
    handle.setAttribute("aria-valuetext", width + "픽셀");
    handle.setAttribute("aria-valuemax", maximum());
  }
  function resize(width) {
    preferredSidebarWidth = clamp(width);
    update();
  }
  handle.setAttribute("aria-valuemin", minimum);
  update();
  window.addEventListener("resize", update, { signal });

  let grabOffset;
  handle.onpointerdown = event => {
    if (!event.isPrimary || event.button !== 0) return;
    grabOffset = event.clientX - $("#sidebar").getBoundingClientRect().width;
    handle.setPointerCapture(event.pointerId);
  };
  handle.onpointermove = event => {
    if (handle.hasPointerCapture(event.pointerId)) resize(event.clientX - grabOffset);
  };
  handle.onkeydown = event => {
    const width = $("#sidebar").getBoundingClientRect().width;
    switch (event.key) {
      case "ArrowLeft": resize(width - 16); break;
      case "ArrowRight": resize(width + 16); break;
      case "Home": resize(minimum); break;
      case "End": resize(maximum()); break;
      default: return;
    }
    event.preventDefault();
  };
}
function bindChatFileDrop() {
  const form = $("#composer");
  const field = form.elements.input;
  const hasFiles = event => Array.from(event.dataTransfer.types).includes("Files");
  form.ondragover = event => {
    if (!hasFiles(event)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = field.disabled ? "none" : "copy";
    form.classList.toggle("file-hover", !field.disabled);
  };
  form.ondragleave = event => {
    if (!form.contains(event.relatedTarget)) form.classList.remove("file-hover");
  };
  form.ondrop = async event => {
    form.classList.remove("file-hover");
    if (!hasFiles(event)) return;
    event.preventDefault();
    if (field.disabled) return;
    const files = Array.from(event.dataTransfer.files);
    const handler = window.webkit?.messageHandlers?.vibeDroppedPaths;
    const button = form.querySelector("button[type=submit]");
    if (button.disabled) return;
    button.disabled = true;
    try {
      const paths = handler ? await handler.postMessage(null) : files.map(file => file.path);
      const names = files.map(file => file.name.normalize()).sort();
      const dropped = paths.map(path => path?.split("/").pop()?.normalize()).sort();
      if (!paths.length || paths.some(path => !path?.startsWith("/")) ||
          names.length !== dropped.length || names.some((name, index) => name !== dropped[index])) {
        throw new Error("전체 경로를 가져올 수 없어요. 파일 경로를 복사해 입력창에 붙여 넣어 주세요.");
      }
      if (!form.isConnected) return;
      const start = field.selectionStart, end = field.selectionEnd;
      const prefix = start && field.value[start - 1] !== "\n" ? "\n" : "";
      const suffix = field.value[end] === "\n" ? "" : "\n";
      field.setRangeText(prefix + paths.join("\n") + suffix, start, end, "end");
      field.dispatchEvent(new Event("input", { bubbles: true }));
      field.focus();
    } catch (error) {
      if (form.isConnected) status($("#feedback"), errorText(error), true);
    } finally {
      button.disabled = false;
    }
  };
}
function bindComposer(key, submit, signal, revision) {
  const form = $("#composer");
  const field = form?.elements.input;
  if (!field || field.disabled) return;
  function resize() {
    field.style.height = "auto";
    field.style.height = field.scrollHeight + 2 + "px";
  }
  field.value = drafts.get(key) || "";
  resize();
  let width = form.clientWidth;
  const observer = new ResizeObserver(() => {
    if (width === form.clientWidth) return;
    width = form.clientWidth;
    resize();
  });
  observer.observe(form);
  signal.addEventListener("abort", () => observer.disconnect(), { once: true });
  field.oninput = () => {
    drafts.set(key, field.value);
    resize();
  };
  const canSubmit = bindTools(form, key, signal, revision);
  let compositionEnded = -Infinity;
  field.oncompositionend = () => { compositionEnded = performance.now(); };
  field.onkeydown = event => {
    if (event.key !== "Enter" || event.shiftKey || event.altKey || event.metaKey || event.ctrlKey ||
        event.isComposing || event.keyCode === 229 || performance.now() - compositionEnded < 30) return;
    event.preventDefault();
    if (!event.repeat) form.querySelector("button[type=submit]").click();
  };
  document.querySelectorAll("[data-fill]").forEach(button => {
    button.onclick = () => {
      field.value = button.dataset.fill;
      field.oninput();
      field.focus();
    };
  });
  form.onsubmit = event => {
    event.preventDefault();
    const input = field.value.trim();
    if (!form.querySelector("button[type=submit]").disabled && canSubmit(input)) submit(input);
  };
}
function publish(key, notice) {
  notices.set(key, notice);
  if (location.hash === "#" + key) refresh();
}
function showNotice(key) {
  const notice = notices.get(key);
  if (notice) status($("#feedback"), notice.text, notice.failed);
}
function recordingNotice(result) {
  if (result.recordingTranscribed === true) return "기기에서 인식한 음성 내용도 전달했어요.";
  if (result.recordingTranscribed === false) {
    return "음성을 글로 변환하지 못해 입력한 문구와 녹음 파일 경로를 전달했어요. 제한 모드에서는 음성을 확인할 수 없어요.";
  }
  return "";
}
async function sendTurn(key, input) {
  if (turns.has(key)) return;
  const controller = new AbortController();
  const previous = retryRequests.get(key);
  const version = toolsVersion(key);
  const requestId = previous?.input === input && previous.version === version ? previous.requestId : crypto.randomUUID();
  retryRequests.set(key, { input, version, requestId });
  turns.set(key, { controller, input: input || "첨부한 녹음의 요청을 반영해 주세요.", id: requestId, started: Date.now() });
  const references = await toolsPayload(key);
  drafts.delete(key);
  notices.delete(key);
  refresh();
  let notice;
  try {
    const result = await post(key + "/turns", { input, requestId, ...references }, controller.signal);
    clearTools(key);
    retryRequests.delete(key);
    notice = { text: recordingNotice(result) };
  } catch (error) {
    drafts.set(key, input);
    notice = controller.signal.aborted ? { text: "작업을 취소했어요. 요청을 수정하거나 다시 보낼 수 있어요." } : { failed: true, text: errorText(error) };
  } finally {
    turns.delete(key);
    publish(key, notice);
  }
}
function buildControls(build) {
  if (build.packages) {
    return `<details class="card" id="local-run" open><summary>로컬 실행 및 테스트</summary>${build.packages.map(pkg =>
      `<div class="stack"><p>터미널에서 다음 폴더를 열고 의존성을 설치하세요.</p><code>${esc(pkg.directory)}</code><pre>npm install</pre>
      ${pkg.test ? "<p>테스트</p><pre>npm test</pre>" : ""}${pkg.build ? "<p>빌드</p><pre>npm run build</pre>" : ""}
      ${pkg.start ? `<p>개발 서버 실행</p><pre>${esc(pkg.start)}</pre>` : "<p>실행 방법은 프로젝트의 README.md를 확인하세요.</p>"}</div>`).join("")}</details>`;
  }
  if (build.approval) {
    const { id, program, version, source, scope } = build.approval;
    return `<div class="notice stack"><strong>${esc(program)} 설치 확인</strong><p>${esc(build.detail)}</p><small>버전 · ${esc(version)}<br>배포처 · ${esc(source)}<br>설치 범위 · ${esc(scope)}</small><div class="row"><button class="primary" data-decision="yes" data-id="${esc(id)}">${build.approval.recheck ? "설치 상태 다시 확인" : "설치하고 계속"}</button><button data-decision="no" data-id="${esc(id)}">지금은 건너뛰기</button></div></div>`;
  }
  return build.ready ? `<div class="notice row spread"><span>${esc(build.detail || "빌드 완료")}</span>${link("프로젝트 목록에서 실행", "/projects")}</div>` : "";
}
async function runScreen(ctx) {
  const build = await api(ctx.base + "/build", { signal: ctx.signal });
  if (!ctx.current()) return;
  shell(ctx, `<header><h1>실행 및 테스트</h1></header>
    <div id="build-result">${buildControls(build)}</div>${feedback}
    ${build.packages ? "" : '<div><button class="primary" id="build">빌드하기</button></div>'}`, "실행 및 테스트");
  if (!build.ready && !build.approval && !build.packages) status($("#feedback"), build.detail || "");
  bindBuild(ctx);
}
function bindBuild(ctx) {
  const { base } = ctx;
  const panel = $("#build-result");
  const message = $("#feedback");
  const submit = async (button, path, body) => {
    const buttons = [$("#build"), ...panel.querySelectorAll("button")].filter(Boolean);
    buttons.forEach(b => { b.disabled = true; });
    await action(button, message, "빌드 요청을 처리하는 중…", async () => {
      const build = await post(path, body);
      if (!ctx.current()) return;
      panel.innerHTML = buildControls(build);
      status(message, build.approval || build.ready ? "" : build.detail);
    });
    buttons.forEach(b => { b.disabled = false; });
  };
  const build = $("#build");
  if (build) build.onclick = () => submit(build, base + "/build", {});
  panel.onclick = event => {
    const button = event.target.closest("[data-decision]");
    if (button) submit(button, base + "/build/decision", { id: button.dataset.id, approve: button.dataset.decision === "yes" });
  };
}
function progressPanel(cancel = false) {
  return `<section class="notice progress-panel"><div class="row spread"><strong>작업 진행</strong><small id="elapsed"></small></div>
    <ol id="progress-log" role="log" aria-live="polite"><li>요청 전달 중</li></ol>
    <div id="live-draft" hidden><strong>작성 중인 초안</strong><pre></pre></div>
    <small id="progress-silence"></small>${cancel ? '<button id="cancel">작업 취소</button>' : ''}</section>`;
}
function visibleSteps(messages) {
  const steps = [];
  for (const message of messages || []) {
    if (message === steps[steps.length - 1]) continue;
    if (message.startsWith("응답 수신 중") && steps[steps.length - 1]?.startsWith("응답 수신 중")) steps.pop();
    steps.push(message);
  }
  return steps;
}
function monitorProgress(ctx, key, task) {
  const log = $("#progress-log");
  const elapsed = $("#elapsed");
  const draft = $("#live-draft");
  const preview = draft.querySelector("pre");
  const silence = $("#progress-silence");
  const started = new Date(task.started || task.updated || Date.now()).getTime();
  let lastUpdate = Date.parse(task.progressAt) || started;
  const tick = () => {
    elapsed.textContent = Math.max(0, Math.floor((Date.now() - started) / 1000)) + "초 경과";
    const quiet = Math.floor((Date.now() - lastUpdate) / 1000);
    silence.textContent = quiet >= 8 ? `마지막 진행 알림 후 ${quiet}초 · 다음 출력 대기 중` : (lastUpdate > started ? "방금 진행 알림 수신" : "");
  };
  function showDraft(text) {
    if (typeof text !== "string" || preview.textContent === text) return;
    const scroller = draft.closest(".chat-history, .document-content");
    const atEnd = scroller && scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 60;
    preview.textContent = text;
    draft.hidden = !text;
    preview.scrollTop = preview.scrollHeight;
    if (atEnd) scroller.scrollTop = scroller.scrollHeight;
  }
  showDraft(task.draft);
  tick();
  const clock = setInterval(tick, 1000);
  let shown = [];
  function render(messages) {
    const lines = visibleSteps(messages);
    if (!lines.length || (shown.length === lines.length && shown.every((line, i) => line === lines[i]))) return;
    const scroller = log.closest(".chat-history, .document-content");
    const atEnd = scroller && scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 60;
    for (const [i, line] of lines.entries()) {
      if (line === shown[i]) continue;
      const li = log.children[i] || log.appendChild(document.createElement("li"));
      li.textContent = line;
    }
    while (log.children.length > lines.length) log.lastElementChild.remove();
    shown = lines;
    if (atEnd) scroller.scrollTop = scroller.scrollHeight;
  }
  render(task.progress);
  const stream = new EventSource("/api" + ctx.base + "/events");
  let timer;
  let checking = false;
  async function poll() {
    if (!ctx.current() || checking) return;
    clearTimeout(timer);
    checking = true;
    try {
      const jobs = await api(key + "/jobs", { signal: ctx.signal });
      if (!ctx.current()) return;
      const job = jobs?.find(entry => entry.id === task.id);
      if (job?.progressAt) lastUpdate = Date.parse(job.progressAt);
      showDraft(job?.draft);
      if (job?.progress) render(job.progress);
      if (job && job.status !== "running" && !turns.has(key)) {
        refresh();
        return;
      }
    } catch (error) {
      if (ctx.current()) status($("#feedback"), errorText(error), true);
    } finally {
      checking = false;
      if (ctx.current()) timer = setTimeout(poll, 1500);
    }
  }
  stream.addEventListener("project", event => {
    let record;
    try { record = JSON.parse(event.data); } catch { return; }
    if (record.job !== task.id) return;
    if (key) {
      if (record.type === "progress" || record.type === "draft" || record.type.startsWith("turn.")) poll();
    } else if (record.type === "draft") {
      lastUpdate = Date.parse(record.time);
      showDraft(record.message);
    } else if (record.type === "progress") {
      lastUpdate = Date.parse(record.time);
      render([...shown, record.message]);
    }
  });
  ctx.signal.addEventListener("abort", () => { stream.close(); clearTimeout(timer); clearInterval(clock); }, { once: true });
  if (key) poll();
}
async function chatScreen(ctx) {
  const { base, id, chats, agent, docs } = ctx;
  const chat = chats.find(item => item.id === id);
  if (!chat) {
    if (id) throw new Error("대화를 찾을 수 없습니다.");
    shell(ctx, '<div class="card"><h1>첫 대화를 시작하세요</h1><p>메뉴에서 새 채팅을 열어 주세요.</p></div>', "새 채팅");
    return;
  }
  rememberedChat.set(base, id);
  const key = base + "/chats/" + encodeURIComponent(id);
  const [messages, jobs] = await Promise.all([api(key + "/messages"), api(key + "/jobs")]);
  const latest = jobs?.[0];
  const turn = turns.get(key) || jobs?.find(job => job.status === "running");
  if (!ctx.current()) return;
  const retry = latest && ["cancelled", "interrupted", "failed"].includes(latest.status);
  if (!turn && retry && !drafts.has(key)) drafts.set(key, latest.input);
  if (retry && retryRequests.get(key)?.requestId === latest.id) retryRequests.delete(key);
  const thread = (messages || []).map(m => m.role === "user" ? `<div class="bubble">${smartContent(m.content)}</div>` :
    `<div class="answer"><b>${esc(m.role === "assistant" ? agent.name : m.role)}</b>${smartContent(m.content)}</div>`).join("");
  const currentDoc = docs.find(doc => !doc.legacy && !doc.written) || docs[0];
  const prompts = chip(thread ? "다음에 어떤 기능을 추가하면 좋을까요?" : "무엇부터 정하면 좋을까요?") +
    link(currentDoc.name + (currentDoc.written ? " 확인하기" : " 문서 만들기"), base + "/documents/" + currentDoc.id);
  const waiting = turn ? `<p class="bubble plain">${esc(turn.input)}</p>${progressPanel(true)}` : "";
  const failedDraft = !turn && retry && latest.draft ? `<details class="card"><summary>마지막으로 받은 초안</summary><pre class="plain">${esc(latest.draft)}</pre></details>` : "";
  shell(ctx, `<div class="chat-history"><header><h1>${esc(chat.name || "새 채팅")}</h1></header><section class="dialogue" aria-label="대화 내용">${thread || (turn ? "" : '<div class="card"><h2>무엇을 만들고 싶나요?</h2><p class="mute">사용할 사람과 필요한 기능을 한 문장으로 알려주세요.</p></div>')}</section>${waiting}
  ${feedback}${failedDraft}${turn ? "" : suggestions(prompts)}</div>${composer("프로젝트에 보낼 메시지", "메시지를 입력하거나 파일을 여기에 놓으세요.", Boolean(turn))}`, chat.name || "새 채팅");
  const rendered = renderSmartContent(ctx);
  bindComposer(key, input => sendTurn(key, input), ctx.signal);
  bindChatFileDrop();
  if (turn) {
    $("#cancel").onclick = event => action(event.currentTarget, $("#feedback"), "작업 취소 요청 중…", async () => {
      await post(key + "/jobs/" + encodeURIComponent(turn.id) + "/cancel");
      turn.controller?.abort();
      if (ctx.current()) refresh();
    });
    monitorProgress(ctx, key, turn);
  }
  if (!turn && retry && !notices.get(key)?.text) {
    const reason = { failed: "작업을 완료하지 못했어요.", interrupted: "프로그램이 종료되어 작업이 중단됐어요.", cancelled: "작업을 취소했어요." }[latest.status];
    status($("#feedback"), [reason, latest.error, "요청을 수정하거나 다시 보낼 수 있어요."].filter(Boolean).join(" "), latest.status === "failed");
  } else showNotice(key);
  await rendered;
  if (!ctx.current()) return;
  const history = $(".chat-history");
  const latestAnswer = history.querySelector(".dialogue > .answer:last-child");
  if (!turn && !retry && latestAnswer) {
    history.scrollTop += latestAnswer.getBoundingClientRect().top - history.getBoundingClientRect().top;
  } else {
    history.scrollTop = history.scrollHeight;
  }
}

function smartContent(text) {
  return `<div class="smartmd smartmd-source">${esc(text)}</div>`;
}

function renderSmartContent(ctx, folder = "") {
  const slots = [...document.querySelectorAll(".smartmd-source")];
  if (!slots.length) return;
  return import("./smartmd/render.js").then(({ render }) => {
    for (const slot of slots) {
      if (!ctx.current()) return;
      // Escaped source remains readable if a system WebKit lacks a renderer feature.
      render(slot, slot.textContent, ctx.base, folder).catch(() => {});
    }
  }).catch(() => {});
}

async function documentScreen(ctx) {
  const { base, chats, id } = ctx;
  const key = base + "/documents/" + encodeURIComponent(id);
  let doc = await api(key);
  if (!ctx.current()) return;
  if (doc.legacyScreens) {
    // Migrate through the normal versioned save and keep the original Markdown.
    doc = await api(key, { method: "PUT", data: { revision: doc.revision, content: doc.content, requestId: crypto.randomUUID() } });
    if (!ctx.current()) return;
  }
  const view = id === "screens" && ctx.file ? screenPath(key, ctx.file) : key;
  const name = doc.name;
  const exists = written(doc);
  const ask = preparing.has(key);
  const busy = pendingDocuments.has(key);
  const edit = () => {
    if (!ctx.current() || pendingDocuments.has(key)) return;
    notices.delete(key);
    editDocument(ctx, key, doc, () => {
      preparing.delete(key);
      publish(key, { text: "문서를 저장했어요." });
    });
  };
  if (!busy && hasDocumentEdit(key)) {
    shell(ctx, "", name);
    return edit();
  }
  const records = (doc.history || []).map(entry => `<li><p class="plain">${esc(entry.input)}</p><small>${esc(({ saved: "저장됨", unchanged: "변경 없음", conflict: "충돌" })[entry.status] || entry.status)} · 개정 ${esc(entry.revision?.slice(0, 12))}</small></li>`).join("");
  const history = records ? `<details class="card"><summary>문서 요청 이력</summary><ol>${records}</ol></details>` : "";
  const candidate = doc.draft ? `<details class="card"><summary>충돌로 보존된 문서 초안</summary><small>기준 개정 ${esc(doc.draftRevision?.slice(0, 12))}</small>
    <details><summary>초안 원문 보기</summary><pre class="plain"><code>${esc(doc.draft)}</code></pre></details>${smartContent(doc.draft)}</details>` : "";
  const generate = async (input, { screen, draftKey = key, onSuccess } = {}) => {
    if (!ctx.current() || pendingDocuments.has(key)) return;
    const requestId = crypto.randomUUID();
    pendingDocuments.set(key, { id: requestId, started: Date.now() });
    const references = await toolsPayload(draftKey);
    notices.delete(view);
    refresh();
    let notice;
    let target = view;
    try {
      const saved = await post(key + "/generate", { input, screen, revision: doc.revision, requestId, ...references });
      clearTools(draftKey);
      drafts.delete(draftKey);
      preparing.delete(key);
      const added = screen === undefined ? [] : (saved.screenFiles || []).filter(file => !(doc.screenFiles || []).includes(file));
      if (added.length) target = screenPath(key, added[0]);
      const message = onSuccess ? onSuccess(saved, added) : exists ? "문서에 반영했어요." : "첫 문서를 작성했어요.";
      notice = { text: [message, recordingNotice(saved)].filter(Boolean).join(" ") };
    } catch (error) {
      if (!input && errorText(error).startsWith("무엇을 만들고 싶나요?")) {
        preparing.add(key);
        return;
      }
      notice = { failed: true, text: error.status === 409 && /문서.*변경|충돌/.test(errorText(error)) ? errorText(error) + " 요청 초안을 보존했어요. 최신 본문을 확인하고 다시 요청하세요." : errorText(error) };
    } finally {
      pendingDocuments.delete(key);
      if (target !== view && location.hash === "#" + view) window.history.replaceState(null, "", "#" + target);
      publish(target, notice);
      // A sibling can be open while the shared document request finishes.
      if (id === "screens" && location.hash !== "#" + target &&
          (location.hash === "#" + key || location.hash.startsWith("#" + key + "/"))) refresh();
    }
  };
  // Don't discard an unsent instruction when the header action is used.
  const generateDefault = fallback => {
    const form = $("#composer");
    if (form.elements.input.value.trim() || !form.elements.input.required) form.requestSubmit();
    else generate(fallback);
  };
  if (id === "screens") {
    const entry = ctx.docs.find(item => item.id === id);
    entry.screenFiles = doc.screenFiles;
    shell(ctx, "", name);
    screenDesign({ key, view, file: ctx.file, doc, ask, busy, generate, generateDefault, composer,
      bindComposer: (draftKey, submit, revision) => bindComposer(draftKey, submit, ctx.signal, revision),
      records: candidate + history, progress: busy ? progressPanel() : "", feedback });
    if (busy) monitorProgress(ctx, null, pendingDocuments.get(key));
    showNotice(view);
    return;
  }
  const chatID = rememberedChat.get(base) || chats[0]?.id;
  const back = chatID ? base + "/chats/" + encodeURIComponent(chatID) : base;
  const body = exists ? `<article class="paper"><small>개정 ${esc(doc.revision.slice(0, 12))}</small>${smartContent(doc.content)}</article>` :
    ask ? '<div class="notice">무엇을 만들까요? 누가 어떤 상황에서 쓸지 알려주시면 첫 문서를 작성할게요.</div>' :
      `<div class="notice stack"><strong>아직 작성된 내용이 없어요</strong><p>이 문서를 생성할까요?</p><div class="row"><button class="primary" id="create-doc">문서 생성</button>${link("돌아가기", back)}</div></div>`;
  const controls = exists ? '<button id="update-doc">업데이트</button><button id="edit-doc">수정</button>' : '<button id="edit-doc">직접 작성</button>';
  shell(ctx, `<div class="document-content"><header><h1>${esc(name)}</h1><div class="row">${controls}</div></header>${body}${candidate}${history}${busy ? progressPanel() : ""}${feedback}
  ${exists && !busy ? suggestions(chip("첫 화면의 표시 항목을 더 자세히 써 주세요") + chip("수정할 내용을 함께 확인해 주세요")) : ""}</div>
  ${composer("문서에 보낼 메시지", exists ? "이 문서에서 수정할 내용을 적으세요." : "문서에 담을 내용을 적으세요.", busy)}`, name);
  renderSmartContent(ctx, "docs");
  if (busy) {
    monitorProgress(ctx, null, pendingDocuments.get(key));
    $("#progress-log").scrollIntoView({ block: "nearest" });
    document.querySelectorAll("#update-doc, #edit-doc, #create-doc").forEach(b => { b.disabled = true; });
  } else {
    // The inline editor replaces the reading view without a route change.
    const reader = new AbortController();
    ctx.signal.addEventListener("abort", () => reader.abort(), { once: true });
    $("#edit-doc").onclick = () => { reader.abort(); edit(); };
    const create = $("#create-doc");
    // Let the service inspect the whole project. An old message must never
    // become a new instruction just because its room was opened last.
    if (create) create.onclick = () => generateDefault("");
    const update = $("#update-doc");
    if (update) update.onclick = () => generateDefault("프로젝트의 현재 상태와 요구사항을 반영해 이 문서를 업데이트해 주세요.");
    bindComposer(key, generate, reader.signal, doc.revision);
  }
  showNotice(key);
}
export async function workspace(ctx) {
  const docs = await api(ctx.base + "/documents");
  if (!ctx.current()) return;
  ctx.docs = docs;
  if (ctx.section === "run") return runScreen(ctx);
  if (ctx.section === "documents") return documentScreen(ctx);
  if (!ctx.section || ctx.section === "chats") return chatScreen(ctx);
  throw new Error("화면을 찾을 수 없습니다.");
}
