#!/usr/bin/env python3
"""The internal menu driven by window messages (Windows only).

Posts F10 as the system key Windows treats it as (WM_SYSKEYDOWN/UP) and saves F12
screenshots into --shots, in a run and in the main menu. The window stays behind without focus; the
real mouse and keyboard are never touched. Needs a built game and client data.

    uv run --no-project scripts/menu-window-test.py --shots <dir>

Fails when an F10 leaves the window's thread in a menu loop; whether the Options window opens and
the run pauses is read off the shots. Mouse clicks are not covered: posted ones did not arrive,
probably because winit asks for WM_MOUSELEAVE and the real cursor is elsewhere (not verified).
"""
import argparse
import ctypes
import os
import subprocess
import tempfile
import time
from ctypes import wintypes
from pathlib import Path

user32 = ctypes.windll.user32
user32.SetProcessDPIAware()
user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]

ROOT = Path(__file__).resolve().parent.parent
# (virtual key, scan code); winit reads the key off the scan code.
SCAN = {"f8": (0x77, 0x42), "f10": (0x79, 0x44), "f12": (0x7B, 0x58)}


class GuiThreadInfo(ctypes.Structure):
    _fields_ = [("cbSize", wintypes.DWORD), ("flags", wintypes.DWORD)] + [
        (n, wintypes.HWND) for n in ("active", "focus", "capture", "menu_owner", "move_size", "caret")
    ] + [("caret_rect", wintypes.RECT)]


class Game:
    def __init__(self, args, shots, extra):
        self.shots = shots
        self.home = Path(tempfile.mkdtemp(prefix="menu-test-"))
        env = dict(os.environ, WOW_BG="1", WOW_SURVIVORS_MENU_TEST="1")
        self.proc = subprocess.Popen(
            [args.exe, "--no-sound", "--home", self.home, "--data", args.data, "--size", "1600x900",
             "--dpi", "1", "--shots", shots, *extra],
            env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            creationflags=subprocess.IDLE_PRIORITY_CLASS,
        )
        self.hwnd = self.wait(self.window, 90, "the game window")
        self.thread = user32.GetWindowThreadProcessId(self.hwnd, None)

    def wait(self, probe, seconds, what):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if self.proc.poll() is not None:
                raise SystemExit(f"the game exited ({self.proc.returncode}) waiting for {what}")
            found = probe()
            if found:
                return found
            time.sleep(0.2)
        raise SystemExit(f"timed out waiting for {what}")

    def window(self):
        found = []

        @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
        def see(hwnd, _):
            pid, rect = wintypes.DWORD(), wintypes.RECT()
            user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            user32.GetClientRect(hwnd, ctypes.byref(rect))
            if pid.value == self.proc.pid and (rect.right, rect.bottom) == (1600, 900):
                found.append(hwnd)
            return True

        user32.EnumWindows(see, 0)
        return found[0] if found else None

    def post(self, message, wparam, lparam):
        if not user32.PostMessageW(self.hwnd, message, wparam, lparam):
            raise SystemExit(f"PostMessage {message:#x} failed")

    def key(self, name):
        vk, scan = SCAN[name]
        down, up = (0x104, 0x105) if name == "f10" else (0x100, 0x101)
        self.post(down, vk, 1 | scan << 16)
        time.sleep(0.3)
        self.post(up, vk, 0xC0000001 | scan << 16)
        time.sleep(0.5)

    def shot(self, name):
        before = set(self.shots.glob("survivors-*.png"))
        self.key("f12")
        new = self.wait(lambda: set(self.shots.glob("survivors-*.png")) - before, 30, f"shot {name}")
        time.sleep(1.0)  # the file is written in the background
        new.pop().replace(self.shots / f"{name}.png")
        print(f"shot {name}", flush=True)

    def f10(self, label):
        self.key("f10")
        info = GuiThreadInfo(cbSize=ctypes.sizeof(GuiThreadInfo))
        user32.GetGUIThreadInfo(self.thread, ctypes.byref(info))
        # GUI_INMENUMODE 0x4, GUI_SYSTEMMENUMODE 0x8
        if info.flags & 0xC:
            raise SystemExit(f"F10 {label}: menu loop (flags {info.flags:#x})")
        print(f"F10 {label}: no menu loop", flush=True)

    def stop(self):
        self.proc.kill()
        self.proc.wait(30)


def run_case(args):
    ready = args.shots / "ready.png"
    ready.unlink(missing_ok=True)
    game = Game(args, args.shots, ["--debug", "--class", "mage", "--zone", "barrens", "--script", "1 shot ready"])
    try:
        game.wait(ready.exists, 120, "the run to start")
        game.key("f8")  # hide the debug overlay
        game.shot("run-1")
        time.sleep(2)
        game.shot("run-2")
        game.f10("in the run")
        game.shot("open-1")
        time.sleep(2)
        game.shot("open-2")
        game.f10("closing")
        game.shot("back-1")
        time.sleep(2)
        game.shot("back-2")
    finally:
        game.stop()


def menu_case(args):
    game = Game(args, args.shots, [])
    try:
        time.sleep(args.load)
        game.shot("menu-1")
        game.f10("in the main menu")
        game.shot("menu-2")
        game.f10("closing")
        game.shot("menu-3")
    finally:
        game.stop()


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--shots", type=Path, required=True)
    parser.add_argument("--exe", default=ROOT / "target/play/warcraft-survivors.exe")
    parser.add_argument("--data", default=ROOT / "wow-data/Data")
    parser.add_argument("--load", type=float, default=40, help="seconds until the main menu is up")
    args = parser.parse_args()
    args.shots = args.shots.resolve()
    args.shots.mkdir(parents=True, exist_ok=True)
    run_case(args)
    menu_case(args)


if __name__ == "__main__":
    main()
