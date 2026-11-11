# Sticky Note

Windows 바탕화면에 붙여 두는 메모·할 일 노트입니다. 노트는 아이콘 위, 일반 앱 창 아래에 있고, Win+D(바탕화면 보기)에도 사라지지 않습니다.

Tauri 2(Rust)와 TypeScript로 만들었고, 편집기는 TipTap, 글꼴은 Pretendard를 씁니다.

## 주요 기능

- **바탕화면 고정**: 노트가 바탕화면 레이어에 붙어 있어 다른 창을 가리지 않고, 바탕화면 보기에서도 그대로 보입니다.
- **메모와 할 일을 한 노트에**: `[ ] `로 체크박스 줄을 만들고, 마크다운 서식은 입력하는 대로 적용됩니다.
- **6가지 색 노트**: 색을 골라 두면 새 노트도 같은 색으로 열립니다.
- **휴지통과 자동 백업**: 지운 노트는 30일 동안 복구할 수 있고, 하루 한 번 백업을 남깁니다.
- **검색**: 모든 노트의 내용을 한 창에서 찾습니다.
- **트레이 상주**: Windows 시작 시 자동 실행되고 트레이 아이콘으로 다룹니다.

## 설치

아직 배포 파일은 없습니다. 아래 [개발](#개발) 항목의 `npm run tauri build`로 설치 파일(NSIS)을 만들어 실행하세요.

## 쓰는 법

| 하고 싶은 것 | 방법 |
|---|---|
| 새 노트 | 트레이 아이콘 왼쪽 클릭, 노트 헤더의 ＋ |
| 할 일 줄 만들기 | 줄 처음에 `[ ] ` 입력, 또는 Ctrl+L |
| 완료 표시 | 체크박스 클릭, 또는 Ctrl+Enter |
| 서식 | `# 제목`, `**굵게**`, `*기울임*`, `- 목록` (입력하면 바로 적용) |
| 링크 열기 | Ctrl+클릭 |
| 옮기기 / 크기 조절 | 헤더 드래그 / 오른쪽 아래 모서리 드래그 |
| 접기 / 펼치기 | 헤더 더블클릭 |
| 색 바꾸기 | 헤더의 ● → 6색 중 선택 (새 노트는 마지막 색을 이어받음) |
| 지우기 | 헤더의 × (내용이 있으면 휴지통, 비어 있으면 바로 삭제) |
| 복구 | 트레이 오른쪽 클릭 › 최근 삭제 (30일 보관) |
| 검색 | 트레이 오른쪽 클릭 › 검색…, 또는 `sticky-note.exe --search` |
| 자동 실행 끄기 / 종료 | 트레이 오른쪽 클릭 › Windows 시작 시 실행 / 종료 |

## 데이터

- 노트: `%APPDATA%\com.sticky.note\notes.json` (입력 후 0.5초 안에 자동 저장)
- 백업: 같은 폴더의 `notes.backup-YYYYMMDD.json` (하루 한 번, 최근 7개)
- 로그: 같은 폴더의 `sticky-note.log`

## 개발

필요한 것: Node.js, Rust(stable-msvc), Visual Studio Build Tools(C++), WebView2 런타임.

```powershell
npm install
npm run tauri dev                      # 개발 실행
cd src-tauri; cargo test               # 단위 테스트
npm run tauri build                    # 설치 파일: src-tauri\target\release\bundle\nsis\
npm run tauri build -- --no-bundle     # 실행 파일만: src-tauri\target\release\sticky-note.exe
```

- 테스트용 데이터 폴더: 환경변수 `STICKY_DATA_DIR`. 지정하면 Windows 시작 프로그램 등록은 건드리지 않습니다.
- 아이콘 원본은 `app-icon.svg`. 바꾼 뒤 `npx tauri icon app-icon.svg`로 다시 만듭니다(android·ios 폴더는 지워도 됩니다).
- 설계와 결정 기록: [`docs/PLAN.md`](docs/PLAN.md)

## 구조

| 파일 | 역할 |
|---|---|
| `src-tauri/src/desktop_layer.rs` | Win32: 바탕화면 레이어 찾기·붙이기·떼기, 좌표 변환 |
| `src-tauri/src/note_windows.rs` | 노트 창 관리, 드래그, 접기, 감시 스레드(재부착·재생성) |
| `src-tauri/src/store.rs` | `notes.json` 저장소, 휴지통, 검색, 백업 (단위 테스트) |
| `src-tauri/src/lib.rs` | 커맨드, 트레이, 검색 창, 자동 실행, 시작·종료 |
| `src/main.ts`, `src/editor.ts` | 노트 창 UI, TipTap 편집기 |
| `src/search.ts` | 검색 창 UI |
