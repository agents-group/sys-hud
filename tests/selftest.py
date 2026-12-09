"""Offscreen checks for HUD logic: thresholds, hover fade, Top-3 ranking."""

from __future__ import annotations

import os
import sys

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if ROOT not in sys.path:
    sys.path.insert(0, ROOT)

from PySide6.QtCore import QPoint, Qt  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from app import hud as hud_module  # noqa: E402
from app.common import state_for  # noqa: E402


def check(condition: bool, message: str) -> None:
    if not condition:
        raise AssertionError(message)
    print(f"ok  {message}")


class FakeCursor:
    point = QPoint(0, 0)

    @classmethod
    def pos(cls) -> QPoint:
        return cls.point


def main() -> int:
    app = QApplication([])

    check(state_for("cpu", 10) == "green", "cpu 10% -> green")
    check(state_for("cpu", 80) == "amber", "cpu 80% -> amber")
    check(state_for("cpu", 95) == "red", "cpu 95% -> red")
    check(state_for("mem", 85) == "amber", "mem 85% -> amber")
    check(state_for("gpu", 92) == "red", "gpu 92% -> red")

    config = {
        "x": None,
        "y": None,
        "opacity": 0.94,
        "hover_opacity": 0.16,
        "interval": 1500,
        "passthrough": False,
        "always_on_top": True,
        "autostart": False,
    }

    original_cursor = hud_module.QCursor
    hud_module.QCursor = FakeCursor
    try:
        window = hud_module.HudWindow(config, "i7-12700")
        window.move(120, 160)
        window.show()
        app.processEvents()

        check(abs(window.windowOpacity() - 0.94) < 0.01, "initial opacity matches config")

        window.set_passthrough_active(True)
        FakeCursor.point = QPoint(200, 240)
        window._check_hover()
        check(window._hovered, "cursor inside window triggers hover state")
        for _ in range(14):
            window._anim_tick()
        check(abs(window.windowOpacity() - 0.16) < 0.02, "hover fades to hover_opacity")

        FakeCursor.point = QPoint(5, 5)
        window._check_hover()
        check(not window._hovered, "cursor outside clears hover state")
        for _ in range(14):
            window._anim_tick()
        check(abs(window.windowOpacity() - 0.94) < 0.02, "leaving restores opacity")

        metrics = {
            "t": 1,
            "cpu": 42.0,
            "cores": 20,
            "memTotal": 64 * 1024 ** 3,
            "memUsed": 32 * 1024 ** 3,
            "gpuFallback": 30.0,
            "apps": [
                {"name": "chrome", "cpu": 20.0, "mem": 3 * 1024 ** 3, "gpu": 10.0, "pid": 1},
                {"name": "code", "cpu": 9.0, "mem": 2 * 1024 ** 3, "gpu": 2.0, "pid": 2},
                {"name": "wechat", "cpu": 4.0, "mem": 1 * 1024 ** 3, "gpu": 1.0, "pid": 3},
                {"name": "spotify", "cpu": 1.0, "mem": 512 * 1024 ** 2, "gpu": 0.0, "pid": 4},
                {"name": "system", "cpu": 99.0, "mem": 9 * 1024 ** 3, "gpu": 90.0, "pid": 5},
                {"name": "memory compression", "cpu": 30.0, "mem": 8 * 1024 ** 3, "gpu": 0.0, "pid": 6},
                {"name": "syshud", "cpu": 50.0, "mem": 7 * 1024 ** 3, "gpu": 50.0, "pid": 7},
            ],
        }
        window.set_metrics(metrics)

        cpu_names = [item["name"] for item in window.tops["cpu"]]
        check(cpu_names == ["chrome", "code", "wechat"], f"cpu top3 = {cpu_names}")
        mem_names = [item["name"] for item in window.tops["mem"]]
        check(mem_names == ["chrome", "code", "wechat"], f"mem top3 = {mem_names}")
        gpu_names = [item["name"] for item in window.tops["gpu"]]
        check(gpu_names == ["chrome", "code", "wechat"], f"gpu top3 = {gpu_names}")
        check(
            all(item["name"] not in ("system", "memory compression", "syshud") for item in window.tops["cpu"]),
            "system/self processes are filtered out",
        )

        window.set_metrics({**metrics, "memHw": {"count": 2, "speed": 3200, "type": 26}})
        check(window.mem_hw.get("count") == 2, "memory hardware info is kept from samples")
        check(window._mem_side_text(1000) == "DDR4 3200 ×2", "memory detail shows type/speed/count")

        window.set_metrics({**metrics, "perCore": [10.0, 75.0, 95.0]})
        check(window.per_core == [10.0, 75.0, 95.0], "per-core load is kept from samples")

        gib = 1024 ** 3
        disk_metrics = {
            **metrics,
            "disks": [
                {"name": "C:", "total": 500 * gib, "free": 200 * gib, "load": 30.0},
                {"name": "D:", "total": 1000 * gib, "free": 100 * gib, "load": 96.0},
            ],
        }
        window.set_metrics(disk_metrics)
        check(window._disk_rows == 2, "disk rows follow volume count")
        check(window.height() > hud_module.HUD_H, "hud grows for the disk section")
        bucket = window._disk_bucket
        check(window._disk_hist["D:"].get(bucket) == 96.0, "disk load lands in the current bucket")
        check(hud_module._disk_pair_text(200 * gib, 500 * gib) == "200G/500G", "disk text shows free/total")

        window.set_metrics({**disk_metrics, "disks": disk_metrics["disks"][:1]})
        check(window._disk_rows == 1, "disk rows shrink when a volume disappears")
        window.set_metrics({**metrics, "disks": []})
        check(window.height() == hud_module.HUD_H, "hud returns to base height without disks")

        window.set_gpu_info({"name": "NVIDIA GeForce RTX 3060", "util": 20, "used_mb": 2048, "total_mb": 12288})
        check(window._gpu_mem_text() == "可用 10.0G/12.0G", "gpu detail shows available/total vram")

        window.set_passthrough_active(False)
        check(not window.is_passthrough_active(), "passthrough can be turned off")
        check(window.cursor().shape() == Qt.CursorShape.SizeAllCursor, "drag cursor restored")

        window.close()
    finally:
        hud_module.QCursor = original_cursor

    app.quit()
    print("all checks passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
