//! 纯 Rust HTTP 字节出口：用 ureq 实现 core `http::Transport`，供供应商测连/拉模型复用。

use std::time::Duration;

use namecat_core::http::{Response, Transport};

pub struct UreqTransport;

impl Transport for UreqTransport {
    fn request(
        &self,
        method: &str,
        url: &str,
        payload: Option<&[u8]>,
        headers: &[(String, String)],
        timeout: u64,
    ) -> Response {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(timeout.max(1))))
            .http_status_as_error(false)
            .build();
        let agent = ureq::Agent::new_with_config(config);
        let result = if method.eq_ignore_ascii_case("GET") {
            let mut req = agent.get(url);
            for (k, v) in headers {
                req = req.header(k, v);
            }
            req.call()
        } else {
            let mut req = agent.post(url);
            for (k, v) in headers {
                req = req.header(k, v);
            }
            match payload {
                Some(data) => req.send(data.to_vec()),
                None => req.send_empty(),
            }
        };
        match result {
            Ok(mut resp) => {
                let status = resp.status().as_u16();
                match resp.body_mut().read_to_string() {
                    Ok(body) => Response {
                        status,
                        body,
                        error: String::new(),
                    },
                    Err(err) => Response {
                        status,
                        body: String::new(),
                        error: format!("读取响应失败：{err}"),
                    },
                }
            }
            Err(err) => Response {
                status: 0,
                body: String::new(),
                error: format!("网络请求失败：{err}"),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn ureq_transport_posts_payload_and_reads_response() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local");
        let addr = listener.local_addr().expect("addr");
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut raw = Vec::new();
            let mut chunk = [0u8; 1024];
            loop {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&chunk[..n]);
                if raw.windows(11).any(|w| w == b"{\"hello\":1}") {
                    break;
                }
            }
            let req = String::from_utf8_lossy(&raw).to_string();
            assert!(req.starts_with("POST /v1/echo HTTP/1.1"), "request: {req}");
            assert!(req.to_ascii_lowercase().contains("x-test: yes"));
            let body = r#"{"ok":true}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
            // 等客户端读完并关闭，避免服务端提前关闭导致 RST 造成偶发 10054。
            let mut sink = [0u8; 64];
            while matches!(stream.read(&mut sink), Ok(n) if n > 0) {}
        });
        let transport = UreqTransport;
        let headers = vec![("X-Test".to_string(), "yes".to_string())];
        let resp = transport.request(
            "POST",
            &format!("http://{addr}/v1/echo"),
            Some(br#"{"hello":1}"#),
            &headers,
            5,
        );
        handle.join().expect("server thread");
        assert!(resp.ok(), "error: {}", resp.error);
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, r#"{"ok":true}"#);
    }
}
