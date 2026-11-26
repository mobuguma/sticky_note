# Sticky Note

**English** | [한국어](README.ko.md)

> Sticky notes and to-dos that stay pinned to your Windows desktop

[![platform](https://img.shields.io/badge/platform-Windows-0078D6?logo=windows&logoColor=white)](#install)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](https://tauri.app)
[![Rust](https://img.shields.io/badge/Rust-2024-000?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![TypeScript](https://img.shields.io/badge/TypeScript-6-3178C6?logo=typescript&logoColor=white)](https://www.typescriptlang.org)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

Notes sit on the desktop layer: above your desktop icons, below regular app windows.
They never cover the window you're working in, and they stay put when you press Win+D (Show desktop).
Built with Tauri 2 (Rust) and TypeScript, with a TipTap editor and the Pretendard typeface.

![Demo: checking off to-dos, a new note with live Markdown, changing colors, moving and folding notes, search, and a new note from the tray](docs/demo.gif)

## Meet Sticky Note 📌

Sticky Note is a sticky note app that lives right on your Windows desktop.
So what makes it different from every other sticky note app out there?

**It's cuter.**
That's it. That's the pitch. 🐣

Okay, fine, a little more detail:

- Every note is held up by a strip of masking tape, tilted at its own random angle (up to 12° either way), as if stuck on by hand.
- Eight soft pastels with cozy names: apricot, butter, sage, mint, dusty blue, lavender, rose, and oatmeal.
- Each color comes in two styles: **filled** (colored paper, gingham tape) and **line** (ivory paper framed by a thick colored border, plain tape).
- Flat paper with no clutter and the Pretendard typeface keep everything tidy.

Cute, but not flimsy: it saves as you type, keeps deleted notes for 30 days, and backs up every day.

## Features

- **Pinned to the desktop**: notes live on the desktop layer, so they stay visible in Show desktop.
- **Notes and to-dos together**: start a line with `[ ] ` for a checkbox; Markdown formatting applies as you type.
- **16 themes**: 8 colors × filled or line. New notes open in the theme you picked last.
- **Compact size**: the first note opens at 200×200, and each new note copies the size of the note it opens beside.
  Resize any note from its edges or corners.
- **Multi-monitor friendly**: positions are measured from the primary monitor's top-right corner,
  so notes stay in place when you plug in or unplug another monitor or change the resolution.
- **Trash and daily backups**: deleted notes can be restored for 30 days, and a backup is saved once a day.
- **Search**: find text across every note from one window.
- **Lives in the tray**: starts right after you sign in to Windows and is controlled from the tray icon.

## Install

There's no prebuilt release yet, so you build the installer from source.
You'll need Node.js, Rust (stable-msvc), Visual Studio Build Tools (C++), and the WebView2 runtime.

```powershell
git clone https://github.com/mobuguma/sticky_note.git
cd sticky_note
npm install
npm run tauri build
```

Run the installer created in `src-tauri\target\release\bundle\nsis\`.
It installs for the current user only, so no administrator rights are needed.

## Usage

The app's interface is in Korean; tray menu labels are shown below with their English meaning.

| To | Do this |
|---|---|
| Create a note | Left-click the tray icon, or ＋ in a note's top bar (icons appear when you hover the top bar). |
| Make a to-do line | Type `[ ] ` at the start of a line, or press Ctrl+L |
| Check off a to-do | Click its checkbox, or press Ctrl+Enter |
| Format text | `# Heading`, `**bold**`, `*italic*`, `- list` (applied as you type) |
| Open a link | Ctrl+click |
| Move / resize | Drag the top bar or the tape / drag any edge or corner (minimum 120×120) |
| Fold / unfold | Double-click the top bar or the tape |
| Change theme | ● in the top bar → pick one of 16 themes (new notes inherit the last theme) |
| Delete | × in the top bar (notes with content go to the trash; empty notes are removed) |
| Restore | Right-click the tray › 최근 삭제 (Recently deleted, kept for 30 days) |
| Search | Right-click the tray › 검색… (Search), or run `sticky-note.exe --search` |
| Turn off autostart / quit | Right-click the tray › Windows 시작 시 실행 (Run at startup) / 종료 (Quit) |

## Data

Everything is stored in `%APPDATA%\com.sticky.note\`.

| File | Contents |
|---|---|
| `notes.json` | All notes. Saved automatically within a second after you stop typing. |
| `notes.backup-YYYYMMDD.json` | Daily backup. The 7 most recent are kept. |
| `sticky-note.log` | Runtime log |

Note positions are stored as the distance from the primary monitor's top-right corner (`right`, `top`; file format version 4).
Position and size refer to the whole window, including the margin where the tape sticks out above the note.
Older files and backups (versions 1 to 3) are converted automatically the first time they're loaded, and notes keep their place and color.
Versions before this change can't read a version 4 file.

## Known limitations

- Windows only. Tested on Windows 11 25H2.
- Autostart is a Task Scheduler logon task named `Sticky Note`, so it doesn't appear in Task Manager's Startup apps.
  Turn it off from the tray menu. (A Startup-apps entry would launch a minute or more after sign-in.)
- Pinning to the desktop relies on undocumented shell windows (`Progman` / `WorkerW`).
  If a Windows update changes that structure, notes may stop attaching to the desktop.
- When the primary monitor's resolution changes, notes move to their new positions after it has stayed the same for 10 seconds.
  This keeps them from jumping around while a monitor is being connected. Moves made during those 10 seconds aren't saved.
- The app and installer UI are Korean only. The demo GIF above was recorded with English dummy data.
- No cloud sync, reminders or due dates, image attachments, or dark mode.

## Development

Prerequisites are the same as for [Install](#install).

```powershell
npm install
npm run tauri dev                      # run in development
cd src-tauri; cargo test               # unit tests
npm run tauri build                    # installer: src-tauri\target\release\bundle\nsis\
npm run tauri build -- --no-bundle     # executable only: src-tauri\target\release\sticky-note.exe
```

- Test data folder: set the `STICKY_DATA_DIR` environment variable. When it's set, the autostart task is left untouched.
- The icon source is `src/assets/app-icon.svg`. After editing it, regenerate with `npx tauri icon src/assets/app-icon.svg` (the android and ios folders can be deleted).
- PRD (Korean): [`docs/spec/01-PRD.md`](docs/spec/01-PRD.md); full spec (Korean): [`docs/spec/02-SPEC.md`](docs/spec/02-SPEC.md); color, type and spacing rules: [`docs/spec/design-system.md`](docs/spec/design-system.md)
- Design notes and decision log (Korean): [`docs/PLAN.md`](docs/PLAN.md)
- The demo GIF (`docs/demo.gif`) is recorded from a stage page in `demo/` that runs the real note UI with English dummy data.
  The Tauri backend is mocked, so no personal notes end up in the recording.
  Requires Python Playwright and ffmpeg.

  ```powershell
  npx vite --port 1430 --strictPort      # in another terminal
  python demo/record.py                  # regenerate docs/demo.gif
  ```

## Architecture

```mermaid
flowchart LR
  subgraph Front["WebView2 windows (TypeScript)"]
    Note["Note window<br/>main.ts · editor.ts"]
    Search["Search window<br/>search.ts"]
  end
  Note -- invoke --> Core["lib.rs<br/>commands · tray · autostart"]
  Search -- invoke --> Core
  Core --> NW["note_windows.rs<br/>note windows · watchdog"]
  Core --> Store["store.rs<br/>storage · trash · search · backup"]
  NW --> Store
  NW --> DL["desktop_layer.rs<br/>Win32"]
  DL --> Shell["Desktop layer<br/>Progman / WorkerW"]
  Store --> File[("notes.json")]
```

| File | Role |
|---|---|
| `src-tauri/src/desktop_layer.rs` | Win32: find, attach to, and detach from the desktop layer; coordinate conversion (primary monitor top-right anchor) |
| `src-tauri/src/note_windows.rs` | Note window management, moving and resizing, folding, watchdog thread (reattach, recreate, reposition after monitor changes) |
| `src-tauri/src/store.rs` | `notes.json` storage, trash, search, backups, file format migration (unit tested) |
| `src-tauri/src/lib.rs` | Commands, tray, search window, autostart, startup and shutdown |
| `src/main.ts`, `src/editor.ts` | Note window UI, TipTap editor |
| `src/search.ts` | Search window UI |
| `src/styles.css`, `src/themes.css` | Note styling, colors for the 16 themes |
| `src/assets/` | App icon source, SVG assets from the design doc (`svg/`) |
| `docs/spec/`, `docs/design/` | PRD, spec and design rules (Korean), original design doc |

## License

[MIT](LICENSE) © leewongjin
