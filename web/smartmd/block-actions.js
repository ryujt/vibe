const blocks = ".mermaid, .jobflow-diagram, .layout-diagram, pre, img";
const expandIcon = `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor"
  stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d="M9 4H4v5m11-5h5v5M4 15v5h5m11-5v5h-5"/></svg>`;

export function copyButton(getText, label = "코드 복사") {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "smartmd-copy";
  button.title = label;
  button.setAttribute("aria-label", button.title);
  button.innerHTML = `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor"
    stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <rect x="8" y="8" width="13" height="13" rx="2"/><path d="M15 5V4a1 1 0 0 0-1-1H5a2 2 0 0 0-2 2v9a1 1 0 0 0 1 1h1"/></svg>
    <span role="status"></span>`;
  const status = button.querySelector("span");
  status.textContent = label;
  let timer;
  button.onclick = async () => {
    try {
      const code = getText();
      const native = window.webkit?.messageHandlers?.vibeCopyText;
      if (native) await native.postMessage(code);
      else await navigator.clipboard.writeText(code);
      button.dataset.copyState = "copied";
      status.textContent = "복사됨";
    } catch {
      button.dataset.copyState = "failed";
      status.textContent = "복사 실패";
    }
    clearTimeout(timer);
    timer = setTimeout(() => {
      delete button.dataset.copyState;
      status.textContent = label;
    }, 1800);
  };
  return button;
}

function openViewer(wrapper, content, label, code) {
  const dialog = document.createElement("dialog");
  dialog.className = "smartmd-fullscreen";
  dialog.setAttribute("aria-label", label + " 전체 화면");
  dialog.innerHTML = `<header><strong>${label}</strong>
    <button type="button" class="smartmd-close" title="전체 화면 닫기 (Esc)" autofocus>닫기 <kbd>Esc</kbd></button>
  </header><div class="smartmd-stage" tabindex="0"></div>`;
  // Reserve the original space and move the sanitized node so SVG IDs stay unique
  // and diagrams still rendering can finish in the viewer.
  const { width, height } = wrapper.getBoundingClientRect();
  wrapper.style.width = width + "px";
  wrapper.style.height = height + "px";
  const scrollLeft = content.scrollLeft;
  const parent = content.parentNode;
  const next = content.nextSibling;
  wrapper.append(dialog);
  dialog.querySelector(".smartmd-stage").append(content);
  const close = dialog.querySelector(".smartmd-close");
  if (code !== undefined) close.before(copyButton(() => code));
  close.onclick = () => dialog.close();
  dialog.onclose = () => {
    parent.insertBefore(content, next);
    dialog.remove();
    wrapper.removeAttribute("style");
    content.scrollLeft = scrollLeft;
  };
  dialog.showModal();
}

export function enableBlockActions(fragment, sources) {
  const canExpand = Boolean(window.HTMLDialogElement?.prototype.showModal);
  for (const content of fragment.querySelectorAll(blocks)) {
    // Mermaid contains a fallback pre until the SVG is ready.
    if (content.parentElement?.closest(blocks)) continue;
    const image = content.matches("img");
    const code = sources.get(content.dataset.vibeCode) ?? (content.matches("pre") ? content.textContent : undefined);
    content.removeAttribute("data-vibe-code");
    if (!canExpand && code === undefined) continue;
    const label = image ? "이미지" : content.matches("pre") ? "코드 블록" : "다이어그램";
    const wrapper = document.createElement(image ? "span" : "div");
    wrapper.className = "smartmd-block";
    // Keep the control outside linked images so opening the viewer never follows the link.
    const host = content.closest("a") || content;
    host.before(wrapper);
    wrapper.append(host);
    if (code !== undefined) wrapper.append(copyButton(() => code));
    if (canExpand) {
      const button = document.createElement("button");
      button.className = "smartmd-expand";
      button.type = "button";
      button.title = label + " 전체 화면 보기";
      button.setAttribute("aria-label", button.title);
      button.setAttribute("aria-haspopup", "dialog");
      button.innerHTML = expandIcon;
      button.onclick = () => openViewer(wrapper, content, label, code);
      wrapper.append(button);
    }
  }
}
