//! Sticky Note — 1단계: 편집기, 자동 저장·복원, 여러 노트 창.

#[cfg(windows)]
mod autostart;
mod desktop_layer;
mod note_windows;
mod store;

use std::io::Write;
use std::sync::{Arc, OnceLock};
use std::path::PathBuf;

use chrono::Utc;
use tauri::{AppHandle, Manager, RunEvent, State, WindowEvent};

use note_windows::NoteWindows;
use store::{Note, Store};

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn log(msg: impl AsRef<str>) {
    let line = format!("[{}] {}\n", Utc::now().format("%H:%M:%S%.3f"), msg.as_ref());
    eprint!("{line}");
    if let Some(path) = LOG_PATH.get() {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = f.write_all(line.as_bytes());
        }
    }
}

/// 기본 노트 크기(테이프 제외, 논리 픽셀). 테이프(72×24)와 어울리게 시안(240×240)보다 작게.
const DEFAULT_NOTE: (f64, f64) = (200.0, 200.0);
/// 새 노트를 기존 노트 옆에 만들 때 어긋나는 거리(논리 픽셀)
const CASCADE: f64 = 32.0;

const WELCOME: &str = "# 스티커 노트\n\n\
- [ ] 바탕화면에 붙어 있는 노트예요\n\
- [ ] 줄 처음에 [ ] 를 입력하면 할 일이 돼요\n\
- [ ] Ctrl+Enter로 완료 표시, Ctrl+L로 할 일 줄 전환\n\n\
여기는 자유롭게 메모하는 공간이에요. **굵게**, *기울임*, # 제목도 바로 적용돼요.\n";

fn scale_factor(app: &AppHandle) -> f64 {
    app.primary_monitor().ok().flatten().map(|m| m.scale_factor()).unwrap_or(1.0)
}

fn new_note_record(app: &AppHandle, store: &Store, near: Option<&str>, content: &str) -> Note {
    let scale = scale_factor(app);
    // 저장하는 크기는 창 기준이라 테이프 여백을 더한다(note_windows::TAPE_MARGIN 참고).
    let (dw, dh) = (
        (DEFAULT_NOTE.0 * scale) as i32,
        ((DEFAULT_NOTE.1 + note_windows::TAPE_MARGIN) * scale) as i32,
    );
    let offset = (CASCADE * scale) as i32;
    // 위치는 주 모니터 오른쪽 위 모서리에서 잰 거리다(store::Note 참고).
    let primary_width = desktop_layer::primary_rect().map(|r| r.right - r.left).unwrap_or(0);
    let (right, top, width, height, color) = store.read(|d| {
        match near.and_then(|id| d.note(id)) {
            // 새 노트는 옆 노트가 아니라 마지막으로 고른 색을 이어받는다(기획서 4.4).
            // 오른쪽 아래로 어긋나게 놓는다.
            Some(n) => (n.right - offset, n.top + offset, n.width, n.height, d.settings.last_color.clone()),
            // 주 모니터 왼쪽 위에서 (200, 200) 떨어진 자리
            None => (
                primary_width - (200.0 * scale) as i32 - dw,
                (200.0 * scale) as i32,
                dw,
                dh,
                d.settings.last_color.clone(),
            ),
        }
    });
    let now = Utc::now();
    Note {
        id: ulid::Ulid::generate().to_string(),
        content: content.into(),
        color,
        right,
        top,
        legacy_x: None,
        legacy_y: None,
        width,
        height,
        collapsed: false,
        tape_angle: store::random_tape_angle(),
        created_at: now,
        updated_at: now,
        deleted_at: None,
    }
}

#[tauri::command]
fn get_note(store: State<Arc<Store>>, id: String) -> Option<Note> {
    store.read(|d| d.note(&id).cloned())
}

/// 노트 색을 바꾼다. 허용된 색(store::COLORS)이 아니면 무시한다.
#[tauri::command]
fn set_color(store: State<Arc<Store>>, id: String, color: String) -> bool {
    store.update(|d| d.set_color(&id, &color))
}

#[tauri::command]
fn set_content(store: State<Arc<Store>>, id: String, content: String) {
    store.update(|d| {
        let Some(n) = d.note_mut(&id) else { return false };
        if n.content == content {
            return false;
        }
        n.content = content;
        n.updated_at = Utc::now();
        true
    });
}

/// 새 노트를 저장소에 추가하고 창을 연다. `near`가 없으면 가장 최근 노트 옆에 만든다.
/// 창 생성은 메인 스레드로 넘긴다.
/// 메인 스레드에서 도는 콜백(트레이 이벤트, 두 번째 실행 알림)용.
/// 그 안에서 곧바로 창을 만들면 Windows에서 교착되므로 작업 스레드로 넘긴 뒤 만든다.
fn spawn_new_note_from_main(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        spawn_new_note(&app, None);
    });
}

fn spawn_new_note(app: &AppHandle, near: Option<String>) -> String {
    let store = app.state::<Arc<Store>>().inner().clone();
    let near = near.or_else(|| {
        store.read(|d| d.live_notes().max_by_key(|n| n.created_at).map(|n| n.id.clone()))
    });
    let note = new_note_record(app, &store, near.as_deref(), "");
    let id = note.id.clone();
    store.update(|d| {
        d.notes.push(note.clone());
        true
    });
    let a = app.clone();
    let _ = app.run_on_main_thread(move || a.state::<NoteWindows>().open(&a, &note));
    id
}

/// 창 생성이 메인 스레드에서 일어나도록 async 커맨드로 받는다
/// (Windows에서 동기 커맨드 안에서 창을 만들면 교착될 수 있다).
#[tauri::command]
async fn new_note(app: AppHandle, near: Option<String>) -> String {
    spawn_new_note(&app, near)
}

/// 종료. 저장(flush)은 RunEvent::Exit에서 한 번만 한다.
fn quit_app(app: &AppHandle, reason: &str) {
    log(format!("quit: {reason}"));
    app.exit(0);
}

/// 휴지통에 30일 넘게 있던 노트는 시작할 때 영구 삭제한다.
const TRASH_KEEP_DAYS: i64 = 30;
/// 트레이 "최근 삭제"에 보여 줄 최대 개수
const TRASH_MENU_MAX: usize = 15;
const TRAY_ID: &str = "main";
const RESTORE_PREFIX: &str = "restore:";

/// 노트를 휴지통으로 보내고 창을 닫는다.
#[tauri::command]
async fn delete_note(app: AppHandle, id: String) {
    let store = app.state::<Arc<Store>>().inner().clone();
    let mut result = store::TrashResult::NotFound;
    store.update(|d| {
        result = d.trash(&id, Utc::now());
        result != store::TrashResult::NotFound
    });
    log(format!("delete {id}: {result:?}"));
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        a.state::<NoteWindows>().close(&a, &id);
        refresh_tray_menu(&a);
    });
}

/// 휴지통에서 꺼내 원래 자리에 다시 연다. 메인 스레드 콜백에서 불리므로 작업 스레드로 넘긴다.
fn restore_note_from_main(app: &AppHandle, id: String) {
    let app = app.clone();
    std::thread::spawn(move || {
        let store = app.state::<Arc<Store>>().inner().clone();
        if !store.update(|d| d.restore(&id)) {
            return;
        }
        log(format!("restore {id}"));
        let Some(note) = store.read(|d| d.note(&id).cloned()) else { return };
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            a.state::<NoteWindows>().open(&a, &note);
            refresh_tray_menu(&a);
        });
    });
}

fn build_tray_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};

    let store = app.state::<Arc<Store>>();
    let autostart_on = store.read(|d| d.settings.autostart);
    let trashed: Vec<(String, String)> = store.read(|d| {
        d.trashed()
            .into_iter()
            .take(TRASH_MENU_MAX)
            .map(|n| {
                let when = n
                    .deleted_at
                    .map(|t| t.with_timezone(&chrono::Local).format("%m/%d %H:%M").to_string())
                    .unwrap_or_default();
                (n.id.clone(), format!("{}   ({when})", store::note_title(&n.content, 24)))
            })
            .collect()
    });

    let trash_menu = Submenu::with_id(app, "trash", "최근 삭제", true)?;
    if trashed.is_empty() {
        trash_menu.append(&MenuItem::with_id(app, "trash-empty", "비어 있음", false, None::<&str>)?)?;
    } else {
        for (id, label) in trashed {
            let item_id = format!("{RESTORE_PREFIX}{id}");
            trash_menu.append(&MenuItem::with_id(app, item_id, label, true, None::<&str>)?)?;
        }
    }

    Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "new", "새 노트", true, None::<&str>)?,
            &MenuItem::with_id(app, "search", "검색…", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &trash_menu,
            &PredefinedMenuItem::separator(app)?,
            &CheckMenuItem::with_id(app, "autostart", "Windows 시작 시 실행", true, autostart_on, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?,
        ],
    )
}

/// 자동 실행을 OS에 실제로 반영해도 되는 실행인지: 릴리스 빌드 + 실제 데이터 폴더일 때만.
/// (개발·테스트 빌드가 시작 프로그램을 자기 exe 경로로 바꿔 놓지 않도록)
fn autostart_managed() -> bool {
    !cfg!(debug_assertions) && std::env::var_os("STICKY_DATA_DIR").is_none()
}

/// 자동 실행 반영을 한 번에 하나씩만 하도록 막는다(트레이에서 빠르게 여러 번 눌렀을 때).
static AUTOSTART_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 저장된 설정값을 Windows 자동 실행에 반영한다. 작업 스케줄러의 로그온 작업을 쓰고,
/// 등록에 실패하면 예전 방식(HKCU Run)으로 되돌아간다. exe 위치가 바뀌었으면 새 경로로 다시 등록된다.
/// schtasks.exe 실행에 시간이 걸리므로 별도 스레드에서 한다. `_on`은 로그용이고, 실제 값은 저장소에서 읽는다.
fn apply_autostart(app: &AppHandle, _on: bool) {
    if !autostart_managed() {
        log(format!("autostart: {_on} (dev/test run, task and registry untouched)"));
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let _guard = AUTOSTART_LOCK.lock().unwrap();
        // 잠금을 얻은 뒤에 읽어야 마지막으로 바꾼 값이 최종 상태가 된다.
        let on = app.state::<Arc<Store>>().read(|d| d.settings.autostart);
        use tauri_plugin_autostart::ManagerExt;
        let run_key = app.autolaunch();
        let run_key_on = run_key.is_enabled().unwrap_or(false);
        if on {
            match autostart::enable() {
                Ok(()) => {
                    // 예전 버전이 HKCU Run에 등록해 둔 항목은 지운다(두 번 실행되지 않게).
                    if run_key_on {
                        if let Err(e) = run_key.disable() {
                            log(format!("autostart: failed to remove Run entry: {e}"));
                        }
                    }
                    log("autostart: enabled (logon task)");
                }
                Err(e) => {
                    log(format!("autostart: logon task failed: {e} -> Run entry"));
                    match run_key.enable() {
                        Ok(()) => log("autostart: enabled (Run entry)"),
                        Err(e) => log(format!("autostart: failed to enable: {e}")),
                    }
                }
            }
        } else {
            if let Err(e) = autostart::disable() {
                log(format!("autostart: failed to remove logon task: {e}"));
            }
            if run_key_on {
                if let Err(e) = run_key.disable() {
                    log(format!("autostart: failed to remove Run entry: {e}"));
                }
            }
            log("autostart: disabled");
        }
    });
}

/// 트레이에서 자동 실행을 켜고 끈다.
fn toggle_autostart(app: &AppHandle) {
    let store = app.state::<Arc<Store>>();
    let mut on = false;
    store.update(|d| {
        d.settings.autostart = !d.settings.autostart;
        on = d.settings.autostart;
        true
    });
    apply_autostart(app, on);
    refresh_tray_menu(app);
}

/// 휴지통 내용이 바뀌면 트레이 메뉴를 다시 만든다. 메인 스레드에서 호출한다.
fn refresh_tray_menu(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return };
    match build_tray_menu(app) {
        Ok(menu) => {
            let _ = tray.set_menu(Some(menu));
        }
        Err(e) => log(format!("tray menu rebuild failed: {e}")),
    }
}

/// 트레이 아이콘: 왼쪽 클릭 = 새 노트, 오른쪽 클릭 = 메뉴(새 노트 / 최근 삭제 / 종료)
fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let menu = build_tray_menu(app.handle())?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Sticky Note")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let id = event.id.as_ref();
            match id {
                "new" => spawn_new_note_from_main(app),
                "search" => show_search_from_main(app),
                "quit" => quit_app(app, "tray menu"),
                "autostart" => toggle_autostart(app),
                _ => {
                    if let Some(note_id) = id.strip_prefix(RESTORE_PREFIX) {
                        restore_note_from_main(app, note_id.to_string());
                    }
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                spawn_new_note_from_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// 접기/펼치기 (헤더 더블클릭)
#[tauri::command]
fn set_collapsed(app: AppHandle, windows: State<NoteWindows>, store: State<Arc<Store>>, id: String, collapsed: bool) {
    windows.set_collapsed(&app, &store, &id, collapsed);
}

#[tauri::command]
fn search_notes(store: State<Arc<Store>>, query: String) -> Vec<store::SearchHit> {
    store.read(|d| d.search(&query))
}

const SEARCH_LABEL: &str = "search";

/// 검색 창을 띄운 시각. 띄운 직후(포커스가 자리 잡는 중) 오는 blur로 바로 숨지 않게 한다.
static SEARCH_SHOWN_AT: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// 검색 창을 연다(처음이면 만든다). 메인 스레드에서 호출한다.
fn show_search(app: &AppHandle) {
    use tauri::{Emitter, WebviewUrl, WebviewWindowBuilder};
    let win = match app.get_webview_window(SEARCH_LABEL) {
        Some(w) => w,
        None => match WebviewWindowBuilder::new(app, SEARCH_LABEL, WebviewUrl::App("search.html".into()))
            .title("노트 검색")
            .inner_size(440.0, 380.0)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .center()
            .visible(false)
            .build()
        {
            Ok(w) => w,
            Err(e) => {
                log(format!("search window build failed: {e}"));
                return;
            }
        },
    };
    *SEARCH_SHOWN_AT.lock().unwrap() = Some(std::time::Instant::now());
    let _ = win.center();
    let _ = win.show();
    let focused = win.set_focus();
    log(format!("search: shown (set_focus: {focused:?})"));
    let _ = app.emit_to(SEARCH_LABEL, "search-open", ());
}

fn show_search_from_main(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let a = app.clone();
        let _ = app.run_on_main_thread(move || show_search(&a));
    });
}

#[tauri::command]
fn hide_search(app: AppHandle) {
    if let Some(w) = app.get_webview_window(SEARCH_LABEL) {
        let _ = w.hide();
    }
}

/// 검색 결과 선택: 검색 창을 숨기고 그 노트를 잠시 맨 앞으로 띄운다.
#[tauri::command]
async fn focus_note(app: AppHandle, id: String) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = a.get_webview_window(SEARCH_LABEL) {
            let _ = w.hide();
        }
        a.state::<NoteWindows>().float_to_front(&a, &id);
    });
}

/// 노트 헤더 드래그. 창 이동을 OS 이동 루프(startDragging)에 맡기면 시작이 늦은 만큼
/// 첫 움직임이 사라져 노트가 커서에서 밀린다. 그래서 프론트는 잡은 지점만 알려 주고,
/// 이동할 때마다 여기서 실제 커서 위치를 읽어 "커서 - 잡은 지점"으로 옮긴다.
#[tauri::command]
fn drag_begin(windows: State<NoteWindows>, id: String, grab_x: i32, grab_y: i32) {
    windows.drag_begin(&id, grab_x, grab_y);
}

#[tauri::command]
fn drag_move(windows: State<NoteWindows>, id: String) {
    windows.drag_move(&id);
}

#[tauri::command]
fn drag_end(windows: State<NoteWindows>, store: State<Arc<Store>>, id: String) {
    windows.drag_end(&store, &id);
}

/// 크기 조절 시작. `edge`는 잡은 변·모서리: "n" "s" "e" "w" "ne" "nw" "se" "sw".
#[tauri::command]
fn resize_begin(windows: State<NoteWindows>, id: String, edge: String) {
    if let Some(edges) = note_windows::Edges::parse(&edge) {
        windows.resize_begin(&id, edges);
    }
}

#[tauri::command]
fn resize_move(app: AppHandle, windows: State<NoteWindows>, id: String) {
    windows.resize_move(&app, &id);
}

#[tauri::command]
fn resize_end(windows: State<NoteWindows>, store: State<Arc<Store>>, id: String) {
    windows.resize_end(&store, &id);
}

/// 클릭한 노트를 다른 노트들 위로 올린다(바탕화면 레이어 안에서만. 일반 앱 창보다 위로 가지는 않는다).
#[tauri::command]
fn raise_note(windows: State<NoteWindows>, id: String) {
    if let Some(h) = windows.hwnd_of(&id) {
        desktop_layer::raise_within_host(desktop_layer::hwnd_from_raw(h));
    }
}

#[tauri::command]
fn diag(windows: State<NoteWindows>, id: String) -> Option<desktop_layer::Diag> {
    let h = windows.hwnd_of(&id)?;
    Some(desktop_layer::diag(desktop_layer::hwnd_from_raw(h), desktop_layer::Mode::from_env()))
}

/// 하루 한 번 notes.json을 백업한다(최근 7개 보관). 시작할 때 한 번, 그 뒤로 1시간마다 날짜를 확인한다.
const BACKUP_KEEP: usize = 7;

fn spawn_daily_backup(store: Arc<Store>) {
    std::thread::spawn(move || loop {
        let today = chrono::Local::now().date_naive();
        match store.backup_daily(today, BACKUP_KEEP) {
            Ok(true) => log(format!("backup: created for {today}")),
            Ok(false) => {}
            Err(e) => log(format!("backup: failed: {e}")),
        }
        std::thread::sleep(std::time::Duration::from_secs(60 * 60));
    });
}

fn shutdown(app: &AppHandle) {
    let store = app.state::<Arc<Store>>();
    let windows = app.state::<NoteWindows>();
    for id in windows.ids() {
        windows.sync_rect(&store, &id);
    }
    store.flush();
    log("shutdown: flushed");
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 이 실행이 두 번째 실행(예: `--search`)이면 곧 끝나고 이미 떠 있는 앱이 창을 띄운다.
    // 사용자가 실행한 쪽이 가진 "앞으로 가져오기" 권한을 넘겨줘야 그 창이 포커스를 받을 수 있다.
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(
            windows::Win32::UI::WindowsAndMessaging::ASFW_ANY,
        );
    }
    let app = tauri::Builder::default()
        // 반드시 첫 플러그인: 이미 실행 중이면 새 인스턴스는 바로 끝나고, 기존 인스턴스가 새 노트를 만든다.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // `sticky-note.exe --search`: 검색 창 열기 (바로가기 등에 쓸 수 있음). 그 밖에는 새 노트.
            if args.iter().any(|a| a == "--search") {
                log("second instance launched with --search -> open search");
                show_search_from_main(app);
            } else {
                log("second instance launched -> new note");
                spawn_new_note_from_main(app);
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .manage(NoteWindows::default())
        .invoke_handler(tauri::generate_handler![get_note, set_content, set_color, new_note, delete_note, raise_note, drag_begin, drag_move, drag_end, resize_begin, resize_move, resize_end, set_collapsed, search_notes, hide_search, focus_note, diag])
        .setup(|app| {
            let dir = std::env::var_os("STICKY_DATA_DIR")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_data_dir()?);
            let _ = std::fs::create_dir_all(&dir);
            let _ = LOG_PATH.set(dir.join("sticky-note.log"));
            log(format!("start: data dir {}", dir.display()));

            let store = Store::load(&dir);
            if let Some(p) = desktop_layer::primary_rect() {
                if store.update(|d| d.migrate_to_top_right(p.right, p.top)) {
                    log("store: positions now anchored to primary monitor top-right (v2)");
                }
            }
            // 테이프 디자인(v3): 창이 테이프 여백만큼 위로 커진다. 배율은 주 모니터 기준.
            let margin = |m: f64| (m * scale_factor(app.handle())).round() as i32;
            if store.update(|d| d.migrate_to_tape(margin(note_windows::TAPE_MARGIN_V3))) {
                log("store: migrated to tape design (v3)");
            }
            // 테이프 각도 범위 확대(v4): 테이프 여백이 커진 만큼 창이 위로 커진다.
            let grow = margin(note_windows::TAPE_MARGIN) - margin(note_windows::TAPE_MARGIN_V3);
            if store.update(|d| d.migrate_tape_margin(grow)) {
                log("store: widened tape margin (v4)");
            }
            store.spawn_saver();
            spawn_daily_backup(store.clone());
            app.manage(store.clone());

            let purged = store.update(|d| {
                d.purge_trash(Utc::now(), chrono::Duration::days(TRASH_KEEP_DAYS)) > 0
            });
            if purged {
                log("store: purged old trash");
            }

            let handle = app.handle();
            // 환영 노트는 처음 실행할 때만(노트가 하나도 없을 때). 모두 휴지통에 있으면 띄우지 않는다.
            if store.read(|d| d.notes.is_empty()) {
                let note = new_note_record(handle, &store, None, WELCOME);
                store.update(|d| {
                    d.notes.push(note);
                    true
                });
            }
            let windows = app.state::<NoteWindows>();
            let host = desktop_layer::find_host();
            windows.set_layout(desktop_layer::Layout::current(host));
            if host.is_some() {
                for note in store.read(|d| d.live_notes().cloned().collect::<Vec<_>>()) {
                    windows.open(handle, &note);
                }
            } else {
                // 로그온 직후라 바탕화면이 아직 준비되지 않았다. 지금 열면 노트가 바탕화면에 붙지 못하고
                // 일반 창으로 떠 버린다. 감시 스레드가 바탕화면이 생기는 대로 연다.
                log("setup: desktop host not ready -> notes open when it appears");
            }
            apply_autostart(handle, store.read(|d| d.settings.autostart));
            setup_tray(app)?;
            note_windows::spawn_watchdog(handle.clone(), store);
            Ok(())
        })
        .on_window_event(|win, event| {
            let app = win.app_handle();
            match event {
                WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                    if let Some(id) = note_windows::label_to_id(win.label()) {
                        let store = app.state::<Arc<Store>>();
                        let windows = app.state::<NoteWindows>();
                        windows.sync_rect(&store, id);
                        if matches!(event, WindowEvent::Resized(_)) {
                            windows.apply_shape(app, id);
                        }
                    }
                }
                WindowEvent::Focused(false) => {
                    if win.label() == SEARCH_LABEL {
                        // 검색 창은 다른 곳을 누르면 숨긴다.
                        let just_shown = SEARCH_SHOWN_AT
                            .lock()
                            .unwrap()
                            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(500));
                        if just_shown {
                            log("search: lost focus right after showing -> keep");
                        } else {
                            log("search: lost focus -> hide");
                            let _ = win.hide();
                        }
                    } else if let Some(id) = note_windows::label_to_id(win.label()) {
                        app.state::<NoteWindows>().unfloat_on_blur(id);
                    }
                }
                WindowEvent::Destroyed => {
                    log(format!("window destroyed: {}", win.label()));
                    app.state::<NoteWindows>().forget_label(win.label());
                }
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app, event| match event {
        // 창이 모두 사라져도(탐색기 재시작 등) 앱은 트레이에 살아 있어야 한다.
        RunEvent::ExitRequested { api, code: None, .. } => {
            log("exit requested without code -> prevented");
            api.prevent_exit();
        }
        RunEvent::ExitRequested { code: Some(code), .. } => {
            log(format!("exit requested with code {code}"));
        }
        RunEvent::Exit => shutdown(app),
        _ => {}
    });
}
