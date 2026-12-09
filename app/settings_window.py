from __future__ import annotations

from PySide6.QtCore import (
    Property,
    QEasingCurve,
    QPropertyAnimation,
    QRectF,
    Qt,
    QTimer,
    Signal,
)
from PySide6.QtGui import QColor, QFont, QLinearGradient, QPainter, QPen
from PySide6.QtWidgets import (
    QAbstractButton,
    QButtonGroup,
    QFrame,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QSlider,
    QVBoxLayout,
    QWidget,
)

from .common import CARD_BORDER, draw_card, font

SETTINGS_W = 412
SETTINGS_H = 664
CARD = QRectF(8, 8, 396, 648)


class Switch(QAbstractButton):
    def __init__(self) -> None:
        super().__init__()
        self.setCheckable(True)
        self.setFixedSize(36, 20)
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self._knob = 0.0
        self._anim = QPropertyAnimation(self, b"knob", self)
        self._anim.setDuration(150)
        self._anim.setEasingCurve(QEasingCurve.Type.OutCubic)
        self.toggled.connect(self._animate_to_state)

    def _get_knob(self) -> float:
        return self._knob

    def _set_knob(self, value: float) -> None:
        self._knob = float(value)
        self.update()

    knob = Property(float, _get_knob, _set_knob)

    def _animate_to_state(self, checked: bool) -> None:
        self._anim.stop()
        self._anim.setStartValue(self._knob)
        self._anim.setEndValue(1.0 if checked else 0.0)
        self._anim.start()

    def set_state(self, checked: bool, animate: bool = False) -> None:
        self.blockSignals(True)
        self.setChecked(checked)
        self.blockSignals(False)
        if animate:
            self._animate_to_state(checked)
        else:
            self._anim.stop()
            self._set_knob(1.0 if checked else 0.0)

    def paintEvent(self, _event) -> None:
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        track = QRectF(0.5, 0.5, self.width() - 1, self.height() - 1)

        if self._knob > 0.01:
            grad = QLinearGradient(track.topLeft(), track.topRight())
            off = QColor(255, 255, 255, 26)
            on_a = QColor(34, 197, 94)
            on_b = QColor(52, 211, 153)
            grad.setColorAt(
                0.0,
                QColor(
                    int(off.red() + (on_a.red() - off.red()) * self._knob),
                    int(off.green() + (on_a.green() - off.green()) * self._knob),
                    int(off.blue() + (on_b.blue() - off.blue()) * self._knob),
                    int(off.alpha() + (230 - off.alpha()) * self._knob),
                ),
            )
            grad.setColorAt(1.0, QColor(52, 211, 153, int(90 + 140 * self._knob)))
            painter.setBrush(grad)
        else:
            painter.setBrush(QColor(255, 255, 255, 26))

        border = QColor(255, 255, 255, int(24 + 60 * self._knob))
        painter.setPen(QPen(border, 1))
        painter.drawRoundedRect(track, 10, 10)

        knob_x = 3.0 + self._knob * (self.width() - 26)
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(0, 0, 0, 60))
        painter.drawEllipse(QRectF(knob_x + 0.6, 4.6, 14, 14))
        painter.setBrush(QColor(246, 255, 251) if self._knob > 0.5 else QColor(198, 208, 222))
        painter.drawEllipse(QRectF(knob_x, 3, 14, 14))
        painter.end()


class Segmented(QWidget):
    changed = Signal(int)

    def __init__(self, options: list[tuple[int, str]]) -> None:
        super().__init__()
        self.setObjectName("seg")
        layout = QHBoxLayout(self)
        layout.setContentsMargins(2, 2, 2, 2)
        layout.setSpacing(2)
        self._group = QButtonGroup(self)
        self._group.setExclusive(True)
        self._buttons: dict[int, QPushButton] = {}
        for value, text in options:
            button = QPushButton(text)
            button.setCheckable(True)
            button.setCursor(Qt.CursorShape.PointingHandCursor)
            button.clicked.connect(lambda _checked=False, v=value: self.changed.emit(v))
            layout.addWidget(button)
            self._group.addButton(button)
            self._buttons[value] = button

    def set_value(self, value: int) -> None:
        for key, button in self._buttons.items():
            button.blockSignals(True)
            button.setChecked(key == value)
            button.blockSignals(False)


class SettingsWindow(QWidget):
    settings_changed = Signal(dict)
    reset_position_requested = Signal()
    quit_requested = Signal()
    closed = Signal()

    def __init__(self, cfg: dict, version: str = "") -> None:
        super().__init__(None, self._flags())
        self.cfg = dict(cfg)
        self._version = version
        self._patch_timer = QTimer(self)
        self._patch_timer.setSingleShot(True)
        self._patch_timer.setInterval(120)
        self._patch_timer.timeout.connect(self._flush_patch)
        self._pending_patch: dict = {}

        self.setWindowTitle("SysHUD 设置")
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self.setAttribute(Qt.WidgetAttribute.WA_NoSystemBackground, True)
        self.setFixedSize(SETTINGS_W, SETTINGS_H)

        self._build_ui()
        self.apply_config(self.cfg)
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
        screen = self.screen()
        if screen is None:
            return
        area = screen.availableGeometry()
        self.move(
            area.left() + (area.width() - SETTINGS_W) // 2,
            area.top() + (area.height() - SETTINGS_H) // 2,
        )

    # ------------------------------------------------------------------ ui
    def _build_ui(self) -> None:
        self.setStyleSheet(
            """
            QLabel { color: #dbe3f0; background: transparent; }
            QLabel#groupTitle {
                color: #6f7b90;
                font-size: 10px;
                font-weight: 700;
                letter-spacing: 1.6px;
            }
            QLabel#hint { color: #6f7b90; font-size: 10px; }
            QLabel#title { color: #eef3fb; font-size: 14px; font-weight: 600; }
            QLabel#version { color: #626d81; font-size: 10px; }
            QFrame#group {
                background: rgba(255, 255, 255, 6);
                border: 1px solid rgba(255, 255, 255, 16);
                border-radius: 10px;
            }
            QWidget#seg {
                background: rgba(255, 255, 255, 12);
                border: 1px solid rgba(255, 255, 255, 14);
                border-radius: 7px;
            }
            QWidget#seg QPushButton {
                border: none;
                background: transparent;
                color: #8d99ad;
                font-size: 11px;
                padding: 3px 9px;
                border-radius: 5px;
            }
            QWidget#seg QPushButton:hover { color: #e8eef8; }
            QWidget#seg QPushButton:checked {
                background: rgba(255, 255, 255, 34);
                color: #ffffff;
            }
            QPushButton#close {
                border: none;
                background: transparent;
                color: #8d99ad;
                font-size: 15px;
                border-radius: 7px;
            }
            QPushButton#close:hover { background: rgba(255, 255, 255, 20); color: #ffffff; }
            QPushButton#btn {
                border: 1px solid rgba(255, 255, 255, 26);
                background: rgba(255, 255, 255, 14);
                color: #dbe3f0;
                font-size: 11px;
                padding: 6px 13px;
                border-radius: 7px;
            }
            QPushButton#btn:hover { background: rgba(255, 255, 255, 28); }
            QPushButton#danger {
                border: 1px solid rgba(239, 68, 68, 70);
                background: rgba(239, 68, 68, 20);
                color: #ff9aa7;
                font-size: 11px;
                padding: 6px 13px;
                border-radius: 7px;
            }
            QPushButton#danger:hover { background: rgba(239, 68, 68, 40); }
            QSlider::groove:horizontal {
                height: 4px;
                background: rgba(255, 255, 255, 24);
                border-radius: 2px;
            }
            QSlider::sub-page:horizontal {
                background: #34d399;
                border-radius: 2px;
            }
            QSlider::handle:horizontal {
                width: 12px;
                height: 12px;
                margin: -5px 0;
                border-radius: 6px;
                background: #eafff6;
                border: 2px solid #34d399;
            }
            """
        )

        root = QVBoxLayout(self)
        root.setContentsMargins(22, 58, 22, 14)
        root.setSpacing(8)

        header = QHBoxLayout()
        header.setContentsMargins(0, 0, 0, 0)
        title = QLabel("设置")
        title.setObjectName("title")
        header.addWidget(title)
        header.addStretch(1)
        close_button = QPushButton("✕")
        close_button.setObjectName("close")
        close_button.setFixedSize(26, 26)
        close_button.setCursor(Qt.CursorShape.PointingHandCursor)
        close_button.clicked.connect(self.close)
        header.addWidget(close_button)
        root.addLayout(header)

        root.addWidget(self._build_display_group())
        root.addWidget(self._build_behavior_group())
        root.addWidget(self._build_window_group())

        tip = QLabel("穿透模式下无法拖动窗口：请通过任务栏右下角的托盘图标重新打开本面板。")
        tip.setObjectName("hint")
        tip.setWordWrap(True)
        root.addWidget(tip)
        root.addStretch(1)

        footer = QHBoxLayout()
        footer.setContentsMargins(0, 4, 0, 0)
        version = QLabel(f"SysHUD {self._version}".strip())
        version.setObjectName("version")
        footer.addWidget(version)
        footer.addStretch(1)
        quit_button = QPushButton("退出应用")
        quit_button.setObjectName("danger")
        quit_button.setCursor(Qt.CursorShape.PointingHandCursor)
        quit_button.clicked.connect(self.quit_requested.emit)
        footer.addWidget(quit_button)
        root.addLayout(footer)

    def _build_display_group(self) -> QFrame:
        group, box = self._group("显示")

        row = QHBoxLayout()
        row.setContentsMargins(0, 4, 0, 4)
        text_box = self._text_block("刷新频率", "数据采集间隔，越短越实时")
        row.addLayout(text_box, 1)
        self.seg_interval = Segmented([(1000, "1s"), (1500, "1.5s"), (2000, "2s"), (3000, "3s")])
        self.seg_interval.changed.connect(lambda value: self._queue_patch({"interval": value}))
        row.addWidget(self.seg_interval, 0, Qt.AlignmentFlag.AlignVCenter)
        box.addLayout(row)

        box.addLayout(self._slider_block("整体透明度", "opacity", 50, 100, "%"))
        box.addLayout(
            self._slider_block("悬停透明度", "hover_opacity", 4, 60, "%", "穿透模式下鼠标悬停时淡出到该透明度")
        )
        return group

    def _build_behavior_group(self) -> QFrame:
        group, box = self._group("行为")
        self.sw_passthrough = self._switch_row(
            box, "穿透模式", "鼠标完全穿透，点击直达后方窗口；悬停自动淡化", "passthrough"
        )
        self.sw_topmost = self._switch_row(box, "始终置顶", "悬浮窗保持在其他窗口之上", "always_on_top")
        self.sw_autostart = self._switch_row(box, "开机自启", "登录 Windows 后自动启动悬浮窗", "autostart")
        return group

    def _build_window_group(self) -> QFrame:
        group, box = self._group("窗口")
        row = QHBoxLayout()
        row.setContentsMargins(0, 4, 0, 4)
        row.addLayout(self._text_block("位置", "找不到悬浮窗时，可恢复默认位置"), 1)
        button = QPushButton("重置位置")
        button.setObjectName("btn")
        button.setCursor(Qt.CursorShape.PointingHandCursor)
        button.clicked.connect(self._on_reset)
        row.addWidget(button, 0, Qt.AlignmentFlag.AlignVCenter)
        box.addLayout(row)
        return group

    def _group(self, title: str) -> tuple[QFrame, QVBoxLayout]:
        frame = QFrame()
        frame.setObjectName("group")
        box = QVBoxLayout(frame)
        box.setContentsMargins(12, 10, 12, 10)
        box.setSpacing(4)
        label = QLabel(title)
        label.setObjectName("groupTitle")
        box.addWidget(label)
        return frame, box

    def _text_block(self, title: str, hint: str) -> QVBoxLayout:
        box = QVBoxLayout()
        box.setContentsMargins(0, 0, 0, 0)
        box.setSpacing(2)
        label = QLabel(title)
        label.setStyleSheet("font-size: 12px; color: #dbe3f0;")
        box.addWidget(label)
        if hint:
            desc = QLabel(hint)
            desc.setObjectName("hint")
            desc.setWordWrap(True)
            box.addWidget(desc)
        return box

    def _slider_block(
        self, title: str, key: str, minimum: int, maximum: int, suffix: str, hint: str = ""
    ) -> QVBoxLayout:
        box = QVBoxLayout()
        box.setContentsMargins(0, 4, 0, 4)
        box.setSpacing(2)
        head = QHBoxLayout()
        head.setContentsMargins(0, 0, 0, 0)
        label = QLabel(title)
        label.setStyleSheet("font-size: 12px; color: #dbe3f0;")
        head.addWidget(label)
        head.addStretch(1)
        value = QLabel("--")
        value.setStyleSheet("font-size: 11px; color: #8fe3c4;")
        head.addWidget(value)
        box.addLayout(head)

        slider = QSlider(Qt.Orientation.Horizontal)
        slider.setRange(minimum, maximum)
        slider.setCursor(Qt.CursorShape.PointingHandCursor)
        slider.valueChanged.connect(
            lambda v: self._on_slider(key, v, value, suffix)
        )
        box.addWidget(slider)

        if hint:
            desc = QLabel(hint)
            desc.setObjectName("hint")
            desc.setWordWrap(True)
            box.addWidget(desc)

        setattr(self, f"sl_{key}", slider)
        setattr(self, f"lb_{key}", value)
        return box

    def _switch_row(self, box: QVBoxLayout, title: str, hint: str, key: str) -> Switch:
        row = QHBoxLayout()
        row.setContentsMargins(0, 4, 0, 4)
        row.addLayout(self._text_block(title, hint), 1)
        switch = Switch()
        switch.toggled.connect(lambda checked, k=key: self._queue_patch({k: bool(checked)}))
        row.addWidget(switch, 0, Qt.AlignmentFlag.AlignVCenter)
        box.addLayout(row)
        return switch

    # ------------------------------------------------------------------ config
    def apply_config(self, cfg: dict) -> None:
        self.cfg = dict(cfg)
        self.seg_interval.set_value(int(self.cfg.get("interval", 1500)))

        opacity = int(round(float(self.cfg.get("opacity", 0.94)) * 100))
        hover = int(round(float(self.cfg.get("hover_opacity", 0.16)) * 100))
        self.sl_opacity.blockSignals(True)
        self.sl_opacity.setValue(opacity)
        self.sl_opacity.blockSignals(False)
        self.lb_opacity.setText(f"{opacity}%")

        self.sl_hover_opacity.blockSignals(True)
        self.sl_hover_opacity.setValue(hover)
        self.sl_hover_opacity.blockSignals(False)
        self.lb_hover_opacity.setText(f"{hover}%")

        self.sw_passthrough.set_state(bool(self.cfg.get("passthrough")))
        self.sw_topmost.set_state(bool(self.cfg.get("always_on_top")))
        self.sw_autostart.set_state(bool(self.cfg.get("autostart")))

    def _on_slider(self, key: str, value: int, label: QLabel, suffix: str) -> None:
        label.setText(f"{value}{suffix}")
        self._queue_patch({key: value / 100.0})

    def _queue_patch(self, patch: dict) -> None:
        self._pending_patch.update(patch)
        self._patch_timer.start()

    def _flush_patch(self) -> None:
        patch = self._pending_patch
        self._pending_patch = {}
        if patch:
            self.settings_changed.emit(patch)

    def _on_reset(self) -> None:
        self.reset_position_requested.emit()
        self.show_toast("已恢复默认位置")

    def show_toast(self, text: str) -> None:
        if not hasattr(self, "_toast"):
            self._toast = QLabel(self)
            self._toast.setAlignment(Qt.AlignmentFlag.AlignCenter)
            self._toast.setStyleSheet(
                "background: rgba(20, 26, 36, 245); color: #a9f0d5;"
                "border: 1px solid rgba(131, 230, 197, 90); border-radius: 7px;"
                "font-size: 11px; padding: 6px 12px;"
            )
            self._toast.hide()
        self._toast.setText(text)
        self._toast.adjustSize()
        self._toast.move((self.width() - self._toast.width()) // 2, self.height() - 96)
        self._toast.show()
        self._toast.raise_()
        QTimer.singleShot(1600, self._toast.hide)

    # ------------------------------------------------------------------ window
    def paintEvent(self, _event) -> None:
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        draw_card(painter, CARD, 15.0)

        painter.setFont(font(8.0, QFont.Weight.DemiBold, 1.5))
        painter.setPen(QColor(131, 230, 197))
        painter.drawText(
            QRectF(24, 20, 80, 20),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            "SYS HUD",
        )
        painter.setFont(font(8.2))
        painter.setPen(QColor(98, 109, 129))
        painter.drawText(
            QRectF(80, 20, 200, 20),
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            "桌面硬件监控",
        )
        painter.setPen(QPen(QColor(CARD_BORDER.red(), CARD_BORDER.green(), CARD_BORDER.blue(), 16), 1))
        painter.drawLine(22, 50, SETTINGS_W - 22, 50)
        painter.end()

    def mousePressEvent(self, event) -> None:
        if event.button() == Qt.MouseButton.LeftButton and event.position().y() < 50:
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
        self._flush_patch()
        self.closed.emit()
        super().closeEvent(event)
