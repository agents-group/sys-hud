from __future__ import annotations

import json
import os
import sys
from pathlib import Path

from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import (
    QBrush,
    QColor,
    QFont,
    QIcon,
    QLinearGradient,
    QPainter,
    QPainterPath,
    QPen,
    QPixmap,
    QRadialGradient,
)

APP_NAME = "SysHUD"

BG_TOP = QColor(24, 29, 39, 248)
BG_BOTTOM = QColor(12, 15, 21, 252)
CARD_BORDER = QColor(255, 255, 255, 20)
TEXT = QColor(233, 238, 247)
TEXT_SOFT = QColor(195, 204, 219)
DIM = QColor(124, 135, 155)
DIM_SOFT = QColor(111, 122, 141)
FAINT = QColor(255, 255, 255, 64)

STATE_COLORS = {
    "green": {"c1": QColor(34, 197, 94), "c2": QColor(74, 222, 128), "tone": QColor(99, 230, 164)},
    "amber": {"c1": QColor(245, 158, 11), "c2": QColor(251, 191, 36), "tone": QColor(253, 194, 92)},
    "red": {"c1": QColor(239, 68, 68), "c2": QColor(251, 113, 133), "tone": QColor(255, 132, 148)},
}

THRESHOLDS = {
    "cpu": (70.0, 88.0),
    "gpu": (75.0, 90.0),
    "mem": (80.0, 92.0),
    "disk": (80.0, 92.0),
}

NICE_NAMES = {
    "chrome": "Chrome",
    "msedge": "Edge",
    "msedgewebview2": "Edge WebView",
    "firefox": "Firefox",
    "code": "VS Code",
    "vscode": "VS Code",
    "cursor": "Cursor",
    "chatgpt": "ChatGPT",
    "codex": "Codex",
    "explorer": "资源管理器",
    "dwm": "桌面窗口管理器",
    "system": "System",
    "svchost": "服务主机",
    "taskmgr": "任务管理器",
    "powershell": "PowerShell",
    "pwsh": "PowerShell",
    "node": "Node.js",
    "python": "Python",
    "pythonw": "Python",
    "electron": "Electron",
    "steam": "Steam",
    "steamwebhelper": "Steam",
    "wechat": "微信",
    "weixin": "微信",
    "wechatappex": "微信",
    "qq": "QQ",
    "qqnt": "QQ",
    "dingtalk": "钉钉",
    "wemeetapp": "腾讯会议",
    "teams": "Teams",
    "ms-teams": "Teams",
    "spotify": "Spotify",
    "discord": "Discord",
    "telegram": "Telegram",
    "cloudmusic": "网易云音乐",
    "gameviewer": "GameViewer",
    "syshud": "SysHUD",
    "windowsterminal": "Windows Terminal",
    "wt": "Windows Terminal",
    "codemaker-hub-gui": "CodeMaker",
    "cc-switch": "CC Switch",
    "devenv": "Visual Studio",
    "idea64": "IntelliJ IDEA",
    "pycharm64": "PyCharm",
    "wps": "WPS",
    "winword": "Word",
    "excel": "Excel",
    "notepad": "记事本",
    "searchhost": "搜索",
    "startmenuexperiencehost": "开始菜单",
    "textinputhost": "输入法",
    "msmpeng": "Defender",
    "nvcontainer": "NVIDIA",
    "rtkauduservice64": "Realtek 音频",
    "audiodg": "音频设备",
}

DEFAULT_CONFIG = {
    "x": None,
    "y": None,
    "opacity": 0.94,
    "hover_opacity": 0.16,
    "interval": 1500,
    "passthrough": False,
    "always_on_top": True,
    "autostart": False,
}

SYSTEM_PROCESS_NAMES = {
    "system",
    "system idle process",
    "memory compression",
    "vmmem",
    "vmmemwsl",
    "wmiprvse",
    "syshud",
    "registry",
    "secure system",
    "smss",
    "csrss",
    "wininit",
    "services",
    "lsass",
    "fontdrvhost",
    "wudfhost",
}


def resource_path(name: str) -> str:
    base = getattr(sys, "_MEIPASS", None)
    if base:
        return str(Path(base) / "resources" / name)
    return str(Path(__file__).resolve().parent.parent / "resources" / name)


_data_dir: Path | None = None


def _writable(path: Path) -> bool:
    try:
        path.mkdir(parents=True, exist_ok=True)
        probe = path / ".write-test"
        with probe.open("a", encoding="utf-8") as handle:
            handle.write("ok")
        try:
            probe.unlink()
        except OSError:
            pass
        return True
    except Exception:
        return False


def data_dir() -> Path:
    """Writable per-user data directory, with fallbacks for locked-down hosts."""
    global _data_dir
    if _data_dir is not None:
        return _data_dir
    candidates: list[Path] = []
    appdata = os.getenv("APPDATA")
    if appdata:
        candidates.append(Path(appdata) / APP_NAME)
    local = os.getenv("LOCALAPPDATA")
    if local:
        candidates.append(Path(local) / APP_NAME)
    if getattr(sys, "frozen", False):
        candidates.append(Path(sys.executable).resolve().parent / "data")
    else:
        candidates.append(Path(__file__).resolve().parent.parent / "data")
    for candidate in candidates:
        if _writable(candidate):
            _data_dir = candidate
            return candidate
    _data_dir = candidates[0]
    return _data_dir


_temp_dir: Path | None = None


def temp_dir() -> Path:
    """Scratch directory for child processes (Add-Type needs a writable TEMP)."""
    global _temp_dir
    if _temp_dir is not None:
        return _temp_dir
    candidates: list[Path] = []
    local = os.getenv("LOCALAPPDATA")
    if local:
        candidates.append(Path(local) / APP_NAME / "tmp")
    import tempfile

    candidates.append(Path(tempfile.gettempdir()) / f"{APP_NAME}-tmp")
    candidates.append(data_dir() / "tmp")
    for candidate in candidates:
        if _writable(candidate):
            _temp_dir = candidate
            return candidate
    _temp_dir = data_dir()
    return _temp_dir


def config_path() -> Path:
    return data_dir() / "config.json"


def load_config() -> dict:
    cfg = dict(DEFAULT_CONFIG)
    path = config_path()
    try:
        raw = json.loads(path.read_text(encoding="utf-8"))
        if isinstance(raw, dict):
            cfg.update({k: v for k, v in raw.items() if k in DEFAULT_CONFIG})
    except Exception:
        pass

    if cfg["interval"] not in (1000, 1500, 2000, 3000):
        cfg["interval"] = DEFAULT_CONFIG["interval"]
    cfg["opacity"] = _clamp(_as_float(cfg["opacity"], 0.94), 0.5, 1.0)
    cfg["hover_opacity"] = _clamp(_as_float(cfg["hover_opacity"], 0.16), 0.04, 0.6)
    for key in ("passthrough", "always_on_top", "autostart"):
        cfg[key] = bool(cfg[key])
    if not isinstance(cfg["x"], int):
        cfg["x"] = None
    if not isinstance(cfg["y"], int):
        cfg["y"] = None
    return cfg


def save_config(cfg: dict) -> None:
    path = config_path()
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(cfg, ensure_ascii=False, indent=2), encoding="utf-8")
    except Exception:
        pass


def _as_float(value, fallback: float) -> float:
    try:
        return float(value)
    except (TypeError, ValueError):
        return fallback


def _clamp(value: float, low: float, high: float) -> float:
    return max(low, min(high, value))


def state_for(kind: str, pct: float) -> str:
    warn, danger = THRESHOLDS.get(kind, (70.0, 90.0))
    if pct >= danger:
        return "red"
    if pct >= warn:
        return "amber"
    return "green"


def clamp_pct(value) -> float:
    try:
        number = float(value)
    except (TypeError, ValueError):
        return 0.0
    return max(0.0, min(100.0, number))


def fmt_pct(value) -> str:
    try:
        number = float(value)
    except (TypeError, ValueError):
        return "--"
    if number >= 10 or number <= 0:
        return f"{number:.0f}"
    return f"{number:.1f}"


def fmt_gb(num_bytes) -> str:
    try:
        number = float(num_bytes)
    except (TypeError, ValueError):
        return "0.00"
    if number <= 0:
        return "0.00"
    return f"{number / (1024 ** 3):.2f}"


def nice_name(name: str) -> str:
    if not name:
        return "—"
    key = str(name).lower()
    if key in NICE_NAMES:
        return NICE_NAMES[key]
    if ":" in key:
        key = key.split(":")[0]
    return key[:1].upper() + key[1:]


def shorten_gpu_name(name: str) -> str:
    if not name:
        return "GPU"
    text = str(name)
    for prefix in ("NVIDIA GeForce ", "AMD Radeon ", "Intel(R) "):
        if text.startswith(prefix):
            text = text[len(prefix) :]
    return text.replace("(R)", "").strip()


def font(size: float, weight=QFont.Weight.Normal, spacing: float | None = None) -> QFont:
    f = QFont()
    f.setFamilies(["Segoe UI Variable Text", "Segoe UI", "Microsoft YaHei UI"])
    f.setPointSizeF(size)
    f.setWeight(weight)
    if spacing is not None:
        f.setLetterSpacing(QFont.SpacingType.AbsoluteSpacing, spacing)
    return f


def card_path(rect: QRectF, radius: float = 16.0) -> QPainterPath:
    path = QPainterPath()
    path.addRoundedRect(rect, radius, radius)
    return path


def draw_card(painter: QPainter, rect: QRectF, radius: float = 16.0) -> None:
    painter.save()
    painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)

    for i in range(12, 0, -1):
        alpha = int(4 + 16 * (1 - i / 12) ** 1.4)
        halo = QRectF(rect.left() - i * 0.9, rect.top() - i * 0.6 + 3, rect.width() + i * 1.8, rect.height() + i * 1.2)
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(0, 0, 0, alpha))
        painter.drawRoundedRect(halo, radius + i * 0.55, radius + i * 0.55)

    path = card_path(rect, radius)
    painter.setClipPath(path)

    grad = QLinearGradient(QPointF(rect.left(), rect.top()), QPointF(rect.right(), rect.bottom()))
    grad.setColorAt(0.0, BG_TOP)
    grad.setColorAt(1.0, BG_BOTTOM)
    painter.fillPath(path, QBrush(grad))

    glow = QRadialGradient(QPointF(rect.right() - 40, rect.top() + 16), 240)
    glow.setColorAt(0.0, QColor(96, 128, 255, 34))
    glow.setColorAt(1.0, QColor(96, 128, 255, 0))
    painter.fillRect(rect, QBrush(glow))

    painter.setClipping(False)
    painter.setPen(QPen(CARD_BORDER, 1))
    painter.setBrush(Qt.BrushStyle.NoBrush)
    painter.drawPath(path)
    painter.restore()


def draw_tag(painter: QPainter, center: QPointF, color: QColor, radius: float = 2.0) -> None:
    painter.setPen(Qt.PenStyle.NoPen)
    painter.setBrush(QColor(color.red(), color.green(), color.blue(), 60))
    painter.drawEllipse(center, radius + 1.6, radius + 1.6)
    painter.setBrush(color)
    painter.drawEllipse(center, radius, radius)


def draw_button_icon(painter: QPainter, rect: QRectF, kind: str, color: QColor) -> None:
    painter.save()
    painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
    pen = QPen(color, 1.2)
    pen.setCapStyle(Qt.PenCapStyle.RoundCap)
    painter.setPen(pen)
    painter.setBrush(Qt.BrushStyle.NoBrush)

    cx, cy = rect.center().x(), rect.center().y()
    if kind == "settings":
        for offset, knob in ((-3.6, 1.6), (0.0, -1.8), (3.6, 2.6)):
            painter.drawLine(QPointF(cx - 5.4, cy + offset), QPointF(cx + 5.4, cy + offset))
            painter.setBrush(color)
            painter.drawEllipse(QPointF(cx + knob, cy + offset), 1.35, 1.35)
            painter.setBrush(Qt.BrushStyle.NoBrush)
    else:
        dashed = QPen(color, 1.1)
        dashed.setStyle(Qt.PenStyle.DashLine)
        dashed.setDashPattern([2.0, 2.2])
        painter.setPen(dashed)
        painter.drawEllipse(QPointF(cx, cy), 5.2, 5.2)
        painter.setPen(pen)
        painter.drawLine(QPointF(cx, cy - 3.2), QPointF(cx, cy + 3.2))
        painter.drawLine(QPointF(cx - 3.2, cy), QPointF(cx + 3.2, cy))
    painter.restore()


def make_icon(size: int = 64) -> QIcon:
    pixmap = QPixmap(size, size)
    pixmap.fill(Qt.GlobalColor.transparent)
    painter = QPainter(pixmap)
    painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)

    margin = size * 0.045
    body = QRectF(margin, margin, size - margin * 2, size - margin * 2)
    radius = size * 0.2
    grad = QLinearGradient(body.topLeft(), body.bottomRight())
    grad.setColorAt(0.0, QColor(32, 38, 52))
    grad.setColorAt(1.0, QColor(11, 15, 22))
    painter.setPen(QPen(QColor(255, 255, 255, 30), max(1.0, size * 0.012)))
    painter.setBrush(QBrush(grad))
    painter.drawRoundedRect(body, radius, radius)

    bars = [
        (0.30, 0.50, QColor(52, 211, 153)),
        (0.455, 0.38, QColor(251, 191, 36)),
        (0.61, 0.56, QColor(251, 113, 133)),
    ]
    for y, width, color in bars:
        bar = QRectF(size * 0.22, size * y, size * width, size * 0.085)
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(color)
        painter.drawRoundedRect(bar, bar.height() / 2, bar.height() / 2)

    painter.setBrush(QColor(110, 168, 255))
    painter.drawEllipse(QRectF(size * 0.73, size * 0.19, size * 0.09, size * 0.09))
    painter.end()
    return QIcon(pixmap)
