"""README 데모 영상 녹화: demo/stage.html을 Playwright로 열어 시나리오를 재생하고 docs/demo.gif로 만든다.

준비: pip install playwright && python -m playwright install chromium, ffmpeg (PATH)
실행: 프로젝트 루트에서
    npx vite --port 1430 --strictPort      # 다른 터미널
    python demo/record.py                  # docs/demo.gif 생성
    python demo/record.py --dry            # 녹화 없이 시나리오만 재생(클릭 위치 로그)
    python demo/record.py --shot out.png   # 첫 화면만 스크린샷
"""

import asyncio
import base64
import math
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from playwright.async_api import async_playwright

ROOT = Path(__file__).resolve().parent.parent
URL = "http://localhost:1430/demo/stage.html"
W, H = 960, 600
FPS = 30
GIF_FPS = 15


class Director:
    def __init__(self, page):
        self.page = page
        self.x, self.y = W / 2, H + 40

    async def caption(self, text, hold=0):
        print(f"[{asyncio.get_running_loop().time():8.1f}] caption: {text}", flush=True)
        await self.page.evaluate("t => stage.caption(t)", text)
        if hold:
            await self.wait(hold)

    async def wait(self, ms):
        await self.page.wait_for_timeout(ms)

    async def move(self, x, y, ms=550):
        """커서를 부드럽게(ease-in-out) 옮긴다."""
        steps = max(8, int(ms / 16))
        x0, y0 = self.x, self.y
        for i in range(1, steps + 1):
            t = i / steps
            e = 0.5 - math.cos(math.pi * t) / 2
            await self.page.mouse.move(x0 + (x - x0) * e, y0 + (y - y0) * e)
            await self.page.wait_for_timeout(16)
        self.x, self.y = x, y

    async def box(self, locator):
        b = await locator.bounding_box()
        assert b, f"no box for {locator}"
        return b

    async def move_to(self, locator, fx=0.5, fy=0.5, dx=0, dy=0, ms=550):
        b = await self.box(locator)
        await self.move(b["x"] + b["width"] * fx + dx, b["y"] + b["height"] * fy + dy, ms)

    async def click(self, locator=None, fx=0.5, fy=0.5, dx=0, dy=0, ms=550, count=1):
        if locator is not None:
            await self.move_to(locator, fx, fy, dx, dy, ms)
        await self.wait(120)
        if "--dry" in sys.argv:
            print(f"  click at {self.x:.0f},{self.y:.0f} x{count}", flush=True)
        await self.page.mouse.click(self.x, self.y, click_count=count, delay=40)

    async def type(self, text, delay=75):
        await self.page.keyboard.type(text, delay=delay)

    def note(self, note_id):
        return self.page.frame_locator(f'iframe[data-id="{note_id}"]')

    def item(self, note_id, text):
        return self.note(note_id).locator('ul[data-type="taskList"] > li', has_text=text)


async def scenario(d: Director):
    page = d.page
    groceries, week, reading = "demo1", "demo2", "demo3"

    await d.wait(500)
    await d.caption("Sticky notes that live on your Windows desktop", hold=2200)

    # 1. 할 일 체크
    await d.caption("Check things off with a click or Ctrl+Enter")
    await d.click(d.item(groceries, "Sourdough").locator("input"), ms=800)
    await d.wait(600)
    await d.click(d.item(groceries, "Eggs").locator("p"), fx=0.6)
    await d.wait(300)
    await page.keyboard.press("Control+Enter")
    await d.wait(900)

    # 2. 다음 할 일
    await d.caption("Press Enter for the next to-do")
    await d.click(d.item(groceries, "Coffee").locator("p"), fx=0.6)
    await page.keyboard.press("End")
    await d.wait(200)
    await page.keyboard.press("Enter")
    await d.type("Bananas")
    await d.wait(800)

    # 3. 새 노트 + 마크다운
    await d.caption("New note from the + button · Markdown formats as you type")
    await d.move_to(d.note(groceries).locator("#bar"), fx=0.4, ms=500)
    await d.click(d.note(groceries).locator("#new-btn"), ms=400)
    await d.wait(500)
    new_id = (await page.evaluate("stage.noteIds()"))[-1]
    await d.click(d.note(new_id).locator("#body"), fy=0.4, ms=400)
    await d.type("# Weekend")
    await page.keyboard.press("Enter")
    await d.type("[ ] Call **mom**")
    await page.keyboard.press("Enter")
    await d.type("Fix the bike")
    await page.keyboard.press("Enter")
    await d.type("Pick up *dry cleaning*")
    await d.wait(900)

    # 4. 색
    await d.caption("16 themes: 8 colors, filled or line")
    await d.move_to(d.note(new_id).locator("#bar"), fx=0.4, ms=400)
    await d.click(d.note(new_id).locator("#color-btn"), ms=350)
    await d.wait(500)
    await d.click(d.note(new_id).locator('.swatch[data-color="purple-line"]'), ms=450)
    await d.wait(400)
    await d.wait(700)

    # 5. 옮기기 · 접기
    await d.caption("Drag the top bar or tape to move · double-click to fold")
    bar = d.note(new_id).locator("#bar")
    await d.move_to(bar, fx=0.45, ms=450)
    await page.mouse.down()
    await d.move(752, 322, ms=900)
    await page.mouse.up()
    await d.wait(600)
    await d.click(d.note(week).locator("#bar"), fx=0.35, ms=700, count=2)
    await d.wait(1100)
    await d.click(d.note(reading).locator("#bar"), fx=0.35, ms=700, count=2)
    await d.wait(1300)

    # 6. 검색
    await d.caption("Search across all your notes")
    await d.move(830, 470, ms=500)
    await page.evaluate("stage.showSearch()")
    await d.wait(500)
    await d.type("bread", delay=160)
    await d.wait(1200)
    await page.keyboard.press("Enter")
    await d.wait(1800)

    # 7. 트레이
    await d.caption("Click the tray icon for a fresh note")
    await d.click(page.locator("#tray"), ms=900)
    await d.wait(500)
    tray_id = (await page.evaluate("stage.noteIds()"))[-1]
    await d.click(d.note(tray_id).locator("#body"), fy=0.4, ms=450)
    await d.type("Water the plants")
    await d.wait(1600)
    await d.caption("")
    await d.move(W / 2 + 120, H - 70, ms=600)
    await d.wait(900)


async def main():
    shot = "--shot" in sys.argv
    frames = []  # (timestamp, png bytes)
    async with async_playwright() as p:
        browser = await p.chromium.launch()
        ctx = await browser.new_context(viewport={"width": W, "height": H}, device_scale_factor=1)
        await ctx.add_init_script(path=str(ROOT / "demo" / "tauri-mock.js"))
        page = await ctx.new_page()
        page.set_default_timeout(8000)
        page.on("console", lambda m: m.type in ("error", "warning") and print("console:", m.text))
        page.on("pageerror", lambda e: print("pageerror:", e))
        await page.goto(URL)
        for i in (1, 2, 3):
            await page.frame_locator(f'iframe[data-id="demo{i}"]').locator(".ProseMirror").wait_for(state="attached")
        await page.wait_for_timeout(800)
        if shot:
            await page.screenshot(path=sys.argv[sys.argv.index("--shot") + 1])
            await browser.close()
            return

        if "--dry" in sys.argv:
            await scenario(Director(page))
            await browser.close()
            return
        cdp = await ctx.new_cdp_session(page)

        def on_frame(ev):
            frames.append((ev["metadata"]["timestamp"], base64.b64decode(ev["data"])))
            asyncio.ensure_future(cdp.send("Page.screencastFrameAck", {"sessionId": ev["sessionId"]}))

        cdp.on("Page.screencastFrame", on_frame)
        await cdp.send("Page.startScreencast", {"format": "png", "maxWidth": W, "maxHeight": H, "everyNthFrame": 1})
        d = Director(page)
        await scenario(d)
        end_ts = frames[-1][0] + 0.8 if frames else 0
        await cdp.send("Page.stopScreencast")
        await browser.close()

    print(f"captured {len(frames)} frames over {end_ts - frames[0][0]:.1f}s")
    tmp = Path(tempfile.mkdtemp(prefix="sticky-demo-"))
    lines = []
    for i, (ts, png) in enumerate(frames):
        f = tmp / f"f{i:05d}.png"
        f.write_bytes(png)
        nxt = frames[i + 1][0] if i + 1 < len(frames) else end_ts
        lines += [f"file '{f.as_posix()}'", f"duration {max(nxt - ts, 0.001):.4f}"]
    lines.append(f"file '{(tmp / f'f{len(frames) - 1:05d}.png').as_posix()}'")
    (tmp / "list.txt").write_text("\n".join(lines))

    out = ROOT / "docs"
    out.mkdir(exist_ok=True)
    mp4, gif = tmp / "demo.mp4", out / "demo.gif"
    run = lambda *a: subprocess.run(["ffmpeg", "-y", "-loglevel", "error", *a], check=True)
    run("-f", "concat", "-safe", "0", "-i", str(tmp / "list.txt"),
        "-vf", f"fps={FPS},format=yuv420p", "-c:v", "libx264", "-crf", "18", "-preset", "slow",
        "-movflags", "+faststart", str(mp4))
    run("-i", str(mp4), "-vf",
        f"fps={GIF_FPS},split[a][b];[a]palettegen=max_colors=128:stats_mode=diff[p];"
        "[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle",
        str(gif))
    shutil.rmtree(tmp)
    print(f"{gif.relative_to(ROOT)}: {gif.stat().st_size / 1e6:.2f} MB")


asyncio.run(main())
