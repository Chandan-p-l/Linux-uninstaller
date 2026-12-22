#!/usr/bin/env python3
"""
Universal Linux Uninstaller — Native GTK4 + Libadwaita Desktop Application.
Backed directly by the offline Rust engine (`linux-uninstaller --json ...`).
Never runs the GUI as root; privileged actions go through Polkit `pkexec`.
"""

import json
import os
import shutil
import subprocess
import sys
import threading
from pathlib import Path

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
gi.require_version("Gio", "2.0")
gi.require_version("GLib", "2.0")
from gi.repository import Adw, Gio, GLib, Gtk  # noqa: E402

APP_ID = "org.linuxuninstaller.App"
APP_TITLE = "Universal Linux Uninstaller"
APP_VERSION = "0.3.0"


def find_cli_binary() -> str:
    env_bin = os.environ.get("LU_CLI_BIN")
    if env_bin and Path(env_bin).is_file():
        return env_bin
    for candidate in (
        "/usr/bin/linux-uninstaller",
        str(Path.home() / ".local" / "bin" / "linux-uninstaller"),
    ):
        if Path(candidate).is_file():
            return candidate
    found = shutil.which("linux-uninstaller")
    if found:
        return found
    repo_rel = Path(__file__).resolve().parent.parent.parent / "target" / "release" / "linux-uninstaller"
    if repo_rel.is_file():
        return str(repo_rel)
    return "linux-uninstaller"


CLI_BIN = find_cli_binary()


def fmt_bytes(n):
    if n is None:
        return "n/a"
    try:
        b = float(n)
    except (TypeError, ValueError):
        return "n/a"
    for unit, div in (("GiB", 1024 ** 3), ("MiB", 1024 ** 2), ("KiB", 1024)):
        if b >= div:
            return f"{b / div:.1f} {unit}" if unit != "KiB" else f"{b / div:.0f} KiB"
    return f"{int(b)} B"


def run_cli_json(args, timeout=120):
    cmd = [CLI_BIN, "--json", *args]
    proc = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    if proc.returncode != 0:
        err = proc.stderr.strip() or proc.stdout.strip() or f"exit {proc.returncode}"
        raise RuntimeError(err)
    out = proc.stdout.strip()
    return json.loads(out) if out else {}


def clear_listbox(lb: Gtk.ListBox):
    while True:
        row = lb.get_row_at_index(0)
        if row is None:
            break
        lb.remove(row)


def safe_markup(text: str) -> str:
    return GLib.markup_escape_text(str(text or ""))


class UninstallerWindow(Adw.ApplicationWindow):
    def __init__(self, app: Adw.Application, smoke_test: bool = False):
        super().__init__(application=app, title=APP_TITLE)
        self.set_default_size(1180, 760)
        self.set_size_request(760, 520)
        self.smoke_test = smoke_test

        self.all_apps = []
        self.filtered_apps = []
        self.selected_app = None
        self.current_page = "apps"
        self.is_busy = False

        self.toast_overlay = Adw.ToastOverlay()
        self.set_content(self.toast_overlay)

        self.split = Adw.NavigationSplitView()
        self.toast_overlay.set_child(self.split)

        # ---- Sidebar ----
        sidebar_toolbar = Adw.ToolbarView()
        sb_header = Adw.HeaderBar()
        sb_title = Adw.WindowTitle(title="Uninstaller", subtitle=f"v{APP_VERSION} · Offline")
        sb_header.set_title_widget(sb_title)
        sidebar_toolbar.add_top_bar(sb_header)

        self.nav_list = Gtk.ListBox()
        self.nav_list.add_css_class("navigation-sidebar")
        self.nav_list.set_selection_mode(Gtk.SelectionMode.SINGLE)
        self.nav_items = [
            ("apps", "Applications", "applications-system-symbolic"),
            ("leftovers", "Residual Cleaner", "user-trash-symbolic"),
            ("backups", "Backups", "document-save-symbolic"),
            ("history", "History", "document-open-recent-symbolic"),
            ("adapters", "Adapters & Safety", "security-high-symbolic"),
        ]
        self.nav_rows = {}
        for key, label, icon_name in self.nav_items:
            row = Gtk.ListBoxRow()
            row.page_key = key
            box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
            box.set_margin_top(10)
            box.set_margin_bottom(10)
            box.set_margin_start(8)
            box.set_margin_end(8)
            img = Gtk.Image.new_from_icon_name(icon_name)
            lbl = Gtk.Label(label=label, xalign=0)
            box.append(img)
            box.append(lbl)
            row.set_child(box)
            self.nav_list.append(row)
            self.nav_rows[key] = row

        self.nav_list.connect("row-selected", self._on_nav_selected)
        sb_scroll = Gtk.ScrolledWindow(vexpand=True)
        sb_scroll.set_child(self.nav_list)
        sidebar_toolbar.set_content(sb_scroll)

        self.status_footer = Gtk.Label(label="Ready · Zero root GUI", xalign=0)
        self.status_footer.add_css_class("dim-label")
        self.status_footer.add_css_class("caption")
        self.status_footer.set_margin_start(14)
        self.status_footer.set_margin_end(14)
        self.status_footer.set_margin_top(8)
        self.status_footer.set_margin_bottom(10)
        sidebar_toolbar.add_bottom_bar(self.status_footer)

        sidebar_page = Adw.NavigationPage(child=sidebar_toolbar, title="Navigation")
        self.split.set_sidebar(sidebar_page)

        # ---- Main Content ----
        content_toolbar = Adw.ToolbarView()
        self.header = Adw.HeaderBar()
        self.header_title = Adw.WindowTitle(title="Installed Applications", subtitle="Loading cache…")
        self.header.set_title_widget(self.header_title)

        self.spinner = Gtk.Spinner()
        self.header.pack_end(self.spinner)

        self.rescan_btn = Gtk.Button.new_from_icon_name("view-refresh-symbolic")
        self.rescan_btn.set_tooltip_text("Rescan installed applications (Ctrl+R)")
        self.rescan_btn.connect("clicked", lambda *_: self.rescan_all())
        self.header.pack_end(self.rescan_btn)

        content_toolbar.add_top_bar(self.header)

        self.stack = Gtk.Stack()
        self.stack.set_transition_type(Gtk.StackTransitionType.CROSSFADE)
        content_toolbar.set_content(self.stack)

        self.stack.add_named(self._build_apps_page(), "apps")
        self.stack.add_named(self._build_list_page("leftovers", "Residual Files & Broken Entries", "No residual items detected."), "leftovers")
        self.stack.add_named(self._build_list_page("backups", "Metadata Snapshots & Backups", "No backups recorded yet. Create one from an app's details panel."), "backups")
        self.stack.add_named(self._build_list_page("history", "Uninstallation & Dry-Run History", "No operations recorded yet."), "history")
        self.stack.add_named(self._build_list_page("adapters", "Package Manager Adapters & Safety", "No adapter status available."), "adapters")

        content_page = Adw.NavigationPage(child=content_toolbar, title=APP_TITLE)
        self.split.set_content(content_page)

        # Keyboard shortcuts
        self._install_shortcuts(app)

        # Select Applications initially & load data
        self.nav_list.select_row(self.nav_rows["apps"])
        if not smoke_test:
            GLib.idle_add(self.load_apps_initial)

    def _install_shortcuts(self, app: Adw.Application):
        rescan_act = Gio.SimpleAction.new("rescan", None)
        rescan_act.connect("activate", lambda *_: self.rescan_all())
        app.add_action(rescan_act)
        app.set_accels_for_action("app.rescan", ["<Control>r"])

        quit_act = Gio.SimpleAction.new("quit", None)
        quit_act.connect("activate", lambda *_: app.quit())
        app.add_action(quit_act)
        app.set_accels_for_action("app.quit", ["<Control>q"])

        find_act = Gio.SimpleAction.new("find", None)
        find_act.connect("activate", lambda *_: self._focus_search())
        app.add_action(find_act)
        app.set_accels_for_action("app.find", ["<Control>f"])

    def _focus_search(self):
        self.nav_list.select_row(self.nav_rows["apps"])
        self.search_entry.grab_focus()

    def _set_busy(self, busy: bool, msg: str = ""):
        self.is_busy = busy
        self.rescan_btn.set_sensitive(not busy)
        if busy:
            self.spinner.start()
        else:
            self.spinner.stop()
        if msg:
            self.status_footer.set_text(msg)

    def _toast(self, text: str):
        t = Adw.Toast.new(text)
        t.set_timeout(4)
        self.toast_overlay.add_toast(t)

    def _run_bg(self, fn, on_done, busy_msg="Working…"):
        self._set_busy(True, busy_msg)

        def worker():
            try:
                res = fn()
                GLib.idle_add(self._finish_bg, on_done, res, None)
            except Exception as exc:  # noqa: BLE001
                GLib.idle_add(self._finish_bg, on_done, None, str(exc))

        threading.Thread(target=worker, daemon=True).start()

    def _finish_bg(self, on_done, res, err):
        self._set_busy(False, "Ready · Zero root GUI")
        if err:
            self._show_error_dialog("Operation Failed", err)
        else:
            on_done(res)
        return False

    # ---- Page Builders ----
    def _build_apps_page(self) -> Gtk.Widget:
        paned = Gtk.Paned(orientation=Gtk.Orientation.HORIZONTAL)
        paned.set_shrink_start_child(False)
        paned.set_shrink_end_child(False)
        paned.set_position(470)

        # Left column: filters + list
        left = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        left.set_margin_top(10)
        left.set_margin_bottom(10)
        left.set_margin_start(12)
        left.set_margin_end(8)

        self.search_entry = Gtk.SearchEntry(placeholder_text="Search applications, packages, or IDs…")
        self.search_entry.connect("search-changed", lambda *_: self._apply_filters())
        left.append(self.search_entry)

        filt_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self.source_model = Gtk.StringList.new([
            "All sources", "apt", "snap", "flatpak-sys", "flatpak-user",
            "appimage", "manual", "archive", "script", "source",
            "portable", "cargo", "npm", "pip", "orphan-desktop",
        ])
        self.source_dd = Gtk.DropDown(model=self.source_model)
        self.source_dd.set_hexpand(True)
        self.source_dd.connect("notify::selected", lambda *_: self._apply_filters())
        filt_row.append(self.source_dd)

        self.sort_model = Gtk.StringList.new(["Name (A–Z)", "Largest first", "Source"])
        self.sort_dd = Gtk.DropDown(model=self.sort_model)
        self.sort_dd.connect("notify::selected", lambda *_: self._apply_filters())
        filt_row.append(self.sort_dd)
        left.append(filt_row)

        self.apps_count_lbl = Gtk.Label(label="Loading…", xalign=0)
        self.apps_count_lbl.add_css_class("dim-label")
        self.apps_count_lbl.add_css_class("caption")
        left.append(self.apps_count_lbl)

        self.apps_listbox = Gtk.ListBox()
        self.apps_listbox.add_css_class("boxed-list")
        self.apps_listbox.set_selection_mode(Gtk.SelectionMode.SINGLE)
        self.apps_listbox.connect("row-selected", self._on_app_selected)
        sc = Gtk.ScrolledWindow(vexpand=True)
        sc.set_child(self.apps_listbox)
        left.append(sc)
        paned.set_start_child(left)

        # Right column: details pane
        self.detail_scroll = Gtk.ScrolledWindow(vexpand=True, hexpand=True)
        self.detail_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        self.detail_box.set_margin_top(18)
        self.detail_box.set_margin_bottom(24)
        self.detail_box.set_margin_start(20)
        self.detail_box.set_margin_end(20)
        self.detail_scroll.set_child(self.detail_box)
        self._render_empty_detail()
        paned.set_end_child(self.detail_scroll)

        return paned

    def _build_list_page(self, key: str, heading: str, empty_msg: str) -> Gtk.Widget:
        scroll = Gtk.ScrolledWindow(vexpand=True, hexpand=True)
        clamp = Adw.Clamp(maximum_size=900)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        box.set_margin_top(20)
        box.set_margin_bottom(24)
        box.set_margin_start(18)
        box.set_margin_end(18)

        title = Gtk.Label(label=heading, xalign=0)
        title.add_css_class("title-2")
        box.append(title)

        lb = Gtk.ListBox()
        lb.add_css_class("boxed-list")
        lb.set_selection_mode(Gtk.SelectionMode.NONE)
        box.append(lb)

        empty = Gtk.Label(label=empty_msg, xalign=0, wrap=True)
        empty.add_css_class("dim-label")
        box.append(empty)

        setattr(self, f"{key}_listbox", lb)
        setattr(self, f"{key}_empty", empty)
        clamp.set_child(box)
        scroll.set_child(clamp)
        return scroll

    def _render_empty_detail(self):
        self._clear_box(self.detail_box)
        status = Adw.StatusPage(
            icon_name="applications-system-symbolic",
            title="Select an Application",
            description="Inspect installation evidence, generate a Normal, Complete, or Force removal preview, create metadata backups, or safely uninstall.",
        )
        self.detail_box.append(status)

    def _clear_box(self, box: Gtk.Box):
        while True:
            ch = box.get_first_child()
            if ch is None:
                break
            box.remove(ch)

    # ---- Navigation & Data Loading ----
    def _on_nav_selected(self, _lb, row):
        if row is None:
            return
        key = row.page_key
        self.current_page = key
        self.stack.set_visible_child_name(key)
        titles = {
            "apps": ("Installed Applications", f"{len(self.filtered_apps)} shown"),
            "leftovers": ("Residual Cleaner", "Configs, orphaned entries & broken symlinks"),
            "backups": ("Backups", "SQLite metadata snapshots"),
            "history": ("Uninstallation History", "Dry-runs and executed removals"),
            "adapters": ("Adapters & Safety", "Detected package managers & protection policies"),
        }
        t, sub = titles[key]
        self.header_title.set_title(t)
        self.header_title.set_subtitle(sub)
        if self.smoke_test:
            return
        if key == "leftovers":
            self.load_leftovers()
        elif key == "backups":
            self.load_backups()
        elif key == "history":
            self.load_history()
        elif key == "adapters":
            self.load_adapters()

    def load_apps_initial(self):
        self._run_bg(
            lambda: run_cli_json(["list", "--limit", "0"], timeout=120),
            self._on_apps_loaded,
            "Loading installed applications…",
        )
        return False

    def rescan_all(self):
        if self.current_page == "leftovers":
            self.load_leftovers()
            return
        if self.current_page == "backups":
            self.load_backups()
            return
        if self.current_page == "history":
            self.load_history()
            return
        if self.current_page == "adapters":
            self.load_adapters()
            return

        def do_scan():
            run_cli_json(["scan"], timeout=180)
            return run_cli_json(["list", "--limit", "0"], timeout=120)

        self._run_bg(do_scan, self._on_apps_loaded, "Scanning system packages & apps…")

    def _on_apps_loaded(self, apps):
        self.all_apps = apps if isinstance(apps, list) else []
        self._apply_filters()
        self._toast(f"Indexed {len(self.all_apps)} application record(s)")

    def _apply_filters(self):
        q = self.search_entry.get_text().strip().lower()
        src_idx = self.source_dd.get_selected()
        src_filter = None if src_idx == 0 else self.source_model.get_string(src_idx)

        items = []
        for a in self.all_apps:
            method = a.get("method", "")
            # Enum serde serialization may be string or snake_case; normalize
            if src_filter and not self._method_slug(a) == src_filter:
                continue
            if q:
                hay = " ".join([
                    str(a.get("name", "")),
                    str(a.get("id", "")),
                    str(a.get("package_id") or ""),
                    str(a.get("description") or ""),
                ]).lower()
                if q not in hay:
                    continue
            items.append(a)

        sort_idx = self.sort_dd.get_selected()
        if sort_idx == 0:
            items.sort(key=lambda a: str(a.get("name", "")).lower())
        elif sort_idx == 1:
            items.sort(key=lambda a: (a.get("storage") or {}).get("installed_bytes_logical") or 0, reverse=True)
        else:
            items.sort(key=lambda a: (self._method_slug(a), str(a.get("name", "")).lower()))

        self.filtered_apps = items
        clear_listbox(self.apps_listbox)

        # Render up to 300 rows at once so scrolling stays silky-fast on 3000+ APT packages
        cap = 300
        for a in items[:cap]:
            row = Adw.ActionRow()
            row.app_record = a
            row.set_title(safe_markup(a.get("name", "Unknown")))
            ver = a.get("version") or "n/a"
            sz = fmt_bytes((a.get("storage") or {}).get("installed_bytes_logical"))
            slug = self._method_slug(a)
            row.set_subtitle(safe_markup(f"{slug} · v{ver} · {sz}"))
            if a.get("is_protected"):
                shield = Gtk.Image.new_from_icon_name("security-high-symbolic")
                shield.set_tooltip_text(str(a.get("protection_reason") or "Protected system package"))
                row.add_suffix(shield)
            self.apps_listbox.append(row)

        extra = f" (showing first {cap})" if len(items) > cap else ""
        self.apps_count_lbl.set_text(f"{len(items)} matching / {len(self.all_apps)} total{extra}")
        if self.current_page == "apps":
            self.header_title.set_subtitle(f"{len(items)} matching · {len(self.all_apps)} total")

    def _method_slug(self, a: dict) -> str:
        raw = str(a.get("method", ""))
        mapping = {
            "AptDeb": "apt",
            "apt_deb": "apt",
            "FlatpakSystem": "flatpak-sys",
            "flatpak_system": "flatpak-sys",
            "FlatpakUser": "flatpak-user",
            "flatpak_user": "flatpak-user",
            "Snap": "snap",
            "snap": "snap",
            "AppImage": "appimage",
            "app_image": "appimage",
            "ManualArchive": "manual",
            "manual_archive": "manual",
            "TarZip": "archive",
            "tar_zip": "archive",
            "ShellScript": "script",
            "shell_script": "script",
            "SourceCompiled": "source",
            "source_compiled": "source",
            "Portable": "portable",
            "portable": "portable",
            "Cargo": "cargo",
            "cargo": "cargo",
            "NpmGlobal": "npm",
            "npm_global": "npm",
            "Pip": "pip",
            "pip": "pip",
            "BrokenDesktopEntry": "orphan-desktop",
            "broken_desktop_entry": "orphan-desktop",
        }
        if raw in mapping:
            return mapping[raw]
        app_id = str(a.get("id", ""))
        if ":" in app_id:
            return app_id.split(":", 1)[0]
        return raw.lower()

    def _on_app_selected(self, _lb, row):
        if row is None:
            return
        self.selected_app = row.app_record
        self._render_app_detail(self.selected_app)

    def _render_app_detail(self, a: dict):
        self._clear_box(self.detail_box)
        head = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        title_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4, hexpand=True)
        lbl_name = Gtk.Label(label=a.get("name", "Unknown"), xalign=0, wrap=True)
        lbl_name.add_css_class("title-1")
        lbl_sub = Gtk.Label(label=str(a.get("id", "")), xalign=0, selectable=True, wrap=True)
        lbl_sub.add_css_class("dim-label")
        title_box.append(lbl_name)
        title_box.append(lbl_sub)
        head.append(title_box)
        self.detail_box.append(head)

        if a.get("is_protected"):
            banner = Adw.Banner(title=f"Protected: {a.get('protection_reason') or 'Core system package'}")
            banner.set_revealed(True)
            self.detail_box.append(banner)

        # Actions bar
        actions = Gtk.FlowBox()
        actions.set_selection_mode(Gtk.SelectionMode.NONE)
        actions.set_column_spacing(8)
        actions.set_row_spacing(8)
        actions.set_max_children_per_line(4)

        for label, mode in (
            ("Normal Preview", "normal"),
            ("Complete Preview", "complete"),
            ("Force Preview", "force"),
        ):
            btn = Gtk.Button(label=label)
            btn.connect("clicked", lambda _b, m=mode, rec=a: self._preview_uninstall(rec, m))
            actions.append(btn)

        btn_backup = Gtk.Button(label="Backup Metadata")
        btn_backup.connect("clicked", lambda _b, rec=a: self._create_backup(rec))
        actions.append(btn_backup)

        if a.get("install_dir"):
            btn_open = Gtk.Button(label="Open Folder")
            btn_open.connect("clicked", lambda _b, p=a["install_dir"]: self._open_path(p))
            actions.append(btn_open)

        if not a.get("is_protected"):
            btn_rm = Gtk.Button(label="Uninstall…")
            btn_rm.add_css_class("destructive-action")
            btn_rm.connect("clicked", lambda _b, rec=a: self._confirm_uninstall(rec, "normal"))
            actions.append(btn_rm)

        self.detail_box.append(actions)

        # Metadata group
        meta_group = Adw.PreferencesGroup(title="Metadata")
        st = a.get("storage") or {}
        rows = [
            ("Source Method", str(a.get("method", "n/a"))),
            ("Scope", str(a.get("scope", "n/a"))),
            ("Version", str(a.get("version") or "unavailable")),
            ("Publisher", str(a.get("publisher") or "unavailable")),
            ("Package ID", str(a.get("package_id") or "unavailable")),
            ("Executable", str(a.get("executable_path") or "unavailable")),
            ("Install Directory", str(a.get("install_dir") or "unavailable")),
            ("Installed Size", fmt_bytes(st.get("installed_bytes_logical"))),
            ("Confidence", str(a.get("confidence", "unavailable"))),
            ("Install Source", str(a.get("installation_source") or "unavailable")),
        ]
        for k, v in rows:
            r = Adw.ActionRow(title=safe_markup(k), subtitle=safe_markup(v))
            r.set_subtitle_selectable(True)
            meta_group.add(r)
        self.detail_box.append(meta_group)

        # Evidence group
        ev = a.get("evidence") or []
        if ev:
            ev_group = Adw.PreferencesGroup(title="Ownership Evidence")
            for item in ev:
                r = Adw.ActionRow(
                    title=safe_markup(item.get("source", "evidence")),
                    subtitle=safe_markup(item.get("detail", "")),
                )
                ev_group.add(r)
            self.detail_box.append(ev_group)

        # Desktop entries
        desks = a.get("desktop_entries") or []
        if desks:
            d_group = Adw.PreferencesGroup(title="Desktop Entries")
            for d in desks:
                d_group.add(Adw.ActionRow(title=safe_markup(d)))
            self.detail_box.append(d_group)

        # Plan preview container
        self.plan_container = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        self.detail_box.append(self.plan_container)

    def _open_path(self, path_str: str):
        try:
            subprocess.Popen(["xdg-open", path_str], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        except Exception as exc:  # noqa: BLE001
            self._toast(f"Could not open folder: {exc}")

    def _create_backup(self, rec: dict):
        app_id = rec["id"]
        self._run_bg(
            lambda: run_cli_json(["backup", app_id], timeout=60),
            lambda res: self._toast(f"Backup created: {res.get('id', 'ok')}"),
            "Creating metadata snapshot backup…",
        )

    def _preview_uninstall(self, rec: dict, mode: str):
        app_id = rec["id"]
        self._run_bg(
            lambda: run_cli_json(["uninstall", app_id, f"--{mode}", "--dry-run"], timeout=90),
            lambda plan: self._show_plan(rec, plan, mode),
            f"Generating {mode} removal preview…",
        )

    def _show_plan(self, rec: dict, plan: dict, mode: str):
        if not hasattr(self, "plan_container"):
            return
        self._clear_box(self.plan_container)
        grp = Adw.PreferencesGroup(title=f"Dry-Run Removal Plan ({mode})")
        grp.add(Adw.ActionRow(
            title="Estimated Recoverable",
            subtitle=fmt_bytes(plan.get("estimated_recoverable_bytes")),
        ))
        grp.add(Adw.ActionRow(
            title="Requires Privilege (Polkit)",
            subtitle="Yes" if plan.get("requires_privilege") else "No",
        ))
        for b in plan.get("safety_blocked_reasons") or []:
            r = Adw.ActionRow(title="BLOCKED BY SAFETY POLICY", subtitle=safe_markup(b))
            grp.add(r)
        for op in plan.get("package_operations") or []:
            cmd = f"{op.get('program', '')} {' '.join(op.get('args', []))}"
            grp.add(Adw.ActionRow(title="Package Operation", subtitle=safe_markup(cmd)))
        for f in (plan.get("files_to_remove") or [])[:25]:
            grp.add(Adw.ActionRow(title="Verified Remove", subtitle=safe_markup(f.get("path", ""))))
        for f in (plan.get("files_requiring_review") or [])[:15]:
            grp.add(Adw.ActionRow(title="Probable (review required)", subtitle=safe_markup(f.get("path", ""))))
        for p in (plan.get("preserved_data") or [])[:15]:
            grp.add(Adw.ActionRow(title="Preserved User Data", subtitle=safe_markup(p)))
        self.plan_container.append(grp)
        self._toast(f"Dry-run preview saved to history ({mode})")

    def _show_error_dialog(self, title: str, detail: str):
        dlg = Adw.AlertDialog(heading=title, body=str(detail))
        dlg.add_response("close", "OK")
        dlg.set_default_response("close")
        dlg.set_close_response("close")
        dlg.present(self)

    def _confirm_uninstall(self, rec: dict, mode: str):
        app_id = rec["id"]
        self._run_bg(
            lambda: run_cli_json(["uninstall", app_id, "--complete", "--dry-run"], timeout=60),
            lambda plan: self._present_uninstall_dialog(rec, plan),
            f"Inspecting removal plan for {rec.get('name', app_id)}…",
        )

    def _present_uninstall_dialog(self, rec: dict, plan: dict):
        ops = plan.get("package_operations") or []
        files = plan.get("files_to_remove") or []
        review = plan.get("files_requiring_review") or []
        blocked = plan.get("safety_blocked_reasons") or []

        if blocked:
            self._show_error_dialog(
                f"Cannot Uninstall {rec.get('name', 'Application')}",
                "\n".join(blocked),
            )
            return

        if not ops and not files:
            self._show_error_dialog(
                f"No Removal Action Available",
                "This record has no executable package operation or verified removable file. Inspect its metadata or ownership evidence first.",
            )
            return

        lines = []
        if ops:
            lines.append("Package operation (via Polkit):")
            for op in ops:
                lines.append(f"  • {op.get('program', '')} {' '.join(op.get('args', []))}")
        if files:
            lines.append(f"Verified paths to remove ({len(files)}):")
            for f in files[:6]:
                lines.append(f"  • {f.get('path', '')}")
            if len(files) > 6:
                lines.append(f"  • … and {len(files) - 6} more")
        if plan.get("estimated_recoverable_bytes"):
            lines.append(f"\nEstimated recoverable: {fmt_bytes(plan.get('estimated_recoverable_bytes'))}")

        dialog = Adw.AlertDialog(
            heading=f"Uninstall {rec.get('name', 'Application')}?",
            body="\n".join(lines),
        )

        # Optional checkboxes for Probable XDG residuals (e.g., ~/.cache/audiorelay)
        residual_checks = []
        if review:
            extra = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
            extra.set_margin_top(6)
            hdr = Gtk.Label(label="Optional residual folders to delete (unchecked = preserved):", xalign=0)
            hdr.add_css_class("caption")
            hdr.add_css_class("dim-label")
            extra.append(hdr)
            for item in review[:10]:
                p = str(item.get("path", ""))
                chk = Gtk.CheckButton(label=p)
                chk.set_active(False)
                residual_checks.append((chk, p))
                extra.append(chk)
            dialog.set_extra_child(extra)

        dialog.add_response("cancel", "Cancel")
        dialog.add_response("normal", "Normal Uninstall")
        dialog.add_response("complete", "Complete Uninstall")
        dialog.set_response_appearance("normal", Adw.ResponseAppearance.DESTRUCTIVE)
        dialog.set_response_appearance("complete", Adw.ResponseAppearance.DESTRUCTIVE)
        dialog.set_default_response("cancel")
        dialog.set_close_response("cancel")
        dialog.connect("response", self._on_uninstall_response, rec, residual_checks)
        dialog.present(self)

    def _on_uninstall_response(self, _dialog, response: str, rec: dict, residual_checks):
        if response not in ("normal", "complete"):
            return
        app_id = rec["id"]
        extra_args = []
        if response == "complete":
            for chk, p in residual_checks:
                if chk.get_active():
                    extra_args.extend(["--remove-path", p])

        def do_remove():
            return run_cli_json(["uninstall", app_id, f"--{response}", "--yes", *extra_args], timeout=300)

        self._run_bg(
            do_remove,
            lambda res: self._after_uninstall(rec, res),
            f"Removing {rec.get('name', app_id)}…",
        )

    def _after_uninstall(self, rec: dict, res):
        if not isinstance(res, dict) or not res.get("ok") or int(res.get("executed_ops") or 0) == 0:
            msgs = res.get("messages") if isinstance(res, dict) else []
            detail = "\n".join(msgs) if msgs else "No removal operations executed."
            self._show_error_dialog(f"Uninstall Failed — {rec.get('name', '')}", detail)
            return
        msgs = res.get("messages") or []
        summary = msgs[0] if msgs else "Verified removed."
        self._toast(summary)
        self.selected_app = None
        self._render_empty_detail()
        self.rescan_all()

    # ---- Secondary Pages ----
    def load_leftovers(self):
        self._run_bg(lambda: run_cli_json(["leftovers"], timeout=90), self._render_leftovers, "Scanning residual items…")

    def _render_leftovers(self, items):
        lb = self.leftovers_listbox
        clear_listbox(lb)
        items = items if isinstance(items, list) else []
        self.leftovers_empty.set_visible(len(items) == 0)
        for it in items:
            sz = fmt_bytes(it.get("size_bytes"))
            r = Adw.ActionRow(
                title=safe_markup(f"{it.get('identifier', '')}  ({sz})"),
                subtitle=safe_markup(f"[{it.get('kind', '')}] {it.get('description', '')}"),
            )
            lb.append(r)

    def load_backups(self):
        self._run_bg(lambda: run_cli_json(["backups"], timeout=30), self._render_backups, "Loading backups…")

    def _render_backups(self, items):
        lb = self.backups_listbox
        clear_listbox(lb)
        items = items if isinstance(items, list) else []
        self.backups_empty.set_visible(len(items) == 0)
        for b in items:
            r = Adw.ActionRow(
                title=safe_markup(f"{b.get('app_id', '')} — {b.get('id', '')}"),
                subtitle=safe_markup(f"{b.get('created_at', '')} · {b.get('manifest_path', '')}"),
            )
            lb.append(r)

    def load_history(self):
        self._run_bg(lambda: run_cli_json(["history"], timeout=30), self._render_history, "Loading history…")

    def _render_history(self, items):
        lb = self.history_listbox
        clear_listbox(lb)
        items = items if isinstance(items, list) else []
        self.history_empty.set_visible(len(items) == 0)
        for h in items:
            r = Adw.ActionRow(
                title=safe_markup(f"{h.get('app_name', '')} [{h.get('status', '')} · {h.get('mode', '')}]"),
                subtitle=safe_markup(f"{h.get('executed_at', '')} — {h.get('summary', '')}"),
            )
            lb.append(r)

    def load_adapters(self):
        self._run_bg(lambda: run_cli_json(["adapters"], timeout=30), self._render_adapters, "Checking adapters…")

    def _render_adapters(self, items):
        lb = self.adapters_listbox
        clear_listbox(lb)
        items = items if isinstance(items, list) else []
        self.adapters_empty.set_visible(len(items) == 0)
        for s in items:
            r = Adw.ActionRow(
                title=safe_markup(f"{s.get('name', '')} ({s.get('slug', '')})"),
                subtitle=safe_markup(f"{s.get('state', '').upper()} — {s.get('detail', '')}"),
            )
            lb.append(r)


class UninstallerApp(Adw.Application):
    def __init__(self, smoke_test: bool = False):
        super().__init__(application_id=APP_ID, flags=Gio.ApplicationFlags.FLAGS_NONE)
        self.smoke_test = smoke_test
        self.win = None

    def do_activate(self):
        if not self.win:
            self.win = UninstallerWindow(self, smoke_test=self.smoke_test)
        self.win.present()
        if self.smoke_test:
            print(f"SMOKE_TEST_OK title='{self.win.get_title()}' cli='{CLI_BIN}'")
            GLib.timeout_add(150, self.quit)


def main():
    smoke = "--smoke-test" in sys.argv
    app = UninstallerApp(smoke_test=smoke)
    return app.run([sys.argv[0]])


if __name__ == "__main__":
    raise SystemExit(main())
