# SysHUD Rust 版

Rust 实现，取代了早期需要常驻 PowerShell 采样进程的 Python 版本：单进程原生采样，CPU 与内存开销更低。根目录 README 是面向使用者的说明，本文记录实现细节与实测数据。

## 状态

当前为可运行的 MVP，已覆盖原版主要功能：

- 迷你悬浮窗：CPU / GPU / 内存 / 磁盘、三项指标 Top3 应用、每逻辑核心负载点阵。
- 监控中心：左侧设置栏，右侧 CPU / GPU / 内存 Top10、磁盘容量进度、7 天磁盘曲线与高负载归因。
- 鼠标穿透、悬停淡出、拖拽移动、位置记忆、置顶、开机自启。
- 原生托盘：单击打开监控中心、双击显示 / 隐藏、右键菜单切换穿透 / 退出。
- 首次运行会把托盘图标从 Win11 溢出区提升到任务栏可见区，只执行一次，不覆盖之后的手动设置。
- 配置、日志、磁盘历史写入 `%APPDATA%\SysHUD-Rust\`；目录不可写时回退到 exe 同级的 `data\`。

## 实测

测试机：i7-12700 / RTX 3060 Laptop / 64GB，1.5 秒采样，release 构建。

| 项目 | Rust release | 原 Python v1.4 |
| --- | --- | --- |
| 单核 CPU（迷你空闲） | 约 2.1–2.3% | README 记录合计约 2.4% |
| 单核 CPU（监控中心空闲） | 约 2.1% | — |
| 工作集 | 约 161 MB | README 记录合计约 210 MB |
| 常驻进程 | 1 个 | 悬浮窗 + PowerShell 采样进程 |
| 发布体积 | 单个约 4.2 MB exe | PyInstaller onedir |

CPU 为连续 30 秒空闲平均值。宿主机开着桌面串流 / 录屏时数值会偏高，未开串流时同一构建约 1.2–1.5% 单核。首次采样、图标解析和展开动画会有几秒瞬时峰值，之后回落；进程图标在后台线程异步提取，不占用采样帧。

## 构建

需要 Rust stable。CI 使用 MSVC 工具链；本机也验证过 GNU 工具链：

```powershell
rustup toolchain install stable
cargo build --release --manifest-path rust\Cargo.toml
```

产物：

```text
rust\target\release\syshud.exe
```

## 运行

```powershell
.\rust\target\release\syshud.exe
```

调试用假数据，不读取真实硬件：

```powershell
.\rust\target\release\syshud.exe --demo
.\rust\target\release\syshud.exe --demo --panel
```

`--panel` 会在启动后自动展开监控中心。

## 采样实现

- CPU / 进程 / 磁盘：PDH 性能计数器，一次查询拿到总量与每进程数据。
- 进程枚举：`NtQuerySystemInformation`，不依赖 WMI。
- GPU：优先直连 `nvml.dll` 读取显存与利用率；不可用时回退 PDH GPU Engine。
- 磁盘历史：兼容原版 v2 `disk_history.json`，30 分钟一个桶，最多 7 天。
- 进程图标：`SHGetFileInfoW` 提取 exe 图标，失败时回退彩色首字母方块。

单次采样在本机约 3–15ms，在独立采样线程完成，不阻塞界面绘制。

## 已知限制

- 仅支持 Windows 10 / 11。
- 每进程 GPU 占用来自 PDH GPU Engine，无法精确到每进程显存。
- 磁盘高负载的应用归因基于进程总 IO，无法精确到「某块盘 × 某进程」；读 / 写 / 队列是磁盘级真实计数器。
- 如果资源管理器以管理员权限运行，而本程序以普通权限运行，Windows UIPI 会拒绝托盘注册（`Shell_NotifyIconW` 返回错误 5）。请以相同权限启动；普通用户桌面不受影响。
- 当前还没有安装器和自动更新，升级时替换 `syshud.exe` 即可。

## 目录

```text
rust/
  Cargo.toml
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
```
