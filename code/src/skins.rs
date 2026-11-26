//! UI 皮肤：从 exe 同目录 `skins\<name>\{ball,panel}.html` 动态加载。
//!
//! - `default` 使用编译进 exe 的内置 UI，skins 目录不存在也能正常工作
//! - 选择写入 exe 同目录 `token-ball.skin`，下次启动恢复
//! - 文件每次请求时读取，改完 HTML 刷新页面即可看到，无需重新编译

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

pub const DEFAULT_ID: &str = "default";

const DEFAULT_BALL: &str = include_str!("../ui/ball.html");
const DEFAULT_PANEL: &str = include_str!("../ui/panel.html");

pub struct SkinInfo {
    pub id: String,
    pub name: String,
}

pub struct SkinStore {
    dir: PathBuf,
    skins: Vec<SkinInfo>,
    current: Mutex<String>,
}

static STORE: OnceLock<SkinStore> = OnceLock::new();

pub fn store() -> &'static SkinStore {
    STORE.get_or_init(SkinStore::new)
}

fn current_file() -> PathBuf {
    crate::paths::skin_file()
}

fn read_saved() -> String {
    std::fs::read_to_string(current_file())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn write_saved(id: &str) {
    let _ = std::fs::write(current_file(), id);
}

impl SkinStore {
    fn new() -> Self {
        let dir = std::env::var("TOKEN_BALL_SKINS")
            .ok()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| crate::paths::exe_dir().join("skins"));

        let mut skins = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                if path.join("ball.html").is_file() && path.join("panel.html").is_file() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    skins.push(SkinInfo {
                        id: name.clone(),
                        name,
                    });
                }
            }
        }
        skins.sort_by(|a, b| a.id.cmp(&b.id));

        let saved = read_saved();
        let valid = saved == DEFAULT_ID || skins.iter().any(|s| s.id == saved);
        let current = if valid { saved } else { DEFAULT_ID.to_string() };

        Self {
            dir,
            skins,
            current: Mutex::new(current),
        }
    }

    pub fn current(&self) -> String {
        self.current
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| DEFAULT_ID.to_string())
    }

    pub fn set(&self, id: &str) -> bool {
        if id != DEFAULT_ID && !self.skins.iter().any(|s| s.id == id) {
            return false;
        }
        if let Ok(mut guard) = self.current.lock() {
            *guard = id.to_string();
        }
        write_saved(id);
        true
    }

    pub fn set_by_index(&self, index: usize) -> Option<String> {
        if index == 0 {
            self.set(DEFAULT_ID);
            return Some(DEFAULT_ID.to_string());
        }
        let skin = self.skins.get(index - 1)?;
        self.set(&skin.id);
        Some(skin.id.clone())
    }

    pub fn next(&self) -> String {
        let current = self.current();
        let ids: Vec<&str> = std::iter::once(DEFAULT_ID)
            .chain(self.skins.iter().map(|s| s.id.as_str()))
            .collect();
        let index = ids.iter().position(|id| *id == current).unwrap_or(0);
        let next = ids[(index + 1) % ids.len()];
        self.set(next);
        next.to_string()
    }

    pub fn list_json(&self) -> Value {
        let mut list = vec![json!({"id": DEFAULT_ID, "name": "默认（内置）"})];
        for skin in &self.skins {
            list.push(json!({"id": skin.id, "name": skin.name}));
        }
        json!({
            "current": self.current(),
            "skins": list,
            "dir": self.dir.display().to_string(),
        })
    }

    pub fn ball_html(&self) -> String {
        self.read_or_default("ball.html", DEFAULT_BALL)
    }

    pub fn panel_html(&self) -> String {
        self.read_or_default("panel.html", DEFAULT_PANEL)
    }

    fn read_or_default(&self, file: &str, default: &str) -> String {
        let id = self.current();
        if id != DEFAULT_ID {
            let path = self.dir.join(&id).join(file);
            if let Ok(text) = std::fs::read_to_string(path) {
                return text;
            }
        }
        default.to_string()
    }
}
