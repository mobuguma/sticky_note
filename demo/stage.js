// README 데모 녹화용 무대: 가짜 바탕화면 위에 진짜 노트 UI(index.html)를 iframe으로 띄우고,
// Rust 백엔드(lib.rs·store.rs·note_windows.rs)가 하던 일을 아주 단순하게 흉내 낸다.
// 노트 내용은 전부 영어 더미 데이터다.

const COLLAPSED_HEIGHT = 48; // note_windows.rs COLLAPSED_HEIGHT (테이프 여백 20 + 상단 바 28)
const CASCADE = 24;

const desktop = document.getElementById("desktop");
const searchFrame = document.getElementById("search");
const cursor = document.getElementById("cursor");
const pulse = document.getElementById("pulse");
const caption = document.getElementById("caption");
const tray = document.getElementById("tray");

let z = 10;
let lastColor = "yellow";
let seq = 0;
const notes = new Map();
const pointer = { x: -100, y: -100 };
const drag = { id: null, gx: 0, gy: 0 };

const dummy = [
  {
    color: "yellow",
    x: 300, y: 72, width: 250, height: 222,
    content: "# Groceries\n\n- [x] Oat milk\n- [ ] Eggs\n- [ ] Sourdough bread\n- [ ] Coffee beans",
  },
  {
    color: "blue",
    x: 592, y: 100, width: 272, height: 196,
    content:
      "# This week\n\n- [ ] Ship v0.2 release notes\n- [x] Book conference flights\n- [ ] Review Sam's pull request\n\n**Friday:** team lunch at noon",
  },
  {
    color: "green",
    x: 336, y: 340, width: 232, height: 150, collapsed: true,
    content: "# Reading list\n\n- The Left Hand of Darkness\n- A Philosophy of Software Design",
  },
];

function frameOf(id) {
  return notes.get(id)?.frame;
}

function place(n) {
  const f = n.frame;
  f.style.left = `${n.x}px`;
  f.style.top = `${n.y}px`;
  f.style.width = `${n.width}px`;
  f.style.height = `${n.collapsed ? COLLAPSED_HEIGHT : n.height}px`;
}

function addNote(data) {
  const id = `demo${++seq}`;
  const frame = document.createElement("iframe");
  frame.dataset.id = id;
  // 테이프 각도는 만들 때 -12~+12도에서 정한다(store.rs random_tape_angle)
  const tapeAngle = Math.round((Math.random() * 24 - 12) * 100) / 100;
  const n = { id, collapsed: false, updated: Date.now() + seq, tapeAngle, ...data, frame };
  notes.set(id, n);
  frame.style.zIndex = String(++z);
  frame.src = `/index.html?id=${id}`;
  place(n);
  desktop.insertBefore(frame, searchFrame);
  return n;
}

function raise(id) {
  const f = frameOf(id);
  if (f) f.style.zIndex = String(++z);
}

function newNote(near) {
  const base = near && notes.get(near);
  const n = addNote(
    base
      ? { color: lastColor, x: base.x + CASCADE, y: base.y + CASCADE, width: base.width, height: base.height, content: "" }
      : { color: lastColor, x: 112, y: 318, width: 212, height: 170, content: "" },
  );
  return n.id;
}

// store.rs plain_lines·note_title·search를 단순하게 옮긴 것
const plain = (line) =>
  line
    .replace(/^#+\s*/, "")
    .replace(/^- \[[ xX]\]\s*/, "")
    .replace(/^[-*]\s+/, "")
    .replace(/\*\*|\*/g, "")
    .trim();

function search(query) {
  const q = query.trim().toLowerCase();
  return [...notes.values()]
    .sort((a, b) => b.updated - a.updated)
    .flatMap((n) => {
      const lines = n.content.split("\n").map(plain).filter(Boolean);
      const title = lines[0] ?? "(empty note)";
      if (!q) return [{ id: n.id, color: n.color, title, snippet: "" }];
      const text = lines.join(" / ");
      const at = text.toLowerCase().indexOf(q);
      if (at < 0) return [];
      const start = Math.max(0, at - 15);
      const end = Math.min(text.length, at + q.length + 25);
      const snippet = (start > 0 ? "…" : "") + text.slice(start, end) + (end < text.length ? "…" : "");
      return [{ id: n.id, color: n.color, title, snippet }];
    });
}

function idOf(label) {
  return label.startsWith("note-") ? label.slice(5) : null;
}

window.stage = {
  async invoke(label, cmd, a) {
    const n = notes.get(a.id ?? idOf(label));
    switch (cmd) {
      case "get_note":
        return n ? { id: n.id, content: n.content, color: n.color, collapsed: n.collapsed, tapeAngle: n.tapeAngle } : null;
      case "set_content":
        n.content = a.content;
        n.updated = Date.now();
        return null;
      case "set_color":
        n.color = a.color;
        lastColor = a.color;
        return true;
      case "set_collapsed":
        n.collapsed = a.collapsed;
        place(n);
        return null;
      case "raise_note":
        raise(n.id);
        return null;
      case "drag_begin":
        drag.id = n.id;
        drag.gx = a.grabX / devicePixelRatio;
        drag.gy = a.grabY / devicePixelRatio;
        return null;
      case "drag_move":
        if (drag.id === n.id) {
          n.x = Math.round(pointer.x - drag.gx);
          n.y = Math.round(pointer.y - drag.gy);
          place(n);
        }
        return null;
      case "drag_end":
        drag.id = null;
        return null;
      case "new_note":
        return newNote(a.near);
      case "delete_note":
        n.frame.remove();
        notes.delete(n.id);
        return null;
      case "search_notes":
        return search(a.query);
      case "hide_search":
        searchFrame.style.display = "none";
        return null;
      case "focus_note":
        searchFrame.style.display = "none";
        raise(a.id);
        frameOf(a.id)?.contentWindow.__demoEmit("flash");
        return null;
      default:
        return null;
    }
  },
  pointer(frame, type, cx, cy) {
    movePointer(frame.offsetLeft + cx, frame.offsetTop + cy, type);
  },
  // 녹화 스크립트(record.py)가 부른다
  caption(text) {
    if (!text) return caption.classList.remove("show");
    caption.textContent = text;
    caption.classList.add("show");
  },
  showSearch() {
    searchFrame.style.display = "block";
    searchFrame.contentWindow.__demoEmit("search-open");
  },
  noteIds: () => [...notes.keys()],
};

function movePointer(x, y, type) {
  pointer.x = x;
  pointer.y = y;
  cursor.style.transform = `translate(${x - 2}px, ${y - 2}px)`;
  const r = tray.getBoundingClientRect();
  tray.classList.toggle("hover", x >= r.left && x <= r.right && y >= r.top && y <= r.bottom);
  if (type === "pointerdown") {
    pulse.style.left = `${x}px`;
    pulse.style.top = `${y}px`;
    pulse.classList.remove("go");
    void pulse.offsetWidth;
    pulse.classList.add("go");
  }
}

for (const type of ["pointermove", "pointerdown", "pointerup"]) {
  document.addEventListener(type, (e) => movePointer(e.clientX, e.clientY, type), true);
}

// 트레이 아이콘 왼쪽 클릭 = 새 노트 (lib.rs와 같은 동작)
tray.addEventListener("click", () => newNote(null));

for (const d of dummy) addNote(d);
