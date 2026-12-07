export const esc = value => String(value ?? "").replace(/[&<>"']/g, ch => ({
  "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;",
})[ch]);
export const projectPath = id => "/projects/" + encodeURIComponent(id);
export const link = (label, path, style = "button") =>
  `<a class="${style}" href="#${esc(path)}">${esc(label)}</a>`;
export const refresh = () => window.dispatchEvent(new Event("vibe-refresh"));
export const errorText = error => error.message || "요청을 완료할 수 없어요.";
export const $ = selector => document.querySelector(selector);

export async function api(path, options = {}) {
  const { method = "GET", data, signal } = options;
  const init = { method, signal, cache: "no-store" };
  if (data !== undefined) {
    init.headers = { "Content-Type": "application/json" };
    init.body = JSON.stringify(data);
  }
  const response = await fetch("/api" + path, init);
  const body = await response.text();
  let result;
  if (body) {
    try { result = JSON.parse(body); }
    catch { throw new Error("서버 응답을 읽지 못했어요. 프로그램을 다시 열어 주세요."); }
  }
  if (!response.ok) {
    const error = new Error(result?.error || `요청 실패 (${response.status})`);
    error.status = response.status;
    throw error;
  }
  return result;
}
export const post = (path, data = {}, signal) => api(path, { method: "POST", data, signal });
export function mount(page, title, html) {
  document.title = title + " · vibe";
  document.body.dataset.page = page;
  $("#app").innerHTML = html;
}
export function show(page, title, content, header = "") {
  mount(page, title, `<header class="bar"><span class="brand">vibe</span>${header || `<span class="mute">${esc(title)}</span>`}</header><main class="place">${content}</main>`);
}
export function status(element, message, failed = false) {
  element.textContent = message;
  element.classList.toggle("error", failed);
}
export function action(button, feedback, waiting, callback) {
  button.disabled = true;
  status(feedback, waiting);
  return Promise.resolve().then(callback).catch(error => status(feedback, errorText(error), true))
    .finally(() => { button.disabled = false; });
}
const previews = new Map();
export async function runProject(project, feedback) {
  let saved = previews.get(project.id);
  let preview = saved?.window;
  const nativePreview = window.webkit?.messageHandlers?.vibeOpenPreview;
  const fresh = !nativePreview && (!preview || preview.closed);
  if (fresh) {
    preview = window.open("about:blank", "_blank");
    if (preview) {
      preview.opener = null;
      saved = { window: preview, url: "" };
      previews.set(project.id, saved);
    }
  }
  let result;
  try {
    result = await post(projectPath(project.id) + "/run");
  } catch (error) {
    if (fresh) preview?.close();
    throw error;
  }
  const url = new URL(result.url, location.origin);
  if (!["http:", "https:"].includes(url.protocol)) throw new Error("실행 주소가 올바르지 않아요.");
  const launch = document.createElement("a");
  launch.href = url.href;
  launch.target = "_blank";
  launch.rel = "noopener noreferrer";
  launch.className = "button";
  launch.textContent = "실행 화면 열기";
  status(feedback, project.name + " 실행 중 ");
  feedback.append(launch);
  if (nativePreview) {
    await nativePreview.postMessage(url.href);
    return;
  }
  if (preview && !preview.closed) {
    try {
      if (saved.url !== url.href) {
        preview.location = url.href;
        saved.url = url.href;
      }
      preview.focus();
    } catch {
      // The explicit launch link stays available if browser policy prevents navigation.
    }
  }
}
