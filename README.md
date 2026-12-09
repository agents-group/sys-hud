# SysHUD · 桌面硬件悬浮窗

常驻桌面的小卡片，实时显示 CPU / GPU / 内存的总量与已用比例，并用绿、橙、红三档配色提示负载；每个指标列出占用最高的 3 个应用。支持拖拽移动与"鼠标穿透"模式。

每个指标在进度条下方给出一行细节：CPU 是线程数与型号；GPU 是型号与可用/总显存（如 `可用 9.9G/12.0G`）；内存是可用/总量（如 `可用 30G/63.73G`）以及内存类型、频率与条数（如 `DDR4 3200 ×2`）。

CPU 说明行右侧用一排细条替代线程数文字，每条对应一个逻辑核心：默认是与说明文字同色的低饱和灰蓝，≥80% 转为低饱和橙色，≥95% 才转为低饱和红色，可以直接看出是否有单核被打满。

## 直接运行

双击 `dist\SysHUD\SysHUD.exe` 即可（onedir 打包，`_internal` 目录需要和 exe 放在一起）。

## 安装到用户目录（推荐）

Windows 11 默认把新托盘图标收进「^」溢出区；在受管控目录（例如带沙箱 ACL 的代码工作区）里运行时，资源管理器还可能完全不注册托盘图标。装到用户目录可以避开这类问题：

```powershell
.\install.ps1
```

脚本会把 `dist\SysHUD` 复制到 `%LOCALAPPDATA%\Programs\SysHUD` 并启动。如果图标仍在「^」里，到「设置 → 个性化 → 任务栏 → 其他系统托盘图标」把 SysHUD 打开即可固定到可见区域。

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

## 性能开销

在 i7-12700（20 线程）、1.5s 刷新间隔下实测 60s：

- 悬浮窗进程：约 1.0% 单核占用（0.05% 全机），私有内存约 129MB
- 采样进程：约 1.5% 单核占用（0.07% 全机），私有内存约 80MB
- 合计：约 2.4% 单核 / 0.12% 全机

每核心数据与 CPU 总占用来自同一个 `\Processor(*)\% Processor Time` 计数器数组，单次采样仍在 20-30ms；点阵每 1.5s 才重绘一次，额外开销可以忽略。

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
