// README 데모 녹화용: 노트·검색 iframe 안에서 Tauri 백엔드를 흉내 낸다.
// Playwright가 모든 프레임에 init script로 넣는다. 실제 처리는 부모 페이지(stage.js)의 window.stage가 맡는다.
(() => {
  if (window === window.top) return;
  const stage = { invoke: (...a) => window.parent.stage.invoke(...a), pointer: (...a) => window.parent.stage.pointer(...a) };
  const params = new URLSearchParams(location.search);
  const isSearch = location.pathname.endsWith("/search.html");
  const id = params.get("id") ?? "";
  const label = isSearch ? "search" : `note-${id}`;

  const callbacks = new Map();
  const listeners = new Map(); // event -> [callback id]
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_e, cbId) => callbacks.delete(cbId) };
  window.__TAURI_INTERNALS__ = {
    metadata: {
      currentWindow: { label },
      currentWebview: { windowLabel: label, label },
    },
    transformCallback(cb, once = false) {
      const cbId = crypto.getRandomValues(new Uint32Array(1))[0];
      callbacks.set(cbId, (data) => {
        if (once) callbacks.delete(cbId);
        return cb && cb(data);
      });
      return cbId;
    },
    unregisterCallback: (cbId) => callbacks.delete(cbId),
    convertFileSrc: (p) => p,
    async invoke(cmd, args = {}) {
      if (cmd === "plugin:event|listen") {
        if (!listeners.has(args.event)) listeners.set(args.event, []);
        listeners.get(args.event).push(args.handler);
        return args.handler;
      }
      if (cmd.startsWith("plugin:")) return null;
      return stage.invoke(label, cmd, args);
    },
  };
  // 부모가 이 창에 이벤트를 보낼 때 쓴다(검색 결과로 노트 깜빡이기 등).
  window.__demoEmit = (event, payload) => {
    for (const cbId of listeners.get(event) ?? []) callbacks.get(cbId)?.({ event, id: 0, payload });
  };

  // 가짜 커서가 iframe 위에서도 따라오도록 포인터 위치를 부모에 알린다.
  for (const type of ["pointermove", "pointerdown", "pointerup"]) {
    window.addEventListener(type, (e) => stage.pointer(window.frameElement, type, e.clientX, e.clientY), true);
  }

  // 데모 영상은 영어로: 화면에 보이는 한국어 문구만 바꾼다(앱 코드는 그대로).
  // 편집기(ProseMirror) DOM은 건드리지 않는다: 직접 고치면 ProseMirror가 되돌리면서 무한 루프가 생긴다.
  // 편집기 placeholder는 CSS로, 나머지는 편집기 밖의 고정 요소만 바꾼다.
  document.addEventListener("DOMContentLoaded", () => {
    const style = document.createElement("style");
    style.textContent =
      '.ProseMirror p.is-editor-empty:first-child::before { content: "Jot something down, or type [ ] for a to-do" !important; }';
    document.head.append(style);

    if (isSearch) {
      document.getElementById("q").placeholder = "Search notes";
      document.getElementById("empty").textContent = "No matches";
      document.querySelector("footer").textContent = "↑↓ Move · Enter Open · Esc Close";
      return;
    }
    const title = document.getElementById("title");
    new MutationObserver(() => {
      if (title.textContent === "(빈 노트)") title.textContent = "(empty note)";
    }).observe(title, { childList: true, characterData: true, subtree: true });
  });
})();
