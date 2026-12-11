# SysHUD · 桌面硬件悬浮窗

> Windows 桌面硬件悬浮窗：CPU / GPU / 内存 / 磁盘实时占用、每核心点阵、Top3 应用。托盘可开监控中心，查看 Top10 与 7 天磁盘曲线。原生 Rust，单进程。

<p>
  <img alt="platform" src="https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-1f6feb?style=flat-square" />
  <img alt="rust" src="https://img.shields.io/badge/Rust-stable-dea584?style=flat-square&logo=rust&logoColor=white" />
  <a href="https://github.com/dps-product/sys-hud/releases/latest"><img alt="release" src="https://img.shields.io/github/v/release/dps-product/sys-hud?style=flat-square&color=34d399" /></a>
</p>

<img src="docs/assets/hud.png" alt="SysHUD 面板" width="320" />

<img src="docs/assets/center.png" alt="SysHUD 监控中心" width="720" />

官网介绍：[dps-product.github.io/sys-hud](https://dps-product.github.io/sys-hud/)

## 功能

- **四项指标**：总量、占用百分比、进度条。
- **磁盘**：每盘一行，容量进度 + 剩余 / 总量 + 近 2 小时负载条带。
- **每核心点阵**：一个点对应一个逻辑核心。
- **Top3 应用**：每项指标列出占用最高的进程，带真实图标。
- **监控中心**：托盘打开，左侧设置，右侧各指标 Top10。
- **7 天磁盘历史**：30 分钟一桶，最多 336 桶；高负载点标注应用、读写吞吐与队列。
- **硬件信息**：CPU 型号、GPU 型号 / 显存、内存规格。
- **拖拽与穿透**：关闭穿透可拖动并记忆位置；穿透时悬停淡出，点击落到后方窗口。
- **托盘入口**：单击监控中心，双击显示 / 隐藏，右键设置。
- **低开销**：空闲约 1.5% 单核，1.5 秒采样。

## 界面说明

| 区块 | 左侧 | 右侧 |
| --- | --- | --- |
| CPU | 型号（如 `i7-12700`） | 每逻辑核心点阵（20 线程 → 20 点） |
| GPU | 型号（如 `RTX 3060`） | 可用 / 总显存（如 `可用 10.1G/12.0G`） |
| 内存 | 可用 / 总量（如 `可用 30G/63.73G`） | 规格（如 `DDR4 3200 ×2`） |
| 磁盘 | 盘符 + 使用进度 | 剩余 / 总量（如 `余 147G/477G`）+ 近 2 小时负载条带 |

三档状态：

- 绿色：正常
- 橙色：CPU 70% / GPU 75% / 磁盘 80% 起
- 红色：CPU 88% / GPU 90% / 内存与磁盘 92% 起

每核心点阵默认低饱和灰蓝，≥80% 转橙，≥95% 转红。

### 监控中心

托盘单击、右键悬浮窗或再次启动均可进入。面板从 mini 位置展开到 1000 × 700；关闭时缩回 mini。

| 区域 | 内容 |
| --- | --- |
| 左侧设置栏 | 刷新频率、透明度、穿透、置顶、自启、重置位置、退出 |
| CPU / GPU / 内存 | 百分比 + 进度条 + Top10 进程 |
| 磁盘 | 容量进度、7 天曲线、≥80% 峰值与 Top3 归因 |

归因取峰值时刻进程 IO 最高的应用，附磁盘读 / 写、吞吐与队列，例如 `C: · Chrome · 94% · 写入 114MB/s · 队列 3.2`。应用归因基于进程总 IO，为近似值。

## 安装

### 下载安装

1. 到 [Releases](https://github.com/dps-product/sys-hud/releases/latest) 下载 `SysHUD-v2.0.0.zip`；
2. 解压后双击 `syshud.exe`；
3. 或运行 `install.ps1`，安装到 `%LOCALAPPDATA%\Programs\SysHUD`。

> 首次运行若提示“未知发布者”，选择“仍要运行”。程序不需要管理员权限。

### 从源码构建

需要 Rust stable：

```powershell
rustup toolchain install stable
cargo build --release --manifest-path rust\Cargo.toml
.\rust\target\release\syshud.exe
```

演示模式（假数据）：

```powershell
.\rust\target\release\syshud.exe --demo
.\rust\target\release\syshud.exe --demo --panel
```

### 托盘图标看不到？

Win11 默认收进 `^` 溢出区。想常驻，到「设置 → 个性化 → 任务栏 → 其他系统托盘图标」打开 SysHUD。

若从受限目录启动后托盘无图标，改用 `install.ps1` 安装到用户目录。

## 交互

| 操作 | 效果 |
| --- | --- |
| 拖动卡片 | 关闭穿透后可移动位置，自动记住 |
| 右键卡片 | 打开监控中心 |
| 托盘单击 | 从 mini 位置展开监控中心（左侧设置 / 右侧深度数据） |
| 主面板右上角关闭 | 缩回 mini 位置并恢复悬浮窗 |
| 托盘双击 | 显示 / 隐藏悬浮窗 |
| 托盘右键 | 菜单：设置 / 显示 / 穿透 / 退出 |

穿透使用 `WS_EX_TRANSPARENT`：点击落到后方窗口，悬停淡到 16%。移动或改设置时，先在监控中心关闭穿透。

## 设置项

- 刷新频率：1s / 1.5s / 2s / 3s
- 整体透明度：50% – 100%
- 悬停透明度：4% – 60%
- 穿透模式、始终置顶、开机自启
- 重置位置、退出

配置、日志与磁盘历史在 `%APPDATA%\SysHUD-Rust\`；不可写时回退到 exe 同级 `data\`。

## 性能开销

i7-12700（20 线程）、1.5s 刷新，Rust release 构建：

| 进程 | CPU（单核） | CPU（全机） | 总工作集 | 提交内存 |
| --- | --- | --- | --- | --- |
| `syshud.exe`（单进程） | 约 1.5% | 约 0.08% | 约 190 MB（冷启动） | 约 180–200 MB |

单次采样 3–15ms，在独立线程完成，不阻塞界面。工作集主要受显卡驱动影响：冷启动私有工作集约 150 MB，系统回收后可降至约 30 MB（总工作集约 75 MB）；强制回收会增加 CPU，不建议。

## 数据来源

- 单进程原生采样，无 PowerShell / WMI 中转。
- CPU / 进程 / 磁盘：PDH 性能计数器。
- 进程枚举：`NtQuerySystemInformation`。
- GPU：优先 `nvml.dll`，回退 PDH `GPU Engine`。
- 内存规格：`Win32_PhysicalMemory`。
- 磁盘容量：`DriveInfo`。
- 进程图标：`SHGetFileInfoW`。
- 悬浮窗条带：40 桶 × 3 分钟，仅存内存。
- 监控中心历史：336 桶 × 30 分钟，持久化到 `disk_history.json`。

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
- 每进程 GPU 占用来自 PDH，无法精确到显存；多显卡取显存最大的一块。
- 2 小时磁盘条带仅记录本次运行；7 天历史跨重启保留。
- 磁盘应用归因基于进程总 IO；网络盘与光驱不显示。
- 资源管理器与本程序权限不一致时，UIPI 会阻止托盘注册。
- 暂无安装器与自动更新；升级替换 `syshud.exe`，配置保留。

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- Committers and reviewers: [dpsagent](https://github.com/dpsagent)
- Approvers: [dpsagent](https://github.com/dpsagent)

Privacy policy: This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.
