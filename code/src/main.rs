#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

//! ZCode Token 悬浮球（单 exe，直读本地 SQLite）
//!
//! - 球：能量环 + 脉冲动效，显示实时 tok/s、今日累计、运行状态
//! - 面板：卡片网格，点卡片进详情；无横向滚动、隐藏滚动条
//! - 不依赖 Python / Rust 运行时；需要系统 WebView2（Win10/11 自带）

mod db;
mod paths;
mod server;
mod skins;

use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use tao::dpi::{LogicalPosition, LogicalSize, PhysicalPosition, Position};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::{WebContext, WebViewBuilder};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "windows")]
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};

#[derive(Debug, Clone, Copy)]
enum UserEvent {
    ReloadUi,
}

const BALL_SIZE: f64 = 112.0;
const PANEL_W: f64 = 640.0;
const PANEL_H: f64 = 800.0;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SKIN_SWITCHER_JS: &str = include_str!("../ui/skin-switcher.js");

const ERROR_HTML: &str = r#"<!doctype html><html><head><meta charset="utf-8">
<style>
html,body{height:100%;margin:0;background:transparent;overflow:hidden}
body{display:grid;place-items:center;font:12px "Segoe UI","Microsoft YaHei",sans-serif}
.b{width:86px;height:86px;border-radius:50%;display:flex;flex-direction:column;
align-items:center;justify-content:center;gap:3px;color:#f87171;
background:radial-gradient(120% 120% at 30% 18%,#2a1620 0%,#160d12 60%,#0b0709 100%);
box-shadow:0 0 0 1px rgba(248,113,113,.35),0 0 18px rgba(248,113,113,.15)}
.b b{font-size:13px;font-weight:600}
.b span{font-size:8.5px;color:#8b6d73}
</style></head><body><div class="b"><b>启动失败</b><span>本地服务不可用</span></div></body></html>"#;

fn read_saved_pos(path: &Path) -> Option<(i32, i32)> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut parts = text.split(',');
    let x = parts.next()?.trim().parse::<i32>().ok()?;
    let y = parts.next()?.trim().parse::<i32>().ok()?;
    Some((x, y))
}

static LAST_TOGGLE_MS: AtomicU64 = AtomicU64::new(0);

fn toggle_allowed() -> bool {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let last = LAST_TOGGLE_MS.load(Ordering::Relaxed);
    if now.saturating_sub(last) < 350 {
        return false;
    }
    LAST_TOGGLE_MS.store(now, Ordering::Relaxed);
    true
}

fn pos_in_monitor(x: i32, y: i32, width: u32, height: u32) -> bool {
    x >= 0
        && y >= 0
        && (x as u32) < width.saturating_sub(48)
        && (y as u32) < height.saturating_sub(48)
}

fn open_in_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("cmd")
            .arg("/C")
            .arg("start")
            .arg("")
            .arg(url)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

fn toggle_panel(ball: &tao::window::Window, panel: &tao::window::Window, shown: &AtomicBool) {
    if shown.load(Ordering::Relaxed) {
        panel.set_visible(false);
        shown.store(false, Ordering::Relaxed);
        return;
    }

    // 优先恢复到上次拖动的位置；没有记录时才贴着球展开
    let monitor = ball.current_monitor();
    let mut placed = false;

    if let (Some((sx, sy)), Some(monitor)) =
        (read_saved_pos(&crate::paths::panel_pos_file()), monitor.as_ref())
    {
        let mp = monitor.position();
        let ms = monitor.size();
        if sx >= mp.x
            && sy >= mp.y
            && (sx - mp.x) as u32 + 48 < ms.width
            && (sy - mp.y) as u32 + 48 < ms.height
        {
            panel.set_outer_position(PhysicalPosition::new(sx, sy));
            placed = true;
        }
    }

    if !placed {
        if let Ok(ball_pos) = ball.outer_position() {
            let ball_size = ball.outer_size();
            let panel_size = panel.outer_size();
            let (mut x, mut y) = (
                ball_pos.x + ball_size.width as i32 + 12,
                ball_pos.y - (panel_size.height as i32 - ball_size.height as i32) / 2,
            );
            if let Some(monitor) = monitor.as_ref() {
                let mp = monitor.position();
                let ms = monitor.size();
                let min_x = mp.x + 12;
                let max_x = mp.x + ms.width as i32 - panel_size.width as i32 - 12;
                if x > max_x {
                    x = ball_pos.x - panel_size.width as i32 - 12;
                }
                x = x.max(min_x).min(max_x.max(min_x));
                let min_y = mp.y + 12;
                let max_y = mp.y + ms.height as i32 - panel_size.height as i32 - 12;
                y = y.max(min_y).min(max_y.max(min_y));
            }
            panel.set_outer_position(PhysicalPosition::new(x, y));
        }
    }

    panel.set_visible(true);
    panel.set_focus();
    shown.store(true, Ordering::Relaxed);
}

fn main() -> wry::Result<()> {
    crate::paths::migrate_legacy();
    let base = server::start().ok().map(|port| format!("http://127.0.0.1:{port}"));

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let (mon_w, mon_h, logical_w, logical_h) = event_loop
        .primary_monitor()
        .map(|m| {
            let size = m.size();
            let scale = m.scale_factor();
            (
                size.width,
                size.height,
                size.width as f64 / scale,
                size.height as f64 / scale,
            )
        })
        .unwrap_or((1920, 1080, 1920.0, 1080.0));

    let ball_x = 18.0;
    let ball_y = ((logical_h - BALL_SIZE) / 2.0).max(12.0);
    // 小屏自适应：面板不超过可用区域，内容区自身可滚动
    let panel_w = PANEL_W.min((logical_w - 24.0).max(480.0));
    let panel_h = PANEL_H.min((logical_h - 24.0).max(520.0));
    let panel_x = (ball_x + BALL_SIZE + 12.0).min((logical_w - panel_w - 12.0).max(12.0));
    let panel_y = ((ball_y + BALL_SIZE / 2.0) - panel_h / 2.0)
        .max(12.0)
        .min((logical_h - panel_h - 12.0).max(12.0));

    // 上次拖到的位置（物理像素）；超出当前屏幕则回退默认位置
    let saved_pos = read_saved_pos(&crate::paths::pos_file())
        .filter(|(x, y)| pos_in_monitor(*x, *y, mon_w, mon_h));
    let ball_pos = match saved_pos {
        Some((x, y)) => Position::Physical(PhysicalPosition::new(x, y)),
        None => Position::Logical(LogicalPosition::new(ball_x, ball_y)),
    };

    let saved_panel_pos = read_saved_pos(&crate::paths::panel_pos_file())
        .filter(|(x, y)| pos_in_monitor(*x, *y, mon_w, mon_h));
    let panel_pos = match saved_panel_pos {
        Some((x, y)) => Position::Physical(PhysicalPosition::new(x, y)),
        None => Position::Logical(LogicalPosition::new(panel_x, panel_y)),
    };

    let mut ball_builder = WindowBuilder::new()
        .with_title("ZCode Token Ball")
        .with_inner_size(LogicalSize::new(BALL_SIZE, BALL_SIZE))
        .with_position(ball_pos)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_visible(false);
    #[cfg(target_os = "windows")]
    {
        ball_builder = ball_builder.with_undecorated_shadow(false);
    }
    let ball = Arc::new(ball_builder.build(&event_loop).expect("create ball window"));
    #[cfg(target_os = "windows")]
    {
        let _ = ball.set_skip_taskbar(true);
    }

    let mut panel_builder = WindowBuilder::new()
        .with_title("ZCode Token Console")
        .with_inner_size(LogicalSize::new(panel_w, panel_h))
        .with_position(panel_pos)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_visible(false);
    #[cfg(target_os = "windows")]
    {
        panel_builder = panel_builder.with_undecorated_shadow(false);
    }
    let panel = Arc::new(
        panel_builder
            .build(&event_loop)
            .expect("create panel window"),
    );
    #[cfg(target_os = "windows")]
    {
        let _ = panel.set_skip_taskbar(true);
    }

    let shown = Arc::new(AtomicBool::new(false));

    let mut web_context = WebContext::new(Some(paths::webview_data_dir()));

    let ball_wv = {
        let ball_for_ipc = ball.clone();
        let panel_for_ipc = panel.clone();
        let shown_for_ipc = shown.clone();
        let mut builder = WebViewBuilder::new_with_web_context(&mut web_context)
            .with_transparent(true)
            .with_ipc_handler(move |req: wry::http::Request<String>| match req.body().as_str() {
                "toggle" => {
                    if toggle_allowed() {
                        toggle_panel(&ball_for_ipc, &panel_for_ipc, &shown_for_ipc);
                    }
                }
                "drag" => {
                    let _ = ball_for_ipc.drag_window();
                }
                "quit" => std::process::exit(0),
                _ => {}
            });
        builder = match &base {
            Some(url) => builder.with_url(format!("{url}/ball")),
            None => builder.with_html(ERROR_HTML),
        };
        builder.build(&*ball)?
    };

    let panel_wv = {
        let panel_for_ipc = panel.clone();
        let shown_for_ipc = shown.clone();
        let base_for_ipc = base.clone();
        let proxy_for_ipc = proxy.clone();
        let mut builder = WebViewBuilder::new_with_web_context(&mut web_context)
            .with_transparent(true)
            .with_initialization_script(SKIN_SWITCHER_JS)
            .with_ipc_handler(
                move |req: wry::http::Request<String>| match req.body().as_str() {
                    "hide" => {
                        panel_for_ipc.set_visible(false);
                        shown_for_ipc.store(false, Ordering::Relaxed);
                    }
                    "drag" => {
                        let _ = panel_for_ipc.drag_window();
                    }
                    "browser" => {
                        if let Some(url) = &base_for_ipc {
                            open_in_browser(&format!("{url}/panel"));
                        }
                    }
                    "skin-next" => {
                        crate::skins::store().next();
                        let _ = proxy_for_ipc.send_event(UserEvent::ReloadUi);
                    }
                    msg if msg.starts_with("skin:") => {
                        if crate::skins::store().set(&msg[5..]) {
                            let _ = proxy_for_ipc.send_event(UserEvent::ReloadUi);
                        }
                    }
                    _ => {}
                },
            );
        builder = match &base {
            Some(url) => builder.with_url(format!("{url}/panel")),
            None => builder.with_html(ERROR_HTML),
        };
        builder.build(&*panel)?
    };

    ball.set_visible(true);

    let ball_id = ball.id();
    let panel_id = panel.id();
    let panel_for_loop = panel.clone();
    let shown_for_loop = shown.clone();
    let pos_path = crate::paths::pos_file();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::ReloadUi) => {
                // 皮肤切换：两个 WebView 都重载，服务端会返回新的 ball/panel HTML
                let _ = ball_wv.reload();
                let _ = panel_wv.reload();
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Moved(pos),
                ..
            } if window_id == ball_id => {
                let _ = std::fs::write(&pos_path, format!("{},{}", pos.x, pos.y));
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Moved(pos),
                ..
            } if window_id == panel_id => {
                let _ = std::fs::write(
                    crate::paths::panel_pos_file(),
                    format!("{},{}", pos.x, pos.y),
                );
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if window_id == panel_id {
                    panel_for_loop.set_visible(false);
                    shown_for_loop.store(false, Ordering::Relaxed);
                } else if window_id == ball_id {
                    std::process::exit(0);
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Destroyed,
                ..
            } => {
                if window_id == ball_id {
                    std::process::exit(0);
                }
            }
            _ => {
                // 保持两个 WebView 存活到事件循环结束
                let _keep = (&ball_wv, &panel_wv, &web_context);
            }
        }
    });
}
