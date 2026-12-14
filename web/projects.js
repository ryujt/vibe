import { $, action, api, esc, link, post, projectPath, refresh, runProject, show, status } from "./ui.js";

const feedback = '<span class="feedback" role="status"></span>';
function bindPicker(form, name) {
  const picker = form.querySelector("[data-picker]");
  picker.onclick = () => action(picker, form.querySelector(".feedback"), "폴더 선택기를 여는 중…", async () => {
    const picker = window.webkit?.messageHandlers?.vibeChooseFolder;
    const path = picker ? await picker.postMessage(null) : (await post("/folder")).path;
    if (path) form.elements[name].value = path;
    status(form.querySelector(".feedback"), "");
  });
}
export async function setup(agents, current, lastWorkspace) {
  const settings = await api("/settings");
  if (!current()) return;
  const missing = agents.filter(agent => !agent.installed);
  if (!agents.some(agent => agent.id === "builtin")) {
    missing.push({ id: "builtin", name: "내장 에이전트", reason: "준비 중" });
  }
  function group(title, list, empty) {
    const rows = list.map(agent => {
      const enabled = agent.installed && (agent.ready || agent.status === "needs_skills");
      const reason = agent.reason || (agent.installed ? "설치됨" : "미설치");
      return `<label class="item"><span><b>${esc(agent.name)}</b><small>${esc(reason)}</small></span>
      <input type="radio" name="agent" value="${esc(agent.id)}" ${enabled ? "required" : "disabled"} ${enabled && agent.selected ? "checked" : ""}></label>`;
    }).join("");
    return `<section class="agent-group"><h2>${title}</h2>${rows ? `<div class="list">${rows}</div>` : empty}</section>`;
  }
  const header = agents.some(a => a.selected)
    ? link(lastWorkspace ? "작업으로 돌아가기" : "프로젝트 목록", lastWorkspace || "/projects") : "";
  show("setup", "시작 설정", `<div class="intro"><h1>함께 작업할 에이전트</h1><p class="mute">이 컴퓨터에서 프로젝트를 만들고 고칠 도구를 선택하세요. 선택한 모델 서비스에 같은 프로젝트의 다른 채팅과 답변, 설계 문서와 수정 요청, Git 커밋 제목과 변경 경로, 소스 내용이 전달될 수 있어요.</p></div>
  <div class="scene"><form class="card stack" id="root-form"><label class="field">프로젝트 저장 폴더<input required name="root" value="${esc(settings.root)}"></label><small>폴더를 선택하거나 경로를 입력하세요. 새 프로젝트부터 적용됩니다.</small><div class="row"><button type="button" data-picker>폴더 선택</button><button>저장</button>${feedback}</div></form>
  <section class="card stack"><label class="item"><span><b>모든 권한으로 실행</b><small>켜면 다음 프로젝트 채팅부터 에이전트가 현재 사용자 권한으로 파일을 변경하고 설치·실행·테스트 명령을 직접 수행할 수 있어요.</small></span><input id="full-access" type="checkbox" ${settings.fullAccess ? "checked" : ""}></label><span id="access-status" role="status"></span></section>
  <form class="stack" id="agent-form">${group("설치된 에이전트", agents.filter(a => a.installed), '<div class="notice">설치된 에이전트를 찾지 못했어요. 로컬 CLI를 설치한 뒤 다시 확인하세요.</div>')}
  ${group("설치되지 않은 에이전트", missing, '<small>모두 설치되었어요.</small>')}
  <div class="row"><button type="button" id="rescan">다시 확인</button></div>
  <div class="notice row spread" id="skill-panel">${feedback}<div class="row"><button class="primary" type="submit"></button><button id="reinstall-skills" type="submit" hidden>스킬 업데이트·재설치</button></div></div></form></div>`, header);
  const access = $("#full-access");
  access.onchange = async () => {
    access.disabled = true;
    try {
      const saved = await api("/settings", { method: "PUT", data: { fullAccess: access.checked } });
      settings.fullAccess = saved.fullAccess;
      if (current()) status($("#access-status"), "저장했어요.");
    } catch (error) {
      access.checked = settings.fullAccess;
      if (current()) status($("#access-status"), error.message, true);
    } finally {
      access.disabled = false;
    }
  };
  const root = $("#root-form");
  bindPicker(root, "root");
  root.onsubmit = event => {
    event.preventDefault();
    action(event.submitter, root.querySelector(".feedback"), "저장 중…", async () => {
      const saved = await api("/settings", { method: "PUT", data: { root: root.elements.root.value.trim() } });
      root.elements.root.value = saved.root;
      status(root.querySelector(".feedback"), "저장했어요.");
    });
  };
  const form = $("#agent-form");
  const button = form.querySelector("#skill-panel .primary");
  const reinstall = form.querySelector("#reinstall-skills");
  const message = form.querySelector(".feedback");
  const chosen = () => agents.find(a => a.id === form.elements.agent.value);
  function update() {
    const agent = chosen();
    button.disabled = !agent;
    reinstall.hidden = !agent?.ready;
    button.textContent = agent?.ready ? "프로젝트 보기" : "스킬 설치";
    status(message, agent?.ready ? agent.name + "에 스킬 2개가 설치되었습니다." : agent ? "스킬 미설치 · project-guides와 vibe-workflow를 설치하세요." : "사용할 에이전트를 선택하면 스킬 설치 상태를 확인할 수 있어요.");
  }
  update();
  form.onchange = update;
  $("#rescan").onclick = refresh;
  form.onsubmit = async event => {
    event.preventDefault();
    const agent = chosen();
    if (!agent || button.disabled) return;
    const replacing = event.submitter === reinstall;
    const controls = Array.from(form.querySelectorAll("input:enabled, button:enabled"));
    controls.forEach(control => { control.disabled = true; });
    const waiting = replacing ? "최신 동봉 스킬을 다시 설치하는 중…" : agent.ready ? "연결 중…" : agent.name + "에 스킬을 설치하는 중…";
    await action(button, message, waiting, async () => {
      if (agent.ready && !replacing) {
        await post("/agents/select", { agent: agent.id });
        if (current()) location.hash = "/projects";
      } else {
        const verified = await post(replacing ? "/skills/reinstall" : "/skills", { agent: agent.id });
        if (!verified?.ready) throw new Error("스킬 설치를 확인하지 못했어요. 다시 시도해 주세요.");
        Object.assign(agent, verified);
        const radio = form.querySelector("input:checked");
        if (radio && verified.reason) radio.closest("label").querySelector("small").textContent = verified.reason;
        update();
        if (replacing) status(message, agent.name + "에 최신 동봉 스킬 2개를 다시 설치했어요.");
      }
    });
    controls.forEach(control => { control.disabled = false; });
  };
}

export async function projects(agent, scene, current, existing, reason) {
  const header = `<div class="row"><span class="mute">선택한 에이전트 · ${esc(agent.name)}</span>${link("설정", "/setup")}</div>`;
  const choices = link("새 프로젝트 만들기", "/projects/create", "button primary") + link("기존 폴더 연결", "/projects/connect");
  if (scene === "delete") {
    show("projects", "프로젝트 삭제", `<div class="intro"><h1>프로젝트 삭제</h1></div>
    <form id="delete-project" class="card stack">
      <div><h2>${esc(existing.name)}</h2><small>${esc(existing.path)}</small></div>
      <p>프로젝트를 목록에서 제거하고 대화와 편집 기록을 삭제합니다. 폴더의 파일도 함께 삭제할까요?</p>
      <label><input type="checkbox" name="deleteFiles"> 폴더와 안의 파일을 모두 영구 삭제</label>
      <div class="row">${link("취소", "/projects")}<button class="danger">프로젝트만 삭제</button>${feedback}</div>
    </form>`, header);
    const form = $("#delete-project");
    const files = form.elements.deleteFiles;
    const button = form.querySelector("button");
    const cancel = form.querySelector("a");
    files.onchange = () => { button.textContent = files.checked ? "폴더까지 삭제" : "프로젝트만 삭제"; };
    form.onsubmit = async event => {
      event.preventDefault();
      if (button.disabled) return;
      files.disabled = true;
      cancel.hidden = true;
      await action(button, form.querySelector(".feedback"), "삭제 중…", async () => {
        const result = await api(projectPath(existing.id), { method: "DELETE", data: { deleteFiles: files.checked, path: existing.path } });
        if (!current()) return;
        if (result.remaining.length) {
          show("projects", "프로젝트 삭제", `<section class="card stack"><h2>프로젝트를 목록에서 제거했어요</h2><p>다음 위치에 삭제하지 못한 파일이 남아 있어요.</p><ul>${result.remaining.map(path => `<li>${esc(path)}</li>`).join("")}</ul>${link("프로젝트 목록", "/projects")}</section>`);
        } else {
          location.replace("#/projects");
        }
      });
      files.disabled = false;
      cancel.hidden = false;
    };
    return;
  }
  if (scene) {
    const create = scene === "create";
    const settings = await api("/settings");
    if (!current()) return;
    const heading = create ? "새 프로젝트 만들기" : existing ? "프로젝트 폴더 다시 연결" : "기존 폴더 연결";
    show("projects", heading, `<div class="intro"><h1>${heading}</h1>${existing ? `<p class="mute">${esc(existing.name)} · ${esc(reason)}</p>` : ""}</div><form id="project-form" class="card stack"><label class="field">${create ? '프로젝트 이름<input name="name" required maxlength="64">' : '기존 프로젝트 폴더 경로<input name="path" required>'}</label>
    ${create ? `<small>저장 위치 · ${esc(settings.root)}</small>` : '<div><button type="button" data-picker>폴더 선택</button></div>'}
    <div class="row"><button class="primary">${create ? "만들고 대화 시작" : "연결하고 대화 시작"}</button>${link("취소", "/projects")}${feedback}</div></form>`, header);
    const form = $("#project-form");
    if (!create) {
      if (existing) form.elements.path.value = existing.path;
      bindPicker(form, "path");
    }
    form.onsubmit = event => {
      event.preventDefault();
      action(event.submitter, form.querySelector(".feedback"), "프로젝트 여는 중…", async () => {
        const key = create ? "name" : "path";
        const endpoint = existing ? projectPath(existing.id) + "/reconnect" : "/projects";
        const project = await post(endpoint, { [key]: form.elements[key].value.trim() });
        if (current()) {
          if (existing) refresh();
          else location.hash = projectPath(project.id);
        }
      });
    };
    return;
  }
  const list = (await api("/projects")) || [];
  if (!current()) return;
  const rows = list.map((project, index) => {
    return `<div class="item project-row"><div class="row"><span class="disk" aria-hidden="true">▤</span><div>${link(project.name, projectPath(project.id), "project-name")}<small id="build-${index}">빌드 상태 확인 중…</small></div></div>
    <div class="row project-actions"><button data-run="${index}" disabled aria-describedby="build-${index}" aria-label="${esc(project.name)} 실행">▷ 실행</button>
    <a class="button" href="#${esc(projectPath(project.id))}/delete" aria-label="${esc(project.name)} 삭제">삭제</a></div></div>`;
  }).join("");
  show("projects", "내 프로젝트", `<div class="intro row spread"><div><h1>내 프로젝트</h1><p class="mute">이어서 만들 프로젝트를 선택하세요.</p></div>${list.length ? `<div class="row">${choices}</div>` : ""}</div>
  <div class="scene"><div class="feedback" role="status"></div>${list.length ? `<div class="list">${rows}</div>` : `<section class="card empty"><h2>첫 프로젝트를 시작하세요</h2><p class="mute">만들고 싶은 것에 이름을 붙이면 대화를 시작할 수 있어요.</p><div class="row center">${choices}</div></section>`}</div>`, header);
  document.querySelectorAll("[data-run]").forEach(async button => {
    const index = Number(button.dataset.run);
    const project = list[index];
    const message = $("#build-" + index);
    let local = false;
    async function updateBuild() {
      const build = await api(projectPath(project.id) + "/build").catch(error => ({ detail: error.message, ready: false }));
      if (!current()) return;
      message.textContent = build.detail || (build.ready ? "빌드 완료" : "빌드 전 · 실행 및 테스트에서 빌드하세요");
      local = Boolean(build.packages);
      button.textContent = local ? "실행 안내" : "▷ 실행";
      button.disabled = !build.ready && !local;
    }
    button.onclick = async () => {
      if (local) { location.hash = projectPath(project.id) + "/run"; return; }
      await action(button, $(".feedback"), "실행하는 중…", () => runProject(project, $(".feedback")));
      if (current()) await updateBuild();
    };
    await updateBuild();
  });
}
