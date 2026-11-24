import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

type Hit = { id: string; color: string; title: string; snippet: string };

const input = document.getElementById("q") as HTMLInputElement;
const list = document.getElementById("results") as HTMLUListElement;
const empty = document.getElementById("empty") as HTMLElement;

let hits: Hit[] = [];
let selected = 0;
let seq = 0; // 늦게 도착한 이전 검색 결과를 버리기 위한 번호

/** 검색어 부분을 <mark>로 감싼다. 내용은 textContent로만 넣어 HTML로 해석되지 않게 한다. */
function highlight(el: HTMLElement, text: string, query: string) {
  const q = query.trim().toLowerCase();
  const i = q ? text.toLowerCase().indexOf(q) : -1;
  if (i < 0) {
    el.textContent = text;
    return;
  }
  const mark = document.createElement("mark");
  mark.textContent = text.slice(i, i + q.length);
  el.append(text.slice(0, i), mark, text.slice(i + q.length));
}

function render(query: string) {
  list.replaceChildren(
    ...hits.map((h, i) => {
      const li = document.createElement("li");
      li.setAttribute("role", "option");
      li.dataset.index = String(i);
      li.classList.toggle("selected", i === selected);
      const dot = document.createElement("span");
      dot.className = "dot theme-dot";
      dot.dataset.color = h.color;
      const text = document.createElement("div");
      text.className = "text";
      const title = document.createElement("div");
      title.className = "title";
      highlight(title, h.title, query);
      text.append(title);
      if (h.snippet) {
        const snip = document.createElement("div");
        snip.className = "snippet";
        highlight(snip, h.snippet, query);
        text.append(snip);
      }
      li.append(dot, text);
      return li;
    }),
  );
  empty.hidden = hits.length > 0;
  list.querySelector(".selected")?.scrollIntoView({ block: "nearest" });
}

async function search() {
  const query = input.value;
  const my = ++seq;
  const result = await invoke<Hit[]>("search_notes", { query });
  if (my !== seq) return;
  hits = result;
  selected = 0;
  render(query);
}

function open(i: number) {
  const hit = hits[i];
  if (hit) invoke("focus_note", { id: hit.id });
}

input.addEventListener("input", search);
input.addEventListener("keydown", (e) => {
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    if (!hits.length) return;
    selected = (selected + (e.key === "ArrowDown" ? 1 : hits.length - 1)) % hits.length;
    render(input.value);
  } else if (e.key === "Enter") {
    e.preventDefault();
    open(selected);
  } else if (e.key === "Escape") {
    invoke("hide_search");
  }
});
list.addEventListener("click", (e) => {
  const li = (e.target as HTMLElement).closest<HTMLElement>("li");
  if (li) open(Number(li.dataset.index));
});

// 브라우저 기본 단축키·우클릭 메뉴 차단 (노트 창과 같은 규칙)
window.addEventListener(
  "keydown",
  (e) => {
    const k = e.key.toLowerCase();
    if (e.key === "F5" || (e.ctrlKey && ["r", "p", "f", "g", "j", "u", "s", "o", "n", "t", "w"].includes(k))) {
      e.preventDefault();
    }
  },
  true,
);
window.addEventListener("contextmenu", (e) => {
  if (!import.meta.env.DEV) e.preventDefault();
});

// 트레이에서 열 때마다 검색어를 비우고 목록을 새로 고친다.
getCurrentWebviewWindow().listen("search-open", () => {
  input.value = "";
  input.focus();
  search();
});

input.focus();
search();
