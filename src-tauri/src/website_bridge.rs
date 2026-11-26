use crate::focus_manager::FocusManager;
use serde_json::json;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

pub const WEBSITE_BRIDGE_ENDPOINT: &str = "http://127.0.0.1:43871/api/v1/site-blocks";

pub fn start_website_bridge(manager: Arc<Mutex<FocusManager>>) -> Result<(), String> {
    let listener = TcpListener::bind("127.0.0.1:43871")
        .map_err(|error| format!("Could not start the browser website-blocking bridge: {error}"))?;

    std::thread::Builder::new()
        .name("locked-in-website-bridge".to_string())
        .spawn(move || {
            for connection in listener.incoming() {
                match connection {
                    Ok(stream) => serve_connection(stream, &manager),
                    Err(error) => eprintln!("Website bridge connection failed: {error}"),
                }
            }
        })
        .map(|_| ())
        .map_err(|error| format!("Could not start the browser website-blocking bridge: {error}"))
}

fn serve_connection(mut stream: TcpStream, manager: &Arc<Mutex<FocusManager>>) {
    if let Err(error) = stream.set_read_timeout(Some(Duration::from_secs(2))) {
        eprintln!("Could not set website bridge timeout: {error}");
        return;
    }

    let mut request = [0_u8; 4096];
    let mut bytes_read = 0;
    loop {
        let read_result = stream.read(&mut request[bytes_read..]);
        match read_result {
            Ok(0) => break,
            Ok(count) => {
                bytes_read += count;
                if request[..bytes_read]
                    .windows(4)
                    .any(|window| window == b"\r\n\r\n")
                    || bytes_read == request.len()
                {
                    break;
                }
            }
            Err(error) => {
                eprintln!("Could not read website bridge request: {error}");
                return;
            }
        }
    }
    let request_text = String::from_utf8_lossy(&request[..bytes_read]);
    let mut lines = request_text.lines();
    let mut request_line = lines.next().unwrap_or("").split_whitespace();
    let method = request_line.next().unwrap_or("");
    let path = request_line.next().unwrap_or("");
    let host = lines.find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("host").then(|| value.trim())
    });

    let (status, body) = if host != Some("127.0.0.1:43871") {
        ("403 Forbidden", json!({"error": "Forbidden"}).to_string())
    } else if method != "GET" {
        (
            "405 Method Not Allowed",
            json!({"error": "Method not allowed"}).to_string(),
        )
    } else if path == "/api/v1/site-blocks" {
        let payload = tauri::async_runtime::block_on(async {
            let guard = manager.lock().await;
            let mut websites: Vec<String> = guard.blocked_websites.iter().cloned().collect();
            websites.sort();
            json!({
                "active": guard.session_active,
                "blockedWebsites": websites,
            })
        });
        ("200 OK", payload.to_string())
    } else {
        ("404 Not Found", json!({"error": "Not found"}).to_string())
    };

    let response = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Connection: close\r\n\r\n{}",
        body.len(),
        body
    );
    if let Err(error) = stream.write_all(response.as_bytes()) {
        eprintln!("Could not write website bridge response: {error}");
    }
}
