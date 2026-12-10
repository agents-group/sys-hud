# SysHUD · 桌面硬件悬浮窗

> 常驻 Windows 桌面的硬件仪表盘：CPU / GPU / 内存 / 磁盘实时占用、每核心负载细条、各指标 Top3 应用，外加一个带 Top10 与 7 天磁盘曲线的监控中心。支持鼠标穿透与托盘设置。

<p>
  <img alt="platform" src="https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-1f6feb?style=flat-square" />
  <img alt="python" src="https://img.shields.io/badge/Python-3.11%2B-3776ab?style=flat-square&logo=python&logoColor=white" />
  <img alt="qt" src="https://img.shields.io/badge/PySide6-6.12-41cd52?style=flat-square&logo=qt&logoColor=white" />
  <a href="https://github.com/dps-product/sys-hud/releases/latest"><img alt="release" src="https://img.shields.io/github/v/release/dps-product/sys-hud?style=flat-square&color=34d399" /></a>
</p>

<img src="docs/assets/hud.png" alt="SysHUD 面板" width="320" />

<img src="docs/assets/center.png" alt="SysHUD 监控中心" width="720" />

官网介绍：[dps-product.github.io/sys-hud](https://dps-product.github.io/sys-hud/)

> Rust 重构版正在 [`rust/`](rust/README.md) 开发：单进程原生采样、原生 Win32 托盘，实测空闲约 2% 单核、工作集约 161 MB、单文件约 4.2 MB。原 Python 版仍是当前正式发布版本。

## 功能

- **四项指标**：CPU、GPU、内存的总量与占用百分比，进度条 + 大号百分比。
- **磁盘**：每块盘一行，显示盘符、使用进度、剩余 / 总量，以及近 2 小时的负载条带（3 分钟一格，颜色沿用绿 / 橙 / 红）。
- **每核心负载**：CPU 说明行右侧用一排细条替代线程数，一条对应一个逻辑核心。
- **Top3 应用**：悬浮窗每项指标列出占用最高的三个进程，带真实图标；自动过滤 `System`、`Memory Compression`、本程序自身等伪进程。
- **监控中心**：托盘单击打开双栏面板。左侧是窄设置栏，右侧是深度监控：CPU / GPU / 内存各列 Top10 应用，每块磁盘一行容量进度条，磁盘支持 7 天曲线与高负载归因。
- **7 天磁盘历史**：30 分钟一个桶、最多 336 个桶；每块盘一条曲线。高负载点会标出该时段进程 IO 最高的应用（图标 + 名称），并记录峰值时的磁盘读/写吞吐与队列长度，列出占用最高的 3 次高负载。
- **硬件信息**：CPU 型号、GPU 型号、内存类型 / 频率 / 条数，以及可用 / 总显存与可用 / 总内存。
- **不挡操作**：卡片可拖拽并记住位置；穿透模式下点击直接落到后面的窗口，鼠标悬停时整体淡出。需要挪位置时，在设置里点「调整位置」即可临时恢复拖动。
- **托盘入口**：单击托盘图标打开设置，双击显示 / 隐藏，右键菜单含穿透与退出。
- **低开销**：实测合计约 2.7% 单核占用（含 v1.4 新增读写/队列计数器），1.5 秒采样一次。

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

### 监控中心

托盘单击、再启动一次程序，或右键托盘菜单「打开设置面板」即可进入。面板会从 mini 悬浮窗的位置和尺寸平滑展开到 1000 × 700；点右上角关闭时反向缩回 mini，再恢复悬浮窗，避免两块面板互相遮挡。

| 区域 | 内容 |
| --- | --- |
| 左侧设置栏 | 刷新频率、透明度、悬停透明度、穿透 / 置顶 / 自启、调整位置、重置位置、退出 |
| CPU / GPU / 内存 | 当前百分比 + 进度条 + 该指标的 Top10 进程，带真实图标与数值 |
| 磁盘 | 每块盘容量进度条、7 天负载曲线、≥80% 峰值标记与 Top3 高负载归因（含读写方向 / 吞吐 / 队列） |

磁盘区每块盘一行：容量进度条 + 使用率 + 剩余 / 总量 + 当前负载。高负载归因取「该 30 分钟桶内、峰值时刻进程 IO 最高的应用」，并附带峰值时刻的磁盘读/写方向、吞吐与平均队列长度，例如 `C: · Chrome · 94% · 写入 114MB/s · 队列 3.2`。Windows 没有公开的「每进程 × 每块盘」计数器，所以应用归因是基于进程总 IO 的近似判断；读/写/队列则是磁盘级的真实计数器。

## 安装

### 下载安装（推荐）

1. 到 [Releases](https://github.com/dps-product/sys-hud/releases/latest) 下载 `SysHUD-v1.4.1.zip`；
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
| 托盘单击 | 从 mini 位置展开监控中心（左侧设置 / 右侧深度数据） |
| 主面板右上角关闭 | 缩回 mini 位置并恢复悬浮窗 |
| 穿透模式下「调整位置」 | 临时关闭穿透，拖动 mini 后再点「完成调整」恢复 |
| 托盘双击 | 显示 / 隐藏悬浮窗 |
| 托盘右键 | 菜单：设置 / 显示 / 穿透 / 退出 |

穿透模式使用 `WS_EX_TRANSPARENT`，点击会直接落到后方窗口；鼠标进入卡片时整体淡到 16% 不透明度，离开后恢复。开启穿透后，设置面板「穿透模式」下方会出现「调整位置」：点击后临时关闭穿透并在卡片上画虚线框，拖到目标位置再点「完成调整」，穿透随即恢复并保存坐标。需要设置时单击托盘图标，或再启动一次程序唤起已有实例的监控中心。

## 设置项

- 刷新频率：1s / 1.5s / 2s / 3s
- 卡片不透明度：50% – 100%
- 悬停不透明度：4% – 60%
- 穿透模式、窗口置顶、开机自启
- 重置位置、退出

配置、日志与磁盘历史位于 `%APPDATA%\SysHUD\`（`config.json`、`app.log`、`disk_history.json`）；该目录不可写时自动回退到 exe 同级的 `data\`。

## 性能开销

i7-12700（20 线程）、1.5s 刷新，v1.3 基线连续 60 秒实测：

| 进程 | CPU（单核） | CPU（全机） | 私有内存 |
| --- | --- | --- | --- |
| 悬浮窗 `SysHUD.exe` | 0.96% | 0.05% | 129 MB |
| 采样 `sampler.ps1` | 1.46% | 0.07% | 80 MB |
| 合计 | **2.42%** | **0.12%** | 约 210 MB |

每核心数据与 CPU 总占用来自同一个 `\Processor(*)\% Processor Time` 计数器数组，单次采样约 20–30ms；细条每 1.5 秒才重绘一次。

新增读/写/队列计数器后，单次采样内部耗时中位数从 13ms 增至 17ms（+4ms / 1.5s，约 +0.27% 单核）。这些计数器与原有计数器共用同一次 PDH 查询，不新增进程或 WMI 查询；每 1.5 秒的 JSON 只多约 1–2KB。

监控中心只在打开时绘制；磁盘历史每 1.5 秒做一次 336 桶的内存归并，最多每 2 分钟落盘一次。相比采样进程，这部分开销在噪声范围内。

## 数据来源

- 采样进程：`resources/sampler.ps1`，由主程序以隐藏窗口常驻启动，通过 stdout 输出 JSON 行。
- 首选路径：PowerShell 内嵌 C#（`Add-Type`）直接调用 PDH 性能计数器，按进程统计 CPU / 内存 / GPU Engine / IO，并读取 `IO Read Bytes/sec`、`IO Write Bytes/sec`。
- 兜底路径：`Add-Type` 被策略或权限拦截时，自动切到 WMI 性能类（`Win32_PerfFormattedData_*`）。数值仍可用，但每进程 GPU 占用为空。
- GPU 总量优先用 `nvidia-smi` 轮询（2.5s），失败时回退到 PDH 的 GPU Engine 汇总。
- 内存规格来自 `Win32_PhysicalMemory`（类型 / 频率 / 条数），只在启动时读取一次。
- 磁盘容量来自 `DriveInfo`（固定盘与已就绪的可移动盘）；磁盘负载来自 `\LogicalDisk(*)\% Disk Time`，读/写吞吐来自 `Disk Read/Write Bytes/sec`，队列来自 `Avg. Disk Queue Length`；WMI 兜底时用 `Win32_PerfFormattedData_PerfDisk_LogicalDisk` 的同名字段。
- 悬浮窗的磁盘负载条带：40 个桶 × 3 分钟，覆盖近 2 小时，只存在内存里。
- 监控中心的磁盘历史：336 个桶 × 30 分钟，覆盖 7 天，持久化到 `%APPDATA%\SysHUD\disk_history.json`。每桶记录每块盘的峰值、峰值时刻的磁盘读/写/队列，以及进程 IO 最高的应用及其读/写拆分。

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

离屏验证三档阈值、悬停淡出 / 恢复、Top3 排序、系统进程过滤、每核心数据、内存规格解析、磁盘行数与负载入桶；另外覆盖 7 天历史入桶 / 归因 / 读写队列 / 旧存档兼容 / 裁剪 / 持久化、5 块盘进度条渲染、开关旋钮边界、监控中心双栏几何与 Top10 渲染。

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
- 悬浮窗的 2 小时磁盘条带只记录程序运行期间的数据，重启后从头累积；监控中心的 7 天历史会跨重启保留。
- 磁盘高负载归因的应用部分基于进程总 IO，无法精确到「某块盘 + 某进程」；读/写/队列是磁盘级数据，网络盘与光驱不显示。
- 托盘图标位于隐藏图标区时，需要先在任务栏设置里固定。

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- Committers and reviewers: [dpsagent](https://github.com/dpsagent)
- Approvers: [dpsagent](https://github.com/dpsagent)

Privacy policy: This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.
