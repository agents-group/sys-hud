from __future__ import annotations

import os
import re
import subprocess
import sys
import traceback
from pathlib import Path

from PySide6.QtCore import QObject, QRect, Qt, QTimer
from PySide6.QtGui import QGuiApplication
from PySide6.QtWidgets import QApplication, QMenu, QSystemTrayIcon

from .common import APP_NAME, config_path, load_config, make_icon, resource_path, save_config
from .history import DiskHistory
from .hud import HudWindow
from .main_window import MainWindow
from .metrics import GpuPoller, Sampler
from .winapi import (
    acquire_instance,
    autostart_command,
    instance_signaled,
    release_handle,
    set_autostart,
    set_topmost,
)

VERSION = "1.4.0"
EVENT_NAME = "Local\\SysHUD-Show-7B3C"


def log_path() -> Path:
    return config_path().parent / "app.log"


def log(message: str) -> None:
    stamp = __import__("datetime").datetime.now()
    line = f"{stamp:%Y-%m-%d %H:%M:%S} {message}\n"
    candidates = []
    try:
        candidates.append(log_path())
    except Exception:
        pass
    try:
        if getattr(sys, "frozen", False):
            candidates.append(Path(sys.executable).resolve().parent / "app.log")
        else:
            candidates.append(Path(__file__).resolve().parent.parent / "app.log")
    except Exception:
        pass
    problems: list[str] = []
    for path in candidates:
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("a", encoding="utf-8") as handle:
                for problem in problems:
                    handle.write(f"{stamp:%Y-%m-%d %H:%M:%S} log-fallback {problem}\n")
                handle.write(line)
            return
        except Exception as exc:
            problems.append(f"{path}: {exc!r}")
            continue


def install_excepthook() -> None:
    def handler(exc_type, exc_value, exc_tb):
        log("UNCAUGHT " + "".join(traceback.format_exception(exc_type, exc_value, exc_tb)))

    sys.excepthook = handler


def run_diagnostics() -> None:
    """One-shot startup probe used to debug frozen builds."""
    from .common import data_dir

    keys = ("SystemRoot", "windir", "TEMP", "TMP", "USERPROFILE", "APPDATA", "PSModulePath")
    lines = ["frozen=%r" % getattr(sys, "frozen", False)]
    lines += [f"{key}={os.environ.get(key)!r}" for key in keys]
    lines.append(f"path_len={len(os.environ.get('PATH') or '')}")
    command = (
        "$PSVersionTable.PSVersion.ToString(); "
        "try { Add-Type -TypeDefinition 'public class T{public static int V(){return 1;}}' "
        "-ErrorAction Stop; 'addtype=ok' } catch { 'addtype=FAIL ' + $_.Exception.Message }"
    )
    exe = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"
    for label, env in (("current-env", os.environ.copy()),):
        lines.append(f"--- {label} ---")
        try:
            result = subprocess.run(
                [exe, "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", command],
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                timeout=40,
                env=env,
                creationflags=0x08000000,
            )
            lines.append(f"rc={result.returncode}")
            lines.append("stdout=" + result.stdout.strip())
            lines.append("stderr=" + result.stderr.strip()[:800])
        except Exception as exc:
            lines.append(f"spawn-failed {exc!r}")
    target = data_dir() / "diag.txt"
    try:
        target.write_text("\n".join(lines) + "\n", encoding="utf-8")
    except Exception:
        pass
    log(f"diagnostics written to {target}")


def cpu_model() -> str:
    raw = ""
    try:
        import winreg

        key = winreg.OpenKey(
            winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"
        )
        try:
            raw = str(winreg.QueryValueEx(key, "ProcessorNameString")[0])
        finally:
            winreg.CloseKey(key)
    except Exception:
        raw = ""
    text = re.sub(r"\(R\)|\(TM\)|CPU|@.*$", " ", raw, flags=re.IGNORECASE)
    text = re.sub(r"\s+", " ", text).strip()
    match = re.search(r"(i[3579]-\d{4,5}\w*|Ryzen\s+\d\s+\w+)", text)
    if match:
        return match.group(1)
    return text[:28] if text else "处理器"


class Tray(QObject):
    def __init__(self, controller: "Controller") -> None:
        super().__init__(controller)
        self.controller = controller
        self.icon = QSystemTrayIcon(make_icon(64), self)
        self.icon.setToolTip("SysHUD · 桌面硬件监控")

        self.menu = QMenu()
        self.menu.setStyleSheet(
            """
            QMenu {
                background: #141a24;
                color: #dbe3f0;
                border: 1px solid rgba(255, 255, 255, 30);
                padding: 6px;
                font-family: "Segoe UI", "Microsoft YaHei UI";
                font-size: 12px;
            }
            QMenu::item { padding: 6px 26px 6px 18px; border-radius: 5px; }
            QMenu::item:selected { background: rgba(255, 255, 255, 24); }
            QMenu::indicator { width: 12px; height: 12px; }
            QMenu::separator { height: 1px; background: rgba(255, 255, 255, 24); margin: 5px 8px; }
            """
        )

        self.act_settings = self.menu.addAction("打开设置面板")
        self.act_settings.triggered.connect(controller.open_settings)
        self.menu.addSeparator()

        self.act_show = self.menu.addAction("显示悬浮窗")
        self.act_show.setCheckable(True)
        self.act_show.triggered.connect(controller.toggle_hud)

        self.act_passthrough = self.menu.addAction("穿透模式（鼠标穿透）")
        self.act_passthrough.setCheckable(True)
        self.act_passthrough.triggered.connect(
            lambda checked: controller.update_config({"passthrough": bool(checked)})
        )

        self.menu.addSeparator()
        self.act_quit = self.menu.addAction("退出")
        self.act_quit.triggered.connect(controller.quit)

        self.icon.setContextMenu(self.menu)
        self.icon.activated.connect(self._on_activated)
        self.icon.show()

        self._click_timer = QTimer(self)
        self._click_timer.setSingleShot(True)
        self._click_timer.setInterval(230)
        self._click_timer.timeout.connect(controller.open_settings)

        self.sync()

    def _on_activated(self, reason) -> None:
        if reason == QSystemTrayIcon.ActivationReason.Trigger:
            self._click_timer.start()
        elif reason == QSystemTrayIcon.ActivationReason.DoubleClick:
            self._click_timer.stop()
            self.controller.toggle_hud()
        elif reason == QSystemTrayIcon.ActivationReason.MiddleClick:
            self.controller.open_settings()

    def sync(self) -> None:
        self.act_show.blockSignals(True)
        self.act_show.setChecked(self.controller.hud.isVisible())
        self.act_show.blockSignals(False)
        self.act_passthrough.blockSignals(True)
        self.act_passthrough.setChecked(bool(self.controller.cfg.get("passthrough")))
        self.act_passthrough.blockSignals(False)


class Controller(QObject):
    def __init__(self, app: QApplication) -> None:
        super().__init__(app)
        self.app = app
        self.cfg = load_config()
        forced_passthrough = os.getenv("SYSHUD_FORCE_PASSTHROUGH")
        if forced_passthrough is not None:
            self.cfg["passthrough"] = forced_passthrough == "1"
        self.settings: MainWindow | None = None
        self.history = DiskHistory()
        self._last_metrics: dict | None = None
        self._last_gpu: dict = {}
        self._adjusting = False

        self.hud = HudWindow(self.cfg, cpu_model())
        self.hud.request_settings.connect(self.open_settings)
        self.hud.request_passthrough.connect(
            lambda value: self.update_config({"passthrough": bool(value)})
        )
        self.hud.request_hide.connect(self.hide_hud)
        self.hud.request_quit.connect(self.quit)
        self.hud.position_changed.connect(self._on_moved)

        self._save_timer = QTimer(self)
        self._save_timer.setSingleShot(True)
        self._save_timer.setInterval(400)
        self._save_timer.timeout.connect(self._save_position)

        self.sampler = Sampler(int(self.cfg.get("interval", 1500)))
        self.sampler.metrics.connect(self._on_metrics)
        self.sampler.failed.connect(lambda message: log("sampler " + message))
        self.sampler.start()

        self.gpu = GpuPoller(self)
        self.gpu.updated.connect(self._on_gpu)
        self.gpu.start()

        self.hud.apply_config(self.cfg)
        self.hud.restore_position()
        self.hud.show()
        self.hud.set_passthrough_active(bool(self.cfg.get("passthrough")))

        self.tray = Tray(self)
        self.apply_autostart()
        log(
            f"tray available={QSystemTrayIcon.isSystemTrayAvailable()} "
            f"visible={self.tray.icon.isVisible()} autostart={bool(self.cfg.get('autostart'))}"
        )

        self._watchdog = QTimer(self)
        self._watchdog.setInterval(30000)
        self._watchdog.timeout.connect(self._watchdog_tick)
        self._watchdog.start()

        log(
            f"started v{VERSION} packaged={getattr(sys, 'frozen', False)} "
            f"cfg={config_path()} sampler={resource_path('sampler.ps1')}"
        )

    # ------------------------------------------------------------------ data
    def _on_metrics(self, data: dict) -> None:
        self._last_metrics = data
        self.hud.set_metrics(data)
        self.history.add(data)
        if self.settings is not None:
            self.settings.set_metrics(data, self.history)
        if not hasattr(self, "_logged_first"):
            self._logged_first = True
            log(
                f"first metrics cpu={data.get('cpu')} apps={len(data.get('apps') or [])} "
                f"mode={data.get('mode')}"
            )

    def _watchdog_tick(self) -> None:
        try:
            if self.hud.isVisible():
                self.hud.update()
        except Exception:
            log("watchdog " + traceback.format_exc())

    def _on_gpu(self, info: dict) -> None:
        self._last_gpu = dict(info or {})
        self.hud.set_gpu_info(info)
        if self.settings is not None:
            self.settings.set_gpu_info(info)

    # ------------------------------------------------------------------ config
    def update_config(self, patch: dict) -> None:
        if not isinstance(patch, dict):
            return
        changed_passthrough = "passthrough" in patch
        old_interval = int(self.cfg.get("interval", 1500))

        for key, value in patch.items():
            if key == "opacity":
                self.cfg["opacity"] = max(0.5, min(1.0, float(value)))
            elif key == "hover_opacity":
                self.cfg["hover_opacity"] = max(0.04, min(0.6, float(value)))
            elif key == "interval":
                number = int(value)
                self.cfg["interval"] = number if number in (1000, 1500, 2000, 3000) else old_interval
            elif key in ("passthrough", "always_on_top", "autostart"):
                self.cfg[key] = bool(value)

        if self.cfg["interval"] != old_interval:
            self.sampler.set_interval(int(self.cfg["interval"]))
        if "autostart" in patch:
            self.apply_autostart()

        self.hud.apply_config(self.cfg)
        if changed_passthrough or self.settings is None:
            self.hud.set_passthrough_active(bool(self.cfg.get("passthrough")))
        if self.settings is not None:
            self.settings.apply_config(self.cfg)
        if self._adjusting and changed_passthrough:
            self.finish_position_adjust(notify=False)
        self.tray.sync()
        save_config(self.cfg)

    def apply_autostart(self) -> None:
        if self.cfg.get("autostart"):
            set_autostart(True, autostart_command())
        else:
            set_autostart(False, "")

    def _on_moved(self, x: int, y: int) -> None:
        self.cfg["x"] = int(x)
        self.cfg["y"] = int(y)
        self._save_timer.start()

    def _save_position(self) -> None:
        save_config(self.cfg)

    # ------------------------------------------------------------------ windows
    def open_settings(self) -> None:
        if self.settings is None:
            hud_rect = QRect(self.hud.geometry())
            if self.hud.isVisible():
                self.hud.hide()
            screen = QGuiApplication.screenAt(hud_rect.center()) or QGuiApplication.primaryScreen()
            self.settings = MainWindow(self.cfg, VERSION, cpu_model(), screen)
            self.settings.settings_changed.connect(self.update_config)
            self.settings.reset_position_requested.connect(self.hud.reset_position)
            self.settings.quit_requested.connect(self.quit)
            self.settings.adjust_position_requested.connect(self.toggle_position_adjust)
            self.settings.closing.connect(self._on_settings_closing)
            self.settings.closed.connect(self._settings_closed)
            self.settings.set_mini_rect_provider(lambda: QRect(self.hud.geometry()))
            if self._last_metrics is not None:
                self.settings.set_metrics(self._last_metrics, self.history)
            self.settings.set_gpu_info(self._last_gpu or self.gpu.info)
            self.settings.animate_open(hud_rect)
        else:
            self.settings.show()
            self.settings.raise_()
            self.settings.activateWindow()
        self.hud.set_passthrough_active(False)
        self.tray.sync()

    def toggle_position_adjust(self) -> None:
        if self.settings is None:
            return
        if self._adjusting:
            self.finish_position_adjust()
        else:
            self.start_position_adjust()

    def start_position_adjust(self) -> None:
        if self.settings is None or not self.cfg.get("passthrough"):
            return
        self._adjusting = True
        self.hud.set_adjusting(True)
        self.hud.set_passthrough_active(False)
        self.hud.setWindowOpacity(float(self.cfg.get("opacity", 0.94)))
        set_topmost(int(self.hud.winId()), True)
        self.hud.show()
        self.hud.raise_()
        self.settings.set_adjusting(True)
        self.settings.show_toast("已临时关闭穿透，拖动 mini 面板调整位置")
        self.tray.sync()

    def finish_position_adjust(self, notify: bool = True) -> None:
        if not self._adjusting:
            return
        self._adjusting = False
        self.hud.set_adjusting(False)
        if self.settings is not None:
            self.settings.set_adjusting(False)
            if notify:
                self.settings.show_toast("位置已保存，穿透已恢复")
        self.hud.apply_config(self.cfg)
        self.hud.set_passthrough_active(bool(self.cfg.get("passthrough")))
        self.tray.sync()

    def _on_settings_closing(self) -> None:
        if self._adjusting:
            self._adjusting = False
            self.hud.set_adjusting(False)
            self.hud.apply_config(self.cfg)
            self.hud.hide()

    def _settings_closed(self) -> None:
        window = self.settings
        self.settings = None
        if self._adjusting:
            self._adjusting = False
            self.hud.set_adjusting(False)
            self.hud.apply_config(self.cfg)
        if window is not None:
            window.set_adjusting(False)
        self.show_hud()
        if window is not None:
            window.deleteLater()
        self.tray.sync()

    def show_hud(self) -> None:
        if not self.hud.isVisible():
            self.hud.show()
        self.hud.set_passthrough_active(bool(self.cfg.get("passthrough")) and self.settings is None)
        self.tray.sync()

    def hide_hud(self) -> None:
        self.hud.hide()
        self.tray.sync()

    def toggle_hud(self) -> None:
        if self.hud.isVisible():
            self.hide_hud()
        else:
            self.show_hud()

    def quit(self) -> None:
        log("quit")
        self.history.save(force=True)
        save_config(self.cfg)
        self.sampler.stop()
        self.gpu.stop()
        try:
            self.tray.icon.hide()
        except Exception:
            pass
        self.app.quit()


def main() -> int:
    install_excepthook()

    if os.getenv("SYSHUD_DIAG"):
        run_diagnostics()

    QGuiApplication.setHighDpiScaleFactorRoundingPolicy(
        Qt.HighDpiScaleFactorRoundingPolicy.PassThrough
    )

    app = QApplication(sys.argv)
    app.setApplicationName(APP_NAME)
    app.setApplicationDisplayName(APP_NAME)
    app.setOrganizationName(APP_NAME)
    app.setWindowIcon(make_icon(64))
    app.setQuitOnLastWindowClosed(False)

    is_first, show_event = acquire_instance(EVENT_NAME)
    if not is_first:
        return 0

    controller = Controller(app)

    if show_event:
        poll = QTimer(app)
        poll.setInterval(350)

        def check_event() -> None:
            if instance_signaled(show_event):
                controller.open_settings()

        poll.timeout.connect(check_event)
        poll.start()
        app.aboutToQuit.connect(lambda: release_handle(show_event))

    log("application ready")
    return app.exec()
