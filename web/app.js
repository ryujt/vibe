import { setup, projects } from "./projects.js";
import { workspace } from "./workspace.js";
import { api, esc, link, projectPath, show, errorText } from "./ui.js";

let navigation = 0;
let agentList;
let visibleHash;
let lastWorkspace;
let viewLifetime;
async function render() {
  viewLifetime?.abort();
  viewLifetime = new AbortController();
  const signal = viewLifetime.signal;
  const sequence = ++navigation;
  const hash = location.hash;
  if (visibleHash !== hash) {
    document.querySelector("#app").innerHTML = '<p class="place" role="status">작업 공간을 여는 중…</p>';
    visibleHash = hash;
  }
  const current = () => sequence === navigation && location.hash === hash;
  const replace = path => {
    if (!current()) return;
    history.replaceState(null, "", "#" + path);
    render();
  };
  try {
    const parts = hash.slice(1).split("/").filter(Boolean).map(decodeURIComponent);
    if (!agentList || parts[0] === "setup") agentList = api("/agents");
    const agents = await agentList;
    if (!current()) return;
    const agent = agents.find(item => item.selected && item.installed && item.ready);
    if (!parts.length) return replace(agent ? "/projects" : "/setup");
    if (parts[0] === "setup") return await setup(agents, current, () => { agentList = null; }, lastWorkspace);
    if (!agent) return replace("/setup");
    if (parts[0] !== "projects") throw new Error("화면을 찾을 수 없습니다.");
    if (!parts[1] || ["create", "connect"].includes(parts[1])) {
      lastWorkspace = null;
      return await projects(agent, parts[1], current);
    }
    const base = projectPath(parts[1]);
    const [allProjects, chatState] = await Promise.all([api("/projects"), api(base + "/chats").catch(error => {
      if (error.status === 409) return { inaccessible: true, error };
      throw error;
    })]);
    if (!current()) return;
    const project = allProjects.find(item => item.id === parts[1]);
    if (!project) throw new Error("프로젝트를 찾을 수 없습니다.");
    if (chatState.inaccessible) return await projects(agent, "reconnect", current, project, chatState.error.message);
    const chats = chatState || [];
    if (!parts[2] && chats.length) return replace(base + "/chats/" + encodeURIComponent(chats[0].id));
    lastWorkspace = hash.slice(1);
    return await workspace({ agent, project, base, chats, section: parts[2], id: parts[3], current, signal });
  } catch (error) {
    if (!current()) return;
    agentList = null;
    show("projects", "작업 공간", `<div class="card stack"><h2>화면을 열 수 없어요</h2><p class="error" role="alert">${esc(errorText(error))}</p><div class="row"><button id="retry">다시 확인</button>${link("프로젝트 목록", "/projects")}${link("설정", "/setup")}</div></div>`);
    document.querySelector("#retry")?.addEventListener("click", render);
  }
}
window.addEventListener("hashchange", render);
window.addEventListener("vibe-refresh", render);
render();
