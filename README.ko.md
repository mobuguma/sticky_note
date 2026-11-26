# Sticky Note

[English](README.md) | **한국어**

> Windows 바탕화면에 붙여 두는 메모·할 일 노트

[![platform](https://img.shields.io/badge/platform-Windows-0078D6?logo=windows&logoColor=white)](#설치)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](https://tauri.app)
[![Rust](https://img.shields.io/badge/Rust-2024-000?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![TypeScript](https://img.shields.io/badge/TypeScript-6-3178C6?logo=typescript&logoColor=white)](https://www.typescriptlang.org)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

노트는 바탕화면 아이콘 위, 일반 앱 창 아래에 붙어 있습니다.
다른 창을 가리지 않고, Win+D(바탕화면 보기)를 눌러도 사라지지 않습니다.
Tauri 2(Rust)와 TypeScript로 만들었고, 편집기는 TipTap, 글꼴은 Pretendard를 씁니다.

![할 일 체크, 새 노트와 마크다운, 색 바꾸기, 옮기기와 접기, 검색, 트레이로 새 노트 만들기를 보여 주는 데모](docs/demo.gif)

## 소개 📌

Sticky Note는 Windows 바탕화면에서 쓰는 스티키 노트 앱이에요.
그럼 세상에 널린 다른 스티키 노트 앱과 뭐가 다르냐고요?

**더 귀여워요.**
네, 그게 다예요. 🐣

음, 그래도 조금만 더 자랑하자면:

- 노트마다 마스킹 테이프가 붙어 있어요. 테이프는 노트마다 좌우 12° 안에서 제각각 기울어져 있어서 손으로 붙인 것 같아요.
- 색은 포근한 이름의 파스텔 여덟 가지예요. 살구, 버터, 세이지, 민트, 더스티 블루, 라벤더, 로즈, 오트밀.
- 색마다 두 가지 모양이 있어요. 색종이 같은 **채움형**(체크무늬 테이프)과 아이보리 종이에 도톰한 색 테두리를 두른 **라인형**(민무늬 테이프).
- 군더더기 없는 평평한 종이와 Pretendard 글꼴로 깔끔해요.

귀엽다고 허술하진 않아요. 쓰는 대로 저장하고, 지운 노트는 30일 동안 보관하고, 매일 백업해요.

## 주요 기능

- **바탕화면 고정**: 노트가 바탕화면 레이어에 붙어 있어 바탕화면 보기에서도 그대로 보입니다.
- **메모와 할 일을 한 노트에**: `[ ] `로 체크박스 줄을 만들고, 마크다운 서식은 입력하는 대로 적용됩니다.
- **16가지 테마**: 8색 × 채움형·라인형. 골라 두면 새 노트도 같은 테마로 열립니다.
- **작은 기본 크기**: 첫 노트는 200×200으로 열리고, 새 노트는 옆에 있는 노트와 같은 크기로 열립니다.
  크기는 네 변과 네 모서리 어디서든 바꿀 수 있습니다.
- **멀티 모니터 대응**: 위치를 주 모니터 오른쪽 위 모서리 기준으로 저장해서,
  다른 모니터를 연결하거나 빼도, 해상도를 바꿔도 노트가 제자리에 있습니다.
- **휴지통과 자동 백업**: 지운 노트는 30일 동안 복구할 수 있고, 하루 한 번 백업을 남깁니다.
- **검색**: 모든 노트의 내용을 한 창에서 찾습니다.
- **트레이 상주**: Windows에 로그인하면 바로 실행되고 트레이 아이콘으로 다룹니다.

## 설치

아직 배포 파일이 없어 소스에서 설치 파일을 만듭니다.
필요한 것: Node.js, Rust(stable-msvc), Visual Studio Build Tools(C++), WebView2 런타임.

```powershell
git clone https://github.com/mobuguma/sticky_note.git
cd sticky_note
npm install
npm run tauri build
```

`src-tauri\target\release\bundle\nsis\` 폴더에 생긴 설치 파일을 실행합니다.
현재 사용자 계정에만 설치되므로 관리자 권한이 필요 없습니다.

## 쓰는 법

| 하고 싶은 것 | 방법 |
|---|---|
| 새 노트 | 트레이 아이콘 왼쪽 클릭, 노트 상단 바의 ＋ (상단 바에 마우스를 올리면 아이콘이 나옵니다) |
| 할 일 줄 만들기 | 줄 처음에 `[ ] ` 입력, 또는 Ctrl+L |
| 완료 표시 | 체크박스 클릭, 또는 Ctrl+Enter |
| 서식 | `# 제목`, `**굵게**`, `*기울임*`, `- 목록` (입력하면 바로 적용) |
| 링크 열기 | Ctrl+클릭 |
| 옮기기 / 크기 조절 | 상단 바나 테이프 드래그 / 네 변이나 네 모서리 드래그 (최소 120×120) |
| 접기 / 펼치기 | 상단 바나 테이프 더블클릭 |
| 테마 바꾸기 | 상단 바의 ● → 16개 테마 중 선택 (새 노트는 마지막 테마를 이어받음) |
| 지우기 | 상단 바의 × (내용이 있으면 휴지통, 비어 있으면 바로 삭제) |
| 복구 | 트레이 오른쪽 클릭 › 최근 삭제 (30일 보관) |
| 검색 | 트레이 오른쪽 클릭 › 검색…, 또는 `sticky-note.exe --search` |
| 자동 실행 끄기 / 종료 | 트레이 오른쪽 클릭 › Windows 시작 시 실행 / 종료 |

## 데이터

모든 파일은 `%APPDATA%\com.sticky.note\`에 있습니다.

| 파일 | 내용 |
|---|---|
| `notes.json` | 노트 전체. 입력이 멈추고 1초 안에 자동 저장됩니다. |
| `notes.backup-YYYYMMDD.json` | 하루 한 번 만드는 백업. 최근 7개를 남깁니다. |
| `sticky-note.log` | 실행 로그 |

노트 위치는 주 모니터 오른쪽 위 모서리에서 잰 거리(`right`, `top`)로 저장합니다(파일 형식 버전 4).
위치와 크기는 노트 위로 튀어나온 테이프 여백까지 포함한 창 기준입니다.
예전 파일과 백업(버전 1~3)은 처음 불러올 때 자동으로 바뀌고, 노트는 같은 자리·같은 색으로 보입니다.
이 변경 이전 버전의 앱은 버전 4 파일을 읽지 못합니다.

## 알려진 제약

- Windows 전용입니다. Windows 11 25H2에서 확인했습니다.
- 자동 실행은 작업 스케줄러의 로그온 작업(`Sticky Note`)으로 등록되므로 작업 관리자의 시작 앱 목록에는 보이지 않습니다.
  끄려면 트레이 메뉴를 쓰세요. (시작 앱으로 등록하면 로그인하고 1분 넘게 지나서야 실행됩니다.)
- 바탕화면 레이어에 붙이는 방식은 문서화되지 않은 셸 창 구조(`Progman` / `WorkerW`)에 기댑니다.
  Windows 업데이트로 이 구조가 바뀌면 노트가 바탕화면에 붙지 않을 수 있습니다.
- 주 모니터 해상도가 바뀌면, 바뀐 해상도가 10초 동안 유지된 뒤에 노트를 새 위치로 옮깁니다.
  모니터를 연결하는 동안 노트가 이리저리 움직이지 않게 하기 위해서입니다. 그 10초 동안 옮긴 위치는 저장되지 않습니다.
- 클라우드 동기화, 알림·마감일, 이미지 첨부, 다크 모드는 지원하지 않습니다.
- 앱 화면과 설치 프로그램은 한국어로만 나옵니다. 데모 GIF는 영어 더미 데이터로 녹화했습니다.

## 개발

준비물은 [설치](#설치)와 같습니다.

```powershell
npm install
npm run tauri dev                      # 개발 실행
cd src-tauri; cargo test               # 단위 테스트
npm run tauri build                    # 설치 파일: src-tauri\target\release\bundle\nsis\
npm run tauri build -- --no-bundle     # 실행 파일만: src-tauri\target\release\sticky-note.exe
```

- 테스트용 데이터 폴더: 환경변수 `STICKY_DATA_DIR`. 지정하면 자동 실행 작업은 건드리지 않습니다.
- 아이콘 원본은 `src/assets/app-icon.svg`. 바꾼 뒤 `npx tauri icon src/assets/app-icon.svg`로 다시 만듭니다(android·ios 폴더는 지워도 됩니다).
- PRD: [`docs/spec/01-PRD.md`](docs/spec/01-PRD.md), 전체 스펙: [`docs/spec/02-SPEC.md`](docs/spec/02-SPEC.md), 색·글꼴·간격 원칙: [`docs/spec/design-system.md`](docs/spec/design-system.md)
- 설계와 결정 기록: [`docs/PLAN.md`](docs/PLAN.md)
- 데모 GIF(`docs/demo.gif`)는 `demo/`의 무대 페이지에서 실제 노트 UI를 영어 더미 데이터로 띄워 녹화합니다.
  Tauri 백엔드는 흉내만 내므로 개인 노트가 들어가지 않습니다.
  Python Playwright와 ffmpeg가 필요합니다.

  ```powershell
  npx vite --port 1430 --strictPort      # 다른 터미널에서
  python demo/record.py                  # docs/demo.gif 다시 만들기
  ```

## 구조

```mermaid
flowchart LR
  subgraph Front["WebView2 창 (TypeScript)"]
    Note["노트 창<br/>main.ts · editor.ts"]
    Search["검색 창<br/>search.ts"]
  end
  Note -- invoke --> Core["lib.rs<br/>커맨드 · 트레이 · 자동 실행"]
  Search -- invoke --> Core
  Core --> NW["note_windows.rs<br/>노트 창 관리 · 감시 스레드"]
  Core --> Store["store.rs<br/>저장소 · 휴지통 · 검색 · 백업"]
  NW --> Store
  NW --> DL["desktop_layer.rs<br/>Win32"]
  DL --> Shell["바탕화면 레이어<br/>Progman / WorkerW"]
  Store --> File[("notes.json")]
```

| 파일 | 역할 |
|---|---|
| `src-tauri/src/desktop_layer.rs` | Win32: 바탕화면 레이어 찾기·붙이기·떼기, 좌표 변환(주 모니터 우상단 기준) |
| `src-tauri/src/note_windows.rs` | 노트 창 관리, 옮기기·크기 조절, 접기, 감시 스레드(재부착·재생성, 모니터 변경 시 재배치) |
| `src-tauri/src/store.rs` | `notes.json` 저장소, 휴지통, 검색, 백업, 파일 형식 변환 (단위 테스트) |
| `src-tauri/src/lib.rs` | 커맨드, 트레이, 검색 창, 자동 실행, 시작·종료 |
| `src/main.ts`, `src/editor.ts` | 노트 창 UI, TipTap 편집기 |
| `src/search.ts` | 검색 창 UI |
| `src/styles.css`, `src/themes.css` | 노트 모양, 테마 16종 색 |
| `src/assets/` | 앱 아이콘 원본, 설계서에서 뽑은 SVG 에셋(`svg/`) |
| `docs/spec/`, `docs/design/` | PRD · 스펙 · 디자인 원칙, 상세 설계서 원본 |

## 라이선스

[MIT](LICENSE) © leewongjin
