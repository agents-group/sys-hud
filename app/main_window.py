from __future__ import annotations

import time

from PySide6.QtCore import (
    QEasingCurve,
    QFileInfo,
    QParallelAnimationGroup,
    QPropertyAnimation,
    QRect,
    QRectF,
    QSize,
    Qt,
    Signal,
)
from PySide6.QtGui import (
    QBrush,
    QColor,
    QFont,
    QFontMetrics,
    QLinearGradient,
    QPainter,
    QPainterPath,
    QPen,
    QPixmap,
)
from PySide6.QtWidgets import QFileIconProvider, QPushButton, QWidget

from .common import (
    STATE_COLORS,
    clamp_pct,
    draw_card,
    font,
    nice_name,
    shorten_gpu_name,
    state_for,
)
from .hud import MEMORY_TYPES
from .settings_window import PANE_W, SettingsPane
from .winapi import process_exe

MAIN_W = 1000
MAIN_H = 700
CARD = QRectF(8, 8, MAIN_W - 16, MAIN_H - 16)

BODY_TOP = 58
PANE_X = 20
PANE_H = MAIN_H - BODY_TOP - 16
DASH_X = PANE_X + PANE_W + 16
DASH_W = MAIN_W - DASH_X - 20
DASH_H = MAIN_H - BODY_TOP - 16

CARD_GAP = 12
CARD_H = 300
DISK_TOP = 340
DISK_H = DASH_H - DISK_TOP

ACCENTS = {
    "cpu": QColor(110, 168, 255),
    "gpu": QColor(79, 209, 197),
    "mem": QColor(185, 140, 255),
    "disk": QColor(226, 168, 96),
}

DISK_COLORS = (
    QColor(110, 168, 255),
    QColor(79, 209, 197),
    QColor(246, 193, 119),
    QColor(192, 132, 252),
    QColor(244, 114, 182),
    QColor(148, 163, 184),
)

CORE_BAR_COLORS = {
    "green": QColor(111, 122, 141),
    "amber": QColor(170, 141, 96),
    "red": QColor(180, 105, 110),
}
CORE_BAR_WARN = 80.0
CORE_BAR_DANGER = 95.0

DISK_PEAK_MIN = 80.0
DISK_PEAK_COUNT = 3
DISK_ROWS_TOP = 31
DISK_ROW_PITCH = 18
DISK_CHART_TOP = 92
DISK_CHART_H = 82


def _num(value) -> float:
    try:
        return float(value)
    except (TypeError, ValueError):
        return 0.0


def _ago(stamp: int) -> str:
    seconds = max(0.0, time.time() - stamp)
    if seconds < 3600:
        return f"{seconds / 60:.0f} 分钟前"
    if seconds < 86400:
        return f"{seconds / 3600:.1f} 小时前"
    return f"{seconds / 86400:.1f} 天前"


def _gb(num_bytes: float) -> str:
    return f"{_num(num_bytes) / (1024 ** 3):.0f}G"


def _rate(num_bytes: float) -> str:
    value = max(0.0, _num(num_bytes))
    if value >= 1024 ** 3:
        return f"{value / (1024 ** 3):.1f}GB/s"
    if value >= 1024 ** 2:
        return f"{value / (1024 ** 2):.0f}MB/s"
    if value >= 1024:
        return f"{value / 1024:.0f}KB/s"
    return f"{value:.0f}B/s"


class Dashboard(QWidget):
    def __init__(self, parent: QWidget | None = None, cpu_model: str = "") -> None:
        super().__init__(parent)
        self.cpu_model = cpu_model
        self.data: dict = {}
        self.gpu_info: dict = {}
        self.tops: dict[str, list] = {"cpu": [], "gpu": [], "mem": []}
        self.series: list[dict] = []
        self.by_disk: dict[str, list[dict]] = {}
        self.peaks: list[dict] = []
        self.span_hours = 0.0

        self._icons: dict[str, QPixmap | None] = {}
        self._provider = QFileIconProvider()

        self._f_title = font(8.6, QFont.Weight.DemiBold)
        self._f_value = font(19.0, QFont.Weight.DemiBold)
        self._f_unit = font(8.4)
        self._f_caption = font(7.6)
        self._f_rank = font(7.4, QFont.Weight.Bold)
        self._f_app = font(8.2)
        self._f_app_val = font(7.8)
        self._f_section = font(9.0, QFont.Weight.DemiBold)
        self._f_pill = font(7.4, QFont.Weight.DemiBold)

    # ------------------------------------------------------------------ data
    def set_metrics(self, data: dict, history=None) -> None:
        self.data = data if isinstance(data, dict) else {}
        apps = self.data.get("apps") or []
        if not isinstance(apps, list):
            apps = []
        self.tops = {
            "cpu": self._rank(apps, "cpu"),
            "gpu": self._rank(apps, "gpu"),
            "mem": self._rank(apps, "mem"),
        }
        if history is not None:
            self.series = history.series()
            self.by_disk = history.series_by_disk()
            self.peaks = history.peaks(DISK_PEAK_COUNT, DISK_PEAK_MIN)
            self.span_hours = history.span_hours()
        self._resolve_icons()
        self.update()

    def set_gpu_info(self, info: dict) -> None:
        self.gpu_info = dict(info or {})
        self.update()

    @staticmethod
    def _rank(apps: list, key: str) -> list[dict]:
        from .common import SYSTEM_PROCESS_NAMES

        rows = []
        for app in apps:
            if not isinstance(app, dict):
                continue
            name = str(app.get("name") or "")
            if not name or name.lower() in SYSTEM_PROCESS_NAMES:
                continue
            value = _num(app.get(key))
            if value <= 0:
                continue
            rows.append((value, app))
        rows.sort(key=lambda item: item[0], reverse=True)
        return [app for _, app in rows[:10]]

    def _resolve_icons(self) -> None:
        items = [app for rows in self.tops.values() for app in rows]
        items += [row for row in self.peaks if row.get("app")]
        for app in items:
            name = str(app.get("name") or app.get("app") or "")
            if not name or name in self._icons:
                continue
            self._icons[name] = self._load_icon(app)

    def _load_icon(self, app: dict) -> QPixmap | None:
        try:
            pid = int(app.get("pid") or 0)
        except (TypeError, ValueError):
            pid = 0
        path = process_exe(pid)
        if not path:
            return None
        try:
            icon = self._provider.icon(QFileInfo(path))
            pixmap = icon.pixmap(QSize(16, 16))
            return None if pixmap.isNull() else pixmap
        except Exception:
            return None

    # ------------------------------------------------------------------ paint
    def paintEvent(self, _event) -> None:
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        painter.setRenderHint(QPainter.RenderHint.TextAntialiasing, True)

        self._paint_head(painter)
        for index, kind in enumerate(("cpu", "gpu", "mem")):
            self._paint_metric(painter, kind, index)
        self._paint_disk(painter)
        painter.end()

    def _paint_head(self, painter: QPainter) -> None:
        painter.setFont(self._f_section)
        painter.setPen(QColor(226, 233, 244))
        painter.drawText(
            QRectF(0, 0, 120, 22),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            "实时监控",
        )
        painter.setFont(self._f_caption)
        painter.setPen(QColor(96, 107, 126))
        painter.drawText(
            QRectF(74, 0, 180, 22),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            "CPU / GPU / 内存 Top 10 · 磁盘 7 天",
        )

        mode = str(self.data.get("mode") or "").upper()
        stamp = self.data.get("t")
        clock = ""
        if stamp:
            try:
                clock = time.strftime("%H:%M:%S", time.localtime(float(stamp) / 1000.0))
            except Exception:
                clock = ""
        parts = [part for part in (mode, clock) if part]
        painter.setPen(QColor(111, 122, 141))
        painter.drawText(
            QRectF(DASH_W - 260, 0, 260, 22),
            int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
            " · ".join(parts) or "--",
        )

    def _paint_metric(self, painter: QPainter, kind: str, index: int) -> None:
        width = (DASH_W - CARD_GAP * 2) / 3.0
        rect = QRectF(index * (width + CARD_GAP), 28, width, CARD_H)
        self._card(painter, rect)

        pad = 13.0
        pct = self._pct(kind)
        tone = STATE_COLORS[state_for(kind, pct or 0.0)]["tone"]

        painter.setFont(self._f_title)
        painter.setPen(ACCENTS[kind].lighter(120))
        painter.drawText(
            QRectF(rect.left() + pad, rect.top() + 10, 80, 18),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            {"cpu": "CPU", "gpu": "GPU", "mem": "内存"}[kind],
        )

        text = "--" if pct is None else f"{pct:.0f}"
        fm = QFontMetrics(self._f_value)
        unit_fm = QFontMetrics(self._f_unit)
        unit_w = unit_fm.horizontalAdvance("%")
        text_w = fm.horizontalAdvance(text)
        pct_left = rect.right() - pad - unit_w - text_w - 3
        painter.setFont(self._f_value)
        painter.setPen(tone)
        painter.drawText(
            QRectF(pct_left, rect.top() + 2, text_w + 2, 28),
            int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
            text,
        )
        if pct is not None:
            painter.setFont(self._f_unit)
            painter.setPen(QColor(124, 135, 155))
            painter.drawText(
                QRectF(rect.right() - pad - unit_w, rect.top() + 9, unit_w, 14),
                int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
                "%",
            )

        bar = QRectF(rect.left() + pad, rect.top() + 42, width - pad * 2, 4)
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(255, 255, 255, 18))
        painter.drawRoundedRect(bar, 2.0, 2.0)
        if pct:
            colors = STATE_COLORS[state_for(kind, pct)]
            fill = QRectF(
                bar.left(),
                bar.top(),
                max(2.0, bar.width() * clamp_pct(pct) / 100.0),
                bar.height(),
            )
            grad = QLinearGradient(fill.topLeft(), fill.topRight())
            grad.setColorAt(0.0, colors["c1"])
            grad.setColorAt(1.0, colors["c2"])
            painter.setBrush(QBrush(grad))
            painter.drawRoundedRect(fill, 2.0, 2.0)

        self._paint_caption(painter, rect, kind, pad)
        self._paint_rows(painter, rect, kind, pad)

    def _paint_caption(self, painter: QPainter, rect: QRectF, kind: str, pad: float) -> None:
        top = rect.top() + 50
        inner = rect.width() - pad * 2
        fm = QFontMetrics(self._f_caption)
        painter.setFont(self._f_caption)
        painter.setPen(QColor(111, 122, 141))

        if kind == "cpu":
            cores = int(_num(self.data.get("cores")))
            per_core = self.data.get("perCore")
            per_core = per_core if isinstance(per_core, list) else []
            strip_w = 0.0
            if per_core:
                pitch = min(4.2, 96.0 / len(per_core))
                strip_w = len(per_core) * pitch - 1.2
            left_w = max(20.0, inner - (strip_w + 7 if strip_w else 0))
            model = fm.elidedText(
                self.cpu_model or "处理器", Qt.TextElideMode.ElideRight, int(left_w)
            )
            painter.drawText(
                QRectF(rect.left() + pad, top, left_w, 14),
                int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
                model,
            )
            if strip_w:
                self._paint_core_bars(painter, rect.right() - pad, top, per_core)
            elif cores:
                painter.drawText(
                    QRectF(rect.right() - pad - 64, top, 64, 14),
                    int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
                    f"{cores} 线程",
                )
            return

        if kind == "gpu":
            name = shorten_gpu_name(str(self.gpu_info.get("name") or "")) or "GPU"
            used = self.gpu_info.get("used_mb")
            total = self.gpu_info.get("total_mb")
            right = ""
            if used is not None and total is not None:
                right = f"显存 {float(total) / 1024 - float(used) / 1024:.1f}/{float(total) / 1024:.1f}G"
            self._paint_pair(painter, rect, pad, name, right)
            return

        used = _num(self.data.get("memUsed"))
        total = _num(self.data.get("memTotal"))
        left = f"可用 {(total - used) / (1024 ** 3):.1f}G/{total / (1024 ** 3):.1f}G" if total else "内存"
        hw = self.data.get("memHw") or {}
        kind_name = MEMORY_TYPES.get(int(_num(hw.get("type"))), "")
        speed = int(_num(hw.get("speed")))
        count = int(_num(hw.get("count")))
        if speed and count:
            right = f"{kind_name} {speed} ×{count}".strip()
        elif speed:
            right = f"{speed} MHz"
        else:
            right = ""
        self._paint_pair(painter, rect, pad, left, right)

    def _paint_pair(
        self, painter: QPainter, rect: QRectF, pad: float, left: str, right: str
    ) -> None:
        top = rect.top() + 50
        inner = rect.width() - pad * 2
        fm = QFontMetrics(self._f_caption)
        right_w = min(inner * 0.55, fm.horizontalAdvance(right)) if right else 0.0
        left_w = max(20.0, inner - (right_w + 8 if right_w else 0))
        painter.drawText(
            QRectF(rect.left() + pad, top, left_w, 14),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            fm.elidedText(left, Qt.TextElideMode.ElideRight, int(left_w)),
        )
        if right:
            painter.setPen(QColor(93, 104, 123))
            painter.drawText(
                QRectF(rect.right() - pad - right_w, top, right_w, 14),
                int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
                right,
            )

    def _paint_core_bars(
        self, painter: QPainter, right: float, top: float, per_core: list
    ) -> None:
        count = len(per_core)
        if count <= 0:
            return
        pitch = min(4.2, 96.0 / count)
        bar_w = max(1.4, pitch - 1.2)
        left = right - (count * pitch - 1.2)
        painter.setPen(Qt.PenStyle.NoPen)
        for index, raw in enumerate(per_core):
            value = clamp_pct(raw)
            if value >= CORE_BAR_DANGER:
                tone = "red"
            elif value >= CORE_BAR_WARN:
                tone = "amber"
            else:
                tone = "green"
            color = CORE_BAR_COLORS[tone]
            painter.setBrush(QColor(color.red(), color.green(), color.blue(), 225))
            painter.drawRoundedRect(
                QRectF(left + index * pitch, top + 1.5, bar_w, 11.0), 1.0, 1.0
            )

    def _paint_rows(self, painter: QPainter, rect: QRectF, kind: str, pad: float) -> None:
        rows = self.tops.get(kind) or []
        row_top = rect.top() + 70
        inner = rect.width() - pad * 2

        painter.setFont(self._f_caption)
        painter.setPen(QColor(83, 94, 113))
        painter.drawText(
            QRectF(rect.left() + pad, row_top - 6, inner, 12),
            int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
            "TOP 10",
        )

        if not rows:
            painter.setFont(self._f_app)
            painter.setPen(QColor(255, 255, 255, 60))
            painter.drawText(
                QRectF(rect.left() + pad, row_top + 4, inner, 20),
                int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
                "暂无数据",
            )
            return

        for rank, app in enumerate(rows):
            self._paint_row(painter, rect, kind, app, rank, row_top, pad)

        if len(rows) < 10:
            note_top = row_top + len(rows) * 21.0 + 3
            painter.setPen(QPen(QColor(255, 255, 255, 14), 1, Qt.PenStyle.DashLine))
            painter.drawLine(
                int(rect.left() + pad), int(note_top), int(rect.right() - pad), int(note_top)
            )
            painter.setFont(self._f_caption)
            painter.setPen(QColor(255, 255, 255, 55))
            painter.drawText(
                QRectF(rect.left() + pad, note_top + 3, inner, 18),
                int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
                "其余进程无 GPU 活动" if kind == "gpu" else "其余进程低于显示阈值",
            )

    def _paint_row(
        self,
        painter: QPainter,
        rect: QRectF,
        kind: str,
        app: dict,
        rank: int,
        row_top: float,
        pad: float,
    ) -> None:
        y = row_top + rank * 21.0
        name = str(app.get("name") or "")
        painter.setFont(self._f_rank)
        painter.setPen(ACCENTS[kind].lighter(115) if rank == 0 else QColor(93, 104, 123))
        painter.drawText(
            QRectF(rect.left() + pad, y, 12, 21),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            str(rank + 1),
        )

        icon_rect = QRectF(rect.left() + pad + 15, y + 3.5, 14, 14)
        pixmap = self._icons.get(name)
        if pixmap is not None and not pixmap.isNull():
            painter.drawPixmap(icon_rect.toRect(), pixmap)
        else:
            seed = sum(ord(ch) for ch in (name or "?"))
            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(QColor.fromHsv((seed * 47) % 360, 105, 140, 210))
            painter.drawRoundedRect(icon_rect, 3.5, 3.5)

        painter.setFont(self._f_app)
        painter.setPen(QColor(196, 205, 220))
        name_w = int(rect.width() - pad * 2 - 15 - 16 - 58)
        fm = QFontMetrics(self._f_app)
        painter.drawText(
            QRectF(rect.left() + pad + 33, y, name_w, 21),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            fm.elidedText(nice_name(name), Qt.TextElideMode.ElideRight, name_w),
        )

        painter.setFont(self._f_app_val)
        painter.setPen(QColor(132, 144, 166))
        painter.drawText(
            QRectF(rect.right() - pad - 52, y, 52, 21),
            int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
            self._row_value(kind, app),
        )

    @staticmethod
    def _row_value(kind: str, app: dict) -> str:
        if kind == "mem":
            return f"{_num(app.get('mem')) / (1024 ** 3):.2f} GB"
        return f"{_num(app.get(kind)):.1f}%"

    # ------------------------------------------------------------------ disk
    def _paint_disk(self, painter: QPainter) -> None:
        rect = QRectF(0, DISK_TOP, DASH_W, DISK_H)
        self._card(painter, rect)
        pad = 16.0
        inner = rect.width() - pad * 2

        painter.setFont(self._f_section)
        painter.setPen(QColor(226, 233, 244))
        painter.drawText(
            QRectF(rect.left() + pad, rect.top() + 9, 120, 18),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            "磁盘",
        )

        filled = [row for row in self.series if row["load"] is not None]
        peak = max((row["load"] for row in filled), default=0.0)
        if filled:
            if self.span_hours < 0.2:
                summary = f"刚开始记录 · 峰值 {peak:.0f}%"
            elif self.span_hours < 24:
                summary = f"已记录 {self.span_hours:.1f} 小时 · 峰值 {peak:.0f}%"
            else:
                summary = f"近 7 天 · 峰值 {peak:.0f}%"
        else:
            summary = "开始记录中"
        extra = max(0, len(self.by_disk) - 6)
        if extra:
            summary = f"{summary} · +{extra} 块"
        painter.setFont(self._f_caption)
        painter.setPen(QColor(111, 122, 141))
        painter.drawText(
            QRectF(rect.right() - pad - 300, rect.top() + 9, 300, 18),
            int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
            summary,
        )

        names = self._visible_disks()
        self._paint_disk_rows(painter, rect, pad, names)
        chart = QRectF(rect.left() + pad, rect.top() + DISK_CHART_TOP, inner, DISK_CHART_H)
        self._paint_chart(painter, chart, names)
        self._paint_axis(painter, chart)
        self._paint_peak_list(painter, rect, pad)

    def _visible_disks(self) -> list[str]:
        names = list(self.by_disk.keys())
        return names[:6]

    def _paint_disk_rows(
        self, painter: QPainter, rect: QRectF, pad: float, names: list[str]
    ) -> None:
        if not names:
            painter.setFont(self._f_caption)
            painter.setPen(QColor(255, 255, 255, 60))
            painter.drawText(
                QRectF(rect.left() + pad, rect.top() + DISK_ROWS_TOP, rect.width() - pad * 2, 18),
                int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
                "等待首个采样…",
            )
            return

        inner = rect.width() - pad * 2
        gap = 16.0
        col_w = (inner - gap) / 2.0
        by_name = {str(d.get("name") or ""): d for d in (self.data.get("disks") or []) if isinstance(d, dict)}
        for index, name in enumerate(names):
            col = index % 2
            row = index // 2
            x = rect.left() + pad + col * (col_w + gap)
            y = rect.top() + DISK_ROWS_TOP + row * DISK_ROW_PITCH
            color = DISK_COLORS[index % len(DISK_COLORS)]
            disk = by_name.get(name) or {}
            self._paint_disk_row(painter, x, y, col_w, name, disk, color)

    def _paint_disk_row(
        self,
        painter: QPainter,
        x: float,
        y: float,
        width: float,
        name: str,
        disk: dict,
        color: QColor,
    ) -> None:
        total = _num(disk.get("total"))
        free = _num(disk.get("free"))
        used = 0.0
        if total > 0:
            used = max(0.0, min(100.0, (total - free) / total * 100.0))
        load = clamp_pct(disk.get("load"))
        state = STATE_COLORS[state_for("disk", used)]

        painter.setFont(self._f_pill)
        painter.setPen(color.lighter(125))
        painter.drawText(
            QRectF(x, y, 18, 16),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            name,
        )

        bar = QRectF(x + 19, y + 5.5, max(48.0, width * 0.32), 5.0)
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(255, 255, 255, 20))
        painter.drawRoundedRect(bar, 2.5, 2.5)
        if used > 0:
            fill = QRectF(bar.left(), bar.top(), max(1.5, bar.width() * used / 100.0), bar.height())
            grad = QLinearGradient(fill.topLeft(), fill.topRight())
            grad.setColorAt(0.0, state["c1"])
            grad.setColorAt(1.0, state["c2"])
            painter.setBrush(QBrush(grad))
            painter.drawRoundedRect(fill, 2.5, 2.5)

        painter.setFont(self._f_caption)
        painter.setPen(state["tone"])
        painter.drawText(
            QRectF(bar.right() + 6, y, 32, 16),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            f"{used:.0f}%",
        )
        painter.setPen(QColor(124, 135, 155))
        painter.drawText(
            QRectF(bar.right() + 40, y, 102, 16),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            f"余 {_gb(free)}/{_gb(total)}" if disk else "无容量数据",
        )
        painter.setPen(
            STATE_COLORS[state_for("disk", load)]["tone"]
            if load >= 60
            else QColor(113, 124, 143)
        )
        painter.drawText(
            QRectF(x + width - 50, y, 50, 16),
            int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
            f"负载 {load:.0f}%",
        )

    def _paint_chart(self, painter: QPainter, chart: QRectF, names: list[str]) -> None:
        baseline = chart.bottom()
        painter.setPen(QPen(QColor(255, 255, 255, 16), 1))
        painter.drawLine(int(chart.left()), int(baseline), int(chart.right()), int(baseline))

        painter.setPen(QPen(QColor(255, 255, 255, 12), 1, Qt.PenStyle.DashLine))
        for fraction in (0.5, 1.0):
            y = baseline - chart.height() * fraction
            painter.drawLine(int(chart.left()), int(y), int(chart.right()), int(y))

        threshold = baseline - chart.height() * DISK_PEAK_MIN / 100.0
        painter.setPen(QPen(QColor(180, 105, 110, 90), 1, Qt.PenStyle.DashLine))
        painter.drawLine(int(chart.left()), int(threshold), int(chart.right()), int(threshold))
        painter.setFont(self._f_caption)
        painter.setPen(QColor(180, 105, 110, 150))
        painter.drawText(
            QRectF(chart.right() - 30, threshold - 14, 30, 12),
            int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
            "80%",
        )

        count = max(1, len(self.series))
        pitch = chart.width() / count
        if not names:
            return

        filled_count = sum(1 for row in self.series if row["load"] is not None)
        if filled_count < 12:
            hint = (
                "正在积累磁盘历史 · 30 分钟一个采样点，最长保留 7 天"
                if filled_count == 0
                else f"历史数据积累中 · 已记录 {filled_count} 个半小时时段"
            )
            painter.setFont(self._f_caption)
            painter.setPen(QColor(255, 255, 255, 92))
            painter.drawText(
                QRectF(chart.left(), chart.center().y() - 10, chart.width(), 20),
                int(Qt.AlignmentFlag.AlignCenter),
                hint,
            )

        for index, name in enumerate(names):
            rows = self.by_disk.get(name) or []
            if not rows:
                continue
            color = DISK_COLORS[index % len(DISK_COLORS)]
            pen = QPen(QColor(color.red(), color.green(), color.blue(), 215), 1.5)
            pen.setJoinStyle(Qt.PenJoinStyle.RoundJoin)
            pen.setCapStyle(Qt.PenCapStyle.RoundCap)
            painter.setPen(pen)
            painter.setBrush(Qt.BrushStyle.NoBrush)

            path = QPainterPath()
            started = False
            last_index = -2
            segment: list[tuple[float, float]] = []
            for row_index, row in enumerate(rows):
                load = row["load"]
                if load is None:
                    if len(segment) == 1:
                        painter.setPen(Qt.PenStyle.NoPen)
                        painter.setBrush(QColor(color.red(), color.green(), color.blue(), 220))
                        painter.drawEllipse(
                            QRectF(segment[0][0] - 1.4, segment[0][1] - 1.4, 2.8, 2.8)
                        )
                    segment = []
                    started = False
                    continue
                x = chart.left() + row_index * pitch + pitch / 2
                y = baseline - chart.height() * clamp_pct(load) / 100.0
                if not started or row_index != last_index + 1:
                    path.moveTo(x, y)
                    started = True
                else:
                    path.lineTo(x, y)
                segment.append((x, y))
                last_index = row_index
            painter.drawPath(path)
            if segment:
                painter.setPen(Qt.PenStyle.NoPen)
                painter.setBrush(QColor(color.red(), color.green(), color.blue(), 225))
                painter.drawEllipse(
                    QRectF(segment[-1][0] - 1.6, segment[-1][1] - 1.6, 3.2, 3.2)
                )

        self._paint_peak_marks(painter, chart, pitch)

    def _paint_peak_marks(self, painter: QPainter, chart: QRectF, pitch: float) -> None:
        if not self.peaks or len(self.series) < 2:
            return
        first = self.series[0]["ts"]
        baseline = chart.bottom()
        for row in self.peaks:
            index = int(round((row["ts"] - first) / max(1, self.series[1]["ts"] - first)))
            if index < 0 or index >= len(self.series):
                continue
            x = chart.left() + index * pitch + pitch / 2
            y = baseline - chart.height() * clamp_pct(row["load"]) / 100.0
            painter.setPen(QPen(QColor(255, 255, 255, 28), 1))
            painter.drawLine(int(x), int(y), int(x), int(baseline))
            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(QColor(251, 113, 133, 235))
            painter.drawEllipse(QRectF(x - 2.6, y - 2.6, 5.2, 5.2))

    def _paint_axis(self, painter: QPainter, chart: QRectF) -> None:
        count = max(1, len(self.series))
        pitch = chart.width() / count
        painter.setFont(self._f_caption)
        painter.setPen(QColor(98, 109, 129))
        for fraction, text in ((0.0, "7 天前"), (0.5, "3 天前"), (1.0, "现在")):
            index = min(count - 1, int(fraction * (count - 1)))
            x = chart.left() + index * pitch
            if fraction >= 1.0:
                left, align = x - 60, Qt.AlignmentFlag.AlignRight
            elif fraction <= 0.0:
                left, align = x, Qt.AlignmentFlag.AlignLeft
            else:
                left, align = x - 30, Qt.AlignmentFlag.AlignHCenter
            painter.drawText(
                QRectF(left, chart.bottom() + 6, 60, 13),
                int(align | Qt.AlignmentFlag.AlignVCenter),
                text,
            )

    def _paint_peak_list(self, painter: QPainter, rect: QRectF, pad: float) -> None:
        label_top = rect.top() + 196
        inner = rect.width() - pad * 2
        painter.setFont(self._f_caption)
        painter.setPen(QColor(150, 160, 178))
        painter.drawText(
            QRectF(rect.left() + pad, label_top, 120, 14),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            "高负载归因",
        )
        painter.setPen(QColor(83, 94, 113))
        painter.drawText(
            QRectF(rect.left() + pad + 64, label_top, inner - 64, 14),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            "峰值时进程 IO 最高 + 盘读写队列 · ≥80%",
        )

        peaks = [row for row in self.peaks if row["load"] is not None]
        if not peaks:
            painter.setPen(QColor(255, 255, 255, 60))
            painter.drawText(
                QRectF(rect.left() + pad, label_top + 20, inner, 20),
                int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
                "暂无 ≥80% 的磁盘高负载记录",
            )
            return

        fm = QFontMetrics(self._f_app)
        for index, row in enumerate(peaks[:DISK_PEAK_COUNT]):
            top = label_top + 20 + index * 22
            name = str(row.get("app") or "")
            app_text = nice_name(name) if name else "未归因（系统 IO）"
            disk_index = self._disk_index(str(row.get("disk") or ""))
            color = DISK_COLORS[disk_index % len(DISK_COLORS)]

            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(QColor(color.red(), color.green(), color.blue(), 190))
            painter.drawRoundedRect(QRectF(rect.left() + pad, top + 3, 2.5, 14), 1.2, 1.2)

            icon_rect = QRectF(rect.left() + pad + 8, top + 3.5, 13, 13)
            pixmap = self._icons.get(name)
            if pixmap is not None and not pixmap.isNull():
                painter.drawPixmap(icon_rect.toRect(), pixmap)
            else:
                seed = sum(ord(ch) for ch in (name or "?"))
                painter.setBrush(QColor.fromHsv((seed * 47) % 360, 105, 140, 210))
                painter.drawRoundedRect(icon_rect, 3.0, 3.0)

            painter.setFont(self._f_app)
            painter.setPen(QColor(196, 205, 220))
            text = f"{row.get('disk') or ''} · {app_text} · {row['load']:.0f}%"
            cause = self._peak_cause(row)
            if cause:
                text = f"{text} · {cause}"
            text_w = inner - 120
            painter.drawText(
                QRectF(rect.left() + pad + 26, top, text_w, 20),
                int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
                fm.elidedText(text, Qt.TextElideMode.ElideRight, int(text_w)),
            )
            painter.setFont(self._f_caption)
            painter.setPen(QColor(111, 122, 141))
            painter.drawText(
                QRectF(rect.right() - pad - 90, top, 90, 20),
                int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
                _ago(int(row["ts"])),
            )

    @staticmethod
    def _peak_cause(row: dict) -> str:
        read = _num(row.get("read"))
        write = _num(row.get("write"))
        queue = _num(row.get("queue"))
        if read <= 0 and write <= 0:
            return ""
        if write >= read * 1.5 and write > 0:
            flow = f"写入 {_rate(write)}"
        elif read >= write * 1.5 and read > 0:
            flow = f"读取 {_rate(read)}"
        else:
            flow = f"读写 {_rate(read + write)}"
        if queue >= 0.5:
            flow += f" · 队列 {queue:.1f}" if queue < 10 else f" · 队列 {queue:.0f}"
        return flow

    def _disk_index(self, name: str) -> int:
        names = list(self.by_disk.keys())
        return names.index(name) if name in names else 0

    # ------------------------------------------------------------------ helpers
    def _card(self, painter: QPainter, rect: QRectF) -> None:
        painter.setPen(QPen(QColor(255, 255, 255, 16), 1))
        painter.setBrush(QColor(255, 255, 255, 6))
        painter.drawRoundedRect(rect, 12.0, 12.0)

    def _pct(self, kind: str) -> float | None:
        if not self.data:
            return None
        if kind == "cpu":
            return clamp_pct(self.data.get("cpu"))
        if kind == "mem":
            total = _num(self.data.get("memTotal"))
            used = _num(self.data.get("memUsed"))
            if total <= 0:
                return 0.0
            return max(0.0, min(100.0, used / total * 100.0))
        util = self.gpu_info.get("util")
        if util is not None:
            return clamp_pct(util)
        return clamp_pct(self.data.get("gpuFallback"))


class MainWindow(QWidget):
    settings_changed = Signal(dict)
    reset_position_requested = Signal()
    quit_requested = Signal()
    adjust_position_requested = Signal()
    closing = Signal()
    closed = Signal()

    def __init__(
        self, cfg: dict, version: str = "", cpu_model: str = "", screen=None
    ) -> None:
        super().__init__(None, self._flags())
        self.cfg = dict(cfg)
        self.cpu_model = cpu_model
        self._version = version
        self._screen = screen or self.screen()
        self._mini_rect: QRect | None = None
        self._mini_rect_provider = None
        self._target_rect = QRect()
        self._anim: QParallelAnimationGroup | None = None
        self._closing = False
        self._allow_close = False
        self._closed_emitted = False

        self.setWindowTitle("SysHUD 监控中心")
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self.setAttribute(Qt.WidgetAttribute.WA_NoSystemBackground, True)
        self.resize(MAIN_W, MAIN_H)

        self.pane = SettingsPane(cfg, version)
        self.pane.setParent(self)
        self.pane.setGeometry(PANE_X, BODY_TOP, PANE_W, PANE_H)
        self.pane.settings_changed.connect(self.settings_changed)
        self.pane.reset_position_requested.connect(self.reset_position_requested)
        self.pane.quit_requested.connect(self.quit_requested)
        self.pane.adjust_position_requested.connect(self.adjust_position_requested)

        self.dash = Dashboard(self, cpu_model)
        self.dash.setGeometry(DASH_X, BODY_TOP, DASH_W, DASH_H)

        self.close_button = QPushButton("✕", self)
        self.close_button.setObjectName("closeMain")
        self.close_button.setFixedSize(28, 28)
        self.close_button.move(MAIN_W - 46, 12)
        self.close_button.setCursor(Qt.CursorShape.PointingHandCursor)
        self.close_button.setStyleSheet(
            "QPushButton#closeMain { border: none; background: transparent;"
            " color: #8d99ad; font-size: 15px; border-radius: 7px; }"
            "QPushButton#closeMain:hover { background: rgba(255, 255, 255, 20); color: #ffffff; }"
        )
        self.close_button.clicked.connect(self.close)

        self._center()

    @staticmethod
    def _flags():
        return (
            Qt.WindowType.FramelessWindowHint
            | Qt.WindowType.Window
            | Qt.WindowType.WindowStaysOnTopHint
            | Qt.WindowType.NoDropShadowWindowHint
        )

    def _center(self) -> None:
        screen = self._screen or self.screen()
        if screen is None:
            return
        area = screen.availableGeometry()
        self.move(
            area.left() + max(0, (area.width() - MAIN_W) // 2),
            area.top() + max(0, (area.height() - MAIN_H) // 2),
        )

    # ------------------------------------------------------------------ api
    def apply_config(self, cfg: dict) -> None:
        self.cfg = dict(cfg)
        self.pane.apply_config(cfg)

    def set_metrics(self, data: dict, history=None) -> None:
        self.dash.set_metrics(data, history)

    def set_gpu_info(self, info: dict) -> None:
        self.dash.set_gpu_info(info)

    def set_adjusting(self, active: bool) -> None:
        self.pane.set_adjusting(active)

    def set_mini_rect_provider(self, provider) -> None:
        self._mini_rect_provider = provider

    def show_toast(self, text: str) -> None:
        self.pane.show_toast(text)

    # ------------------------------------------------------------------ animation
    def animate_open(self, start_rect: QRect) -> None:
        self._mini_rect = QRect(start_rect)
        self._target_rect = QRect(self.geometry())
        self.setMinimumSize(0, 0)
        self.setMaximumSize(16777215, 16777215)
        self.setGeometry(self._mini_rect)
        self.setWindowOpacity(0.0)
        self.show()
        self.raise_()
        self.activateWindow()

        group = QParallelAnimationGroup(self)
        geometry = QPropertyAnimation(self, b"geometry", group)
        geometry.setDuration(300)
        geometry.setStartValue(self._mini_rect)
        geometry.setEndValue(self._target_rect)
        geometry.setEasingCurve(QEasingCurve.Type.OutCubic)

        fade = QPropertyAnimation(self, b"windowOpacity", group)
        fade.setDuration(240)
        fade.setStartValue(0.0)
        fade.setEndValue(1.0)
        fade.setEasingCurve(QEasingCurve.Type.OutCubic)

        group.addAnimation(geometry)
        group.addAnimation(fade)
        group.finished.connect(self._on_open_finished)
        self._anim = group
        group.start()

    def _on_open_finished(self) -> None:
        if self._closing:
            return
        self.setFixedSize(MAIN_W, MAIN_H)
        self.setWindowOpacity(1.0)

    def animate_close(self) -> None:
        if self._closing:
            return
        target = self._mini_rect
        if self._mini_rect_provider is not None:
            try:
                candidate = self._mini_rect_provider()
                if isinstance(candidate, QRect) and candidate.isValid():
                    target = QRect(candidate)
            except Exception:
                pass
        if target is None or not target.isValid():
            self._finish_close()
            return

        self._closing = True
        self.closing.emit()
        if self._anim is not None:
            self._anim.stop()
        self.setMinimumSize(0, 0)
        self.setMaximumSize(16777215, 16777215)

        group = QParallelAnimationGroup(self)
        geometry = QPropertyAnimation(self, b"geometry", group)
        geometry.setDuration(240)
        geometry.setStartValue(self.geometry())
        geometry.setEndValue(target)
        geometry.setEasingCurve(QEasingCurve.Type.InCubic)

        fade = QPropertyAnimation(self, b"windowOpacity", group)
        fade.setDuration(220)
        fade.setStartValue(self.windowOpacity())
        fade.setEndValue(0.0)
        fade.setEasingCurve(QEasingCurve.Type.InCubic)

        group.addAnimation(geometry)
        group.addAnimation(fade)
        group.finished.connect(self._finish_close)
        self._anim = group
        group.start()

    def _finish_close(self) -> None:
        self._closing = False
        self._allow_close = True
        self.close()

    # ------------------------------------------------------------------ window
    def paintEvent(self, _event) -> None:
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        card = QRectF(8, 8, max(0, self.width() - 16), max(0, self.height() - 16))
        draw_card(painter, card, 16.0)

        painter.setFont(font(8.2, QFont.Weight.DemiBold, 1.6))
        painter.setPen(QColor(131, 230, 197))
        painter.drawText(
            QRectF(24, 12, 90, 24),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            "SYS HUD",
        )
        painter.setFont(font(8.4))
        painter.setPen(QColor(98, 109, 129))
        painter.drawText(
            QRectF(104, 12, 220, 24),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            "监控中心 · 悬浮窗设置与深度数据",
        )

        version = f"v{self._version}" if self._version else ""
        if version:
            painter.setFont(font(7.6))
            painter.setPen(QColor(83, 94, 113))
            painter.drawText(
                QRectF(MAIN_W - 130, 12, 70, 24),
                int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
                version,
            )

        painter.setPen(QPen(QColor(255, 255, 255, 14), 1))
        painter.drawLine(20, 46, max(20, self.width() - 20), 46)
        painter.end()

    def mousePressEvent(self, event) -> None:
        if event.button() == Qt.MouseButton.LeftButton and event.position().y() < 46:
            handle = self.windowHandle()
            if handle is not None:
                handle.startSystemMove()
                return
        super().mousePressEvent(event)

    def keyPressEvent(self, event) -> None:
        if event.key() == Qt.Key.Key_Escape:
            self.close()
            return
        super().keyPressEvent(event)

    def closeEvent(self, event) -> None:
        if self._allow_close or self._mini_rect is None:
            if not self._closed_emitted:
                self._closed_emitted = True
                self.pane.flush()
                self.closed.emit()
            event.accept()
            return
        event.ignore()
        self.animate_close()
