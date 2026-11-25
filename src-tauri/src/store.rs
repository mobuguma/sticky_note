//! `notes.json` 하나에 모든 노트를 저장하는 저장소.
//!
//! - 파일을 읽고 쓰는 쪽은 이 모듈 하나뿐이다. 노트 창들은 커맨드로 변경을 보낸다.
//! - 변경이 생기면 500ms 디바운스 후 저장 스레드가 쓴다.
//! - 쓰기는 임시 파일에 쓴 뒤 rename으로 교체한다(원자적 쓰기).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::log;

const DEBOUNCE: Duration = Duration::from_millis(500);

/// 노트 테마: 8색 × 2형(채움형 `<색>`, 라인형 `<색>-line`). 팔레트에 놓이는 순서다.
/// 실제 색 값은 프론트 CSS(`src/themes.css`)에 있다.
pub const COLORS: [&str; 16] = [
    "peach-line", "yellow-line", "green-line", "mint-line", "blue-line", "purple-line", "pink-line", "beige-line",
    "peach", "yellow", "green", "mint", "blue", "purple", "pink", "beige",
];
/// 새 노트·첫 실행의 기본 테마
pub const DEFAULT_COLOR: &str = "yellow";
/// 테이프 각도 범위(도). 노트를 만들 때 이 안에서 무작위로 정하고 바꾸지 않는다.
pub const TAPE_ANGLE_MAX: f64 = 12.0;

/// -12.00 ~ +12.00도 사이의 무작위 각도(0.01도 단위).
pub fn random_tape_angle() -> f64 {
    let r = ulid::Ulid::generate().random();
    let max = (TAPE_ANGLE_MAX * 100.0) as i64; // 0.01도 단위
    // 정수로 고른 뒤 한 번만 나눠 0.01 단위 값으로 저장되게 한다(1.5500000000000007 같은 오차 없이).
    ((r % (2 * max + 1) as u128) as i64 - max) as f64 / 100.0
}
pub const FILE_NAME: &str = "notes.json";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    /// 마크다운 원문
    pub content: String,
    pub color: String,
    /// 주 모니터 오른쪽 끝에서 노트 오른쪽 끝까지 거리(물리 픽셀, 왼쪽으로 갈수록 +).
    /// 위치를 주 모니터 오른쪽 위 모서리 기준으로 저장해서, 모니터를 붙이거나 떼도,
    /// 주 모니터 해상도가 바뀌어도 그 모서리에서 같은 거리에 나타난다.
    #[serde(default)]
    pub right: i32,
    /// 주 모니터 위 끝에서 노트 위 끝까지 거리(물리 픽셀, 아래로 갈수록 +)
    #[serde(default)]
    pub top: i32,
    /// 버전 1 파일의 화면 좌표(노트 왼쪽 위). 불러온 뒤 `Data::migrate_to_top_right`가
    /// right/top으로 바꾸고 비운다. 파일에는 다시 쓰지 않는다.
    #[serde(default, rename = "x", skip_serializing)]
    pub legacy_x: Option<i32>,
    #[serde(default, rename = "y", skip_serializing)]
    pub legacy_y: Option<i32>,
    pub width: i32,
    pub height: i32,
    #[serde(default)]
    pub collapsed: bool,
    /// 테이프 각도(도, 시계 방향 +). 만들 때 정하고 바꾸지 않는다.
    #[serde(default)]
    pub tape_angle: f64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub last_color: String,
    pub autostart: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { last_color: DEFAULT_COLOR.into(), autostart: true }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Data {
    pub version: u32,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub notes: Vec<Note>,
}

impl Default for Data {
    fn default() -> Self {
        Self { version: 4, settings: Settings::default(), notes: Vec::new() }
    }
}

impl Data {
    /// 버전 1(화면 좌표) 파일을 버전 2(주 모니터 오른쪽 위 기준)로 바꾼다.
    /// `primary_right`·`primary_top`은 지금 주 모니터의 오른쪽 끝·위 끝(화면 좌표). 바꿨으면 true.
    pub fn migrate_to_top_right(&mut self, primary_right: i32, primary_top: i32) -> bool {
        if self.version >= 2 {
            return false;
        }
        for n in &mut self.notes {
            if let (Some(x), Some(y)) = (n.legacy_x.take(), n.legacy_y.take()) {
                n.right = primary_right - (x + n.width);
                n.top = y - primary_top;
            }
        }
        self.version = 2;
        true
    }

    /// 버전 2 파일을 버전 3(테이프 디자인)으로 바꾼다. 바꿨으면 true.
    /// - 창이 테이프가 노트 위로 튀어나온 만큼(`tape_margin`, 물리 픽셀) 위로 커졌으므로,
    ///   노트가 화면에서 제자리에 보이도록 top을 그만큼 올리고 height를 늘린다.
    /// - 옛 색 이름을 새 테마 이름으로 바꾼다(pink=살구 → peach, gray=오트밀 → beige).
    ///   나머지 넷은 이름과 색이 그대로다. 모르는 값은 기본 테마로 돌린다.
    /// - 테이프 각도를 정한다.
    pub fn migrate_to_tape(&mut self, tape_margin: i32) -> bool {
        // 버전 1은 먼저 버전 2(위치 기준 변경)를 거쳐야 한다.
        if self.version != 2 {
            return false;
        }
        let rename = |c: &str| -> String {
            match c {
                "pink" => "peach".into(),
                "gray" => "beige".into(),
                c if COLORS.contains(&c) => c.into(),
                _ => DEFAULT_COLOR.into(),
            }
        };
        for n in &mut self.notes {
            n.top -= tape_margin;
            n.height += tape_margin;
            n.color = rename(&n.color);
            n.tape_angle = random_tape_angle();
        }
        self.settings.last_color = rename(&self.settings.last_color);
        self.version = 3;
        true
    }

    /// 버전 3 파일을 버전 4로 바꾼다. 바꿨으면 true.
    /// 테이프 각도 범위를 ±8도에서 ±12도로 넓히며 테이프 여백이 커졌다.
    /// 노트가 화면에서 제자리에 보이도록 top을 늘어난 여백(`grow`, 물리 픽셀)만큼 올리고 height를 늘린다.
    /// 이미 정해진 테이프 각도는 그대로 둔다.
    pub fn migrate_tape_margin(&mut self, grow: i32) -> bool {
        if self.version != 3 {
            return false;
        }
        for n in &mut self.notes {
            n.top -= grow;
            n.height += grow;
        }
        self.version = 4;
        true
    }

    pub fn note(&self, id: &str) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }
    pub fn note_mut(&mut self, id: &str) -> Option<&mut Note> {
        self.notes.iter_mut().find(|n| n.id == id)
    }
    /// 휴지통에 있지 않은 노트
    pub fn live_notes(&self) -> impl Iterator<Item = &Note> {
        self.notes.iter().filter(|n| n.deleted_at.is_none())
    }

    /// 노트 색을 바꾸고, 새 노트가 이어받을 "마지막 색"으로 기억한다.
    /// 허용된 색이 아니거나 노트가 없으면 false.
    pub fn set_color(&mut self, id: &str, color: &str) -> bool {
        if !COLORS.contains(&color) {
            return false;
        }
        let Some(n) = self.note_mut(id) else { return false };
        n.color = color.to_string();
        self.settings.last_color = color.to_string();
        true
    }

    /// 휴지통에 있는 노트. 최근에 지운 것부터.
    pub fn trashed(&self) -> Vec<&Note> {
        let mut v: Vec<&Note> = self.notes.iter().filter(|n| n.deleted_at.is_some()).collect();
        v.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at));
        v
    }

    /// 노트를 지운다. 내용이 비어 있으면 휴지통을 거치지 않고 바로 없앤다.
    pub fn trash(&mut self, id: &str, now: DateTime<Utc>) -> TrashResult {
        let Some(idx) = self.notes.iter().position(|n| n.id == id && n.deleted_at.is_none()) else {
            return TrashResult::NotFound;
        };
        if self.notes[idx].content.trim().is_empty() {
            self.notes.remove(idx);
            TrashResult::Removed
        } else {
            self.notes[idx].deleted_at = Some(now);
            TrashResult::Trashed
        }
    }

    /// 휴지통에서 꺼낸다. 꺼냈으면 true.
    pub fn restore(&mut self, id: &str) -> bool {
        match self.notes.iter_mut().find(|n| n.id == id && n.deleted_at.is_some()) {
            Some(n) => {
                n.deleted_at = None;
                true
            }
            None => false,
        }
    }

    /// 휴지통에 `max_age`보다 오래 있던 노트를 영구 삭제한다. 지운 개수를 돌려준다.
    pub fn purge_trash(&mut self, now: DateTime<Utc>, max_age: chrono::Duration) -> usize {
        let before = self.notes.len();
        self.notes.retain(|n| match n.deleted_at {
            Some(t) => now - t < max_age,
            None => true,
        });
        before - self.notes.len()
    }
}

/// `notes.backup-YYYYMMDD.json`을 날짜순으로 정렬해 최근 `keep`개만 남긴다.
fn prune_backups(dir: &Path, keep: usize) -> std::io::Result<()> {
    let mut backups: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("notes.backup-") && n.ends_with(".json"))
        })
        .collect();
    backups.sort(); // 이름에 날짜가 YYYYMMDD로 들어 있어 이름순 = 날짜순
    let excess = backups.len().saturating_sub(keep);
    for old in &backups[..excess] {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub id: String,
    pub color: String,
    pub title: String,
    /// 일치한 부분 주변 글자. 검색어가 비어 있으면 빈 문자열.
    pub snippet: String,
}

/// 마크다운 기호를 뗀 줄들. 검색과 제목 추출이 같은 규칙을 쓴다.
fn plain_lines(content: &str) -> impl Iterator<Item = String> + '_ {
    content.lines().map(|l| {
        let mut s = l.trim();
        for prefix in ["- [ ] ", "- [x] ", "- [X] ", "[ ] ", "[x] ", "- ", "* ", "+ "] {
            if let Some(rest) = s.strip_prefix(prefix) {
                s = rest;
                break;
            }
        }
        s.trim_start_matches('#').trim().replace(['*', '\\'], "")
    })
}

impl Data {
    /// 휴지통에 없는 노트에서 `query`를 찾는다(대소문자 무시). 최근에 고친 노트부터.
    /// 검색어가 비어 있으면 모든 노트를 돌려준다(노트 목록으로 쓰도록).
    pub fn search(&self, query: &str) -> Vec<SearchHit> {
        let q: Vec<char> = query.trim().chars().map(lower).collect();
        let mut notes: Vec<&Note> = self.live_notes().collect();
        notes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        notes
            .into_iter()
            .filter_map(|n| {
                let title = note_title(&n.content, 40);
                let snippet = if q.is_empty() {
                    String::new()
                } else {
                    let text: Vec<char> = plain_lines(&n.content)
                        .filter(|l| !l.is_empty())
                        .collect::<Vec<_>>()
                        .join(" / ")
                        .chars()
                        .collect();
                    let at = find_chars(&text, &q)?;
                    let start = at.saturating_sub(15);
                    let end = (at + q.len() + 25).min(text.len());
                    let mut s: String = text[start..end].iter().collect();
                    if start > 0 {
                        s.insert(0, '…');
                    }
                    if end < text.len() {
                        s.push('…');
                    }
                    s
                };
                Some(SearchHit { id: n.id.clone(), color: n.color.clone(), title, snippet })
            })
            .collect()
    }
}

/// 글자 수가 바뀌지 않는 소문자 변환(위치 계산이 어긋나지 않게)
fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn find_chars(text: &[char], q: &[char]) -> Option<usize> {
    if q.len() > text.len() {
        return None;
    }
    (0..=text.len() - q.len()).find(|&i| text[i..i + q.len()].iter().zip(q).all(|(a, b)| lower(*a) == *b))
}

#[derive(Debug, PartialEq, Eq)]
pub enum TrashResult {
    /// 휴지통으로 옮김
    Trashed,
    /// 내용이 없어서 바로 삭제함
    Removed,
    NotFound,
}

/// 메뉴 등에 보여 줄 노트 제목: 내용이 있는 첫 줄에서 마크다운 기호를 떼고 `max`자로 자른다.
pub fn note_title(content: &str, max: usize) -> String {
    let line = plain_lines(content)
        .find(|l| !l.is_empty())
        .unwrap_or_else(|| "(빈 노트)".into());
    if line.chars().count() > max {
        let cut: String = line.chars().take(max).collect();
        format!("{cut}…")
    } else {
        line
    }
}

pub struct Store {
    path: PathBuf,
    data: Mutex<Data>,
    /// 마지막 변경 시각. None이면 저장할 것이 없다.
    pending: Mutex<Option<Instant>>,
    wake: Condvar,
    /// 저장 스레드와 flush가 동시에 쓰지 않게 막는다.
    write_lock: Mutex<()>,
}

impl Store {
    pub fn load(dir: &Path) -> Arc<Store> {
        let _ = std::fs::create_dir_all(dir);
        let path = dir.join(FILE_NAME);
        let data = match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Data>(&text) {
                Ok(d) => d,
                Err(e) => {
                    // 깨진 파일은 지우지 않고 옆에 보관한 뒤 새로 시작한다.
                    let ts = Utc::now().format("%Y%m%d-%H%M%S");
                    let bad = dir.join(format!("notes.corrupt-{ts}.json"));
                    let _ = std::fs::rename(&path, &bad);
                    log(format!("store: parse error ({e}); moved to {}", bad.display()));
                    Data::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Data::default(),
            Err(e) => {
                log(format!("store: read error ({e}); starting empty"));
                Data::default()
            }
        };
        log(format!("store: loaded {} notes from {}", data.notes.len(), path.display()));
        Arc::new(Store {
            path,
            data: Mutex::new(data),
            pending: Mutex::new(None),
            wake: Condvar::new(),
            write_lock: Mutex::new(()),
        })
    }

    pub fn read<R>(&self, f: impl FnOnce(&Data) -> R) -> R {
        f(&self.data.lock().unwrap())
    }

    /// 데이터를 바꾼다. `f`가 true를 돌려주면 저장을 예약한다.
    pub fn update(&self, f: impl FnOnce(&mut Data) -> bool) -> bool {
        let changed = f(&mut self.data.lock().unwrap());
        if changed {
            *self.pending.lock().unwrap() = Some(Instant::now());
            self.wake.notify_all();
        }
        changed
    }

    /// 예약된 저장이 있으면 지금 바로 쓴다(종료 직전 등).
    pub fn flush(&self) {
        let had = self.pending.lock().unwrap().take().is_some();
        if had {
            self.write();
        }
    }

    fn write(&self) {
        let _guard = self.write_lock.lock().unwrap();
        let json = {
            let data = self.data.lock().unwrap();
            match serde_json::to_string_pretty(&*data) {
                Ok(s) => s,
                Err(e) => {
                    log(format!("store: serialize error: {e}"));
                    return;
                }
            }
        };
        let tmp = self.path.with_extension("json.tmp");
        let result = std::fs::write(&tmp, json.as_bytes()).and_then(|_| std::fs::rename(&tmp, &self.path));
        if let Err(e) = result {
            log(format!("store: write error: {e}"));
            // 다음 변경 때 다시 시도하도록 예약을 되살린다.
            *self.pending.lock().unwrap() = Some(Instant::now());
        }
    }

    /// 오늘 날짜의 백업(`notes.backup-YYYYMMDD.json`)이 없으면 만들고, 오래된 백업은 `keep`개만 남긴다.
    /// 백업을 새로 만들었으면 true.
    pub fn backup_daily(&self, today: chrono::NaiveDate, keep: usize) -> std::io::Result<bool> {
        let dir = self.path.parent().unwrap_or(Path::new("."));
        let target = dir.join(format!("notes.backup-{}.json", today.format("%Y%m%d")));
        let mut created = false;
        if !target.exists() {
            // 아직 저장되지 않은 변경이 있으면 먼저 써서 최신 상태를 백업한다.
            self.flush();
            if self.path.exists() {
                std::fs::copy(&self.path, &target)?;
                created = true;
            }
        }
        prune_backups(dir, keep)?;
        Ok(created)
    }

    /// 디바운스 저장 스레드를 띄운다.
    pub fn spawn_saver(self: &Arc<Self>) {
        let store = Arc::clone(self);
        std::thread::spawn(move || {
            let mut pending = store.pending.lock().unwrap();
            loop {
                match *pending {
                    None => pending = store.wake.wait(pending).unwrap(),
                    Some(t) => {
                        let elapsed = t.elapsed();
                        if elapsed >= DEBOUNCE {
                            *pending = None;
                            drop(pending);
                            store.write();
                            pending = store.pending.lock().unwrap();
                        } else {
                            pending = store.wake.wait_timeout(pending, DEBOUNCE - elapsed).unwrap().0;
                        }
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: &str) -> Note {
        let now = Utc::now();
        Note {
            id: id.into(),
            content: "# 제목\n\n- [ ] 할 일".into(),
            color: "yellow".into(),
            right: 10,
            top: 20,
            legacy_x: None,
            legacy_y: None,
            width: 300,
            height: 200,
            collapsed: false,
            tape_angle: 0.0,
            created_at: now,
            updated_at: now,
            deleted_at: None,
        }
    }

    const V1_FILE: &str = r#"{
      "version": 1,
      "settings": { "lastColor": "pink", "autostart": true },
      "notes": [{
        "id": "a", "content": "memo", "color": "yellow",
        "x": 2000, "y": 100, "width": 300, "height": 240,
        "createdAt": "2026-11-07T03:32:06Z", "updatedAt": "2026-11-07T03:32:06Z"
      }]
    }"#;

    #[test]
    fn v1_positions_migrate_to_top_right_anchor() {
        let mut d: Data = serde_json::from_str(V1_FILE).unwrap();
        // 주 모니터 2560px: 노트 오른쪽 끝(2300)에서 260px, 위에서 100px
        assert!(d.migrate_to_top_right(2560, 0));
        assert_eq!(d.version, 2);
        let n = d.note("a").unwrap();
        assert_eq!((n.right, n.top, n.width, n.height), (260, 100, 300, 240));
        assert_eq!((n.legacy_x, n.legacy_y), (None, None));
        // 한 번만 바꾼다
        assert!(!d.migrate_to_top_right(1920, 0));
        assert_eq!(d.note("a").unwrap().right, 260);
    }

    #[test]
    fn v2_file_does_not_write_screen_coords() {
        let mut d: Data = serde_json::from_str(V1_FILE).unwrap();
        d.migrate_to_top_right(2560, 0);
        let text = serde_json::to_string(&d).unwrap();
        assert!(text.contains("\"right\":260") && text.contains("\"top\":100"));
        assert!(!text.contains("\"x\"") && !text.contains("\"y\""));
        assert_eq!(Data::default().version, 4);
    }

    const V2_FILE: &str = r#"{
      "version": 2,
      "settings": { "lastColor": "gray", "autostart": true },
      "notes": [
        { "id": "a", "content": "", "color": "pink", "right": 10, "top": 100, "width": 300, "height": 240,
          "createdAt": "2026-11-07T03:32:06Z", "updatedAt": "2026-11-07T03:32:06Z" },
        { "id": "b", "content": "", "color": "blue", "right": 10, "top": 100, "width": 300, "height": 240,
          "createdAt": "2026-11-07T03:32:06Z", "updatedAt": "2026-11-07T03:32:06Z" },
        { "id": "c", "content": "", "color": "weird", "right": 10, "top": 100, "width": 300, "height": 240,
          "createdAt": "2026-11-07T03:32:06Z", "updatedAt": "2026-11-07T03:32:06Z" }
      ]
    }"#;

    #[test]
    fn v2_migrates_to_tape_design() {
        let mut d: Data = serde_json::from_str(V2_FILE).unwrap();
        assert!(d.migrate_to_tape(23));
        assert_eq!(d.version, 3);
        let a = d.note("a").unwrap();
        // 창이 테이프만큼 위로 커져도 노트 본체는 제자리
        assert_eq!((a.top, a.height, a.width, a.right), (77, 263, 300, 10));
        assert_eq!(a.color, "peach");
        assert_eq!(d.note("b").unwrap().color, "blue");
        assert_eq!(d.note("c").unwrap().color, DEFAULT_COLOR);
        assert_eq!(d.settings.last_color, "beige");
        for n in &d.notes {
            assert!(n.tape_angle.abs() <= TAPE_ANGLE_MAX);
        }
        // 한 번만 바꾼다
        assert!(!d.migrate_to_tape(23));
        assert_eq!(d.note("a").unwrap().top, 77);
    }

    #[test]
    fn v3_widens_tape_margin() {
        let mut d: Data = serde_json::from_str(V2_FILE).unwrap();
        assert!(!d.migrate_tape_margin(2), "버전 2는 먼저 버전 3을 거친다");
        assert!(d.migrate_to_tape(23));
        let angle = d.note("a").unwrap().tape_angle;
        assert!(d.migrate_tape_margin(2));
        assert_eq!(d.version, 4);
        let a = d.note("a").unwrap();
        assert_eq!((a.top, a.height, a.width, a.right), (75, 265, 300, 10));
        assert_eq!(a.tape_angle, angle, "각도는 그대로");
        // 한 번만 바꾼다
        assert!(!d.migrate_tape_margin(2));
        assert_eq!(d.note("a").unwrap().top, 75);
    }

    #[test]
    fn tape_angles_stay_in_range() {
        for _ in 0..2000 {
            let a = random_tape_angle();
            assert!((-TAPE_ANGLE_MAX..=TAPE_ANGLE_MAX).contains(&a), "{a}");
            assert_eq!(a, (a * 100.0).round() / 100.0, "0.01도 단위: {a}");
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sticky-store-test-{name}-{}", ulid::Ulid::generate()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn save_and_reload_roundtrip() {
        let dir = temp_dir("roundtrip");
        let store = Store::load(&dir);
        store.update(|d| {
            d.notes.push(sample("A"));
            true
        });
        store.flush();
        let again = Store::load(&dir);
        assert_eq!(again.read(|d| d.notes.clone()), vec![sample_with_times(&store, "A")]);
        assert!(!dir.join("notes.json.tmp").exists());
    }

    fn sample_with_times(store: &Store, id: &str) -> Note {
        store.read(|d| d.note(id).cloned().unwrap())
    }

    #[test]
    fn debounced_saver_writes_file() {
        let dir = temp_dir("saver");
        let store = Store::load(&dir);
        store.spawn_saver();
        store.update(|d| {
            d.notes.push(sample("B"));
            true
        });
        assert!(!dir.join(FILE_NAME).exists(), "디바운스 전에는 쓰지 않아야 한다");
        std::thread::sleep(Duration::from_millis(900));
        let text = std::fs::read_to_string(dir.join(FILE_NAME)).unwrap();
        assert!(text.contains("\"id\": \"B\""));
    }

    #[test]
    fn corrupt_file_is_kept_aside() {
        let dir = temp_dir("corrupt");
        std::fs::write(dir.join(FILE_NAME), "{ not json").unwrap();
        let store = Store::load(&dir);
        assert_eq!(store.read(|d| d.notes.len()), 0);
        let kept = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().starts_with("notes.corrupt-"));
        assert!(kept, "깨진 파일은 notes.corrupt-*.json으로 보관해야 한다");
    }

    #[test]
    fn trash_restore_and_purge() {
        let mut d = Data::default();
        let mut empty = sample("EMPTY");
        empty.content = "  \n".into();
        d.notes.push(sample("A"));
        d.notes.push(empty);
        let now = Utc::now();

        assert_eq!(d.trash("A", now), TrashResult::Trashed);
        assert_eq!(d.trash("A", now), TrashResult::NotFound, "이미 휴지통에 있음");
        assert_eq!(d.trash("EMPTY", now), TrashResult::Removed);
        assert!(d.note("EMPTY").is_none(), "빈 노트는 바로 없어진다");
        assert_eq!(d.live_notes().count(), 0);
        assert_eq!(d.trashed().len(), 1);

        assert!(d.restore("A"));
        assert!(!d.restore("A"));
        assert_eq!(d.live_notes().count(), 1);

        d.trash("A", now - chrono::Duration::days(31));
        let mut recent = sample("B");
        recent.deleted_at = Some(now - chrono::Duration::days(2));
        d.notes.push(recent);
        assert_eq!(d.purge_trash(now, chrono::Duration::days(30)), 1);
        assert!(d.note("A").is_none(), "30일 지난 노트는 영구 삭제");
        assert!(d.note("B").is_some(), "30일 안 된 노트는 남는다");
    }

    #[test]
    fn set_color_updates_note_and_last_color() {
        let mut d = Data::default();
        d.notes.push(sample("A"));
        assert!(d.set_color("A", "pink"));
        assert_eq!(d.note("A").unwrap().color, "pink");
        assert_eq!(d.settings.last_color, "pink");

        assert!(!d.set_color("A", "red"), "목록에 없는 색은 거부");
        assert!(!d.set_color("NOPE", "blue"), "없는 노트는 거부");
        assert_eq!(d.note("A").unwrap().color, "pink");
        assert_eq!(d.settings.last_color, "pink");
    }

    #[test]
    fn search_finds_matches_case_insensitive_and_skips_trash() {
        let mut d = Data::default();
        let mut a = sample("A");
        a.content = "# 장보기\n- [ ] 우유\n- [x] Eggs 12개".into();
        let mut b = sample("B");
        b.content = "회의 메모\n다음 주 우유 회사 미팅".into();
        b.updated_at = a.updated_at + chrono::Duration::seconds(5);
        let mut c = sample("C");
        c.content = "우유 (지운 노트)".into();
        c.deleted_at = Some(Utc::now());
        d.notes.extend([a, b, c]);

        let hits = d.search("우유");
        assert_eq!(hits.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), ["B", "A"], "최근 수정순, 휴지통 제외");
        assert_eq!(hits[1].title, "장보기");
        assert!(hits[1].snippet.contains("우유"));
        assert!(!hits[1].snippet.contains("- ["), "스니펫에는 마크다운 기호가 없다");

        assert_eq!(d.search("eggs").len(), 1, "대소문자 무시");
        assert!(d.search("없는말").is_empty());
        assert_eq!(d.search("  ").len(), 2, "빈 검색어는 전체 목록");
    }

    #[test]
    fn search_snippet_is_trimmed_around_match() {
        let mut d = Data::default();
        let mut a = sample("A");
        a.content = format!("{}찾는말{}", "가".repeat(40), "나".repeat(40));
        d.notes.push(a);
        let s = &d.search("찾는말")[0].snippet;
        assert!(s.starts_with('…') && s.ends_with('…'));
        assert!(s.contains("찾는말"));
        assert!(s.chars().count() < 50);
    }

    #[test]
    fn daily_backup_once_per_day_and_keeps_last_seven() {
        let dir = temp_dir("backup");
        let store = Store::load(&dir);
        store.update(|d| {
            d.notes.push(sample("A"));
            true
        });
        // 아직 파일로 쓰이지 않은 변경도 백업에 들어가야 한다.
        let day = |n: u32| chrono::NaiveDate::from_ymd_opt(2026, 11, n).unwrap();
        assert!(store.backup_daily(day(1), 7).unwrap());
        let first = std::fs::read_to_string(dir.join("notes.backup-20261101.json")).unwrap();
        assert!(first.contains("\"id\": \"A\""));
        assert!(!store.backup_daily(day(1), 7).unwrap(), "같은 날에는 다시 만들지 않는다");

        for n in 2..=9 {
            store.backup_daily(day(n), 7).unwrap();
        }
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("notes.backup-"))
            .collect();
        names.sort();
        assert_eq!(names.len(), 7);
        assert_eq!(names.first().unwrap(), "notes.backup-20261103.json", "가장 오래된 것부터 지운다");
        assert_eq!(names.last().unwrap(), "notes.backup-20261109.json");
        assert!(dir.join(FILE_NAME).exists(), "본 파일은 지우지 않는다");
    }

    #[test]
    fn titles() {
        assert_eq!(note_title("# 장보기\n- [ ] 우유", 30), "장보기");
        assert_eq!(note_title("\n\n- [x] **우유** 사기", 30), "우유 사기");
        assert_eq!(note_title("   \n", 30), "(빈 노트)");
        assert_eq!(note_title("가나다라마바사", 3), "가나다…");
        assert_eq!(note_title("줄 처음에 \\[ \\] 입력", 30), "줄 처음에 [ ] 입력");
    }

    #[test]
    fn unchanged_update_does_not_schedule_write() {
        let dir = temp_dir("nochange");
        let store = Store::load(&dir);
        assert!(!store.update(|_| false));
        store.flush();
        assert!(!dir.join(FILE_NAME).exists());
    }
}
