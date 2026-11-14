import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { openUrl } from "@tauri-apps/plugin-opener";
import { createEditor } from "./editor";

type Note = {
  id: string;
  content: string;
  color: string;
  collapsed: boolean;
};

const SAVE_DELAY_MS = 300;

const win = getCurrentWebviewWindow();
const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const noteId = new URLSearchParams(location.search).get("id") ?? "";

// 브라우저 기본 단축키(새로 고침·인쇄·찾기 등)와 기본 우클릭 메뉴를 막는다.
window.addEventListener(
  "keydown",
  (e) => {
    const k = e.key.toLowerCase();
    const blocked =
      e.key === "F5" ||
      e.key === "F7" ||
      (e.ctrlKey && ["r", "p", "f", "g", "j", "u", "s", "o", "n", "t", "w"].includes(k)) ||
      (e.ctrlKey && e.shiftKey && ["i", "j", "c"].includes(k) && !import.meta.env.DEV);
    if (blocked) e.preventDefault();
  },
  true,
);
window.addEventListener("contextmenu", (e) => {
  if (!import.meta.env.DEV) e.preventDefault();
});

async function main() {
  const note = await invoke<Note | null>("get_note", { id: noteId });
  if (!note) {
    document.body.textContent = `노트를 찾을 수 없습니다: ${noteId}`;
    return;
  }
  document.documentElement.dataset.color = note.color;

  // 저장: 입력이 멈추고 300ms 뒤, 또는 포커스를 잃을 때 바로.
  let pending: string | null = null;
  let timer: number | undefined;
  const flush = async () => {
    clearTimeout(timer);
    if (pending === null) return;
    const content = pending;
    pending = null;
    await invoke("set_content", { id: noteId, content }).catch((e) => console.error("save failed", e));
  };

  const editor = createEditor($("editor"), note.content, {
    onChange: (md) => {
      pending = md;
      clearTimeout(timer);
      timer = window.setTimeout(flush, SAVE_DELAY_MS);
    },
    onBlur: flush,
    openLink: (href) => openUrl(href).catch((e) => console.error("open link failed", e)),
  });
  window.addEventListener("beforeunload", flush);

  // 접기: 헤더를 더블클릭하면 헤더만 남고, 헤더에 첫 줄이 제목처럼 보인다.
  const titleEl = $("title");
  const updateTitle = () => {
    let first = "";
    editor.state.doc.descendants((node) => {
      if (first) return false;
      if (node.isTextblock && node.textContent.trim()) first = node.textContent.trim();
      return !first;
    });
    titleEl.textContent = first || "(빈 노트)";
  };
  const applyCollapsed = (collapsed: boolean) => {
    document.documentElement.classList.toggle("collapsed", collapsed);
    if (collapsed) {
      updateTitle();
      $("palette").hidden = true;
    }
  };
  editor.on("update", () => {
    if (document.documentElement.classList.contains("collapsed")) updateTitle();
  });
  applyCollapsed(note.collapsed);
  $("bar").addEventListener("dblclick", (e) => {
    if ((e.target as HTMLElement).closest("button")) return;
    const collapsed = !document.documentElement.classList.contains("collapsed");
    applyCollapsed(collapsed);
    invoke("set_collapsed", { id: noteId, collapsed });
  });

  // 검색 결과로 불려 왔을 때 테두리를 깜빡여 어느 노트인지 알려 준다.
  win.listen("flash", () => {
    const el = $("note");
    el.classList.remove("flash");
    void el.offsetWidth; // 애니메이션을 처음부터 다시 시작
    el.classList.add("flash");
  });

  // 노트 어디든 누르면 다른 노트들 위로 올린다(드래그 시작 전에 처리되도록 capture 단계에서).
  document.addEventListener("pointerdown", () => invoke("raise_note", { id: noteId }), true);

  // 본문 빈 곳을 클릭하면 마지막 줄 끝에 커서를 둔다.
  $("body").addEventListener("mousedown", (e) => {
    if (e.target === $("body")) {
      e.preventDefault();
      editor.commands.focus("end");
    }
  });

  // 헤더 드래그로 이동(버튼 위는 제외), 오른쪽 아래 모서리 드래그로 크기 조절.
  // 시작할 때만 Rust에 알리고, 움직일 때마다 "옮겨/늘려" 신호만 보낸다. 실제 위치·크기는 Rust가 OS 커서 위치로 계산한다.
  // 신호는 한 번에 하나만 보내고 그사이 들어온 움직임은 하나로 합친다.
  const pointerDrag = (
    el: HTMLElement,
    accept: (e: PointerEvent) => boolean,
    begin: (e: PointerEvent) => Promise<unknown>,
    move: string,
    end: string,
  ) => {
    let active = false;
    let started: Promise<unknown> = Promise.resolve();
    let inflight: Promise<unknown> | null = null;
    let pending = false;
    const pump = () => {
      if (inflight || !pending) return;
      pending = false;
      inflight = started
        .then(() => invoke(move, { id: noteId }))
        .finally(() => {
          inflight = null;
          pump();
        });
    };
    el.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || !accept(e)) return;
      e.preventDefault();
      el.setPointerCapture(e.pointerId);
      active = true;
      started = begin(e);
    });
    el.addEventListener("pointermove", () => {
      if (!active) return;
      pending = true;
      pump();
    });
    const finish = async () => {
      if (!active) return;
      active = false;
      await started;
      await inflight;
      await invoke(move, { id: noteId }); // 놓은 자리로 마지막 한 번
      await invoke(end, { id: noteId });
    };
    el.addEventListener("pointerup", finish);
    el.addEventListener("lostpointercapture", finish);
  };

  pointerDrag(
    $("bar"),
    (e) => !(e.target as HTMLElement).closest("button"),
    (e) => {
      const dpr = window.devicePixelRatio;
      return invoke("drag_begin", {
        id: noteId,
        grabX: Math.round(e.clientX * dpr),
        grabY: Math.round(e.clientY * dpr),
      });
    },
    "drag_move",
    "drag_end",
  );
  pointerDrag($("grip"), () => true, () => invoke("resize_begin", { id: noteId }), "resize_move", "resize_end");

  $("new-btn").addEventListener("click", () => {
    flush();
    invoke("new_note", { near: noteId });
  });

  // 색상: 버튼을 누르면 6색 팔레트가 열리고, 고르면 바로 적용·저장된다.
  const palette = $("palette");
  const markCurrent = () =>
    palette.querySelectorAll<HTMLElement>(".swatch").forEach((s) => {
      s.classList.toggle("current", s.dataset.color === document.documentElement.dataset.color);
    });
  const closePalette = () => (palette.hidden = true);
  $("color-btn").addEventListener("click", (e) => {
    e.stopPropagation();
    markCurrent();
    palette.hidden = !palette.hidden;
  });
  palette.addEventListener("click", (e) => {
    const color = (e.target as HTMLElement).closest<HTMLElement>(".swatch")?.dataset.color;
    if (!color) return;
    document.documentElement.dataset.color = color;
    invoke("set_color", { id: noteId, color });
    closePalette();
  });
  document.addEventListener("pointerdown", (e) => {
    if (!palette.hidden && !(e.target as HTMLElement).closest("#palette, #color-btn")) closePalette();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") closePalette();
  });

  // 휴지통으로: 입력 중인 내용을 먼저 저장한 뒤 지운다(빈 노트는 바로 삭제).
  $("close-btn").addEventListener("click", async () => {
    await flush();
    await invoke("delete_note", { id: noteId });
  });
}

main();
