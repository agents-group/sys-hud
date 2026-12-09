# SysHUD · 桌面硬件悬浮窗

> 常驻 Windows 桌面的硬件仪表盘：CPU / GPU / 内存 / 磁盘实时占用、每核心负载细条、各指标 Top3 应用，支持鼠标穿透与托盘设置。

<p>
  <img alt="platform" src="https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-1f6feb?style=flat-square" />
  <img alt="python" src="https://img.shields.io/badge/Python-3.11%2B-3776ab?style=flat-square&logo=python&logoColor=white" />
  <img alt="qt" src="https://img.shields.io/badge/PySide6-6.12-41cd52?style=flat-square&logo=qt&logoColor=white" />
  <a href="https://github.com/agents-group/sys-hud/releases/latest"><img alt="release" src="https://img.shields.io/github/v/release/agents-group/sys-hud?style=flat-square&color=34d399" /></a>
</p>

<img src="docs/assets/hud.png" alt="SysHUD 面板" width="320" />

官网介绍：[agents-group.github.io/sys-hud](https://agents-group.github.io/sys-hud/)

## 功能

- **四项指标**：CPU、GPU、内存的总量与占用百分比，进度条 + 大号百分比。
- **磁盘**：每块盘一行，显示盘符、使用进度、剩余 / 总量，以及近 2 小时的负载条带（3 分钟一格，颜色沿用绿 / 橙 / 红）。
- **每核心负载**：CPU 说明行右侧用一排细条替代线程数，一条对应一个逻辑核心。
- **Top3 应用**：每项指标列出占用最高的三个进程，带真实图标；自动过滤 `System`、`Memory Compression`、本程序自身等伪进程。
- **硬件信息**：CPU 型号、GPU 型号、内存类型 / 频率 / 条数，以及可用 / 总显存与可用 / 总内存。
- **不挡操作**：卡片可拖拽并记住位置；穿透模式下点击直接落到后面的窗口，鼠标悬停时整体淡出。
- **托盘入口**：单击托盘图标打开设置，双击显示 / 隐藏，右键菜单含穿透与退出。
- **低开销**：实测合计约 2.4% 单核占用，1.5 秒采样一次。

## 界面说明

| 区块 | 左侧 | 右侧 |
| --- | --- | --- |
| CPU | 型号（如 `i7-12700`） | 每逻辑核心细条（20 线程 → 20 条） |
| GPU | 型号（如 `RTX 3060`） | 可用 / 总显存（如 `可用 10.1G/12.0G`） |
| 内存 | 规格（如 `DDR4 3200 ×2`） | 可用 / 总量（如 `可用 30G/63.73G`） |
| 磁盘 | 盘符 + 使用进度 | 剩余 / 总量（如 `余 147G/477G`）+ 近 2 小时负载条带 |

三档状态：

- 绿色：正常余量
- 橙色：有点吃力（CPU / GPU 70% / 75% 起，磁盘 80% 起）
- 红色：接近吃满（CPU 88% / GPU 90% / 内存 / 磁盘 92% 起）

每核心细条使用更克制的配色：默认是与说明文字同色的低饱和灰蓝，≥80% 转低饱和橙色，≥95% 才转低饱和红色。

## 安装

### 下载安装（推荐）

1. 到 [Releases](https://github.com/agents-group/sys-hud/releases/latest) 下载 `SysHUD-v1.1.0.zip`；
2. 解压后双击 `SysHUD.exe`；
3. 或者运行压缩包里的 `install.ps1`，安装到 `%LOCALAPPDATA%\Programs\SysHUD` 并启动。

> 首次运行若提示“未知发布者”，选择“仍要运行”。程序不需要管理员权限。

### 从源码运行

```powershell
python -m pip install -r requirements.txt
python run.pyw
```

### 托盘图标看不到？

Windows 11 默认把新图标收进任务栏的 `^` 溢出区。点击 `^` 即可看到 SysHUD；想常驻可见区，到「设置 → 个性化 → 任务栏 → 其他系统托盘图标」把 SysHUD 打开。

另外，从带沙箱 ACL 的目录（例如受限的代码工作区）启动时，资源管理器可能完全不注册托盘图标。此时用 `install.ps1` 安装到用户目录即可。

## 交互

| 操作 | 效果 |
| --- | --- |
| 拖动卡片 | 移动位置，自动记住 |
| 右键卡片 | 菜单：设置 / 穿透 / 隐藏 / 退出 |
| 托盘单击 | 打开设置面板 |
| 托盘双击 | 显示 / 隐藏悬浮窗 |
| 托盘右键 | 菜单：设置 / 显示 / 穿透 / 退出 |

穿透模式使用 `WS_EX_TRANSPARENT`，点击会直接落到后方窗口；鼠标进入卡片时整体淡到 16% 不透明度，离开后恢复。需要设置时单击托盘图标，或再启动一次程序唤起已有实例的设置面板。

## 设置项

- 刷新频率：1s / 1.5s / 2s / 3s
- 卡片不透明度：50% – 100%
- 悬停不透明度：4% – 60%
- 穿透模式、窗口置顶、开机自启
- 重置位置、退出

配置与日志位于 `%APPDATA%\SysHUD\`（`config.json`、`app.log`）；该目录不可写时自动回退到 exe 同级的 `data\`。

## 性能开销

i7-12700（20 线程）、1.5s 刷新，连续 60 秒实测：

| 进程 | CPU（单核） | CPU（全机） | 私有内存 |
| --- | --- | --- | --- |
| 悬浮窗 `SysHUD.exe` | 0.96% | 0.05% | 129 MB |
| 采样 `sampler.ps1` | 1.46% | 0.07% | 80 MB |
| 合计 | **2.42%** | **0.12%** | 约 210 MB |

每核心数据与 CPU 总占用来自同一个 `\Processor(*)\% Processor Time` 计数器数组，单次采样约 20–30ms；细条每 1.5 秒才重绘一次。

## 数据来源

- 采样进程：`resources/sampler.ps1`，由主程序以隐藏窗口常驻启动，通过 stdout 输出 JSON 行。
- 首选路径：PowerShell 内嵌 C#（`Add-Type`）直接调用 PDH 性能计数器，按进程统计 CPU / 内存 / GPU Engine。
- 兜底路径：`Add-Type` 被策略或权限拦截时，自动切到 WMI 性能类（`Win32_PerfFormattedData_*`）。数值仍可用，但每进程 GPU 占用为空。
- GPU 总量优先用 `nvidia-smi` 轮询（2.5s），失败时回退到 PDH 的 GPU Engine 汇总。
- 内存规格来自 `Win32_PhysicalMemory`（类型 / 频率 / 条数），只在启动时读取一次。
- 磁盘容量来自 `DriveInfo`（固定盘与已就绪的可移动盘），磁盘负载来自 `\LogicalDisk(*)\% Disk Time`，WMI 兜底时用 `Win32_PerfFormattedData_PerfDisk_LogicalDisk`。
- 磁盘负载历史由界面进程保存，40 个桶 × 3 分钟，覆盖近 2 小时。

## 构建

需要 Python 3.11+、PySide6 与 PyInstaller：

```powershell
python -m pip install -r requirements.txt pyinstaller
.\build.ps1
```

或手动执行：

```powershell
pyinstaller --noconfirm --windowed --name SysHUD --icon resources\icon.ico --add-data "resources/sampler.ps1;resources" run.pyw
```

产物在 `dist\SysHUD\`（onedir，`_internal` 需与 exe 一起分发）。

## 自检

```powershell
python tests\selftest.py
```

离屏验证三档阈值、悬停淡出 / 恢复、Top3 排序、系统进程过滤、每核心数据、内存规格解析、磁盘行数与负载入桶。

## 目录结构

```text
app/            主程序（窗口、绘制、采样、设置、Win32 调用）
resources/      sampler.ps1 与图标
tests/          离屏自检
docs/           GitHub Pages 官网
build.ps1       PyInstaller 打包
install.ps1     安装到 %LOCALAPPDATA%\Programs\SysHUD
```

## 已知限制

- 每进程 GPU 占用依赖 PDH 的 `GPU Engine` 计数器；WMI 兜底模式下只显示 GPU 总占用。
- 多显卡机器取显存最大的那块（通常是独显）。
- 磁盘负载条带只记录程序运行期间的数据，重启后从头累积；网络盘与光驱不显示。
- 托盘图标位于隐藏图标区时，需要先在任务栏设置里固定。
