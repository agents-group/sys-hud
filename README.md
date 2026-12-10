# SysHUD · 桌面硬件悬浮窗

> 常驻 Windows 桌面的硬件仪表盘：CPU / GPU / 内存 / 磁盘实时占用、每核心负载点阵、各指标 Top3 应用，外加一个带 Top10 与 7 天磁盘曲线的监控中心。原生 Rust 单进程，支持鼠标穿透与托盘设置。

<p>
  <img alt="platform" src="https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-1f6feb?style=flat-square" />
  <img alt="rust" src="https://img.shields.io/badge/Rust-stable-dea584?style=flat-square&logo=rust&logoColor=white" />
  <a href="https://github.com/dps-product/sys-hud/releases/latest"><img alt="release" src="https://img.shields.io/github/v/release/dps-product/sys-hud?style=flat-square&color=34d399" /></a>
</p>

<img src="docs/assets/hud.png" alt="SysHUD 面板" width="320" />

<img src="docs/assets/center.png" alt="SysHUD 监控中心" width="720" />

官网介绍：[dps-product.github.io/sys-hud](https://dps-product.github.io/sys-hud/)

## 功能

- **四项指标**：CPU、GPU、内存的总量与占用百分比，进度条 + 大号百分比。
- **磁盘**：每块盘一行，显示盘符、使用进度、剩余 / 总量，以及近 2 小时的负载条带（3 分钟一格，颜色沿用绿 / 橙 / 红）。
- **每核心负载**：CPU 说明行右侧用一排细点替代线程数，一个点对应一个逻辑核心。
- **Top3 应用**：悬浮窗每项指标列出占用最高的三个进程，带真实图标；自动过滤 `System`、`Memory Compression`、本程序自身等伪进程。
- **监控中心**：托盘单击打开双栏面板。左侧是窄设置栏，右侧是深度监控：CPU / GPU / 内存各列 Top10 应用，每块磁盘一行容量进度条，磁盘支持 7 天曲线与高负载归因。
- **7 天磁盘历史**：30 分钟一个桶、最多 336 个桶；每块盘一条曲线。高负载点会标出该时段进程 IO 最高的应用（图标 + 名称），并记录峰值时的磁盘读/写吞吐与队列长度，列出占用最高的 3 次高负载。
- **硬件信息**：CPU 型号与线程数、GPU 型号与可用 / 总显存、内存类型 / 频率 / 条数与可用 / 总量。
- **不挡操作**：关闭穿透后可直接拖动卡片并记住位置；穿透模式下点击直接落到后面的窗口，鼠标悬停时整体淡出。
- **托盘入口**：单击托盘图标打开监控中心，双击显示 / 隐藏，右键菜单含穿透与退出。
- **低开销**：单进程，空闲实测约 2.1–2.3% 单核、工作集约 161 MB，1.5 秒采样一次。

## 界面说明

| 区块 | 左侧 | 右侧 |
| --- | --- | --- |
| CPU | 型号（如 `i7-12700`）+ 线程数 | 每逻辑核心负载点阵（20 线程 → 20 点） |
| GPU | 型号（如 `RTX 3060`） | 可用 / 总显存（如 `可用 10.1G/12.0G`） |
| 内存 | 可用 / 总量（如 `可用 30G/63.73G`） | 规格（如 `DDR4 3200 ×2`） |
| 磁盘 | 盘符 + 使用进度 | 剩余 / 总量（如 `余 147G/477G`）+ 近 2 小时负载条带 |

三档状态：

- 绿色：正常余量
- 橙色：有点吃力（CPU / GPU 70% / 75% 起，磁盘 80% 起）
- 红色：接近吃满（CPU 88% / GPU 90% / 内存 / 磁盘 92% 起）

每核心点阵使用更克制的配色：默认是与说明文字同色的低饱和灰蓝，≥80% 转低饱和橙色，≥95% 才转低饱和红色。

### 监控中心

托盘单击、右键悬浮窗，或再次启动程序即可进入。面板会从 mini 悬浮窗的位置和尺寸平滑展开到 1000 × 700；点右上角关闭时反向缩回 mini，再恢复悬浮窗，避免两块面板互相遮挡。

| 区域 | 内容 |
| --- | --- |
| 左侧设置栏 | 刷新频率、整体 / 悬停透明度、穿透 / 始终置顶 / 开机自启、重置位置、退出 |
| CPU / GPU / 内存 | 当前百分比 + 进度条 + 该指标的 Top10 进程，带真实图标与数值 |
| 磁盘 | 每块盘容量进度条、7 天负载曲线、≥80% 峰值标记与 Top3 高负载归因（含读写方向 / 吞吐 / 队列） |

磁盘区每块盘一行：容量进度条 + 使用率 + 剩余 / 总量 + 当前负载。高负载归因取「该 30 分钟桶内、峰值时刻进程 IO 最高的应用」，并附带峰值时刻的磁盘读/写方向、吞吐与平均队列长度，例如 `C: · Chrome · 94% · 写入 114MB/s · 队列 3.2`。Windows 没有公开的「每进程 × 每块盘」计数器，所以应用归因是基于进程总 IO 的近似判断；读/写/队列则是磁盘级的真实计数器。

## 安装

### 下载安装（推荐）

1. 到 [Releases](https://github.com/dps-product/sys-hud/releases/latest) 下载 `SysHUD-v2.0.0.zip`；
2. 解压后双击 `syshud.exe`；
3. 或者运行压缩包里的 `install.ps1`，安装到 `%LOCALAPPDATA%\Programs\SysHUD` 并启动。

> 首次运行若提示“未知发布者”，选择“仍要运行”。程序不需要管理员权限。

### 从源码构建

需要 Rust stable（CI 使用 MSVC 工具链，本机也验证过 GNU 工具链）：

```powershell
rustup toolchain install stable
cargo build --release --manifest-path rust\Cargo.toml
.\rust\target\release\syshud.exe
```

调试用假数据，不读取真实硬件：

```powershell
.\rust\target\release\syshud.exe --demo
.\rust\target\release\syshud.exe --demo --panel
```

### 托盘图标看不到？

Windows 11 默认把新图标收进任务栏的 `^` 溢出区。点击 `^` 即可看到 SysHUD；想常驻可见区，到「设置 → 个性化 → 任务栏 → 其他系统托盘图标」把 SysHUD 打开。

另外，从带沙箱 ACL 的目录（例如受限的代码工作区）启动时，资源管理器可能完全不注册托盘图标。此时用 `install.ps1` 安装到用户目录即可。

## 交互

| 操作 | 效果 |
| --- | --- |
| 拖动卡片 | 关闭穿透后可移动位置，自动记住 |
| 右键卡片 | 打开监控中心 |
| 托盘单击 | 从 mini 位置展开监控中心（左侧设置 / 右侧深度数据） |
| 主面板右上角关闭 | 缩回 mini 位置并恢复悬浮窗 |
| 托盘双击 | 显示 / 隐藏悬浮窗 |
| 托盘右键 | 菜单：设置 / 显示 / 穿透 / 退出 |

穿透模式使用 `WS_EX_TRANSPARENT`，点击会直接落到后方窗口；鼠标进入卡片时整体淡到 16% 不透明度，离开后恢复。需要挪位置或改设置时，在监控中心关掉「穿透模式」，拖动卡片，再重新打开即可。

## 设置项

- 刷新频率：1s / 1.5s / 2s / 3s
- 整体透明度：50% – 100%
- 悬停透明度：4% – 60%
- 穿透模式、始终置顶、开机自启
- 重置位置、退出

配置、日志与磁盘历史位于 `%APPDATA%\SysHUD-Rust\`（`config.json`、`app.log`、`disk_history.json`）；该目录不可写时自动回退到 exe 同级的 `data\`。

## 性能开销

i7-12700（20 线程）、1.5s 刷新，Rust release 构建：

| 进程 | CPU（单核） | CPU（全机） | 工作集 |
| --- | --- | --- | --- |
| `syshud.exe`（单进程） | 约 2.1–2.3% | 约 0.11% | 约 161 MB |

单次采样约 3–15ms，在独立采样线程完成，不阻塞界面绘制；每核心点阵每 1.5 秒才重绘一次。监控中心只在打开时绘制；磁盘历史每 1.5 秒做一次 336 桶的内存归并，最多每 2 分钟落盘一次。

## 数据来源

- 单进程原生采样，不启动 PowerShell 或 WMI 中转。
- CPU / 进程 / 磁盘：PDH 性能计数器，一次查询拿到总量与每进程数据（`\Process(*)\% Processor Time`、`Working Set - Private`、`IO Data Bytes/sec`、`\LogicalDisk(*)\% Disk Time` 等）。
- 进程枚举：`NtQuerySystemInformation`。
- GPU：优先直连 `nvml.dll` 读取显存与利用率；不可用时回退 PDH `GPU Engine` 汇总。
- 内存规格：`Win32_PhysicalMemory`（类型 / 频率 / 条数），只在启动时读取一次。
- 磁盘容量：`DriveInfo`（固定盘与已就绪的可移动盘）。
- 进程图标：`SHGetFileInfoW` 提取 exe 图标，失败时回退彩色首字母方块。
- 悬浮窗的磁盘负载条带：40 个桶 × 3 分钟，覆盖近 2 小时，只存在内存里。
- 监控中心的磁盘历史：336 个桶 × 30 分钟，覆盖 7 天，持久化到 `%APPDATA%\SysHUD-Rust\disk_history.json`，兼容旧版存档。

## 目录结构

```text
rust/           Rust 主程序（Cargo 工程）
  src/
    app.rs        eframe 应用、托盘事件、动画、窗口状态
    hud.rs        迷你悬浮窗
    panel.rs      监控中心
    sampler.rs    采样调度
    pdh.rs        PDH 计数器
    procs.rs      进程枚举与 TopN
    nvml.rs       NVML 动态加载
    history.rs    7 天磁盘历史
    tray.rs       原生 Win32 托盘
    winapi.rs     窗口 / 位置 / 穿透 / 单实例
docs/           GitHub Pages 官网
install.ps1     安装到 %LOCALAPPDATA%\Programs\SysHUD
resources/      图标
```

## 已知限制

- 仅支持 Windows 10 / 11 x64。
- 每进程 GPU 占用来自 PDH `GPU Engine` 计数器，无法精确到每进程显存；多显卡机器取显存最大的那块。
- 悬浮窗的 2 小时磁盘条带只记录程序运行期间的数据，重启后从头累积；监控中心的 7 天历史会跨重启保留。
- 磁盘高负载归因的应用部分基于进程总 IO，无法精确到「某块盘 × 某进程」；读/写/队列是磁盘级数据，网络盘与光驱不显示。
- 如果资源管理器以管理员权限运行、而本程序以普通权限运行，Windows UIPI 会拒绝托盘注册；请以相同权限启动。
- 暂无安装器与自动更新，升级时替换 `syshud.exe` 即可，配置会保留。

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- Committers and reviewers: [dpsagent](https://github.com/dpsagent)
- Approvers: [dpsagent](https://github.com/dpsagent)

Privacy policy: This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.
