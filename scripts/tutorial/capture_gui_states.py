#!/usr/bin/env python3
"""
Captures 100% REAL pixel screenshots of every key screen in the running
v0.3.0 GTK4 + Libadwaita desktop app on a headless Xvfb display (:99)
using Cairo rendering and ffmpeg x11grab. Uses a temporary XDG_DATA_HOME so
no real user DB or installed applications are modified.
"""

import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path("/home/chandan/Documents/uninstall")
OUT_DIR = ROOT / "media" / "frames" / "tutorial" / "captures"
OUT_DIR.mkdir(parents=True, exist_ok=True)
CLI_BIN = str(ROOT / "target" / "release" / "linux-uninstaller")


def grab_window(display: str, out_path: Path, x: int, y: int, w: int, h: int):
    subprocess.check_call([
        "ffmpeg", "-y", "-v", "error",
        "-f", "x11grab", "-video_size", f"{w}x{h}",
        "-i", f"{display}+{x},{y}",
        "-frames:v", "1", str(out_path),
    ])


def main():
    tmp_data = Path(tempfile.mkdtemp(prefix="lu-tut-cap-"))
    os.environ["LU_CLI_BIN"] = CLI_BIN
    os.environ["XDG_DATA_HOME"] = str(tmp_data)
    os.environ["GDK_BACKEND"] = "x11"
    os.environ["GSK_RENDERER"] = "cairo"
    os.environ["DISPLAY"] = ":99"

    xvfb = subprocess.Popen(
        ["Xvfb", ":99", "-screen", "0", "1920x1080x24", "-nocursor", "-nolisten", "tcp"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    time.sleep(0.7)

    try:
        # Pre-seed SQLite cache with a real read-only scan + 1 real metadata backup + 1 dry-run
        print("Seeding temporary cache with real read-only scan...", flush=True)
        subprocess.check_call([CLI_BIN, "--json", "scan"], stdout=subprocess.DEVNULL)
        subprocess.check_call([CLI_BIN, "--json", "backup", "manual:system:opt-audiorelay"], stdout=subprocess.DEVNULL)

        # Import GUI directly inside this process so we can step cleanly through EVERY real state
        sys.path.insert(0, str(ROOT / "scripts" / "gui"))
        import gi
        gi.require_version("Gtk", "4.0")
        gi.require_version("Adw", "1")
        from gi.repository import Adw, GLib, Gtk
        import linux_uninstaller_gui as gui

        class CaptureApp(Adw.Application):
            def __init__(self):
                super().__init__(application_id="org.linuxuninstaller.TutorialCap")
                self.win = None
                self.step_idx = 0

            def do_activate(self):
                self.win = gui.UninstallerWindow(self, smoke_test=False)
                self.win.set_default_size(1420, 860)
                self.win.set_size_request(1420, 860)
                from gi.repository import Gdk
                self.win.set_cursor(Gdk.Cursor.new_from_name("none"))
                self.win.stack.set_transition_type(Gtk.StackTransitionType.NONE)
                self.win.present()
                GLib.timeout_add(900, self._wait_loaded)

            def _wait_loaded(self):
                if self.win.is_busy or not self.win.all_apps:
                    return True
                GLib.timeout_add(500, self._next_step)
                return False

            def _wait_idle_then(self, fn, delay=450):
                def check():
                    if self.win.is_busy:
                        return True
                    GLib.timeout_add(delay, fn)
                    return False
                GLib.timeout_add(200, check)

            def _snap(self, fname: str):
                out = OUT_DIR / fname
                grab_window(":99", out, 0, 0, 1420, 860)
                print(f"  captured {fname} ({out.stat().st_size // 1024} KiB)", flush=True)

            def _select_app_row(self, predicate):
                for i in range(300):
                    row = self.win.apps_listbox.get_row_at_index(i)
                    if row is None:
                        break
                    if predicate(row.app_record):
                        self.win.apps_listbox.select_row(row)
                        return row.app_record
                return None

            def _next_step(self):
                self.step_idx += 1
                s = self.step_idx

                if s == 1:
                    self._snap("01_apps_home.png")
                    # Switch source dropdown to 'snap' (index 2)
                    self.win.source_dd.set_selected(2)
                    GLib.timeout_add(650, self._next_step)
                elif s == 2:
                    self._snap("02_apps_snap.png")
                    # Reset dropdown, search 'audiorelay'
                    self.win.source_dd.set_selected(0)
                    self.win.search_entry.set_text("audiorelay")
                    GLib.timeout_add(700, self._next_step)
                elif s == 3:
                    self._snap("03_search_audiorelay.png")
                    rec = self._select_app_row(lambda a: a.get("id") == "manual:system:opt-audiorelay")
                    if rec:
                        self.current_rec = rec
                    GLib.timeout_add(600, self._next_step)
                elif s == 4:
                    self._snap("04_audiorelay_detail.png")
                    # Click Normal Preview
                    self.win._preview_uninstall(self.current_rec, "normal")
                    self._wait_idle_then(self._next_step, delay=650)
                elif s == 5:
                    # Scroll details down slightly to show plan cleanly
                    adj = self.win.detail_scroll.get_vadjustment()
                    adj.set_value(adj.get_upper())
                    GLib.timeout_add(350, lambda: (self._snap("05_normal_plan.png"), GLib.timeout_add(300, self._next_step))[1] and False)
                elif s == 6:
                    # Complete preview
                    self.win._preview_uninstall(self.current_rec, "complete")
                    def after_comp():
                        adj = self.win.detail_scroll.get_vadjustment()
                        adj.set_value(adj.get_upper())
                        GLib.timeout_add(400, lambda: (self._snap("06_complete_plan.png"), GLib.timeout_add(300, self._next_step))[1] and False)
                    self._wait_idle_then(after_comp, delay=500)
                elif s == 7:
                    # Open REAL v0.3.0 Adw.AlertDialog confirmation modal
                    self.win._confirm_uninstall(self.current_rec, "normal")
                    def snap_dlg():
                        self._snap("07_uninstall_dialog.png")
                        # Close dialog cleanly before tab captures
                        self.win.get_visible_dialog() and self.win.get_visible_dialog().close()
                        GLib.timeout_add(500, self._next_step)
                    self._wait_idle_then(snap_dlg, delay=600)
                elif s == 8:
                    self.win.nav_list.select_row(self.win.nav_rows["leftovers"])
                    self._wait_idle_then(lambda: (self._snap("08_leftovers.png"), GLib.timeout_add(250, self._next_step))[1] and False, delay=550)
                elif s == 9:
                    self.win.nav_list.select_row(self.win.nav_rows["backups"])
                    self._wait_idle_then(lambda: (self._snap("09_backups.png"), GLib.timeout_add(250, self._next_step))[1] and False, delay=500)
                elif s == 10:
                    self.win.nav_list.select_row(self.win.nav_rows["history"])
                    self._wait_idle_then(lambda: (self._snap("10_history.png"), GLib.timeout_add(250, self._next_step))[1] and False, delay=500)
                elif s == 11:
                    self.win.nav_list.select_row(self.win.nav_rows["adapters"])
                    self._wait_idle_then(lambda: (self._snap("11_adapters.png"), GLib.timeout_add(300, self.quit))[1] and False, delay=500)
                return False

        app = CaptureApp()
        app.run([sys.argv[0]])

        # Also capture real CLI outputs as JSON for verbatim terminal animation
        cli_shots = {}
        for key, args in [
            ("scan", ["scan"]),
            ("info", ["info", "manual:system:opt-audiorelay"]),
            ("leftovers", ["leftovers"]),
            ("plan", ["uninstall", "manual:system:opt-audiorelay", "--complete", "--dry-run"]),
        ]:
            cli_shots[key] = subprocess.check_output([CLI_BIN, *args], text=True).strip()
        cli_shots["block_systemd"] = subprocess.run(
            [str(ROOT / "target" / "release" / "linux-uninstaller-helper")],
            input='{"action":"remove_apt_package","package":"systemd"}',
            text=True, capture_output=True,
        ).stdout.strip()
        cli_shots["block_etc"] = subprocess.run(
            [str(ROOT / "target" / "release" / "linux-uninstaller-helper")],
            input='{"action":"remove_verified_path","path":"/etc"}',
            text=True, capture_output=True,
        ).stdout.strip()

        import json
        (OUT_DIR / "cli_outputs.json").write_text(json.dumps(cli_shots, indent=2))
        print("Saved cli_outputs.json", flush=True)
    finally:
        xvfb.terminate()
        try:
            xvfb.wait(timeout=4)
        except subprocess.TimeoutExpired:
            xvfb.kill()
        shutil.rmtree(tmp_data, ignore_errors=True)


if __name__ == "__main__":
    main()
