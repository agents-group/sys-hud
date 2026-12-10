"""Offscreen checks for HUD logic: thresholds, hover fade, Top-3 ranking."""

from __future__ import annotations

import os
import json
import sys
import tempfile
import time
from pathlib import Path

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if ROOT not in sys.path:
    sys.path.insert(0, ROOT)

from PySide6.QtCore import QPoint, QRect, Qt  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from app import hud as hud_module  # noqa: E402
from app.common import state_for  # noqa: E402
from app.history import BUCKET_SEC, MAX_BUCKETS, DiskHistory  # noqa: E402
from app.main_window import (  # noqa: E402
    CARD_H,
    DASH_W,
    MAIN_H,
    MAIN_W,
    PANE_W as MW_PANE_W,
    Dashboard,
    MainWindow,
)
from app.settings_window import Switch  # noqa: E402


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

    switch = Switch()
    switch.set_state(True)
    knob_right = 3.0 + switch._knob * (switch.width() - 20) + 14
    check(knob_right <= switch.width() - 1, "switch knob stays inside the track")

    history_dir = Path(tempfile.mkdtemp(prefix="syshud-history-"))
    history = DiskHistory(history_dir / "disk_history.json")
    base = int(time.time() // BUCKET_SEC * BUCKET_SEC)
    gib = 1024 ** 3
    history.add(
        {
            "disks": [{"name": "C:", "total": 500 * gib, "free": 200 * gib, "load": 86.0}],
            "apps": [
                {"name": "chrome", "io": 5_000_000, "pid": 11},
                {"name": "system", "io": 9_000_000, "pid": 4},
            ],
        },
        now=base - 4 * BUCKET_SEC,
    )
    history.add(
        {
            "disks": [{"name": "C:", "total": 500 * gib, "free": 200 * gib, "load": 65.0}],
            "apps": [{"name": "code", "io": 30_000_000, "pid": 99}],
        },
        now=base - 4 * BUCKET_SEC + 60,
    )
    history.add(
        {
            "disks": [{"name": "C:", "total": 500 * gib, "free": 200 * gib, "load": 97.0}],
            "apps": [{"name": "code", "io": 8_000_000, "pid": 12}],
        },
        now=base - BUCKET_SEC,
    )
    history.add({"disks": [{"name": "D:", "total": 900 * gib, "free": 90 * gib, "load": 20.0}]}, now=base)
    history.add(
        {
            "disks": [{"name": "E:", "total": 100 * gib, "free": 50 * gib, "load": 99.0}],
            "apps": [{"name": "svchost", "io": 3_000_000, "pid": 13}],
        },
        now=base - 8 * 86400,
    )

    c_rows = history.series_for("C:", now=base)
    check(len(c_rows) == MAX_BUCKETS, "disk history keeps a 7-day timeline")
    attributed = {row["ts"]: row for row in c_rows if row["load"] is not None}
    check(attributed[base - 4 * BUCKET_SEC]["app"] == "chrome", "high disk load is attributed to top IO app")
    check(attributed[base - 4 * BUCKET_SEC]["pid"] == 11, "attribution keeps the app pid")
    check(
        attributed[base - 4 * BUCKET_SEC]["pid"] != 99,
        "a later lower-load sample does not overwrite peak attribution",
    )
    check(attributed[base - BUCKET_SEC]["app"] == "code", "attribution follows the newest high-load sample")
    by_disk = history.series_by_disk(now=base)
    check(set(by_disk) == {"C:", "D:"}, f"per-disk series ignore pruned volumes: {sorted(by_disk)}")
    check(all(len(rows) == MAX_BUCKETS for rows in by_disk.values()), "each disk gets a full timeline")
    check(all(row["load"] is None for row in c_rows[:10]), "empty buckets stay blank before recording")
    peaks = history.peaks(3, 80.0)
    check([row["app"] for row in peaks] == ["chrome", "code"], "peaks keep attributed apps in time order")

    rw_history = DiskHistory(history_dir / "disk_rw.json")
    rw_history.add(
        {
            "disks": [
                {
                    "name": "C:",
                    "total": 500 * gib,
                    "free": 200 * gib,
                    "load": 91.0,
                    "read": 2_000_000,
                    "write": 40_000_000,
                    "queue": 2.4,
                }
            ],
            "apps": [
                {
                    "name": "code",
                    "io": 42_000_000,
                    "ioRead": 1_500_000,
                    "ioWrite": 40_500_000,
                    "pid": 21,
                }
            ],
        },
        now=base - 2 * BUCKET_SEC,
    )
    rw_row = next(row for row in rw_history.series_for("C:", now=base) if row["load"] is not None)
    check(
        rw_row["read"] == 2_000_000 and rw_row["write"] == 40_000_000,
        "peak keeps disk read/write throughput",
    )
    check(rw_row["queue"] == 2.4, "peak keeps disk queue length")
    check(rw_row["app_write"] == 40_500_000, "peak keeps app write bytes")
    check(
        Dashboard._peak_cause(rw_row) == "写入 38MB/s · 队列 2.4",
        "peak cause explains write pressure",
    )
    check(
        Dashboard._peak_cause({"read": 50_000_000, "write": 1_000_000, "queue": 0}) == "读取 48MB/s",
        "peak cause explains read pressure",
    )
    check(
        Dashboard._peak_cause({"read": 20_000_000, "write": 20_000_000, "queue": 0})
        == "读写 38MB/s",
        "peak cause explains mixed read/write",
    )

    old_path = history_dir / "old_history.json"
    old_stamp = base - 3 * BUCKET_SEC
    old_path.write_text(
        json.dumps(
            {"v": 1, "buckets": {str(old_stamp): {"C:": {"l": 88.0, "a": "chrome", "p": 7, "i": 9000000}}}}
        ),
        encoding="utf-8",
    )
    old_history = DiskHistory(old_path)
    old_row = next(row for row in old_history.series_for("C:", now=base) if row["load"] is not None)
    check(old_row["read"] == 0 and old_row["queue"] == 0, "old history without io reasons still loads")
    check(old_row["app"] == "chrome", "old history keeps app attribution")

    history.save(force=True)
    reloaded = DiskHistory(history_dir / "disk_history.json")
    check(set(reloaded.disks()) == {"C:", "D:"}, "disk history persists and reloads")
    check(len(reloaded.series_for("C:")) == MAX_BUCKETS, "reloaded history keeps the timeline shape")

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

        window.set_adjusting(True)
        check(window._adjusting, "hud enters position-adjust mode")
        check(not window.grab().isNull(), "hud still renders with the adjust outline")
        window.set_adjusting(False)

        window.close()
    finally:
        hud_module.QCursor = original_cursor

    main = MainWindow(config, "1.2.0", "i7-12700")
    main.set_gpu_info({"name": "NVIDIA GeForce RTX 3060", "util": 24, "used_mb": 3072, "total_mb": 12288})
    main.set_metrics(disk_metrics, history)
    app.processEvents()

    check(main.pane.width() == MW_PANE_W, "settings pane keeps its narrow fixed width")
    check(main.pane.x() + main.pane.width() < main.dash.x(), "settings and dashboard do not overlap")
    check(main.dash.x() + main.dash.width() <= MAIN_W - 8, "dashboard stays inside the window")
    check(main.dash.width() == DASH_W, "dashboard uses the remaining width")
    check(70 + 10 * 21 <= CARD_H, "ten app rows fit inside a metric card")
    check(len(main.dash.tops["cpu"]) == 4 and len(main.dash.tops["mem"]) == 4, "dashboard ranks apps per metric")
    check(main.dash.tops["cpu"][0]["name"] == "chrome", "dashboard sorts apps by the metric value")
    check(set(main.dash.by_disk) == {"C:", "D:"}, "dashboard receives per-disk history")
    check(main.dash.peaks and main.dash.peaks[-1]["app"] == "code", "dashboard receives peak attribution")
    check(Dashboard._row_value("mem", {"mem": 3 * gib}) == "3.00 GB", "memory rows show GB values")

    five_names = ["C:", "D:", "E:", "F:", "G:"]
    main.dash.by_disk = {name: [] for name in five_names}
    main.dash.data = {
        **main.dash.data,
        "disks": [
            {"name": name, "total": 500 * gib, "free": 100 * gib, "load": 30.0}
            for name in five_names
        ],
    }
    check(len(main.dash._visible_disks()) == 5, "dashboard shows every disk up to six")
    check(not main.dash.grab().isNull(), "five disk progress rows render")

    main.apply_config({**config, "passthrough": False})
    check(main.pane.adjust_row.isHidden(), "adjust-position row hides without passthrough")
    main.apply_config({**config, "passthrough": True})
    check(not main.pane.adjust_row.isHidden(), "adjust-position row appears with passthrough")
    check(main.pane.btn_adjust.text() == "调整位置", "adjust button starts in idle state")
    main.pane.set_adjusting(True)
    check(main.pane.btn_adjust.text() == "完成调整", "adjust button switches to finish state")
    main.pane.set_adjusting(False)
    check(main.pane.btn_adjust.text() == "调整位置", "adjust button returns to idle state")

    render = main.grab()
    check(not render.isNull() and render.width() == MAIN_W, "monitoring centre renders offscreen")
    main.close()

    check(main.dash.width() > 600, "dashboard is the wide side of the split layout")

    animated = MainWindow(config, "1.4.0", "i7-12700")
    target = QRect(animated.geometry())
    start = QRect(10, 20, 221, 500)
    animated.animate_open(start)
    check(animated._mini_rect == start, "main window remembers the mini panel origin")
    check(animated._target_rect == target, "main window keeps the centered target geometry")
    if animated._anim is not None:
        animated._anim.stop()
    animated._on_open_finished()
    check(animated.width() == MAIN_W and animated.height() == MAIN_H, "open animation ends at full size")
    animated._allow_close = True
    animated.close()

    app.quit()
    print("all checks passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
