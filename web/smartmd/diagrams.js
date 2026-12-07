import { prepareSvgLabels } from "./mdview/mermaid-label.js";

let ready;
function diagramFrame() {
  if (ready) return ready;
  ready = new Promise((resolve, reject) => {
    const frame = document.createElement("iframe");
    frame.className = "diagram-render-frame";
    frame.title = "다이어그램 렌더러";
    frame.tabIndex = -1;
    frame.setAttribute("aria-hidden", "true");
    frame.setAttribute("sandbox", "allow-scripts");
    const timeout = setTimeout(() => {
      window.removeEventListener("message", loaded);
      frame.remove();
      ready = undefined;
      reject(new Error("다이어그램 렌더러를 열 수 없습니다."));
    }, 15000);
    function loaded(event) {
      if (event.source !== frame.contentWindow || event.origin !== "null" || event.data !== "vibe-diagram-ready") return;
      window.removeEventListener("message", loaded);
      clearTimeout(timeout);
      resolve(frame);
    }
    window.addEventListener("message", loaded);
    frame.src = "/smartmd/diagram-frame.html";
    document.body.append(frame);
  });
  return ready;
}

export async function diagramSvg(code) {
  if (code.length > 50000) throw new Error("다이어그램 크기가 너무 큽니다.");
  const frame = await diagramFrame();
  const labels = prepareSvgLabels(code);
  return new Promise((resolve, reject) => {
    const { port1, port2 } = new MessageChannel();
    const timer = setTimeout(() => { port1.close(); reject(new Error("렌더링 시간 초과")); }, 20000);
    port1.onmessage = ({ data }) => {
      clearTimeout(timer);
      port1.close();
      if (typeof data?.svg === "string" && data.svg.length < 5000000) resolve(labels.restore(data.svg));
      else reject(new Error("다이어그램 문법을 확인해 주세요."));
    };
    frame.contentWindow.postMessage(labels.code, "*", [port2]);
  });
}
