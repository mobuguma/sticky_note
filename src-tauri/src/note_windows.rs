//! 노트 한 장 = 창 하나. 창을 만들고 바탕화면 레이어에 붙이고, 감시한다.
//!
//! 0단계에서 확인한 사항:
//! - `show()` 뒤에 `SetParent`해야 한다(순서가 반대면 tao가 스타일을 덮어써 연결이 풀린다).
//! - 탐색기가 재시작되면 자식으로 붙은 창이 함께 파괴되고 Tauri는 이를 모른다.
//!   그래서 다시 만들 때는 매번 새 label(`note-<id>-<세대>`)을 쓰고 옛 창 객체는 정리한다.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use windows::Win32::Foundation::RECT;

use crate::desktop_layer::{self, Layout, Mode};
use crate::log;
use crate::store::{Note, Store};

struct Entry {
    label: String,
    hwnd: isize,
}

#[derive(Default)]
pub struct NoteWindows {
    /// note id → 현재 창
    entries: Mutex<HashMap<String, Entry>>,
    generation: Mutex<u32>,
    /// 드래그 중인 노트의 시작 위치(화면 좌표)
    drag_origin: Mutex<HashMap<String, (i32, i32)>>,
    /// 크기 조절 중인 노트 → (시작할 때 창 영역, 시작할 때 커서 위치, 잡은 변). 물리 픽셀.
    resize_origin: Mutex<HashMap<String, (RECT, (i32, i32), Edges)>>,
    /// 검색 결과로 바탕화면에서 잠시 떼어 앞으로 띄운 노트 → 띄운 시각.
    /// 감시 스레드는 이 노트를 다시 붙이지 않는다.
    floating: Mutex<HashMap<String, Instant>>,
    /// 노트를 마지막으로 배치한 화면 배치. 지금 배치가 이와 다르면 노트가 아직 옛 배치 기준으로
    /// 놓여 있는 것이므로 위치를 저장하지 않는다(감시 스레드가 다시 배치한 뒤에 저장한다).
    layout: Mutex<Option<Layout>>,
}

/// 노트 창 맨 위에서 노트 사각형 위 끝까지의 여백(논리 픽셀). 테이프가 노트 위로 튀어나오는 자리다.
/// 테이프(72×24)는 노트 위 끝에 세로 가운데가 오도록 붙고 ±12도까지 기운다(store::TAPE_ANGLE_MAX).
/// 기운 테이프 높이의 절반 = (72·sin12° + 24·cos12°) / 2 ≈ 19.2 → 20.
/// 창 크기·위치와 저장되는 값은 모두 이 여백을 포함한 창 기준이다. styles.css의 --tape-margin과 맞춘다.
pub const TAPE_MARGIN: f64 = 20.0;
/// 버전 3 파일의 테이프 여백(±8도 시절). 버전 4로 바꿀 때 늘어난 만큼만 창을 키운다.
pub const TAPE_MARGIN_V3: f64 = 18.0;
/// 테이프 크기(논리 픽셀). 노트 크기와 상관없이 고정.
pub const TAPE_SIZE: (f64, f64) = (72.0, 24.0);
/// 상단 바 높이(논리 픽셀)
pub const BAR_HEIGHT: f64 = 28.0;

/// 접힌 노트 창 높이(논리 픽셀): 테이프 여백 + 상단 바
pub const COLLAPSED_HEIGHT: f64 = TAPE_MARGIN + BAR_HEIGHT;

/// 노트 최소 크기(테이프 제외, 논리 픽셀). 상세 설계서: 120×120.
pub const MIN_NOTE: (f64, f64) = (120.0, 120.0);
/// 창 최소 크기(논리 픽셀) = 노트 최소 크기 + 테이프 여백
pub const MIN_SIZE: (f64, f64) = (MIN_NOTE.0, MIN_NOTE.1 + TAPE_MARGIN);

/// 테이프 외곽선(가장자리가 찢긴 모양). SVG 원본(viewBox 74×24) 좌표.
/// 창 모양을 자를 때 쓴다. index.html의 테이프 SVG polygon과 같은 점들이다.
const TAPE_OUTLINE: [(f64, f64); 22] = [
    (74.0, 15.47), (72.22, 11.1), (73.56, 9.06), (72.49, 6.42), (73.52, 3.1), (72.22, 1.2), (73.9, 0.0),
    (72.19, 0.0), (1.23, 0.0), (0.0, 1.2), (1.76, 3.42), (0.35, 5.55), (1.76, 8.97), (0.0, 11.1),
    (2.12, 16.28), (0.0, 19.15), (2.12, 21.0), (0.45, 24.0), (72.19, 24.0), (73.13, 24.0), (73.82, 21.32),
    (72.22, 19.79),
];
const TAPE_VIEWBOX_WIDTH: f64 = 74.0;

/// 테이프 다각형(창 기준 물리 픽셀). 테이프 가운데가 (창 가로 가운데, 노트 위 끝)에 오고
/// `angle_deg`만큼 시계 방향으로 돈다(CSS rotate와 같은 방향).
pub fn tape_polygon(window_width: i32, scale: f64, angle_deg: f64) -> Vec<(i32, i32)> {
    let (cx, cy) = (window_width as f64 / 2.0, TAPE_MARGIN * scale);
    let (sin, cos) = angle_deg.to_radians().sin_cos();
    let sx = TAPE_SIZE.0 / TAPE_VIEWBOX_WIDTH;
    TAPE_OUTLINE
        .iter()
        .map(|&(px, py)| {
            let x = (px * sx - TAPE_SIZE.0 / 2.0) * scale;
            let y = (py - TAPE_SIZE.1 / 2.0) * scale;
            ((cx + x * cos - y * sin).round() as i32, (cy + x * sin + y * cos).round() as i32)
        })
        .collect()
}

/// 크기 조절로 잡은 변. 모서리는 두 변을 함께 잡는다.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

impl Edges {
    /// "n" "s" "e" "w" "ne" "nw" "se" "sw" (CSS 커서 이름과 같은 방위)
    pub fn parse(s: &str) -> Option<Edges> {
        let e = Edges {
            top: s.contains('n'),
            bottom: s.contains('s'),
            right: s.contains('e'),
            left: s.contains('w'),
        };
        let valid = !s.is_empty()
            && s.len() <= 2
            && s.chars().all(|c| "nsew".contains(c))
            && !(e.top && e.bottom)
            && !(e.left && e.right);
        valid.then_some(e)
    }
}

/// 노트 창을 처음 보일 때 두는 화면 밖 위치(물리 픽셀). 바탕화면에 붙일 때 제자리로 옮긴다.
/// Windows 창 좌표는 16비트 범위(±32767) 안이어야 해서 논리 픽셀로 주면 배율에 따라 넘친다
/// (125%에서 -32000 → -40000, 위치가 무시되고 (128, 128)에 나타났다).
const OFFSCREEN: i32 = -32000;

/// 크기 조절: 잡은 변을 커서가 움직인 만큼 옮기고, 최소 크기 아래로는 줄이지 않는다.
/// 반대쪽 변은 그대로 둔다(왼쪽·위쪽 변을 잡으면 창 위치가 함께 바뀐다).
fn resized(start: RECT, cursor0: (i32, i32), cursor: (i32, i32), min: (i32, i32), edges: Edges) -> RECT {
    let (dx, dy) = (cursor.0 - cursor0.0, cursor.1 - cursor0.1);
    let mut r = start;
    if edges.right {
        r.right = (start.right + dx).max(start.left + min.0);
    }
    if edges.left {
        r.left = (start.left + dx).min(start.right - min.0);
    }
    if edges.bottom {
        r.bottom = (start.bottom + dy).max(start.top + min.1);
    }
    if edges.top {
        r.top = (start.top + dy).min(start.bottom - min.1);
    }
    r
}

/// 주 모니터 영역이 바뀐 뒤 이만큼 그대로 유지돼야 새 영역 기준으로 노트를 다시 놓는다.
/// 모니터를 연결하는 동안 주 모니터가 몇 초간 다른 크기로 잡히는 일이 있다(로그에서 약 8초).
pub const PRIMARY_SETTLE: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq)]
enum LayoutAction {
    /// 배치가 그대로다.
    None,
    /// 주 모니터 영역이 바뀌었지만 아직 자리 잡지 않았다. 노트를 그대로 두고 저장도 하지 않는다.
    Wait,
    /// `anchor`(주 모니터 영역) 기준으로 저장된 위치에 노트를 다시 놓고 `record`를 배치로 기록한다.
    Relayout { anchor: RECT, record: Layout },
}

/// 마지막으로 노트를 놓은 배치(`applied`)와 지금 배치(`live`)를 비교해 할 일을 정한다.
/// `primary_stable_for`는 지금 주 모니터 영역이 같은 값으로 유지된 시간이다.
fn decide_layout(applied: Layout, live: Layout, primary_stable_for: Duration) -> LayoutAction {
    if live == applied {
        return LayoutAction::None;
    }
    if live.primary == applied.primary || primary_stable_for >= PRIMARY_SETTLE {
        // 호스트 원점만 바뀌었으면(왼쪽·위쪽 모니터 연결·해제) 원래 위치가 분명하므로 바로 되돌린다.
        // 주 모니터 영역이 바뀌고 자리 잡았으면 새 영역 기준으로 놓는다.
        return LayoutAction::Relayout { anchor: live.primary, record: live };
    }
    if live.host_origin != applied.host_origin {
        // 주 모니터가 흔들리는 중에 호스트 원점이 바뀌어 노트가 밀렸다.
        // 옛 영역 기준으로 제자리를 지키고, 주 모니터는 옛 값으로 기록해 계속 기다린다.
        let record = Layout { primary: applied.primary, host_origin: live.host_origin };
        return LayoutAction::Relayout { anchor: applied.primary, record };
    }
    LayoutAction::Wait
}

fn physical(app_scale: f64, logical: f64) -> i32 {
    (logical * app_scale).round() as i32
}

pub fn label_to_id(label: &str) -> Option<&str> {
    let rest = label.strip_prefix("note-")?;
    rest.rsplit_once('-').map(|(id, _gen)| id)
}

impl NoteWindows {
    pub fn hwnd_of(&self, id: &str) -> Option<isize> {
        self.entries.lock().unwrap().get(id).map(|e| e.hwnd)
    }

    fn is_alive(&self, id: &str) -> bool {
        self.hwnd_of(id)
            .map(|h| desktop_layer::is_window(desktop_layer::hwnd_from_raw(h)))
            .unwrap_or(false)
    }

    pub fn set_layout(&self, layout: Option<Layout>) {
        *self.layout.lock().unwrap() = layout;
    }

    pub fn layout(&self) -> Option<Layout> {
        *self.layout.lock().unwrap()
    }

    pub fn ids(&self) -> Vec<String> {
        self.entries.lock().unwrap().keys().cloned().collect()
    }

    /// 노트 창을 열고 바탕화면에 붙인다. 반드시 메인 스레드에서 호출한다.
    pub fn open(&self, app: &AppHandle, note: &Note) {
        if self.is_alive(&note.id) {
            return;
        }
        // HWND는 사라졌는데 Tauri에 남아 있는 옛 창 객체를 정리한다.
        if let Some(old) = self.entries.lock().unwrap().remove(&note.id) {
            if let Some(w) = app.get_webview_window(&old.label) {
                log(format!("open: cleaning stale window {}", old.label));
                let _ = w.destroy();
            }
        }
        let label = {
            let mut g = self.generation.lock().unwrap();
            *g += 1;
            format!("note-{}-{}", note.id, *g)
        };
        let url = WebviewUrl::App(format!("index.html?id={}", note.id).into());
        let built = WebviewWindowBuilder::new(app, &label, url)
            .inner_size(MIN_SIZE.0, COLLAPSED_HEIGHT)
            .title("Sticky Note")
            .decorations(false)
            .transparent(true)
            .skip_taskbar(true)
            .shadow(false)
            // 크기 조절은 노트 가장자리 손잡이(main.ts → resize_*)로만 한다. 켜 두면 테두리 없는 창에도
            // OS 크기 조절 테두리가 생겨, 최소 크기(120×120)를 무시하고 테이프 여백에서도 크기가 바뀐다.
            .resizable(false)
            .min_inner_size(MIN_SIZE.0, COLLAPSED_HEIGHT)
            .visible(false)
            .build();
        let win = match built {
            Ok(w) => w,
            Err(e) => {
                log(format!("open {}: build failed: {e}", note.id));
                return;
            }
        };
        // 화면 밖에서 보인다. 그냥 보이면 Windows 기본 위치(왼쪽 위부터 계단식)에 빈 창으로
        // 나타났다가 바탕화면에 붙으며 제자리로 옮겨진다. 부팅 직후처럼 느릴 때 노트 수만큼 창이
        // 우르르 보였던 원인. 아래 attach가 저장된 위치·크기로 옮긴다.
        let _ = win.set_position(tauri::PhysicalPosition::new(OFFSCREEN, OFFSCREEN));
        let _ = win.show(); // SetParent보다 먼저
        let Ok(h) = win.hwnd() else {
            log(format!("open {}: no hwnd", note.id));
            return;
        };
        let hwnd = desktop_layer::hwnd_from_raw(h.0 as isize);
        self.entries
            .lock()
            .unwrap()
            .insert(note.id.clone(), Entry { label, hwnd: desktop_layer::raw(hwnd) });

        // 접힌 노트는 헤더 높이로 연다. note.height는 펼쳤을 때 높이로 남겨 둔다.
        // 최소 크기보다 작게 저장된 노트(옛 최소 크기 160×100 등)는 최소 크기로 연다.
        let scale = win.scale_factor().unwrap_or(1.0);
        let width = note.width.max(physical(scale, MIN_SIZE.0));
        let height = if note.collapsed {
            physical(scale, COLLAPSED_HEIGHT)
        } else {
            note.height.max(physical(scale, MIN_SIZE.1))
        };
        let primary = desktop_layer::primary_rect().unwrap_or_default();
        let rect = desktop_layer::fit_to_monitors(desktop_layer::anchored_rect(
            primary, note.right, note.top, width, height,
        ));
        let attached = match desktop_layer::find_host() {
            Some(host) => match desktop_layer::attach(hwnd, host, Mode::from_env(), rect) {
                Ok(()) => true,
                Err(e) => {
                    log(format!("open {}: attach failed: {e}", note.id));
                    false
                }
            },
            None => {
                log(format!("open {}: desktop host not found", note.id));
                false
            }
        };
        if !attached {
            // 화면 밖에 남겨 두면 보이지도 않고, 그 위치가 저장돼 버린다. 일반 창으로라도 제자리에 둔다.
            // 감시 스레드가 바탕화면이 생기면 이 위치 그대로 붙인다.
            desktop_layer::resize(hwnd, rect.right - rect.left, rect.bottom - rect.top);
            desktop_layer::move_to(hwnd, rect.left, rect.top);
        }
        self.apply_shape(app, &note.id);
    }

    /// 드래그 시작: 노트 안에서 잡은 지점(창 왼쪽 위 기준, 물리 픽셀)을 기억한다.
    pub fn drag_begin(&self, id: &str, grab_x: i32, grab_y: i32) {
        self.drag_origin.lock().unwrap().insert(id.to_string(), (grab_x, grab_y));
    }

    /// 드래그 중: 지금 커서 위치에서 잡은 지점만큼 뺀 곳으로 창을 옮긴다.
    /// 커서 위치는 OS에서 바로 읽으므로, 이벤트가 늦거나 빠져도 노트가 커서에서 밀리지 않는다.
    pub fn drag_move(&self, id: &str) {
        let grab = self.drag_origin.lock().unwrap().get(id).copied();
        let (Some((gx, gy)), Some(h)) = (grab, self.hwnd_of(id)) else { return };
        let Some((cx, cy)) = desktop_layer::cursor_pos() else { return };
        desktop_layer::move_to(desktop_layer::hwnd_from_raw(h), cx - gx, cy - gy);
    }

    pub fn drag_end(&self, store: &Store, id: &str) {
        self.drag_origin.lock().unwrap().remove(id);
        self.sync_rect(store, id);
    }

    /// 크기 조절 시작: 지금 창 영역과 커서 위치, 잡은 변을 기억한다.
    ///
    /// OS 크기 조절 루프(`startResizeDragging`)는 바탕화면에 붙은 자식 창에서
    /// 끄는 동안 노트가 바뀌지 않고 놓은 뒤에야 바뀌었다. 이동과 같은 방식으로 직접 구현한다.
    pub fn resize_begin(&self, id: &str, edges: Edges) {
        let Some(h) = self.hwnd_of(id) else { return };
        let (Some(r), Some(cursor)) =
            (desktop_layer::screen_rect(desktop_layer::hwnd_from_raw(h)), desktop_layer::cursor_pos())
        else {
            return;
        };
        self.resize_origin.lock().unwrap().insert(id.to_string(), (r, cursor, edges));
    }

    /// 크기 조절 중: 잡은 변을 커서가 움직인 만큼 옮기고, 창 모양(테이프 위치)도 바로 다시 맞춘다.
    pub fn resize_move(&self, app: &AppHandle, id: &str) {
        let origin = self.resize_origin.lock().unwrap().get(id).copied();
        let (Some((start, cursor0, edges)), Some(h)) = (origin, self.hwnd_of(id)) else { return };
        let Some(cursor) = desktop_layer::cursor_pos() else { return };
        let scale = self.scale_of(app, id);
        let min = (physical(scale, MIN_SIZE.0), physical(scale, MIN_SIZE.1));
        let rect = resized(start, cursor0, cursor, min, edges);
        desktop_layer::set_rect(desktop_layer::hwnd_from_raw(h), rect);
        self.apply_shape(app, id);
    }

    pub fn resize_end(&self, store: &Store, id: &str) {
        self.resize_origin.lock().unwrap().remove(id);
        self.sync_rect(store, id);
    }

    fn scale_of(&self, app: &AppHandle, id: &str) -> f64 {
        self.label_of(id)
            .and_then(|l| app.get_webview_window(&l))
            .and_then(|w| w.scale_factor().ok())
            .unwrap_or(1.0)
    }

    /// 노트 창을 닫는다(휴지통으로 보낸 경우). 메인 스레드에서 호출한다.
    pub fn close(&self, app: &AppHandle, id: &str) {
        if let Some(entry) = self.entries.lock().unwrap().remove(id) {
            if let Some(w) = app.get_webview_window(&entry.label) {
                let _ = w.destroy();
            }
        }
    }

    /// 창이 Tauri 쪽에서 닫혔을 때 목록에서 뺀다.
    pub fn forget_label(&self, label: &str) {
        let mut entries = self.entries.lock().unwrap();
        entries.retain(|_, e| e.label != label);
    }

    /// 현재 창 위치·크기를 저장소에 반영한다. 바뀌었으면 true.
    /// 화면 배치가 바뀐 뒤 아직 다시 배치하지 않았으면 저장하지 않는다(밀린 위치가 저장되지 않도록).
    pub fn sync_rect(&self, store: &Store, id: &str) -> bool {
        let Some(h) = self.hwnd_of(id) else { return false };
        let hwnd = desktop_layer::hwnd_from_raw(h);
        let Some(r) = desktop_layer::screen_rect(hwnd) else { return false };
        // 창 위치를 먼저 읽고 배치를 확인한다. 그 사이 배치가 바뀌었으면 아래에서 걸러진다.
        let Some(known) = self.layout() else { return false };
        if desktop_layer::primary_rect() != Some(known.primary) {
            return false;
        }
        if let Some(parent) = desktop_layer::parent_of(hwnd) {
            if desktop_layer::client_origin(parent) != known.host_origin {
                return false;
            }
        }
        let (right, top) = desktop_layer::anchor_of(known.primary, r);
        store.update(|d| {
            let Some(n) = d.note_mut(id) else { return false };
            let w = r.right - r.left;
            // 접힌 노트는 높이를 저장하지 않는다(펼칠 때 돌아갈 높이를 지킨다).
            let hgt = if n.collapsed { n.height } else { r.bottom - r.top };
            if w <= 0 || hgt <= 0 || (n.right, n.top, n.width, n.height) == (right, top, w, hgt) {
                return false;
            }
            (n.right, n.top, n.width, n.height) = (right, top, w, hgt);
            true
        })
    }

    /// 화면 배치가 바뀌었을 때(모니터 연결·해제, 해상도 변경) 모든 노트를 저장된 위치,
    /// 즉 `anchor`(주 모니터 영역) 오른쪽 위 모서리에서 같은 거리로 다시 놓고 `record`를 배치로 기록한다.
    /// 메인 스레드에서 호출한다.
    pub fn relayout(&self, store: &Store, anchor: RECT, record: Layout) {
        let notes: Vec<Note> = store.read(|d| d.live_notes().cloned().collect());
        for n in &notes {
            // 검색으로 띄운 노트는 포커스를 잃을 때 지금 자리로 다시 붙는다.
            if self.is_floating(&n.id) {
                continue;
            }
            let Some(h) = self.hwnd_of(&n.id) else { continue };
            let hwnd = desktop_layer::hwnd_from_raw(h);
            let Some(cur) = desktop_layer::screen_rect(hwnd) else { continue };
            // 접힌 노트는 지금 높이(헤더)를 그대로 쓴다.
            let (w, hgt) = (cur.right - cur.left, cur.bottom - cur.top);
            let rect = desktop_layer::fit_to_monitors(desktop_layer::anchored_rect(
                anchor, n.right, n.top, w, hgt,
            ));
            if (rect.left, rect.top) != (cur.left, cur.top) {
                log(format!(
                    "relayout {}: ({}, {}) -> ({}, {})",
                    n.id, cur.left, cur.top, rect.left, rect.top
                ));
                desktop_layer::move_to(hwnd, rect.left, rect.top);
            }
        }
        // 노트를 모두 옮긴 뒤에 새 배치를 기록한다. 그 전까지 sync_rect는 저장하지 않는다.
        self.set_layout(Some(record));
    }

    /// 접기/펼치기. 저장소의 상태를 먼저 바꾼 뒤 창 크기를 바꾼다
    /// (크기 변경 이벤트의 sync_rect가 펼친 높이를 덮어쓰지 않도록).
    pub fn set_collapsed(&self, app: &AppHandle, store: &Store, id: &str, collapsed: bool) {
        let mut expanded_height = None;
        store.update(|d| {
            let Some(n) = d.note_mut(id) else { return false };
            expanded_height = Some(n.height);
            if n.collapsed == collapsed {
                return false;
            }
            n.collapsed = collapsed;
            true
        });
        let (Some(expanded), Some(h)) = (expanded_height, self.hwnd_of(id)) else { return };
        let hwnd = desktop_layer::hwnd_from_raw(h);
        let Some(r) = desktop_layer::screen_rect(hwnd) else { return };
        let height = if collapsed {
            let scale = self
                .label_of(id)
                .and_then(|l| app.get_webview_window(&l))
                .and_then(|w| w.scale_factor().ok())
                .unwrap_or(1.0);
            physical(scale, COLLAPSED_HEIGHT)
        } else {
            expanded.max(physical(self.scale_of(app, id), MIN_SIZE.1))
        };
        desktop_layer::resize(hwnd, r.right - r.left, height);
    }

    /// 창 모양을 노트 사각형 + 테이프에 맞춘다. 창 크기가 바뀔 때마다 부른다.
    pub fn apply_shape(&self, app: &AppHandle, id: &str) {
        let Some(h) = self.hwnd_of(id) else { return };
        let hwnd = desktop_layer::hwnd_from_raw(h);
        let Some(r) = desktop_layer::screen_rect(hwnd) else { return };
        let scale = self.scale_of(app, id);
        let angle = app
            .state::<Arc<Store>>()
            .read(|d| d.note(id).map(|n| n.tape_angle))
            .unwrap_or(0.0);
        let tape = tape_polygon(r.right - r.left, scale, angle);
        desktop_layer::set_note_shape(hwnd, physical(scale, TAPE_MARGIN), &tape);
    }

    fn label_of(&self, id: &str) -> Option<String> {
        self.entries.lock().unwrap().get(id).map(|e| e.label.clone())
    }

    /// 검색 결과: 노트를 바탕화면에서 잠시 떼어 맨 앞으로 띄우고 테두리를 깜빡이게 한다.
    /// 메인 스레드에서 호출한다.
    pub fn float_to_front(&self, app: &AppHandle, id: &str) {
        let (Some(h), Some(label)) = (self.hwnd_of(id), self.label_of(id)) else { return };
        self.floating.lock().unwrap().insert(id.to_string(), Instant::now());
        if let Err(e) = desktop_layer::detach_to_front(desktop_layer::hwnd_from_raw(h)) {
            log(format!("float {id}: detach failed: {e}"));
        }
        let _ = app.emit_to(label.as_str(), "flash", ());
    }

    pub fn is_floating(&self, id: &str) -> bool {
        self.floating.lock().unwrap().contains_key(id)
    }

    /// 띄워 둔 노트가 포커스를 잃으면 다시 바탕화면에 붙인다.
    /// 띄운 직후(포커스가 옮겨 가는 중)에 오는 blur는 무시한다.
    pub fn unfloat_on_blur(&self, id: &str) {
        {
            let mut floating = self.floating.lock().unwrap();
            match floating.get(id) {
                Some(t) if t.elapsed() >= Duration::from_millis(400) => {
                    floating.remove(id);
                }
                _ => return,
            }
        }
        let (Some(h), Some(host)) = (self.hwnd_of(id), desktop_layer::find_host()) else { return };
        let hwnd = desktop_layer::hwnd_from_raw(h);
        if let Some(rect) = desktop_layer::screen_rect(hwnd) {
            if let Err(e) = desktop_layer::attach(hwnd, host, Mode::from_env(), rect) {
                log(format!("unfloat {id}: attach failed: {e}"));
            }
        }
    }
}

/// 1초마다 바탕화면 호스트와 모든 노트 창을 확인한다.
/// - 창이 사라졌으면(탐색기 재시작) 다시 만든다.
/// - 호스트에서 떨어졌으면 다시 붙인다.
/// - 아이콘 뷰 아래로 깔렸으면 다시 올린다.
/// - 위치·크기를 저장소에 반영한다(이동 이벤트가 빠져도 1초 안에 저장되도록).
pub fn spawn_watchdog(app: AppHandle, store: Arc<Store>) {
    std::thread::spawn(move || {
        let mut last_host: Option<isize> = None;
        // 지금 주 모니터 영역과, 그 값이 처음 보인 시각
        let mut primary_since: Option<(RECT, Instant)> = None;
        loop {
            std::thread::sleep(Duration::from_millis(1000));
            let windows = app.state::<NoteWindows>();
            let mode = Mode::from_env();
            let host = desktop_layer::find_host().map(desktop_layer::raw);
            if host != last_host {
                log(format!("host changed: {last_host:?} -> {host:?}"));
                last_host = host;
            }
            // 모니터를 붙이거나 떼면(해상도 변경 포함) 노트를 저장된 위치로 다시 놓는다.
            // 다시 놓기 전에는 밀린 위치를 저장하면 안 되므로 이번 차례는 건너뛴다.
            let live = desktop_layer::Layout::current(host.map(desktop_layer::hwnd_from_raw));
            if let (Some(live), Some(applied)) = (live, windows.layout()) {
                if primary_since.is_none_or(|(p, _)| p != live.primary) {
                    if primary_since.is_some() {
                        log(format!("primary monitor changed: {:?} (waiting to settle)", live.primary));
                    }
                    primary_since = Some((live.primary, Instant::now()));
                }
                let stable_for = primary_since.map(|(_, t)| t.elapsed()).unwrap_or_default();
                match decide_layout(applied, live, stable_for) {
                    LayoutAction::None => {}
                    LayoutAction::Wait => continue,
                    LayoutAction::Relayout { anchor, record } => {
                        log(format!("layout changed: {applied:?} -> {live:?}, anchor {anchor:?}"));
                        let a = app.clone();
                        let s = store.clone();
                        let _ = app.run_on_main_thread(move || {
                            a.state::<NoteWindows>().relayout(&s, anchor, record);
                        });
                        continue;
                    }
                }
            }
            let live: Vec<Note> = store.read(|d| d.live_notes().cloned().collect());
            let mut to_open = Vec::new();
            for note in &live {
                if !windows.is_alive(&note.id) {
                    if host.is_some() {
                        to_open.push(note.clone());
                    }
                    continue;
                }
                windows.sync_rect(&store, &note.id);
                if mode == Mode::Bottom {
                    continue;
                }
                // 검색 결과로 잠시 띄운 노트는 포커스를 잃을 때 다시 붙는다. 여기서는 건드리지 않는다.
                if windows.is_floating(&note.id) {
                    continue;
                }
                let (Some(host_raw), Some(h)) = (host, windows.hwnd_of(&note.id)) else { continue };
                let hwnd = desktop_layer::hwnd_from_raw(h);
                let parent = desktop_layer::parent_of(hwnd).map(desktop_layer::raw);
                if parent != Some(host_raw) {
                    log(format!("watchdog {}: detached -> reattach", note.id));
                    let id = note.id.clone();
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        let Some(h) = a.state::<NoteWindows>().hwnd_of(&id) else { return };
                        let hwnd = desktop_layer::hwnd_from_raw(h);
                        let host = desktop_layer::hwnd_from_raw(host_raw);
                        if let Some(rect) = desktop_layer::screen_rect(hwnd) {
                            if let Err(e) = desktop_layer::attach(hwnd, host, mode, rect) {
                                log(format!("reattach failed: {e}"));
                            }
                        }
                    });
                } else if desktop_layer::above_defview(hwnd, desktop_layer::hwnd_from_raw(host_raw)) == Some(false) {
                    desktop_layer::raise_within_host(hwnd);
                }
            }
            if !to_open.is_empty() {
                log(format!("watchdog: reopening {} note(s)", to_open.len()));
                let a = app.clone();
                let _ = app.run_on_main_thread(move || {
                    let windows = a.state::<NoteWindows>();
                    for n in &to_open {
                        windows.open(&a, n);
                    }
                });
                // 새 창이 만들어질 시간을 준다(중복 생성 방지).
                std::thread::sleep(Duration::from_millis(2000));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{Edges, LayoutAction, PRIMARY_SETTLE, decide_layout, label_to_id, resized, tape_polygon};
    use crate::desktop_layer::Layout;
    use std::time::Duration;
    use windows::Win32::Foundation::RECT;

    const P4K: RECT = RECT { left: 0, top: 0, right: 3840, bottom: 2160 };
    const P1080: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };

    fn layout(primary: RECT, origin: (i32, i32)) -> Layout {
        Layout { primary, host_origin: Some(origin) }
    }

    #[test]
    fn same_layout_does_nothing() {
        let l = layout(P4K, (-1080, 0));
        assert_eq!(decide_layout(l, l, Duration::ZERO), LayoutAction::None);
    }

    #[test]
    fn host_shift_is_undone_right_away() {
        // 왼쪽 모니터 연결: 주 모니터는 그대로, 호스트 원점만 바뀜 → 기다리지 않고 바로 되돌린다
        let (old, new) = (layout(P4K, (0, 0)), layout(P4K, (-1080, 0)));
        assert_eq!(
            decide_layout(old, new, Duration::ZERO),
            LayoutAction::Relayout { anchor: P4K, record: new }
        );
    }

    #[test]
    fn primary_change_waits_until_settled() {
        let (old, new) = (layout(P4K, (-1080, 0)), layout(P1080, (-1080, 0)));
        assert_eq!(decide_layout(old, new, Duration::from_secs(1)), LayoutAction::Wait);
        assert_eq!(
            decide_layout(old, new, PRIMARY_SETTLE),
            LayoutAction::Relayout { anchor: P1080, record: new }
        );
    }

    #[test]
    fn host_shift_while_primary_unsettled_keeps_notes_in_place() {
        // 연결 중 흔들림: 주 모니터 크기가 아직 안 정해졌는데 호스트 원점도 바뀜
        // → 지금 주 모니터 기준(옛 크기)으로 제자리를 지키고, 주 모니터는 옛 값으로 기록해 계속 기다린다
        let old = layout(P4K, (-1080, 0));
        let new = layout(P1080, (-4920, -1404));
        assert_eq!(
            decide_layout(old, new, Duration::from_secs(1)),
            LayoutAction::Relayout { anchor: P4K, record: layout(P4K, (-4920, -1404)) }
        );
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn resize_follows_cursor_delta() {
        // 오른쪽 아래 모서리: 300×200에서 커서가 (+50, +30) 움직이면 350×230
        let se = Edges::parse("se").unwrap();
        assert_eq!(resized(rect(0, 0, 300, 200), (100, 100), (150, 130), (240, 150), se), rect(0, 0, 350, 230));
    }

    #[test]
    fn resize_left_and_top_move_origin() {
        // 왼쪽 위 모서리를 (-20, -10) 끌면 위치가 옮겨지고 오른쪽·아래 변은 그대로
        let nw = Edges::parse("nw").unwrap();
        assert_eq!(
            resized(rect(100, 100, 400, 300), (0, 0), (-20, -10), (120, 138), nw),
            rect(80, 90, 400, 300)
        );
        // 왼쪽 변만: 세로는 그대로
        let w = Edges::parse("w").unwrap();
        assert_eq!(resized(rect(100, 100, 400, 300), (0, 0), (30, 50), (120, 138), w), rect(130, 100, 400, 300));
    }

    #[test]
    fn resize_stops_at_min_size() {
        let se = Edges::parse("se").unwrap();
        assert_eq!(resized(rect(0, 0, 300, 200), (100, 100), (-500, -500), (240, 150), se), rect(0, 0, 240, 150));
        // 왼쪽 위로 줄일 때는 오른쪽·아래 변을 기준으로 멈춘다
        let nw = Edges::parse("nw").unwrap();
        assert_eq!(resized(rect(0, 0, 300, 200), (0, 0), (500, 500), (240, 150), nw), rect(60, 50, 300, 200));
    }

    #[test]
    fn parses_edges() {
        assert_eq!(Edges::parse("e"), Some(Edges { right: true, ..Default::default() }));
        assert_eq!(Edges::parse("sw"), Some(Edges { bottom: true, left: true, ..Default::default() }));
        assert_eq!(Edges::parse(""), None);
        assert_eq!(Edges::parse("ns"), None);
        assert_eq!(Edges::parse("x"), None);
    }

    #[test]
    fn tape_is_centered_on_note_top_edge() {
        // 각도 0, 배율 1, 창 폭 240: 테이프는 x 84~156, y 8~32 (노트 위 끝 y=20이 테이프 세로 가운데)
        let p = tape_polygon(240, 1.0, 0.0);
        let (xs, ys): (Vec<i32>, Vec<i32>) = p.iter().copied().unzip();
        assert_eq!((*xs.iter().min().unwrap(), *xs.iter().max().unwrap()), (84, 156));
        assert_eq!((*ys.iter().min().unwrap(), *ys.iter().max().unwrap()), (8, 32));
    }

    #[test]
    fn tilted_tape_stays_inside_margin() {
        // 가장 많이 기울어도 창 위 끝(y=0) 밖으로 나가지 않는다. 여러 배율에서.
        let max = crate::store::TAPE_ANGLE_MAX;
        for angle in [-max, max] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let w = (240.0 * scale) as i32;
                let p = tape_polygon(w, scale, angle);
                assert!(p.iter().all(|&(_, y)| y >= 0), "angle {angle} scale {scale}: {p:?}");
            }
        }
    }

    #[test]
    fn parses_label() {
        assert_eq!(label_to_id("note-01JC9ABC-3"), Some("01JC9ABC"));
        assert_eq!(label_to_id("note-01JC9ABC-12"), Some("01JC9ABC"));
        assert_eq!(label_to_id("search"), None);
    }
}
