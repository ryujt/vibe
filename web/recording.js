// Record only after a click. The draft holds the file, while the current
// view owns its playback URL and any live microphone tracks.
const maxBytes = 5 * 1024 * 1024;
const maxDuration = 5 * 60 * 1000;
const formats = { "audio/mp4": "m4a", "audio/webm": "webm", "audio/ogg": "ogg" };

const time = ms => [Math.floor(ms / 60000), Math.floor(ms / 1000) % 60]
  .map(value => String(value).padStart(2, "0")).join(":");

export const micButton = disabled => `<button type="button" id="mic-button" title="녹음 시작" aria-label="녹음 시작" aria-pressed="false" ${disabled ? "disabled" : ""}>
  <svg aria-hidden="true" width="21" height="21" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="1.8">
    <rect x="9" y="2" width="6" height="13" rx="3"/><path d="M5 10v2a7 7 0 0 0 14 0v-2M12 19v3M9 22h6"/>
  </svg>
  <span aria-hidden="true"></span>
</button>`;

export const recordingPanel = `<div class="recording" hidden>
  <div class="recording-info">
    <span class="recording-label" role="status"></span><span class="recording-time"></span>
  </div>
  <button type="button" data-cancel-recording>녹음 취소</button>
  <audio controls preload="metadata" aria-label="녹음 미리 듣기" hidden></audio>
  <button type="button" data-remove-recording title="녹음 삭제" aria-label="녹음 삭제" hidden>×</button>
</div>`;

function encode(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result.split(",")[1]);
    reader.onerror = reader.onabort = reject;
    reader.readAsDataURL(file);
  });
}

function instructions(error) {
  if (["NotAllowedError", "SecurityError"].includes(error?.name)) {
    return "마이크 권한을 확인해 주세요. 시스템 설정이나 브라우저에서 마이크를 허용한 뒤 다시 시도하세요.";
  }
  if (error?.name === "NotFoundError") return "연결된 마이크를 찾을 수 없어요.";
  if (error?.name === "NotReadableError") return "마이크를 사용할 수 없어요. 다른 앱에서 사용 중인지 확인해 주세요.";
  return "녹음하지 못했어요. 마이크를 확인하고 다시 시도해 주세요.";
}

export function bindRecording(form, signal, { saved, onChange, onStatus, onBusy, beforeStart }) {
  const button = form.querySelector("#mic-button");
  const panel = form.querySelector(".recording");
  const label = panel.querySelector(".recording-label");
  const timer = panel.querySelector(".recording-time");
  const player = panel.querySelector("audio");
  const remove = panel.querySelector("[data-remove-recording]");
  const cancel = panel.querySelector("[data-cancel-recording]");
  let current = saved, active, url;

  function resetPlayer() {
    if (!url) return;
    player.pause();
    player.removeAttribute("src");
    player.load();
    URL.revokeObjectURL(url);
    url = null;
  }
  function draw() {
    const recording = active?.recorder?.state === "recording" && !active.stopping;
    const title = current ? "기존 녹음을 삭제한 뒤 다시 녹음하세요." :
      recording ? "녹음 종료" : active ? "녹음 취소" : "녹음 시작";
    button.title = title;
    button.setAttribute("aria-label", title);
    button.setAttribute("aria-pressed", String(Boolean(recording)));
    button.disabled = Boolean(current || active?.stopping);
    panel.hidden = !current && !active;
    panel.classList.toggle("capturing", Boolean(recording));
    player.hidden = remove.hidden = !current;
    cancel.hidden = !active;
    label.textContent = current ? current.file.name : recording ? "녹음 중" :
      active?.stopping ? "파일 준비 중…" : active ? "마이크 연결 중…" : "";
    timer.textContent = current ? time(current.durationMs) : recording ? "00:00" : "";
    form.elements.input.required = !current;
    if (current && !url) {
      url = URL.createObjectURL(current.file);
      player.src = url;
    }
  }
  function release(session) {
    clearInterval(session.tick);
    clearTimeout(session.limit);
    for (const track of session.stream?.getTracks() || []) track.stop();
  }
  function end(session, message = "", failed = false) {
    if (active !== session) return;
    active = null;
    clearTimeout(session.timeout);
    if (session.recorder?.state === "recording") {
      try { session.recorder.stop(); } catch { /* tracks are released below */ }
    }
    release(session);
    if (signal.aborted) return;
    onBusy(false);
    draw();
    onStatus(message, failed);
  }
  function stop(session, reason = "") {
    if (session !== active || session.stopping) return;
    session.stopping = true;
    session.durationMs = Math.max(1, Math.round(performance.now() - session.start));
    session.reason = reason;
    // Final dataavailable precedes stop. Do not submit a partial recording.
    try {
      if (session.recorder.state !== "inactive") session.recorder.stop();
      release(session);
      draw();
      session.timeout = setTimeout(() => end(session, "녹음을 마무리하지 못했어요. 다시 시도해 주세요.", true), 10000);
    } catch (error) { end(session, instructions(error), true); }
  }
  async function start() {
    beforeStart();
    if (!navigator.mediaDevices?.getUserMedia || !window.MediaRecorder) {
      onStatus("이 환경에서는 녹음을 지원하지 않아요. Vibe 앱이나 마이크를 지원하는 브라우저에서 열어 주세요.", true);
      return;
    }
    const session = {};
    active = session;
    onBusy(true);
    onStatus("");
    draw();
    try {
      session.stream = await navigator.mediaDevices.getUserMedia({ audio: true, video: false });
      // The permission prompt can outlive this view or a cancelled attempt.
      if (session !== active || signal.aborted) return release(session);
      const mimeType = ["audio/mp4;codecs=mp4a.40.2", "audio/mp4", "audio/webm;codecs=opus", "audio/ogg;codecs=opus"]
        .find(type => MediaRecorder.isTypeSupported?.(type));
      const recorder = new MediaRecorder(session.stream, { ...(mimeType && { mimeType }), audioBitsPerSecond: 48000 });
      session.recorder = recorder;
      const chunks = [];
      let total = 0;
      recorder.ondataavailable = ({ data }) => {
        if (session !== active || !data.size) return;
        total += data.size;
        if (total > maxBytes) return end(session, "녹음 파일이 5 MiB를 넘었어요. 짧게 다시 녹음해 주세요.", true);
        chunks.push(data);
        if (total >= maxBytes - 128 * 1024) stop(session, "용량 한도에 가까워 녹음을 마쳤어요.");
      };
      recorder.onerror = event => end(session, instructions(event.error), true);
      recorder.onstop = async () => {
        if (session !== active) return;
        if (!session.stopping) stop(session, "마이크 연결이 종료되어 녹음을 마쳤어요.");
        const type = (chunks[0]?.type || recorder.mimeType || "").split(";")[0].trim().toLowerCase();
        if (!total || !formats[type]) return end(session, "녹음 파일을 만들 수 없어요. 다시 녹음해 주세요.", true);
        try {
          const file = new File(chunks, "녹음." + formats[type], { type });
          const data = await encode(file);
          if (session !== active || signal.aborted) return;
          current = { file, data, mimeType: type, durationMs: Math.min(session.durationMs, maxDuration) };
          onChange(current);
          end(session, session.reason);
        } catch { end(session, "녹음 파일을 첨부하지 못했어요. 다시 시도해 주세요.", true); }
      };
      session.start = performance.now();
      recorder.start(1000);
      draw();
      session.tick = setInterval(() => { timer.textContent = time(performance.now() - session.start); }, 250);
      session.limit = setTimeout(() => stop(session, "5분이 되어 녹음을 마쳤어요."), maxDuration);
      for (const track of session.stream.getAudioTracks()) {
        track.onended = () => stop(session, "마이크 연결이 종료되어 녹음을 마쳤어요.");
      }
    } catch (error) { end(session, instructions(error), true); }
  }
  const discard = () => { if (active) end(active, "녹음을 취소했어요."); };
  player.addEventListener("durationchange", () => {
    if (current && Number.isFinite(player.duration)) timer.textContent = time(player.duration * 1000);
  }, { signal });
  button.addEventListener("click", () => {
    if (active?.recorder) stop(active);
    else if (active) discard();
    else if (!current) start();
  }, { signal });
  cancel.addEventListener("click", discard, { signal });
  remove.addEventListener("click", () => {
    resetPlayer();
    current = null;
    onChange(null);
    onStatus("");
    draw();
    button.focus();
  }, { signal });
  document.addEventListener("keydown", event => {
    if (event.key === "Escape" && !event.isComposing) discard();
  }, { signal });
  window.addEventListener("pagehide", () => { discard(); player.pause(); }, { signal });
  signal.addEventListener("abort", () => { discard(); resetPlayer(); }, { once: true });
  draw();
}
