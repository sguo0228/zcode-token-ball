# TokenBall · ZCode 用量悬浮球

把 ZCode 的 token 用量做成一个常驻桌面的悬浮球：实时显示 tok/s、今日累计和运行状态，点开是卡片式用量面板。
**Rust + WebView2 单文件 exe，直读本地 SQLite，不依赖 Python。**

![悬浮球](assets/ball-demo.png)
![面板](assets/panel-demo.png)

> 非官方项目，与 ZCode 官方无关。只读本地数据库，不上传任何数据。

## 功能

- **悬浮球**：实时 tok/s、今日累计 token、运行状态点；能量环随速度变化，消耗时脉冲
- **卡片面板**：实时速度、今日/7 天/30 天总量、缓存命中、模型、项目、会话、用量趋势
- **点击进详情**：模型 / 项目 / 会话 / 工具 / 最近请求 / 可靠性
- **多套 UI**：内置 v5 Prism Glass（DistinctPanels），另有 4 套面板布局各不相同的 `skins\` 可切换（`◐` 按钮或 `Ctrl+Shift+U`）
- **位置记忆**：球和面板都可以拖动，重开恢复到上次位置
- **单文件**：运行端不需要 Python / Rust / 插件，只需要系统 WebView2
- **干净目录**：WebView2 缓存和状态文件都在 `%LOCALAPPDATA%\TokenBall`，exe 所在目录不落文件
- **任务结束约 2 秒归零**：用最新 assistant 消息的 `time.completed` 做闸门，不用等 60 秒窗口滑完

## 下载 / 运行

1. 到 [Releases](../../releases) 下载最新的 `token-ball.exe`（可选 `skins.zip`，解压后得到 `skins\` 目录）
2. 确保本机有 **WebView2 Runtime**（Windows 10/11 通常自带）
3. 双击运行

数据来自本机 ZCode 的只读数据库：

```
%USERPROFILE%\.zcode\cli\db\db.sqlite
```

数据库在别处时可以指定：

```bat
set ZCODE_DB=D:\path\to\db.sqlite
token-ball.exe
```

## UI 皮肤

把含 `ball.html` + `panel.html` 的文件夹放进 exe 旁的 `skins\` 即可自动出现在列表里：

```
skins\
├─ 1_黑洞奇点引擎\   ball.html / panel.html
├─ 2_赛博超频核心\
└─ ...
```

- 面板左下角 `◐`：打开皮肤列表
- `Ctrl+Shift+U`：循环切换
- 选择保存在 `%LOCALAPPDATA%\TokenBall\token-ball.skin`

## 构建

前置：Windows + [Rust](https://rustup.rs)（MSVC toolchain）+ Visual Studio 2022 Build Tools（C++ 工作负载）。

```bat
cd code
build.cmd
```

产物会复制到仓库根目录的 `token-ball.exe`。也可以手动构建：

```bat
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
cd code
cargo build --release
copy target\release\token-ball.exe ..\token-ball.exe
```

GitHub Actions 会在 push / PR 时构建，并在打 `v*` tag 时把 exe 和 skins 发到 Release。

## 隐私与边界

- 数据库以**只读**方式打开，不修改 ZCode 的任何文件
- 应用自身不访问外部网络；UI 由进程内的 `127.0.0.1` 随机端口提供，仅本机可访问
- 不包含遥测、不上传用量数据；运行期文件只在本机 `%LOCALAPPDATA%\TokenBall`
- token 数只在请求完成时落库，所以实时速度是“最近 60 秒已完成请求”的滚动值，会有 1–2 秒延迟
- ZCode 更新可能改变本地数据库结构，导致统计不可用；本项目不保证长期兼容

## 目录

```
.
├─ code\
│  ├─ src\      # main / db / server / skins / paths
│  ├─ ui\       # 内置 UI（编译时嵌入 exe）
│  └─ build.cmd
├─ skins\       # 可选的多套 UI
├─ assets\      # README 截图
└─ .github\     # CI
```

## License

[MIT](LICENSE)
