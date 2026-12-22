//! 纯 Rust HTTP 字节出口：用 ureq 实现 core `http::Transport`，供供应商测连/拉模型复用。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use namecat_core::http::{Response, Transport};

pub struct UreqTransport;

/// 按超时秒数复用 Agent（内部持连接池/配置），避免每个 LLM 批次块都重新建立
/// TLS 与连接。超时不同仍保持各自全局时限语义。
fn agent_for(timeout: u64) -> ureq::Agent {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static AGENTS: OnceLock<Mutex<HashMap<u64, ureq::Agent>>> = OnceLock::new();
    let seconds = timeout.max(1);
    let cache = AGENTS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = cache.lock().unwrap_or_else(|e| e.into_inner());
    map.entry(seconds)
        .or_insert_with(|| {
            let config = ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(seconds)))
                .http_status_as_error(false)
                .build();
            ureq::Agent::new_with_config(config)
        })
        .clone()
}

/// 协作取消包装：已发出的 ureq 请求无法中断，但取消后不会再发起新的 HTTP 请求。
/// 供应商测连在模型列表失败后会尝试最小对话兜底；用此包装可阻止取消后的兜底请求。
pub struct CancellableTransport<T> {
    pub inner: T,
    pub cancel: Arc<AtomicBool>,
}

impl<T: Transport> Transport for CancellableTransport<T> {
    fn request(
        &self,
        method: &str,
        url: &str,
        payload: Option<&[u8]>,
        headers: &[(String, String)],
        timeout: u64,
    ) -> Response {
        if self.cancel.load(Ordering::Relaxed) {
            return Response {
                status: 0,
                body: String::new(),
                error: "已取消等待：未发起后续请求".into(),
            };
        }
        self.inner.request(method, url, payload, headers, timeout)
    }
}

impl Transport for UreqTransport {
    fn request(
        &self,
        method: &str,
        url: &str,
        payload: Option<&[u8]>,
        headers: &[(String, String)],
        timeout: u64,
    ) -> Response {
        let agent = agent_for(timeout);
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
                Some(data) => req.send(data),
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
    use std::sync::atomic::AtomicUsize;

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

    #[test]
    fn cancelled_probe_does_not_start_fallback_chat_request() {
        use namecat_core::provider::{self, Config};

        struct FailingModels {
            attempts: Arc<AtomicUsize>,
            cancel: Arc<AtomicBool>,
        }
        impl Transport for FailingModels {
            fn request(
                &self,
                method: &str,
                _url: &str,
                _payload: Option<&[u8]>,
                _headers: &[(String, String)],
                _timeout: u64,
            ) -> Response {
                self.attempts.fetch_add(1, Ordering::SeqCst);
                assert_eq!(method, "GET", "first probe step is model listing");
                // 模拟请求进行中用户点取消，随后当前 GET 以网络错误结束。
                self.cancel.store(true, Ordering::SeqCst);
                Response {
                    status: 0,
                    body: String::new(),
                    error: "mock offline".into(),
                }
            }
        }

        let attempts = Arc::new(AtomicUsize::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        let guarded = CancellableTransport {
            inner: FailingModels {
                attempts: attempts.clone(),
                cancel: cancel.clone(),
            },
            cancel,
        };
        let mut cfg = Config::default();
        cfg.kind = "openai".into();
        cfg.protocol = "openai_chat".into();
        cfg.base_url = "http://mock.invalid/v1".into();
        cfg.model = "mock-model".into();
        cfg.api_key = "test-key".into();
        let result = provider::test_connection(&cfg, &guarded);
        assert!(!result.ok);
        assert_eq!(
            attempts.load(Ordering::SeqCst),
            1,
            "cancelled test connection must not issue the fallback chat request"
        );
        assert!(result.message.contains("已取消"), "{}", result.message);
    }

    #[test]
    fn pre_cancelled_transport_never_connects() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local");
        listener.set_nonblocking(true).expect("nonblocking");
        let addr = listener.local_addr().expect("addr");
        let guarded = CancellableTransport {
            inner: UreqTransport,
            cancel: Arc::new(AtomicBool::new(true)),
        };
        let resp = guarded.request("GET", &format!("http://{addr}/v1/models"), None, &[], 1);
        assert!(!resp.ok());
        assert!(resp.body.is_empty());
        assert!(resp.error.contains("已取消"), "{}", resp.error);
        assert!(
            listener.accept().is_err(),
            "no TCP connection should be made when already cancelled"
        );
    }
}
