from __future__ import annotations

import json
import os
import subprocess
import threading

from PySide6.QtCore import QObject, QTimer, Signal

from .common import resource_path, temp_dir

CREATE_NO_WINDOW = 0x08000000


class Sampler(QObject):
    metrics = Signal(dict)
    exited = Signal()
    failed = Signal(str)

    def __init__(self, interval_ms: int = 1500) -> None:
        super().__init__()
        self.interval_ms = interval_ms
        self._proc: subprocess.Popen | None = None
        self._stop = False
        self._thread: threading.Thread | None = None
        self._restart_timer = QTimer(self)
        self._restart_timer.setSingleShot(True)
        self._restart_timer.setInterval(4000)
        self._restart_timer.timeout.connect(self.start)
        self.exited.connect(self._restart_timer.start)

    def set_interval(self, interval_ms: int) -> None:
        if interval_ms == self.interval_ms:
            return
        self.interval_ms = interval_ms
        self.restart()

    def start(self) -> None:
        if self._thread is not None and self._thread.is_alive():
            return
        script = resource_path("sampler.ps1")
        if not os.path.exists(script):
            return
        self._stop = False
        self._thread = threading.Thread(target=self._run, args=(script,), daemon=True)
        self._thread.start()

    def restart(self) -> None:
        self._kill_proc()
        if self._thread is not None and self._thread.is_alive():
            self._thread.join(timeout=1.5)
        self.start()

    def stop(self) -> None:
        self._stop = True
        self._restart_timer.stop()
        self._kill_proc()

    def _kill_proc(self) -> None:
        proc = self._proc
        self._proc = None
        if proc is not None:
            try:
                proc.kill()
            except Exception:
                pass

    def _run(self, script: str) -> None:
        if not os.path.exists(script):
            self.failed.emit(f"sampler script missing: {script}")
            self._schedule_restart()
            return
        env = os.environ.copy()
        scratch = str(temp_dir())
        env["TEMP"] = scratch
        env["TMP"] = scratch
        args = [
            _powershell(),
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            script,
            "-ParentPid",
            str(os.getpid()),
            "-IntervalMs",
            str(self.interval_ms),
        ]
        try:
            proc = subprocess.Popen(
                args,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                stdin=subprocess.DEVNULL,
                text=True,
                encoding="utf-8",
                errors="replace",
                bufsize=1,
                env=env,
                creationflags=CREATE_NO_WINDOW,
            )
        except Exception as exc:
            self.failed.emit(f"sampler spawn failed: {exc!r}")
            self._schedule_restart()
            return

        self._proc = proc
        try:
            if proc.stdout is not None:
                for line in proc.stdout:
                    if self._stop:
                        break
                    line = line.strip()
                    if not line:
                        continue
                    try:
                        data = json.loads(line)
                    except json.JSONDecodeError:
                        continue
                    if not isinstance(data, dict):
                        continue
                    if data.get("error"):
                        self.failed.emit(f"sampler error: {data['error']}")
                        continue
                    self.metrics.emit(data)
        finally:
            try:
                proc.kill()
            except Exception:
                pass
            try:
                if proc.stderr is not None:
                    err = proc.stderr.read()
                    if err and err.strip():
                        self.failed.emit(f"sampler stderr: {err.strip()[:600]}")
            except Exception:
                pass
            self._proc = None
            if not self._stop:
                self._schedule_restart()

    def _schedule_restart(self) -> None:
        try:
            self.exited.emit()
        except Exception:
            pass


class GpuPoller(QObject):
    updated = Signal(dict)

    def __init__(self, parent=None) -> None:
        super().__init__(parent)
        self._busy = False
        self._timer = QTimer(self)
        self._timer.setInterval(2500)
        self._timer.timeout.connect(self.poll)
        self.info = {"name": "", "util": None, "used_mb": None, "total_mb": None}

    def start(self) -> None:
        self.poll()
        self._timer.start()

    def stop(self) -> None:
        self._timer.stop()

    def poll(self) -> None:
        if self._busy:
            return
        self._busy = True
        threading.Thread(target=self._run, daemon=True).start()

    def _run(self) -> None:
        try:
            result = subprocess.run(
                [
                    "nvidia-smi",
                    "--query-gpu=name,utilization.gpu,memory.used,memory.total",
                    "--format=csv,noheader,nounits",
                ],
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                timeout=4,
                creationflags=CREATE_NO_WINDOW,
            )
            if result.returncode != 0 or not result.stdout:
                return
            best = None
            for line in result.stdout.splitlines():
                parts = [part.strip() for part in line.split(",")]
                if len(parts) < 4:
                    continue
                try:
                    total = float(parts[3])
                    util = float(parts[1])
                    used = float(parts[2])
                except ValueError:
                    continue
                if best is None or total > best["total_mb"]:
                    best = {
                        "name": parts[0],
                        "util": max(0.0, min(100.0, util)),
                        "used_mb": used,
                        "total_mb": total,
                    }
            if best:
                self.info = best
                self.updated.emit(best)
        except Exception:
            pass
        finally:
            self._busy = False


def _powershell() -> str:
    root = os.environ.get("SystemRoot") or os.environ.get("WINDIR") or r"C:\Windows"
    candidate = os.path.join(root, "System32", "WindowsPowerShell", "v1.0", "powershell.exe")
    return candidate if os.path.exists(candidate) else "powershell.exe"
