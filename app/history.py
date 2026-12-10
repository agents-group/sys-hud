from __future__ import annotations

import json
import time
from pathlib import Path

from .common import SYSTEM_PROCESS_NAMES, data_dir

BUCKET_SEC = 1800
MAX_BUCKETS = 336
HIGH_LOAD = 60.0
MIN_ATTR_IO = 256 * 1024


def _num(value) -> float:
    try:
        return float(value)
    except (TypeError, ValueError):
        return 0.0


class DiskHistory:
    """30 分钟一桶、最多 7 天的磁盘负载，附带高负载时的应用归因。"""

    def __init__(self, path: Path | None = None) -> None:
        self.path = path or (data_dir() / "disk_history.json")
        self.buckets: dict[int, dict[str, dict]] = {}
        self._dirty = False
        self._last_save = 0.0
        self.load()

    # ------------------------------------------------------------------ storage
    def load(self) -> None:
        try:
            raw = json.loads(self.path.read_text(encoding="utf-8"))
        except Exception:
            return
        if not isinstance(raw, dict):
            return
        buckets = raw.get("buckets")
        if not isinstance(buckets, dict):
            return
        for key, value in buckets.items():
            try:
                stamp = int(key)
            except (TypeError, ValueError):
                continue
            if not isinstance(value, dict):
                continue
            clean: dict[str, dict] = {}
            for name, item in value.items():
                if not isinstance(item, dict):
                    continue
                clean[str(name)] = {
                    "l": _num(item.get("l")),
                    "a": str(item.get("a") or ""),
                    "p": int(_num(item.get("p"))),
                    "i": _num(item.get("i")),
                    "ar": _num(item.get("ar")),
                    "aw": _num(item.get("aw")),
                    "dr": _num(item.get("dr")),
                    "dw": _num(item.get("dw")),
                    "q": _num(item.get("q")),
                }
            if clean:
                self.buckets[stamp] = clean
        self._prune(int(time.time()))

    def save(self, force: bool = False) -> None:
        now = time.time()
        if not force and (not self._dirty or now - self._last_save < 120):
            return
        try:
            self.path.parent.mkdir(parents=True, exist_ok=True)
            payload = {
                "v": 2,
                "buckets": {str(key): value for key, value in sorted(self.buckets.items())},
            }
            temp = self.path.with_suffix(".tmp")
            temp.write_text(
                json.dumps(payload, ensure_ascii=False, separators=(",", ":")),
                encoding="utf-8",
            )
            temp.replace(self.path)
        except Exception:
            return
        self._dirty = False
        self._last_save = now

    # ------------------------------------------------------------------ ingest
    def add(self, sample: dict, now: float | None = None) -> None:
        if not isinstance(sample, dict):
            return
        stamp = time.time() if now is None else now
        bucket_key = int(stamp // BUCKET_SEC) * BUCKET_SEC
        disks = sample.get("disks")
        if not isinstance(disks, list):
            return
        top_name, top_pid, top_io, top_read, top_write = self._top_io(sample.get("apps"))
        entry = self.buckets.setdefault(bucket_key, {})
        for disk in disks:
            if not isinstance(disk, dict):
                continue
            name = str(disk.get("name") or "")
            if not name:
                continue
            load = max(0.0, min(100.0, _num(disk.get("load"))))
            item = entry.setdefault(name, self._empty_item())
            if load > item["l"] + 0.05:
                item["l"] = round(load, 1)
                self._note_disk(item, disk)
                self._clear_app(item)
                if top_name and item["l"] >= HIGH_LOAD:
                    self._note_app(item, top_name, top_pid, top_io, top_read, top_write)
            elif load >= HIGH_LOAD and load >= item["l"] - 0.05:
                if top_name and top_io > item["i"]:
                    self._note_disk(item, disk)
                    self._note_app(item, top_name, top_pid, top_io, top_read, top_write)
        self._dirty = True
        self._prune(int(stamp))
        self.save()

    @staticmethod
    def _empty_item() -> dict:
        return {
            "l": 0.0,
            "a": "",
            "p": 0,
            "i": 0.0,
            "ar": 0.0,
            "aw": 0.0,
            "dr": 0.0,
            "dw": 0.0,
            "q": 0.0,
        }

    @staticmethod
    def _note_disk(item: dict, disk: dict) -> None:
        item["dr"] = round(max(0.0, _num(disk.get("read"))))
        item["dw"] = round(max(0.0, _num(disk.get("write"))))
        item["q"] = round(min(999.0, max(0.0, _num(disk.get("queue")))), 2)

    @staticmethod
    def _clear_app(item: dict) -> None:
        item["a"] = ""
        item["p"] = 0
        item["i"] = 0.0
        item["ar"] = 0.0
        item["aw"] = 0.0

    @staticmethod
    def _note_app(item: dict, name: str, pid: int, io: float, read: float, write: float) -> None:
        item["a"] = name
        item["p"] = pid
        item["i"] = round(io)
        item["ar"] = round(max(0.0, read))
        item["aw"] = round(max(0.0, write))

    @staticmethod
    def _top_io(apps) -> tuple[str, int, float, float, float]:
        best_name = ""
        best_pid = 0
        best_io = 0.0
        best_read = 0.0
        best_write = 0.0
        if not isinstance(apps, list):
            return best_name, best_pid, best_io, best_read, best_write
        for app in apps:
            if not isinstance(app, dict):
                continue
            name = str(app.get("name") or "")
            if not name or name.lower() in SYSTEM_PROCESS_NAMES:
                continue
            io = _num(app.get("io"))
            if io <= best_io:
                continue
            best_name = name
            best_pid = int(_num(app.get("pid")))
            best_io = io
            best_read = _num(app.get("ioRead"))
            best_write = _num(app.get("ioWrite"))
        if best_io < MIN_ATTR_IO:
            return "", 0, 0.0, 0.0, 0.0
        return best_name, best_pid, best_io, best_read, best_write

    def _prune(self, now: int) -> None:
        oldest = (now // BUCKET_SEC - MAX_BUCKETS + 1) * BUCKET_SEC
        for key in [stamp for stamp in self.buckets if stamp < oldest]:
            del self.buckets[key]

    # ------------------------------------------------------------------ read
    def _timeline(self, now: float | None = None) -> list[int]:
        current = int(time.time() if now is None else now) // BUCKET_SEC * BUCKET_SEC
        return [current - (MAX_BUCKETS - 1 - index) * BUCKET_SEC for index in range(MAX_BUCKETS)]

    def series_for(self, disk: str, now: float | None = None) -> list[dict]:
        rows: list[dict] = []
        for stamp in self._timeline(now):
            item = self.buckets.get(stamp, {}).get(disk)
            if not item:
                rows.append(self._blank_row(stamp))
                continue
            rows.append(
                {
                    "ts": stamp,
                    "load": item["l"],
                    "disk": disk,
                    "app": item.get("a") or "",
                    "pid": int(item.get("p") or 0),
                    "io": _num(item.get("i")),
                    "app_read": _num(item.get("ar")),
                    "app_write": _num(item.get("aw")),
                    "read": _num(item.get("dr")),
                    "write": _num(item.get("dw")),
                    "queue": _num(item.get("q")),
                }
            )
        return rows

    @staticmethod
    def _blank_row(stamp: int, disk: str = "") -> dict:
        return {
            "ts": stamp,
            "load": None,
            "disk": disk,
            "app": "",
            "pid": 0,
            "io": 0.0,
            "app_read": 0.0,
            "app_write": 0.0,
            "read": 0.0,
            "write": 0.0,
            "queue": 0.0,
        }

    def disks(self, now: float | None = None) -> list[str]:
        stamps = set(self._timeline(now))
        names: set[str] = set()
        for stamp in stamps:
            names.update(self.buckets.get(stamp, {}).keys())
        return sorted(names)

    def series_by_disk(self, now: float | None = None) -> dict[str, list[dict]]:
        return {name: self.series_for(name, now) for name in self.disks(now)}

    def series(self, now: float | None = None) -> list[dict]:
        rows: list[dict] = []
        for stamp in self._timeline(now):
            entry = self.buckets.get(stamp)
            if not entry:
                rows.append(self._blank_row(stamp))
                continue
            disk_name = ""
            best = None
            for name, item in entry.items():
                if best is None or item["l"] > best["l"]:
                    best = item
                    disk_name = name
            if best is None:
                rows.append(self._blank_row(stamp))
                continue
            rows.append(
                {
                    "ts": stamp,
                    "load": best["l"],
                    "disk": disk_name,
                    "app": best.get("a") or "",
                    "pid": int(best.get("p") or 0),
                    "io": _num(best.get("i")),
                    "app_read": _num(best.get("ar")),
                    "app_write": _num(best.get("aw")),
                    "read": _num(best.get("dr")),
                    "write": _num(best.get("dw")),
                    "queue": _num(best.get("q")),
                }
            )
        return rows

    def peaks(self, count: int = 3, threshold: float = 80.0) -> list[dict]:
        rows = [row for row in self.series() if row["load"] is not None and row["load"] >= threshold]
        rows.sort(key=lambda row: (row["load"], row["ts"]), reverse=True)
        picked: list[dict] = []
        for row in rows:
            if any(abs(row["ts"] - other["ts"]) <= BUCKET_SEC * 2 for other in picked):
                continue
            picked.append(row)
            if len(picked) >= count:
                break
        picked.sort(key=lambda row: row["ts"])
        return picked

    def span_hours(self) -> float:
        filled = [row for row in self.series() if row["load"] is not None]
        if not filled:
            return 0.0
        return (filled[-1]["ts"] - filled[0]["ts"]) / 3600.0
