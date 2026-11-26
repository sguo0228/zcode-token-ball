//! 极简本地只读 HTTP 服务：嵌入 UI 资源 + 两个 JSON 接口。
//! 绑定 127.0.0.1:0（随机端口），只处理 GET，无外部依赖。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

pub fn start() -> std::io::Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(move || handle(stream));
        }
    });
    Ok(port)
}

fn query_param(query: &str, name: &str) -> Option<String> {
    for pair in query.split('&') {
        let mut it = pair.splitn(2, '=');
        if it.next() == Some(name) {
            return Some(it.next().unwrap_or("").to_string());
        }
    }
    None
}

fn handle(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(2500)));
    let mut buf = [0u8; 8192];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let request = String::from_utf8_lossy(&buf[..n]);
    let line = request.lines().next().unwrap_or("");
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");

    if method != "GET" {
        respond(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain; charset=utf-8",
            b"method not allowed",
        );
        return;
    }

    let (path, query) = target.split_once('?').unwrap_or((target, ""));

    match path {
        "/" | "/ball" => {
            let html = crate::skins::store().ball_html();
            respond(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                html.as_bytes(),
            )
        }
        "/panel" => {
            let html = crate::skins::store().panel_html();
            respond(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                html.as_bytes(),
            )
        }
        "/favicon.ico" => respond(&mut stream, "204 No Content", "image/x-icon", b""),
        "/api/skins" => respond_json(&mut stream, &crate::skins::store().list_json()),
        "/api/skin/select" => {
            let index = query_param(query, "idx")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            let selected = crate::skins::store().set_by_index(index);
            respond_json(
                &mut stream,
                &serde_json::json!({
                    "ok": selected.is_some(),
                    "current": crate::skins::store().current(),
                }),
            )
        }
        "/api/ball" => {
            let window = query_param(query, "window")
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(60);
            match crate::db::ball(window) {
                Ok(value) => respond_json(&mut stream, &value),
                Err(err) => respond_json(
                    &mut stream,
                    &serde_json::json!({"error": err}),
                ),
            }
        }
        "/api/panel" => {
            let period = query_param(query, "period").unwrap_or_else(|| "today".to_string());
            match crate::db::panel(&period) {
                Ok(value) => respond_json(&mut stream, &value),
                Err(err) => respond_json(
                    &mut stream,
                    &serde_json::json!({"error": err}),
                ),
            }
        }
        _ => respond(
            &mut stream,
            "404 Not Found",
            "text/plain; charset=utf-8",
            b"not found",
        ),
    }
}

fn respond_json(stream: &mut TcpStream, value: &serde_json::Value) {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{\"error\":\"json\"}".to_vec());
    respond(
        stream,
        "200 OK",
        "application/json; charset=utf-8",
        &body,
    );
}

fn respond(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}
