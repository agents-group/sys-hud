# SysHUD · 桌面硬件悬浮窗

常驻桌面的小卡片，实时显示 CPU / GPU / 内存的总量与已用比例，并用绿、橙、红三档配色提示负载；每个指标列出占用最高的 3 个应用。支持拖拽移动与"鼠标穿透"模式。

内存标题行直接给出可用容量（如 `可用 30G/63.73G`），进度条与百分比仍按已用比例显示。

## 直接运行

双击 `dist\SysHUD\SysHUD.exe` 即可（onedir 打包，`_internal` 目录需要和 exe 放在一起）。

源码运行：

```powershell
python -m pip install -r requirements.txt
python run.pyw
```

## 交互

| 操作 | 效果 |
| --- | --- |
| 拖动卡片 | 移动位置，自动记住 |
| 右键卡片 | 菜单：设置 / 穿透 / 隐藏 / 退出 |
| 托盘图标单击 | 打开设置面板 |
| 托盘图标双击 | 显示 / 隐藏悬浮窗 |
| 托盘图标右键 | 菜单：设置 / 显示 / 穿透 / 退出 |

穿透模式下窗口带 `WS_EX_TRANSPARENT`，鼠标点击会直接落到后面的窗口；鼠标移到卡片上时卡片整体淡到 16% 透明度，移开后恢复。要再进入设置，单击系统托盘里的绿色圆点图标（或再启动一次 exe，会唤起已有实例的设置面板）。

## 设置项

- 刷新频率：1s / 1.5s / 2s / 3s
- 卡片不透明度：50% - 100%
- 悬停不透明度：4% - 60%
- 穿透模式、窗口置顶、开机自启
- 重置位置、退出

配置与日志位于 `%APPDATA%\SysHUD\`（`config.json`、`app.log`）。如果该目录不可写（只读安装位置、受限账户），会自动退回到 exe 同级的 `data\` 目录。

## 数据来源

- 采样进程：`resources\sampler.ps1`，由主程序以隐藏窗口常驻启动，通过 stdout 输出 JSON 行。
- 首选路径：PowerShell 内嵌 C#（`Add-Type`）直接调用 PDH 性能计数器，单次采样约 20-30ms，可按进程统计 CPU / 内存 / GPU Engine。
- 兜底路径：若 `Add-Type` 被策略或权限拦截，自动切到 WMI 性能类（`Win32_PerfFormattedData_*`）。数值仍可用，但每进程 GPU 占用为空。
- GPU 总量优先用 `nvidia-smi` 轮询（2.5s），失败时回退到 PDH 的 GPU Engine 汇总。
- 系统伪进程（`System`、`Memory Compression`、`vmmemWSL`、`Registry`、本程序自身等）不会出现在 Top3 里。

## 重新打包

需要 PySide6 + PyInstaller：

```powershell
pyinstaller --noconfirm --windowed --name SysHUD --icon resources\icon.ico --add-data "resources/sampler.ps1;resources" run.pyw
```

或直接运行 `build.ps1`（会自动寻找 venv 里的 pyinstaller）。产物在 `dist\SysHUD\`。

## 自检

```powershell
python tests\selftest.py
```

离屏验证三档阈值、悬停淡出/恢复、Top3 排序与系统进程过滤。

## 已知限制

- 每进程 GPU 占用依赖 PDH 的 `GPU Engine` 计数器；WMI 兜底模式下只显示 GPU 总占用。
- 多显卡机器取显存最大的那块（通常是独显）。
- 托盘图标位于系统托盘的隐藏图标区时，需要先在任务栏设置里固定。
