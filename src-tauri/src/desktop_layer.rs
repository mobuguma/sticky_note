//! 노트 창을 Windows 바탕화면 레이어(아이콘 뷰를 품은 창)에 붙이는 모듈.
//!
//! Windows 셸 구조는 문서화되지 않았고 버전마다 다르다.
//! - 24H2 이전: 최상위 `WorkerW` 중 하나가 `SHELLDLL_DefView`를 품는다(아이콘이 많을 때) 또는 `Progman`이 품는다.
//! - 24H2 이후: `Progman`이 `SHELLDLL_DefView`와 `WorkerW`를 자식으로 품는다.
//!
//! 두 경우 모두 "`SHELLDLL_DefView`의 부모"를 호스트로 삼아 노트를 그 자식으로 붙이고,
//! Z-order를 `SHELLDLL_DefView` 위로 둔다.

use serde::Serialize;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// WS_POPUP → WS_CHILD로 바꾸고 호스트의 자식으로 붙인다.
    Child,
    /// 스타일은 그대로 두고 SetParent만 한다.
    Popup,
    /// 붙이지 않고 HWND_BOTTOM에만 둔다(대체 경로).
    Bottom,
}

impl Mode {
    pub fn from_env() -> Self {
        match std::env::var("STICKY_MODE").unwrap_or_default().as_str() {
            "popup" => Mode::Popup,
            "bottom" => Mode::Bottom,
            _ => Mode::Child,
        }
    }
}

pub fn hwnd_from_raw(raw: isize) -> HWND {
    HWND(raw as *mut core::ffi::c_void)
}

pub fn raw(h: HWND) -> isize {
    h.0 as isize
}

unsafe extern "system" fn enum_find_defview_host(top: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        if FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok() {
            *(lparam.0 as *mut HWND) = top;
            return BOOL(0); // 찾았으니 중단
        }
    }
    BOOL(1)
}

/// `SHELLDLL_DefView`를 품은 창(노트를 붙일 호스트)을 찾는다.
pub fn find_host() -> Option<HWND> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), PCWSTR::null()).ok()?;
        // 바탕화면용 WorkerW를 만들게 하는 비공개 메시지. 이미 있으면 아무 일도 하지 않는다.
        let mut result = 0usize;
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0xD),
            LPARAM(1),
            SMTO_NORMAL,
            1000,
            Some(&mut result),
        );
        if FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok() {
            return Some(progman);
        }
        let mut found = HWND::default();
        let _ = EnumWindows(
            Some(enum_find_defview_host),
            LPARAM(&mut found as *mut HWND as isize),
        );
        if found.is_invalid() { None } else { Some(found) }
    }
}

pub fn is_window(h: HWND) -> bool {
    unsafe { IsWindow(Some(h)).as_bool() }
}

pub fn parent_of(h: HWND) -> Option<HWND> {
    unsafe { GetParent(h).ok() }
}

fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// 노트를 호스트에 붙인다. `rect`는 화면 좌표(물리 픽셀)다.
pub fn attach(note: HWND, host: HWND, mode: Mode, rect: RECT) -> windows::core::Result<()> {
    unsafe {
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if mode == Mode::Bottom {
            SetWindowPos(
                note,
                Some(HWND_BOTTOM),
                rect.left,
                rect.top,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
            return Ok(());
        }
        if mode == Mode::Child {
            let style = GetWindowLongPtrW(note, GWL_STYLE);
            let style = (style & !(WS_POPUP.0 as isize)) | WS_CHILD.0 as isize;
            SetWindowLongPtrW(note, GWL_STYLE, style);
        }
        SetParent(note, Some(host))?;
        let mut pt = POINT { x: rect.left, y: rect.top };
        let _ = ScreenToClient(host, &mut pt);
        SetWindowPos(
            note,
            Some(HWND_TOP),
            pt.x,
            pt.y,
            w,
            h,
            SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        )?;
        Ok(())
    }
}

/// 노트가 호스트의 자식들 중 `SHELLDLL_DefView`보다 위에 있는지.
fn above_defview(note: HWND, host: HWND) -> Option<bool> {
    unsafe {
        let mut cur = GetWindow(host, GW_CHILD).ok()?;
        loop {
            if cur == note {
                return Some(true);
            }
            if class_name(cur) == "SHELLDLL_DefView" {
                return Some(false);
            }
            cur = GetWindow(cur, GW_HWNDNEXT).ok()?;
        }
    }
}

/// 노트를 다시 DefView 위로 올린다(아이콘 새로 고침 등으로 아래로 깔린 경우).
pub fn raise_within_host(note: HWND) {
    unsafe {
        let _ = SetWindowPos(
            note,
            Some(HWND_TOP),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// 현재 마우스 커서 위치(화면 좌표, 물리 픽셀)
pub fn cursor_pos() -> Option<(i32, i32)> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt).ok()? };
    Some((pt.x, pt.y))
}

/// 창의 왼쪽 위를 화면 좌표 (x, y)로 옮긴다. 자식 창이면 부모 기준 좌표로 바꿔서 옮긴다.
/// 크기와 Z-order는 그대로 둔다.
pub fn move_to(h: HWND, x: i32, y: i32) {
    let mut pt = POINT { x, y };
    unsafe {
        if let Some(parent) = parent_of(h) {
            if GetWindowLongPtrW(h, GWL_STYLE) & WS_CHILD.0 as isize != 0 {
                let _ = ScreenToClient(parent, &mut pt);
            }
        }
        let _ = SetWindowPos(
            h,
            None,
            pt.x,
            pt.y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// 위치는 그대로 두고 크기만 바꾼다(물리 픽셀).
pub fn resize(h: HWND, width: i32, height: i32) {
    unsafe {
        let _ = SetWindowPos(
            h,
            None,
            0,
            0,
            width,
            height,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// 창의 위치와 크기를 한 번에 바꾼다(화면 좌표, 물리 픽셀). 자식 창이면 부모 기준 좌표로 바꾼다.
/// 왼쪽·위쪽 변으로 크기를 조절할 때 쓴다(옮기기와 늘리기를 따로 하면 반대쪽 변이 흔들린다).
pub fn set_rect(h: HWND, rect: RECT) {
    let mut pt = POINT { x: rect.left, y: rect.top };
    unsafe {
        if let Some(parent) = parent_of(h) {
            if GetWindowLongPtrW(h, GWL_STYLE) & WS_CHILD.0 as isize != 0 {
                let _ = ScreenToClient(parent, &mut pt);
            }
        }
        let _ = SetWindowPos(
            h,
            None,
            pt.x,
            pt.y,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// 창 모양을 "노트 사각형 + 기울어진 테이프"로 자른다(창 기준 물리 픽셀).
/// `note_top`은 노트 사각형의 위 끝(그 위는 테이프가 튀어나오는 여백), `tape`는 테이프 외곽 다각형.
///
/// 바탕화면 레이어에 붙은 자식 창은 투명한 부분이 아래에 겹친 다른 노트가 아니라
/// 바탕화면(부모)을 비춘다. 그래서 테이프 둘레의 투명 여백이 겹친 노트 위에서
/// 배경 조각처럼 보인다. 창 영역 자체를 노트 모양으로 잘라 그 부분을 창에서 빼 버린다.
/// 크기가 바뀔 때마다 다시 호출해야 한다.
pub fn set_note_shape(h: HWND, note_top: i32, tape: &[(i32, i32)]) {
    use windows::Win32::Graphics::Gdi::{
        CombineRgn, CreatePolygonRgn, CreateRectRgn, DeleteObject, SetWindowRgn, RGN_OR, WINDING,
    };
    let Some(r) = screen_rect(h) else { return };
    let (w, hgt) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || hgt <= 0 {
        return;
    }
    let pts: Vec<POINT> = tape.iter().map(|&(x, y)| POINT { x, y }).collect();
    unsafe {
        // 끝 좌표는 포함되지 않는다.
        let rgn = CreateRectRgn(0, note_top, w, hgt);
        if pts.len() >= 3 {
            let poly = CreatePolygonRgn(&pts, WINDING);
            CombineRgn(Some(rgn), Some(rgn), Some(poly), RGN_OR);
            let _ = DeleteObject(poly.into());
        }
        // 성공하면 영역의 소유권은 시스템으로 넘어간다(따로 지우지 않는다).
        SetWindowRgn(h, Some(rgn), true);
    }
}

/// 바탕화면 레이어에서 잠시 떼어 일반 최상위 창으로 만들고 맨 앞으로 가져온다(검색 결과 보여 주기).
/// 다시 붙일 때는 `attach`를 쓴다.
pub fn detach_to_front(h: HWND) -> windows::core::Result<()> {
    unsafe {
        let rect = screen_rect(h).unwrap_or_default();
        // 문서 권장 순서: WS_CHILD를 WS_POPUP으로 바꾼 뒤 부모를 없앤다.
        let style = GetWindowLongPtrW(h, GWL_STYLE);
        let style = (style & !(WS_CHILD.0 as isize)) | WS_POPUP.0 as isize;
        SetWindowLongPtrW(h, GWL_STYLE, style);
        SetParent(h, None)?;
        SetWindowPos(
            h,
            Some(HWND_TOP),
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        )?;
        let _ = SetForegroundWindow(h);
        Ok(())
    }
}

/// 저장된 위치가 어느 모니터에도 걸치지 않으면(외부 모니터를 뺀 경우 등)
/// 주 모니터 작업 영역 안쪽으로 옮긴다. 크기는 유지한다.
pub fn fit_to_monitors(rect: RECT) -> RECT {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
        MonitorFromPoint, MonitorFromRect,
    };
    unsafe {
        if !MonitorFromRect(&rect, MONITOR_DEFAULTTONULL).is_invalid() {
            return rect;
        }
        let primary = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(primary, &mut info);
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        let (x, y) = (info.rcWork.left + 100, info.rcWork.top + 100);
        RECT { left: x, top: y, right: x + w, bottom: y + h }
    }
}

/// 창의 클라이언트 영역 왼쪽 위(화면 좌표). 자식 창의 위치는 이 점을 기준으로 정해진다.
pub fn client_origin(h: HWND) -> Option<(i32, i32)> {
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    let mut pt = POINT::default();
    unsafe { ClientToScreen(h, &mut pt).ok().ok()? };
    Some((pt.x, pt.y))
}

/// 주 모니터 전체 영역(화면 좌표, 물리 픽셀)
pub fn primary_rect() -> Option<RECT> {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
    };
    unsafe {
        let primary = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(primary, &mut info).ok().ok()?;
        Some(info.rcMonitor)
    }
}

/// 주 모니터 오른쪽 위 모서리 기준 거리(`right`, `top`)와 크기로 노트의 화면 영역을 구한다.
pub fn anchored_rect(primary: RECT, right: i32, top: i32, width: i32, height: i32) -> RECT {
    let r = primary.right - right;
    let t = primary.top + top;
    RECT { left: r - width, top: t, right: r, bottom: t + height }
}

/// 노트의 화면 영역을 주 모니터 오른쪽 위 모서리 기준 거리(`right`, `top`)로 바꾼다.
pub fn anchor_of(primary: RECT, rect: RECT) -> (i32, i32) {
    (primary.right - rect.right, rect.top - primary.top)
}

/// 노트 화면 위치를 좌우하는 화면 배치. 이게 바뀌면(모니터 연결·해제, 해상도 변경)
/// 저장된 위치로 노트를 다시 놓아야 한다.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub primary: RECT,
    /// 바탕화면 호스트의 클라이언트 원점. 왼쪽·위쪽에 모니터를 붙이면 호스트가 넓어지며 바뀌고,
    /// 자식으로 붙은 노트는 이 원점을 기준으로 위치를 지키므로 화면에서 함께 밀린다.
    pub host_origin: Option<(i32, i32)>,
}

impl Layout {
    pub fn current(host: Option<HWND>) -> Option<Layout> {
        Some(Layout { primary: primary_rect()?, host_origin: host.and_then(client_origin) })
    }
}

pub fn screen_rect(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).ok()? };
    Some(r)
}

#[derive(Serialize)]
pub struct Diag {
    pub mode: Mode,
    pub hwnd: isize,
    pub parent: Option<isize>,
    pub parent_class: Option<String>,
    pub host: Option<isize>,
    pub host_class: Option<String>,
    pub attached: bool,
    pub above_defview: Option<bool>,
    pub visible: bool,
    pub iconic: bool,
    pub is_child_style: bool,
    pub rect: Option<[i32; 4]>,
}

pub fn diag(note: HWND, mode: Mode) -> Diag {
    let parent = parent_of(note);
    let host = find_host();
    unsafe {
        let style = GetWindowLongPtrW(note, GWL_STYLE);
        Diag {
            mode,
            hwnd: raw(note),
            parent: parent.map(raw),
            parent_class: parent.map(class_name),
            host: host.map(raw),
            host_class: host.map(class_name),
            attached: parent.is_some() && parent == host,
            above_defview: host.and_then(|h| above_defview(note, h)),
            visible: IsWindowVisible(note).as_bool(),
            iconic: IsIconic(note).as_bool(),
            is_child_style: style & WS_CHILD.0 as isize != 0,
            rect: screen_rect(note).map(|r| [r.left, r.top, r.right, r.bottom]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{anchor_of, anchored_rect};
    use windows::Win32::Foundation::RECT;

    const PRIMARY: RECT = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };

    #[test]
    fn anchor_is_distance_from_primary_top_right() {
        let note = RECT { left: 2000, top: 100, right: 2300, bottom: 340 };
        assert_eq!(anchor_of(PRIMARY, note), (260, 100));
    }

    #[test]
    fn anchored_rect_roundtrips() {
        let r = anchored_rect(PRIMARY, 260, 100, 300, 240);
        assert_eq!((r.left, r.top, r.right, r.bottom), (2000, 100, 2300, 340));
    }

    #[test]
    fn keeps_distance_when_primary_resolution_changes() {
        // 주 모니터가 1920px로 바뀌어도 오른쪽 끝에서 260px 떨어진 자리에 둔다.
        let small = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let r = anchored_rect(small, 260, 100, 300, 240);
        assert_eq!((r.left, r.top, r.right, r.bottom), (1360, 100, 1660, 340));
    }
}
