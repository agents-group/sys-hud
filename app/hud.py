from __future__ import annotations

import os
import time

from PySide6.QtCore import QFileInfo, QPoint, QRectF, QSize, Qt, QTimer, Signal
from PySide6.QtGui import (
    QBrush,
    QColor,
    QFont,
    QFontMetrics,
    QCursor,
    QLinearGradient,
    QPainter,
    QPen,
    QPixmap,
)
from PySide6.QtWidgets import QFileIconProvider, QMenu, QWidget

from .common import (
    SYSTEM_PROCESS_NAMES,
    STATE_COLORS,
    clamp_pct,
    draw_card,
    draw_tag,
    fmt_pct,
    font,
    nice_name,
    shorten_gpu_name,
    state_for,
)
from .winapi import process_exe, set_click_through, set_topmost

HUD_W = 221
HUD_H = 412
CARD = QRectF(8, 8, 205, 396)

LEFT = 20.0
RIGHT = 203.0
SECTION_TOPS = (28.0, 154.0, 280.0)
ROW_START = 55.0
ROW_HEIGHT = 18.0
CORE_BAR_W = 3.0
CORE_BAR_GAP = 1.2
CORE_BAR_H = 11.0
CAPTION_RIGHT_W = 90.0

DISK_TOP = 404.0
DISK_HEAD_H = 22.0
DISK_ROW_H = 21.0
DISK_BOTTOM_PAD = 12.0
DISK_MAX_ROWS = 8
DISK_HIST_BUCKETS = 40
DISK_BUCKET_SEC = 180.0

MEMORY_TYPES = {
    20: "DDR",
    21: "DDR2",
    22: "DDR2",
    24: "DDR3",
    26: "DDR4",
    27: "LPDDR",
    28: "LPDDR2",
    29: "LPDDR3",
    30: "LPDDR4",
    34: "DDR5",
    35: "LPDDR5",
}

METRIC_TAGS = {
    "cpu": QColor(110, 168, 255),
    "gpu": QColor(79, 209, 197),
    "mem": QColor(185, 140, 255),
    "disk": QColor(226, 168, 96),
}

CORE_BAR_COLORS = {
    "green": QColor(111, 122, 141),
    "amber": QColor(170, 141, 96),
    "red": QColor(180, 105, 110),
}

CORE_BAR_WARN = 80.0
CORE_BAR_DANGER = 95.0


class HudWindow(QWidget):
    request_settings = Signal()
    request_passthrough = Signal(bool)
    request_hide = Signal()
    request_quit = Signal()
    position_changed = Signal(int, int)

    def __init__(self, cfg: dict, cpu_model: str = "") -> None:
        super().__init__(None, self._window_flags())
        self.cfg = dict(cfg)
        self.cpu_model = cpu_model
        self.metrics: dict | None = None
        self.gpu_info: dict = {"name": "", "util": None, "used_mb": None, "total_mb": None}
        self.mem_hw: dict = {}
        self.per_core: list[float] = []
        self.tops = {"cpu": [], "gpu": [], "mem": []}
        self.disks: list[dict] = []

        self._disk_hist: dict[str, dict[int, float]] = {}
        self._disk_bucket = 0
        self._disk_rows = 0
        self._hud_h = HUD_H
        self._card = CARD

        self._passthrough_active = False
        self._adjusting = False
        self._hovered = False
        self._dragging = False
        self._drag_offset = QPoint(0, 0)

        self._icons: dict[str, QPixmap | None] = {}
        self._icon_provider = QFileIconProvider()

        self._f_label = font(9.0, QFont.Weight.DemiBold, 1.15)
        self._f_value = font(17.5, QFont.Weight.DemiBold)
        self._f_unit = font(8.4)
        self._f_caption = font(8.0)
        self._f_rank = font(7.4, QFont.Weight.Bold)
        self._f_app = font(8.4)
        self._f_app_val = font(8.0)
        self._f_letter = font(7.0, QFont.Weight.DemiBold)
        self._f_disk = font(8.2, QFont.Weight.DemiBold)

        self.setWindowTitle("SysHUD")
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self.setAttribute(Qt.WidgetAttribute.WA_ShowWithoutActivating, True)
        self.setAttribute(Qt.WidgetAttribute.WA_NoSystemBackground, True)
        self.setMouseTracking(True)
        self.setFixedSize(HUD_W, HUD_H)
        self.setCursor(Qt.CursorShape.SizeAllCursor)

        self._hover_timer = QTimer(self)
        self._hover_timer.setInterval(90)
        self._hover_timer.timeout.connect(self._check_hover)

        self._opacity_target = float(self.cfg.get("opacity", 0.94))
        self.setWindowOpacity(self._opacity_target)

    @staticmethod
    def _window_flags():
        flags = Qt.WindowType.FramelessWindowHint | Qt.WindowType.Tool
        flags |= Qt.WindowType.NoDropShadowWindowHint
        return flags

    # ------------------------------------------------------------------ state
    def apply_config(self, cfg: dict) -> None:
        self.cfg = dict(cfg)
        if not self._hovered:
            self.setWindowOpacity(float(self.cfg.get("opacity", 0.94)))
        set_topmost(int(self.winId()), bool(self.cfg.get("always_on_top", True)))
        self.update()

    def set_metrics(self, data: dict) -> None:
        self.metrics = data
        hw = data.get("memHw")
        if isinstance(hw, dict):
            self.mem_hw = hw
        per_core = data.get("perCore")
        if isinstance(per_core, list):
            self.per_core = [clamp_pct(value) for value in per_core]
        else:
            self.per_core = []
        disks = data.get("disks")
        if isinstance(disks, list):
            self.disks = [item for item in disks if isinstance(item, dict)]
            self._track_disks()
            self._apply_disk_layout()
        else:
            self.disks = []
        apps = data.get("apps") or []
        if not isinstance(apps, list):
            apps = []
        self.tops = {
            "cpu": self._top(apps, lambda a: _num(a.get("cpu")), 0.05),
            "gpu": self._top(apps, lambda a: _num(a.get("gpu")), 0.1),
            "mem": self._top(apps, lambda a: _num(a.get("mem")), 1024 * 1024),
        }
        self._resolve_icons()
        self.update()

    def set_gpu_info(self, info: dict) -> None:
        self.gpu_info = dict(info)
        self.update()

    def set_passthrough_active(self, active: bool) -> None:
        self._passthrough_active = bool(active)
        try:
            set_click_through(int(self.winId()), self._passthrough_active)
        except Exception:
            pass
        if self._passthrough_active:
            self._hover_timer.start()
        else:
            self._hover_timer.stop()
            self._set_hovered(False)
            self.update()

    def is_passthrough_active(self) -> bool:
        return self._passthrough_active

    def set_adjusting(self, active: bool) -> None:
        self._adjusting = bool(active)
        self.update()

    # ------------------------------------------------------------------ geometry
    def restore_position(self) -> None:
        screen = self.screen()
        if screen is None:
            return
        area = screen.availableGeometry()
        x = self.cfg.get("x")
        y = self.cfg.get("y")
        if isinstance(x, int) and isinstance(y, int):
            rect = self.frameGeometry()
            rect.moveTopLeft(QPoint(x, y))
            for candidate in self.screen().virtualSiblings():
                if candidate.availableGeometry().intersects(rect):
                    self.move(x, y)
                    return
        self.move(area.right() - HUD_W - 24, area.top() + 60)

    def reset_position(self) -> None:
        screen = self.screen()
        if screen is None:
            return
        area = screen.availableGeometry()
        self.move(area.right() - HUD_W - 24, area.top() + 60)
        self.position_changed.emit(self.x(), self.y())

    def moveEvent(self, event) -> None:
        super().moveEvent(event)
        self.position_changed.emit(self.x(), self.y())

    # ------------------------------------------------------------------ hover
    def _check_hover(self) -> None:
        if not self._passthrough_active:
            return
        inside = self.frameGeometry().contains(QCursor.pos())
        if inside != self._hovered:
            self._set_hovered(inside)

    def _set_hovered(self, value: bool) -> None:
        if self._hovered == value:
            return
        self._hovered = value
        target = float(self.cfg.get("hover_opacity", 0.16)) if value else float(self.cfg.get("opacity", 0.94))
        self._animate_opacity(target)

    def _animate_opacity(self, target: float) -> None:
        target = max(0.03, min(1.0, float(target)))
        if abs(self.windowOpacity() - target) < 0.005:
            return
        start = self.windowOpacity()
        steps = 12
        self._anim_from = start
        self._anim_to = target
        self._anim_step = 0
        if not hasattr(self, "_anim_timer"):
            self._anim_timer = QTimer(self)
            self._anim_timer.setInterval(16)
            self._anim_timer.timeout.connect(self._anim_tick)
        self._anim_step = 0
        self._anim_timer.start()

    def _anim_tick(self) -> None:
        self._anim_step += 1
        t = min(1.0, self._anim_step / 12.0)
        eased = 1 - (1 - t) ** 3
        self.setWindowOpacity(self._anim_from + (self._anim_to - self._anim_from) * eased)
        if t >= 1.0:
            self._anim_timer.stop()

    # ------------------------------------------------------------------ data helpers
    @staticmethod
    def _top(apps: list, pick, minimum: float) -> list:
        ranked = []
        for app in apps:
            name = str(app.get("name") or "").lower()
            if name in SYSTEM_PROCESS_NAMES:
                continue
            try:
                value = pick(app)
            except Exception:
                continue
            if value >= minimum:
                ranked.append((app, value))
        ranked.sort(key=lambda item: item[1], reverse=True)
        return [item[0] for item in ranked[:3]]

    def _resolve_icons(self) -> None:
        changed = False
        for items in self.tops.values():
            for app in items:
                name = str(app.get("name") or "")
                if not name or name in self._icons:
                    continue
                self._icons[name] = self._load_icon(app)
                changed = True
        if changed:
            self.update()

    def _load_icon(self, app: dict) -> QPixmap | None:
        try:
            pid = int(app.get("pid") or 0)
        except (TypeError, ValueError):
            pid = 0
        path = process_exe(pid)
        if not path:
            return None
        try:
            icon = self._icon_provider.icon(QFileInfo(path))
            pixmap = icon.pixmap(QSize(16, 16))
            return None if pixmap.isNull() else pixmap
        except Exception:
            return None

    def _gpu_util(self) -> float | None:
        util = self.gpu_info.get("util")
        if util is not None:
            return clamp_pct(util)
        if self.metrics and self.metrics.get("gpuFallback") is not None:
            return clamp_pct(self.metrics.get("gpuFallback"))
        return None

    def _gpu_mem_text(self) -> str:
        used = self.gpu_info.get("used_mb")
        total = self.gpu_info.get("total_mb")
        if used is None or total is None:
            return "显存 --"
        avail = max(0.0, float(total) - float(used))
        return f"可用 {avail / 1024:.1f}G/{float(total) / 1024:.1f}G"

    def _mem_side_text(self, width: float) -> str:
        hw = self.mem_hw or {}
        count = int(_num(hw.get("count")))
        speed = int(_num(hw.get("speed")))
        kind = MEMORY_TYPES.get(int(_num(hw.get("type"))), "")
        candidates: list[str] = []
        if speed > 0 and count > 0:
            if kind:
                candidates.append(f"{kind} {speed} ×{count}")
            candidates.append(f"{speed}MHz ×{count}")
            candidates.append(f"{speed}×{count}")
        elif speed > 0:
            if kind:
                candidates.append(f"{kind} {speed}MHz")
            candidates.append(f"{speed}MHz")
        elif count > 0:
            candidates.append(f"{count} 根")
        if not candidates:
            return ""
        fm = QFontMetrics(self._f_caption)
        for text in candidates:
            if fm.horizontalAdvance(text) <= width:
                return text
        return candidates[-1]

    # ------------------------------------------------------------------ disks
    def _track_disks(self) -> None:
        bucket = int(time.monotonic() // DISK_BUCKET_SEC)
        self._disk_bucket = bucket
        alive = set()
        for disk in self.disks:
            name = str(disk.get("name") or "")
            if not name:
                continue
            alive.add(name)
            load = clamp_pct(disk.get("load"))
            hist = self._disk_hist.setdefault(name, {})
            prev = hist.get(bucket)
            if prev is None or load > prev:
                hist[bucket] = load
        oldest = bucket - DISK_HIST_BUCKETS + 1
        for name in list(self._disk_hist):
            hist = self._disk_hist[name]
            if name not in alive:
                del self._disk_hist[name]
                continue
            for key in [k for k in hist if k < oldest]:
                del hist[key]

    def _apply_disk_layout(self) -> None:
        rows = min(len(self.disks), DISK_MAX_ROWS)
        height = HUD_H
        if rows > 0:
            height = int(DISK_TOP + DISK_HEAD_H + rows * DISK_ROW_H + DISK_BOTTOM_PAD + 8)
        if rows == self._disk_rows and height == self._hud_h:
            return
        self._disk_rows = rows
        self._hud_h = height
        self._card = QRectF(8, 8, HUD_W - 16, height - 16)
        self.setFixedSize(HUD_W, height)
        self._keep_on_screen()

    def _keep_on_screen(self) -> None:
        screen = self.screen()
        if screen is None:
            return
        area = screen.availableGeometry()
        overflow = self.y() + self._hud_h - area.bottom()
        if overflow > 0:
            self.move(self.x(), max(area.top(), self.y() - overflow))

    # ------------------------------------------------------------------ painting
    def paintEvent(self, _event) -> None:
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        painter.setRenderHint(QPainter.RenderHint.TextAntialiasing, True)

        draw_card(painter, self._card, 16.0)
        self._paint_cpu(painter)
        self._paint_gpu(painter)
        self._paint_mem(painter)
        self._paint_disks(painter)
        if self._adjusting:
            pen = QPen(QColor(131, 230, 197, 170), 1.3, Qt.PenStyle.DashLine)
            pen.setDashPattern([4.0, 3.0])
            painter.setPen(pen)
            painter.setBrush(Qt.BrushStyle.NoBrush)
            painter.drawRoundedRect(self._card.adjusted(1.5, 1.5, -1.5, -1.5), 14.5, 14.5)
        painter.end()

    def _paint_section_header(self, painter: QPainter, index: int, kind: str, pct: float | None) -> None:
        top = SECTION_TOPS[index]
        if index > 0:
            painter.setPen(QColor(255, 255, 255, 12))
            painter.drawLine(int(LEFT), int(top - 8), int(RIGHT), int(top - 8))

        draw_tag(painter, QRectF(LEFT - 6, top + 7, 0, 0).center(), METRIC_TAGS[kind], 2.0)

        label = {"cpu": "CPU", "gpu": "GPU", "mem": "内存"}[kind]
        painter.setFont(self._f_label)
        painter.setPen(QColor(141, 153, 173))
        label_w = QFontMetrics(self._f_label).horizontalAdvance(label)
        painter.drawText(
            QRectF(LEFT + 4, top - 3, label_w + 2, 20),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            label,
        )

        if pct is None:
            tone = QColor(140, 150, 168)
            text = "--"
        else:
            tone = STATE_COLORS[state_for(kind, pct)]["tone"]
            text = fmt_pct(pct)

        fm = QFontMetrics(self._f_value)
        unit_fm = QFontMetrics(self._f_unit)
        unit_w = unit_fm.horizontalAdvance("%")
        text_w = fm.horizontalAdvance(text)
        pct_left = RIGHT - unit_w - text_w - 3
        painter.setFont(self._f_value)
        painter.setPen(tone)
        painter.drawText(
            QRectF(pct_left, top - 6, text_w + 2, 26),
            int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
            text,
        )
        painter.setFont(self._f_unit)
        painter.setPen(QColor(124, 135, 155))
        painter.drawText(
            QRectF(RIGHT - unit_w, top - 6, unit_w, 26),
            int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
            "%",
        )

    def _paint_bar(self, painter: QPainter, index: int, kind: str, pct: float | None) -> None:
        top = SECTION_TOPS[index]
        bar = QRectF(LEFT, top + 26, RIGHT - LEFT, 5)
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(255, 255, 255, 17))
        painter.drawRoundedRect(bar, 2.5, 2.5)

        if pct is None or pct <= 0:
            return
        colors = STATE_COLORS[state_for(kind, pct)]
        width = max(2.0, bar.width() * clamp_pct(pct) / 100.0)
        fill = QRectF(bar.left(), bar.top(), width, bar.height())

        glow_color = colors["c2"]
        painter.setBrush(QColor(glow_color.red(), glow_color.green(), glow_color.blue(), 26))
        painter.drawRoundedRect(fill.adjusted(-3.5, -3.5, 3.5, 3.5), 5.5, 5.5)
        painter.setBrush(QColor(glow_color.red(), glow_color.green(), glow_color.blue(), 42))
        painter.drawRoundedRect(fill.adjusted(-1.6, -1.6, 1.6, 1.6), 4.0, 4.0)

        grad = QLinearGradient(fill.topLeft(), fill.topRight())
        grad.setColorAt(0.0, colors["c1"])
        grad.setColorAt(1.0, colors["c2"])
        painter.setBrush(QBrush(grad))
        painter.drawRoundedRect(fill, 2.5, 2.5)

    def _paint_captions(
        self,
        painter: QPainter,
        index: int,
        left_text: str,
        right_text: str,
        right_w: float = CAPTION_RIGHT_W,
    ) -> None:
        top = SECTION_TOPS[index]
        painter.setFont(self._f_caption)
        painter.setPen(QColor(111, 122, 141))
        fm = QFontMetrics(self._f_caption)
        left_w = int(RIGHT - LEFT - right_w - 8)
        painter.drawText(
            QRectF(LEFT, top + 37, left_w, 14),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            fm.elidedText(left_text, Qt.TextElideMode.ElideRight, left_w),
        )
        painter.drawText(
            QRectF(RIGHT - right_w, top + 37, right_w, 14),
            int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
            fm.elidedText(right_text, Qt.TextElideMode.ElideRight, right_w),
        )

    def _paint_rows(self, painter: QPainter, index: int, kind: str) -> None:
        top = SECTION_TOPS[index]
        items = self.tops.get(kind) or []
        tone = STATE_COLORS[state_for(kind, self._pct_for(kind) or 0.0)]["tone"]
        start = ROW_START

        if not items:
            painter.setFont(self._f_app)
            painter.setPen(QColor(255, 255, 255, 70))
            placeholder = "暂无 GPU 占用" if kind == "gpu" else "空闲"
            painter.drawText(
                QRectF(LEFT + 16, top + start + 2, RIGHT - LEFT - 16, ROW_HEIGHT),
                int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
                placeholder,
            )
            return

        for i, app in enumerate(items):
            y = top + start + i * ROW_HEIGHT
            name = str(app.get("name") or "")
            painter.setFont(self._f_rank)
            painter.setPen(tone if i == 0 else QColor(93, 104, 123))
            painter.drawText(
                QRectF(LEFT, y, 10, ROW_HEIGHT),
                int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
                str(i + 1),
            )

            icon_rect = QRectF(LEFT + 16, y + 2, 14, 14)
            pixmap = self._icons.get(name)
            if pixmap is not None and not pixmap.isNull():
                painter.drawPixmap(icon_rect.toRect(), pixmap)
            else:
                self._paint_letter(painter, icon_rect, name)

            painter.setFont(self._f_app)
            painter.setPen(QColor(195, 204, 219))
            fm = QFontMetrics(self._f_app)
            name_width = int(RIGHT - 54 - (LEFT + 36))
            display = nice_name(name)
            painter.drawText(
                QRectF(LEFT + 36, y, name_width, ROW_HEIGHT),
                int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
                fm.elidedText(display, Qt.TextElideMode.ElideRight, name_width),
            )

            painter.setFont(self._f_app_val)
            painter.setPen(QColor(132, 144, 166))
            painter.drawText(
                QRectF(RIGHT - 52, y, 52, ROW_HEIGHT),
                int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
                self._row_value(kind, app),
            )

    def _paint_letter(self, painter: QPainter, rect: QRectF, name: str) -> None:
        seed = sum(ord(ch) for ch in (name or "?")) if name else 0
        hue = (seed * 47) % 360
        tile = QColor.fromHsv(hue, 110, 150, 210)
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(tile)
        painter.drawRoundedRect(rect, 3.5, 3.5)
        painter.setFont(self._f_letter)
        painter.setPen(QColor(245, 250, 255))
        painter.drawText(rect, int(Qt.AlignmentFlag.AlignCenter), (name[:1] or "?").upper())

    def _paint_cpu(self, painter: QPainter) -> None:
        pct = self._pct_for("cpu")
        self._paint_section_header(painter, 0, "cpu", pct)
        self._paint_bar(painter, 0, "cpu", pct)
        cores = 0
        if self.metrics:
            try:
                cores = int(self.metrics.get("cores") or 0)
            except (TypeError, ValueError):
                cores = 0
        if self.per_core:
            self._paint_captions(
                painter,
                0,
                self.cpu_model or "处理器",
                "",
                self._core_strip_width() + 7,
            )
            self._paint_core_bars(painter, 0)
        else:
            self._paint_captions(
                painter,
                0,
                self.cpu_model or "处理器",
                f"{cores} 线程" if cores else "-- 线程",
            )
        self._paint_rows(painter, 0, "cpu")

    def _core_metrics(self) -> tuple[float, float]:
        count = len(self.per_core)
        if count <= 0:
            return 0.0, 0.0
        pitch = min(CORE_BAR_W + CORE_BAR_GAP, 110.0 / count)
        return pitch, max(1.1, pitch - CORE_BAR_GAP)

    def _core_strip_width(self) -> float:
        count = len(self.per_core)
        if count <= 0:
            return 0.0
        pitch, _ = self._core_metrics()
        return count * pitch - CORE_BAR_GAP

    def _paint_core_bars(self, painter: QPainter, index: int) -> None:
        count = len(self.per_core)
        if count <= 0:
            return
        pitch, bar_w = self._core_metrics()
        top = SECTION_TOPS[index] + 38.5
        left = RIGHT - self._core_strip_width()
        painter.setPen(Qt.PenStyle.NoPen)
        for i, pct in enumerate(self.per_core):
            if pct >= CORE_BAR_DANGER:
                tone = "red"
            elif pct >= CORE_BAR_WARN:
                tone = "amber"
            else:
                tone = "green"
            color = CORE_BAR_COLORS[tone]
            painter.setBrush(QColor(color.red(), color.green(), color.blue(), 225))
            painter.drawRoundedRect(QRectF(left + i * pitch, top, bar_w, CORE_BAR_H), 1.0, 1.0)

    def _paint_gpu(self, painter: QPainter) -> None:
        pct = self._gpu_util()
        self._paint_section_header(painter, 1, "gpu", pct)
        self._paint_bar(painter, 1, "gpu", pct)
        name = self.gpu_info.get("name") or ""
        if not name and self.metrics:
            name = self.metrics.get("gpuName") or ""
        self._paint_captions(painter, 1, shorten_gpu_name(name) or "GPU", self._gpu_mem_text())
        self._paint_rows(painter, 1, "gpu")

    def _paint_mem(self, painter: QPainter) -> None:
        pct = self._pct_for("mem")
        self._paint_section_header(painter, 2, "mem", pct)
        self._paint_bar(painter, 2, "mem", pct)
        used = total = 0.0
        if self.metrics:
            used = _num(self.metrics.get("memUsed"))
            total = _num(self.metrics.get("memTotal"))
        avail = max(0.0, total - used)
        right = f"可用 {avail / (1024 ** 3):.0f}G/{total / (1024 ** 3):.2f}G" if total > 0 else "可用 --"
        side = self._mem_side_text(CAPTION_RIGHT_W) or "规格 --"
        self._paint_captions(painter, 2, side, right)
        self._paint_rows(painter, 2, "mem")

    def _paint_disks(self, painter: QPainter) -> None:
        if self._disk_rows <= 0 or not self.disks:
            return
        top = DISK_TOP
        painter.setPen(QColor(255, 255, 255, 12))
        painter.drawLine(int(LEFT), int(top - 8), int(RIGHT), int(top - 8))

        draw_tag(painter, QRectF(LEFT - 6, top + 7, 0, 0).center(), METRIC_TAGS["disk"], 2.0)
        painter.setFont(self._f_label)
        painter.setPen(QColor(141, 153, 173))
        painter.drawText(
            QRectF(LEFT + 4, top - 3, 60, 22),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            "磁盘",
        )

        peak = 0.0
        for disk in self.disks:
            peak = max(peak, clamp_pct(disk.get("load")))
        painter.setFont(self._f_caption)
        painter.setPen(QColor(124, 135, 155))
        painter.drawText(
            QRectF(RIGHT - 90, top - 3, 90, 22),
            int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter),
            f"负载 {peak:.0f}%",
        )

        for i, disk in enumerate(self.disks[: self._disk_rows]):
            self._paint_disk_row(painter, disk, top + DISK_HEAD_H + i * DISK_ROW_H)

    def _paint_disk_row(self, painter: QPainter, disk: dict, y: float) -> None:
        name = str(disk.get("name") or "--")
        total = _num(disk.get("total"))
        free = _num(disk.get("free"))
        pct = 0.0
        if total > 0:
            pct = max(0.0, min(100.0, (total - free) / total * 100.0))

        painter.setFont(self._f_disk)
        painter.setPen(QColor(198, 208, 223))
        painter.drawText(
            QRectF(LEFT, y, 20, DISK_ROW_H),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            name,
        )

        bar = QRectF(LEFT + 21, y + 8, 34, 4)
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(255, 255, 255, 20))
        painter.drawRoundedRect(bar, 2.0, 2.0)
        if pct > 0:
            colors = STATE_COLORS[state_for("disk", pct)]
            fill = QRectF(bar.left(), bar.top(), max(1.5, bar.width() * pct / 100.0), bar.height())
            grad = QLinearGradient(fill.topLeft(), fill.topRight())
            grad.setColorAt(0.0, colors["c1"])
            grad.setColorAt(1.0, colors["c2"])
            painter.setBrush(QBrush(grad))
            painter.drawRoundedRect(fill, 2.0, 2.0)

        painter.setFont(self._f_caption)
        painter.setPen(QColor(126, 138, 160))
        painter.drawText(
            QRectF(LEFT + 58, y, 72, DISK_ROW_H),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            f"余 {_disk_pair_text(free, total)}",
        )

        self._paint_disk_spark(painter, name, QRectF(RIGHT - 49, y + 4.5, 49, 11.0))

    def _paint_disk_spark(self, painter: QPainter, name: str, rect: QRectF) -> None:
        hist = self._disk_hist.get(name) or {}
        pitch = rect.width() / DISK_HIST_BUCKETS
        bar_w = max(0.6, pitch - 0.45)
        painter.setPen(Qt.PenStyle.NoPen)
        for i in range(DISK_HIST_BUCKETS):
            key = self._disk_bucket - (DISK_HIST_BUCKETS - 1 - i)
            value = hist.get(key)
            x = rect.left() + i * pitch
            if value is None:
                painter.setBrush(QColor(255, 255, 255, 18))
                painter.drawRoundedRect(QRectF(x, rect.bottom() - 1.0, bar_w, 1.0), 0.5, 0.5)
                continue
            if value >= CORE_BAR_DANGER:
                tone = "red"
            elif value >= CORE_BAR_WARN:
                tone = "amber"
            else:
                tone = "green"
            color = CORE_BAR_COLORS[tone]
            height = 2.5 + (clamp_pct(value) / 100.0) * (rect.height() - 2.5)
            painter.setBrush(QColor(color.red(), color.green(), color.blue(), 220))
            painter.drawRoundedRect(QRectF(x, rect.bottom() - height, bar_w, height), 0.8, 0.8)

    def _pct_for(self, kind: str) -> float | None:
        if not self.metrics:
            return None
        if kind == "cpu":
            return clamp_pct(self.metrics.get("cpu"))
        if kind == "mem":
            total = _num(self.metrics.get("memTotal"))
            used = _num(self.metrics.get("memUsed"))
            if total <= 0:
                return 0.0
            return max(0.0, min(100.0, used / total * 100.0))
        return self._gpu_util()

    @staticmethod
    def _row_value(kind: str, app: dict) -> str:
        if kind == "mem":
            return f"{_num(app.get('mem')) / (1024 ** 3):.2f} GB"
        return f"{_num(app.get(kind)):.1f}%"

    # ------------------------------------------------------------------ mouse
    def mouseMoveEvent(self, event) -> None:
        if self._dragging:
            self.move(event.globalPosition().toPoint() - self._drag_offset)
            return
        super().mouseMoveEvent(event)

    def mousePressEvent(self, event) -> None:
        if self._passthrough_active:
            return
        if event.button() == Qt.MouseButton.RightButton:
            self._show_menu(event.globalPosition().toPoint())
            return
        if event.button() != Qt.MouseButton.LeftButton:
            return
        self._dragging = True
        self._drag_offset = event.globalPosition().toPoint() - self.frameGeometry().topLeft()

    def mouseReleaseEvent(self, event) -> None:
        if event.button() != Qt.MouseButton.LeftButton:
            return
        if self._dragging:
            self._dragging = False
            self.position_changed.emit(self.x(), self.y())

    def _show_menu(self, global_pos) -> None:
        menu = QMenu(self)
        menu.setStyleSheet(
            """
            QMenu {
                background: #141a24;
                color: #dbe3f0;
                border: 1px solid rgba(255, 255, 255, 28);
                border-radius: 8px;
                padding: 6px;
                font-family: "Segoe UI", "Microsoft YaHei UI";
                font-size: 12px;
            }
            QMenu::item { padding: 6px 22px 6px 18px; border-radius: 5px; }
            QMenu::item:selected { background: rgba(255, 255, 255, 22); }
            QMenu::separator { height: 1px; background: rgba(255, 255, 255, 22); margin: 5px 8px; }
            """
        )
        action_settings = menu.addAction("打开设置面板")
        action_pass = menu.addAction("穿透模式")
        action_pass.setCheckable(True)
        action_pass.setChecked(bool(self.cfg.get("passthrough")))
        menu.addSeparator()
        action_hide = menu.addAction("隐藏悬浮窗")
        action_quit = menu.addAction("退出")

        chosen = menu.exec(global_pos)
        if chosen == action_settings:
            self.request_settings.emit()
        elif chosen == action_pass:
            self.request_passthrough.emit(not bool(self.cfg.get("passthrough")))
        elif chosen == action_hide:
            self.request_hide.emit()
        elif chosen == action_quit:
            self.request_quit.emit()


def _num(value) -> float:
    try:
        return float(value)
    except (TypeError, ValueError):
        return 0.0


def _disk_pair_text(free, total) -> str:
    free_gb = _num(free) / (1024 ** 3)
    total_gb = _num(total) / (1024 ** 3)
    if total_gb <= 0:
        return "--"
    if total_gb >= 950:
        return f"{free_gb:.0f}G/{total_gb / 1024:.1f}T"
    return f"{free_gb:.0f}G/{total_gb:.0f}G"
