# Token Ball · 悬浮球 & 卡片面板（Rust / WebView2）

把 ZCode 的用量监控做成桌面常驻组件：左边缘/任意位置的**能量环球**，点一下展开**卡片式面板**。
**单 exe，直读本地 SQLite，不依赖 Python 或 Rust 运行时**（运行端只需要系统 WebView2）。
内置默认 UI 为 v5（DistinctPanels）方案的 **`4_棱镜光谱晶体`（Prism Glass）**，其余四套可从 `skins\` 切换，五套面板布局各不相同。

## 形态

```
┌──── 112×112 透明窗口（球 96）────┐
│   ╭──能量环：随 tok/s 加速旋转──╮ │
│   │      75.3                  │ │
│   │      tok/s                 │ │
│   │      1.34亿                │ │
│   ╰──────────────● 状态点──────╯ │
└──────────────────────────────────┘
        │ 左键点击（拖动 >4px 则是移动）
        ▼
┌──────── 640×800 卡片面板 ────────┐
│ Z Token  今日 7天 30天    ● 11:51 │
│ ┌──── 实时速度 + 10 分钟曲线 ───┐ │
│ ├──今日总量──┬──缓存命中──┤      │
│ ├──模型 ─────┼──项目 ─────┤      │
│ ├──── 会话（按 token） ─────┤     │
│ ├──── 用量趋势（分时/逐日）─┤     │
│ └ 速度 p50/p90 · 失败率 · 调用 ┘ │
└──────────────────────────────────┘
```

- **左键单击球**：展开 / 收起面板
- **拖动球**：移动，位置写入同目录 `token-ball.pos`，下次启动恢复
- **右键两次**（2.2 秒内）：退出
- **点卡片**：滑入详情（模型 / 项目 / 会话 / 工具 / 最近请求 / 可靠性），左上角返回，Esc 也可返回
- **拖动面板**：按住标题栏/空白区域，或左侧 10px 轨道（带握把）；位置写入 `token-ball.panel.pos`，下次打开恢复
- 面板右上角「收起」「↗ 浏览器打开」

## UI 皮肤（多套 UI 切换）

exe 旁的 `skins\<名称>\{ball,panel}.html` 会被自动识别，**切换不需要重新编译**：

- 面板左下角 `◐`：打开皮肤列表（默认 + 所有 `skins\` 下的方案）
- 快捷键 `Ctrl+Shift+U`：按列表循环切换
- 选择写入 `token-ball.skin`，下次启动恢复；切换后球和面板同时重载
- 内置默认 UI 已烘焙为 v5 的 `4_棱镜光谱晶体`（Prism Glass）；`skins\` 下保留 `1/2/3/5` 四套 v5 方案（Singularity / Cyber HUD / Chronograph / Solar Foundry）可切换
- 添加新 UI：把含 `ball.html` + `panel.html` 的文件夹放进 `skins\` 即可
- 自定义目录：`set TOKEN_BALL_SKINS=D:\path\to\skins`
- 没有 `skins\` 目录时自动使用编译进 exe 的内置 UI（棱镜光谱晶体），单 exe 仍可独立运行

## 实现

| 层 | 说明 |
|---|---|
| 外壳 | Rust + `tao` + `wry`，系统 WebView2 渲染 |
| 数据 | `rusqlite`（bundled）只读打开 `~/.zcode/cli/db/db.sqlite`，口径与插件 `usage_core.py` 一致 |
| 服务 | 进程内极简 HTTP 服务，绑定 `127.0.0.1:0` 随机端口，只服务嵌入的 UI 与 `/api/ball`、`/api/panel` |
| UI | `ui/ball.html`、`ui/panel.html`（编译时 `include_str!` 嵌入，无外部文件依赖） |
| 依赖 | 运行端不需要 Python、不需要 Rust；ZCode 数据库在默认位置即可 |

统计口径：`input_tokens` 已含缓存读；总 token = input + output；汇总只算 `status='completed'`；
实时速率 = 窗口内已完成请求的输出 token / 窗口秒数（有 1–2 秒落库延迟）。
**任务结束判定**：数据库里没有 `running` 行，改为读 `message` 表最新一条 assistant 消息的
`time.completed`——为空表示正在生成，写入后实时速率立即归零，不必等 60 秒窗口滑完。

## 构建

前置：Rust（MSVC host）+ Visual Studio 2022 Build Tools（C++ 工作负载）。

```bat
cd code
build.cmd
```

产物会复制到上一级根目录：`token-ball.exe`。

手动构建（需要先进入 vcvars64 环境，避免 Git 的 `link.exe` 遮蔽 MSVC 链接器）：

```bat
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
cargo build --release
copy target\release\token-ball.exe ..\token-ball.exe
```

## 分发

把 `token-ball.exe`（以及可选的 `skins\` 目录）拷给同事：

1. 对方电脑有 ZCode（数据库 `%USERPROFILE%\.zcode\cli\db\db.sqlite`）
2. 有 WebView2 运行时（Win10/11 自带；缺失时安装 Evergreen Runtime）
3. 双击运行即可；**不需要 Python / Rust / 本插件**

只拷 exe 时使用内置 UI（v5 Prism Glass）；把 `skins\` 一起拷过去就能切换另外四套 v5 UI。
可选：`set ZCODE_DB=D:\path\db.sqlite` 指定其他数据库。

运行期文件（WebView2 缓存、球/面板位置、当前皮肤）全部写在 `%LOCALAPPDATA%\TokenBall`，
**exe 所在目录不会生成缓存文件**。旧版本在 exe 旁留下的 `token-ball.exe.WebView2` 可以直接删除，新版本不再使用。

## 排障

- 球显示「离线」：数据库不存在或无读取权限；检查 `%USERPROFILE%\.zcode\cli\db\db.sqlite`，或设置 `ZCODE_DB`。
- 球显示「启动失败」：本地服务端口绑定失败（极少见），重启应用。
- 黑框 / 空白：缺少 WebView2 Runtime。
- 位置丢失：`%LOCALAPPDATA%\TokenBall` 下的 `token-ball.pos` / `token-ball.panel.pos` 被删除或屏幕分辨率变化时，球回到左边缘居中、面板回到贴球位置。
- 想彻底重置界面状态：退出应用后删除 `%LOCALAPPDATA%\TokenBall`（会清掉 WebView2 缓存、位置和皮肤选择）。
- exe 旁边仍有 `token-ball.exe.WebView2`：旧版本残留，可直接删除；新版本把缓存放在 `%LOCALAPPDATA%\TokenBall\WebView2`。

## 目录

```
仓库根目录\
├─ token-ball.exe        # 构建产物（build.cmd 复制到此，已 gitignore）
├─ skins\                # 可选：多套 UI（每套一个子目录）
│  └─ <名称>\
│     ├─ ball.html
│     └─ panel.html
└─ code\                 # 源码
   ├─ Cargo.toml
   ├─ build.cmd
   ├─ src\
   │  ├─ main.rs         # 窗口、拖动、面板定位、IPC、皮肤重载
   │  ├─ paths.rs        # LocalAppData 路径 / 旧状态迁移
   │  ├─ server.rs       # 本地只读 HTTP + 皮肤路由
   │  ├─ skins.rs        # skins 目录扫描 / 当前皮肤 / 内置回退
   │  └─ db.rs           # SQLite 查询与 JSON（口径移植）
   └─ ui\
      ├─ ball.html       # 内置能量环球
      ├─ panel.html      # 内置卡片面板
      └─ skin-switcher.js # 注入到面板的皮肤切换器/拖动
```

运行期数据（不在 exe 目录）：

```
%LOCALAPPDATA%\TokenBall\
├─ WebView2\             # WebView2 缓存（可删，会自动重建）
├─ token-ball.pos        # 球位置
├─ token-ball.panel.pos  # 面板位置
└─ token-ball.skin       # 当前皮肤
```
