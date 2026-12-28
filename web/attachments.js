const fileLimit = 64 * 1024;
const totalLimit = 192 * 1024;
const countLimit = 64;
const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true });
const byteLength = text => encoder.encode(text).length;
const buildDirectory = /^(?:node_modules|dist|build|target|coverage|vendor|__pycache__|venv|out)$/i;
const sensitiveName = /^(?:id_rsa|id_dsa|id_ecdsa|id_ed25519|credentials?|secrets?|tokens?|passwords?|client_secret)(?:[._-]|$)/i;
const sensitiveFile = /\.(?:pem|key|p8|p12|pfx|ppk|keystore|jks|kdbx|log)$/i;

function skipReason(path, file, folder) {
  const parts = path.split("/");
  if (byteLength(path) > 512 || /[\\\x00-\x1f\x7f-\x9f]/.test(path) || /^[a-z]:\//i.test(path) ||
      parts.some(part => !part) || (folder && parts.length < 2)) return "잘못된 경로 또는 512바이트 초과";
  if (parts.some(part => part.startsWith(".") || sensitiveName.test(part)) || sensitiveFile.test(path)) return "숨김·민감 파일";
  if (parts.slice(0, -1).some(part => buildDirectory.test(part))) return "빌드·의존성 폴더";
  if (!file.size) return "빈 파일";
  if (file.size > fileLimit) return "파일당 64 KiB 초과";
  if (/^(?:image\/(?!svg\+xml)|audio\/|video\/|font\/|application\/pdf)/i.test(file.type) ||
      /\.(?:pdf|png|jpe?g|gif|webp|ico|zip|docx?|xlsx?|pptx?)$/i.test(path)) return "바이너리 파일";
}

async function readSelection(files, folder, current, onChange, onStatus, signal) {
  const next = [...current];
  const paths = new Set(current.map(item => item.path));
  let total = current.reduce((sum, item) => sum + byteLength(item.content), 0);
  const skipped = new Map();
  function skip(reason, count = 1) {
    skipped.set(reason, (skipped.get(reason) || 0) + count);
  }
  for (let i = 0; i < files.length; i++) {
    if (signal?.aborted) return;
    if (next.length >= countLimit || total >= totalLimit) {
      skip(next.length >= countLimit ? "최대 64개 초과" : "합계 192 KiB 초과", files.length - i);
      break;
    }
    const file = files[i];
    const path = (folder ? file.webkitRelativePath || "" : file.name).normalize();
    const reason = skipReason(path, file, folder);
    if (reason) { skip(reason); continue; }
    if (paths.has(path)) { skip("같은 경로"); continue; }
    if (total + file.size > totalLimit) { skip("합계 192 KiB 초과"); continue; }
    let bytes, content;
    try { bytes = await file.arrayBuffer(); }
    catch { skip("읽기 실패"); continue; }
    if (signal?.aborted) return;
    try { content = decoder.decode(bytes); }
    catch { skip("UTF-8이 아닌 파일"); continue; }
    if (/[\x00-\x08\x0b\x0e-\x1f\x7f]/.test(content)) { skip("바이너리 파일"); continue; }
    if (/^-----BEGIN [A-Z ]*PRIVATE KEY-----/m.test(content)) { skip("숨김·민감 파일"); continue; }
    if (!content.trim()) { skip("빈 파일"); continue; }
    paths.add(path);
    total += byteLength(content);
    next.push({ path, content });
  }
  if (signal?.aborted) return;
  const added = next.length - current.length;
  if (added) onChange(next);
  if (signal?.aborted) return;
  const summary = added ? `파일 ${added}개를 첨부했어요.` : "첨부할 수 있는 UTF-8 텍스트 파일이 없어요.";
  const reasons = [...skipped].map(([reason, n]) => `${reason} ${n}개`).join(", ");
  onStatus(reasons ? `${summary} 제외한 항목은 ${reasons}입니다.` : summary, !added);
}

export function pickAttachments(kind, current, onChange, onStatus, signal, onReading) {
  if (signal?.aborted) return;
  const input = document.createElement("input");
  input.type = "file";
  input.hidden = true;
  input.multiple = true;
  input.dataset.attachmentPicker = kind;
  const folder = kind === "folder";
  if (folder) {
    if (!("webkitdirectory" in input)) {
      onStatus("이 브라우저에서는 폴더를 선택할 수 없어요. 파일을 직접 추가해 주세요.", true);
      return;
    }
    input.setAttribute("webkitdirectory", "");
  }
  function closePicker() {
    signal?.removeEventListener("abort", closePicker);
    input.remove();
  }
  signal?.addEventListener("abort", closePicker, { once: true });
  input.oncancel = () => {
    closePicker();
    if (!signal?.aborted) onStatus("첨부를 취소했어요.");
  };
  input.onchange = async () => {
    const files = input.files;
    closePicker();
    if (signal?.aborted) return;
    onReading?.(true);
    try {
      onStatus("첨부할 파일을 읽고 있어요.");
      await readSelection(files, folder, current, onChange, onStatus, signal);
    } finally {
      if (!signal?.aborted) onReading?.(false);
    }
  };
  document.body.append(input);
  try { input.click(); }
  catch {
    closePicker();
    if (!signal?.aborted) onStatus("파일 선택 창을 열 수 없어요. 다시 시도해 주세요.", true);
  }
}
