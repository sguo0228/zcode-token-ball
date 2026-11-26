//! 运行期文件路径：exe 目录只放程序和可选的 skins，所有可写数据放 LocalAppData。
//!
//! - WebView2 缓存：`%LOCALAPPDATA%\TokenBall\WebView2`
//! - 球/面板位置、当前皮肤：`%LOCALAPPDATA%\TokenBall\`
//! - 旧版本放在 exe 旁边的三个状态文件会在启动时自动迁移并删除

use std::path::PathBuf;

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn state_dir() -> PathBuf {
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(exe_dir)
        .join("TokenBall");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn pos_file() -> PathBuf {
    state_dir().join("token-ball.pos")
}

pub fn panel_pos_file() -> PathBuf {
    state_dir().join("token-ball.panel.pos")
}

pub fn skin_file() -> PathBuf {
    state_dir().join("token-ball.skin")
}

pub fn webview_data_dir() -> PathBuf {
    let dir = state_dir().join("WebView2");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// 把旧版 exe 旁边的状态文件搬到 LocalAppData（只搬三个小的状态文件，缓存不搬）。
pub fn migrate_legacy() {
    let exe = exe_dir();
    let state = state_dir();
    if exe == state {
        return;
    }
    for name in ["token-ball.pos", "token-ball.panel.pos", "token-ball.skin"] {
        let src = exe.join(name);
        let dst = state.join(name);
        if src.is_file() && !dst.exists() {
            let _ = std::fs::copy(&src, &dst);
        }
        if src.is_file() {
            let _ = std::fs::remove_file(&src);
        }
    }
}
