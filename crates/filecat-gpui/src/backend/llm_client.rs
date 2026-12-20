//! 纯 Rust 的 LLM 批量精简客户端：复用 core `llm` 的提示词/请求体/响应解析。
//! 不依赖 Python `LLMClient` 或 `_vendor`；HTTP 字节出口是 `UreqTransport`。
#![allow(
    dead_code,
    reason = "模块保留兼容入口与结构体字段，部分仅由单测/未来调用读取"
)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use namecat_core::http::Transport;
use namecat_core::llm::{self, Config};
use serde_json::Value;

use super::llm_transport::UreqTransport;

#[derive(Debug, Default, Clone)]
pub struct SuggestReport {
    /// 原名（主干）→ 模型建议的新主干。
    pub mapping: HashMap<String, String>,
    pub used: usize,
    pub errors: Vec<String>,
    pub available: bool,
    pub reason: String,
    /// 用户取消或上下文已变化：后台在当前阻塞请求结束后停止批次与重试。
    pub cancelled: bool,
}

fn is_cancelled(token: Option<&AtomicBool>) -> bool {
    token.is_some_and(|token| token.load(Ordering::Relaxed))
}

enum ChatOutcome {
    Reply(String),
    Failed(String),
    Cancelled,
}

/// 一次补全。JSON 模式仅在后续重试启用；网络错误原文折进 Err 不 panic。
fn chat(cfg: &Config, system: &str, user: &str, json_mode: bool) -> Result<String, String> {
    let payload = llm::payload(cfg, system, user, json_mode);
    let body = serde_json::to_vec(&payload).map_err(|err| format!("请求体序列化失败：{err}"))?;
    let headers = llm::headers_for(cfg, true);
    let url = llm::chat_endpoint(cfg);
    let response = UreqTransport.request(
        "POST",
        &url,
        Some(&body),
        &headers,
        cfg.timeout.max(1) as u64,
    );
    if !response.ok() {
        return Err(response.error);
    }
    let data: Value =
        serde_json::from_str(&response.body).map_err(|err| format!("回复不是合法 JSON：{err}"))?;
    llm::extract(&data, &cfg.protocol).map_err(|err| err.to_string())
}

fn chat_with_retry(
    cfg: &Config,
    system: &str,
    user: &str,
    retries: i64,
    cancel: Option<&AtomicBool>,
) -> ChatOutcome {
    let mut last = String::new();
    for attempt in 0..retries.max(1) {
        if is_cancelled(cancel) {
            return ChatOutcome::Cancelled;
        }
        let result = if attempt == 0 {
            chat(cfg, system, user, false)
        } else {
            match chat(cfg, system, user, true) {
                Ok(text) => Ok(text),
                Err(_) if is_cancelled(cancel) => return ChatOutcome::Cancelled,
                Err(_) => chat(cfg, system, user, false),
            }
        };
        match result {
            Ok(text) => return ChatOutcome::Reply(text),
            Err(err) => last = err,
        }
    }
    if is_cancelled(cancel) {
        ChatOutcome::Cancelled
    } else {
        ChatOutcome::Failed(last)
    }
}

/// 按配置批量请求模型并返回「原主干→新主干」。网络/解析失败降级为 errors，不中断其他批次。
pub fn suggest_names(cfg: &Config, names: &[String], instruction: &str) -> SuggestReport {
    suggest_names_with_options(
        cfg,
        names,
        instruction,
        llm::DEFAULT_LANG,
        llm::DEFAULT_MAX_LEN,
        llm::DEFAULT_STYLE,
    )
}

/// 与 `suggest_names` 相同，但允许规则指定输出语言、名字最大长度与风格。
pub fn suggest_names_with_options(
    cfg: &Config,
    names: &[String],
    instruction: &str,
    lang: &str,
    max_len: i64,
    style: &str,
) -> SuggestReport {
    suggest_names_with_options_cancel(cfg, names, instruction, lang, max_len, style, None)
}

/// 同 [`suggest_names_with_options`]，额外接受协作取消标记。
/// 正在进行的 ureq 请求不可中断，但在它返回后不再发起下一次重试或下一批请求。
pub fn suggest_names_with_options_cancel(
    cfg: &Config,
    names: &[String],
    instruction: &str,
    lang: &str,
    max_len: i64,
    style: &str,
    cancel: Option<&AtomicBool>,
) -> SuggestReport {
    let mut report = SuggestReport::default();
    let problem = cfg.problem();
    if !problem.is_empty() {
        report.reason = problem;
        return report;
    }
    let mut seen: Vec<String> = Vec::new();
    for name in names {
        if !seen.iter().any(|n| n == name) {
            seen.push(name.clone());
        }
    }
    if seen.is_empty() {
        report.available = true;
        return report;
    }
    report.available = true;
    let batch = if cfg.batch == 0 {
        llm::DEFAULT_BATCH
    } else {
        cfg.batch
    }
    .max(1) as usize;
    let retries = if cfg.max_retries == 0 {
        1
    } else {
        cfg.max_retries
    };
    let mut start = 0usize;
    while start < seen.len() {
        if is_cancelled(cancel) {
            report.cancelled = true;
            break;
        }
        let end = (start + batch).min(seen.len());
        let chunk = &seen[start..end];
        let user = llm::build_prompt(
            chunk,
            instruction,
            if lang.trim().is_empty() {
                llm::DEFAULT_LANG
            } else {
                lang.trim()
            },
            if max_len > 0 {
                max_len
            } else {
                llm::DEFAULT_MAX_LEN
            },
            if style.trim().is_empty() {
                llm::DEFAULT_STYLE
            } else {
                style.trim()
            },
            false,
        );
        match chat_with_retry(cfg, llm::SYSTEM_PROMPT, &user, retries, cancel) {
            ChatOutcome::Reply(raw) => match llm::parse_suggestions(&raw, chunk.len()) {
                Some(pairs) => {
                    for (idx, value) in pairs {
                        if idx >= 1 && idx as usize <= chunk.len() {
                            let src = &chunk[idx as usize - 1];
                            let clean = llm::sanitize_name(
                                &value,
                                if max_len > 0 {
                                    max_len
                                } else {
                                    llm::DEFAULT_MAX_LEN
                                },
                                if style.trim().is_empty() {
                                    llm::DEFAULT_STYLE
                                } else {
                                    style.trim()
                                },
                            );
                            if !clean.is_empty() && clean != *src {
                                report.mapping.insert(src.clone(), clean);
                                report.used += 1;
                            }
                        }
                    }
                }
                None => report
                    .errors
                    .push(format!("模型回复无法解析（{} 项）", chunk.len())),
            },
            ChatOutcome::Failed(err) => report
                .errors
                .push(format!("{} 项请求失败：{err}", chunk.len())),
            ChatOutcome::Cancelled => {
                report.cancelled = true;
                break;
            }
        }
        start = end;
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn native_suggest_client_uses_core_payload_and_extracts_names() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local");
        let addr = listener.local_addr().expect("addr");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut raw = Vec::new();
            let mut buf = [0u8; 2048];
            loop {
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&raw[..pos]);
                    let content_len = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    if raw.len() >= pos + 4 + content_len {
                        assert!(
                            head.starts_with("POST /v1/chat/completions HTTP/1.1"),
                            "head: {head}"
                        );
                        assert!(
                            head.to_ascii_lowercase()
                                .contains("authorization: bearer test-key")
                        );
                        let body = String::from_utf8_lossy(&raw[pos + 4..pos + 4 + content_len]);
                        assert!(body.contains("IMG_1234"));
                        break;
                    }
                }
            }
            let content = r#"[{"i":1,"n":"海边日落"}]"#;
            let value = serde_json::json!({"choices":[{"message":{"content":content}}]});
            let body = value.to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
            let mut sink = [0u8; 64];
            while matches!(stream.read(&mut sink), Ok(n) if n > 0) {}
        });
        let mut cfg = Config::default();
        cfg.provider = "openai".into();
        cfg.protocol = "openai_chat".into();
        cfg.base_url = format!("http://{addr}");
        cfg.model = "mock-model".into();
        cfg.api_key = "test-key".into();
        cfg.timeout = 5;
        cfg.batch = 20;
        cfg.max_retries = 1;
        let report = suggest_names(&cfg, &["IMG_1234".to_string()], "精简");
        server.join().expect("server");
        assert!(report.available, "{}", report.reason);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.used, 1);
        assert_eq!(
            report.mapping.get("IMG_1234").map(String::as_str),
            Some("海边日落")
        );
    }

    #[test]
    fn native_suggest_client_reports_missing_key_without_network() {
        let mut cfg = Config::default();
        cfg.provider = "openai".into();
        cfg.model = "mock".into();
        let report = suggest_names(&cfg, &["a".into()], "");
        assert!(!report.available);
        assert!(!report.reason.is_empty());
        assert!(report.mapping.is_empty());
    }

    #[test]
    fn cancellation_stops_retry_and_next_batch_after_inflight_request() {
        use std::sync::Arc;
        use std::sync::atomic::AtomicUsize;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local");
        let addr = listener.local_addr().expect("addr");
        let token = Arc::new(AtomicBool::new(false));
        let server_token = token.clone();
        let attempts = Arc::new(AtomicUsize::new(0));
        let server_attempts = attempts.clone();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            server_attempts.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0u8; 8192];
            let _ = stream.read(&mut buf);
            // 模拟「请求已经发出、用户此时点取消」，随后当前请求以 500 失败。
            server_token.store(true, Ordering::SeqCst);
            let body = r#"{"error":{"message":"mock failed"}}"#;
            let resp = format!(
                "HTTP/1.1 500 Internal Server Error\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        });
        let mut cfg = Config::default();
        cfg.provider = "openai".into();
        cfg.protocol = "openai_chat".into();
        cfg.base_url = format!("http://{addr}");
        cfg.model = "mock-model".into();
        cfg.api_key = "test-key".into();
        cfg.timeout = 5;
        cfg.batch = 1;
        cfg.max_retries = 3;
        let names = vec!["a".to_string(), "b".to_string()];
        let report = suggest_names_with_options_cancel(
            &cfg,
            &names,
            "",
            llm::DEFAULT_LANG,
            llm::DEFAULT_MAX_LEN,
            llm::DEFAULT_STYLE,
            Some(token.as_ref()),
        );
        server.join().expect("server");
        assert!(report.cancelled, "report should be marked cancelled");
        assert!(report.mapping.is_empty());
        assert!(
            report.errors.is_empty(),
            "cancelled retry should not be appended as a user-visible failure: {:?}",
            report.errors
        );
        assert_eq!(
            attempts.load(Ordering::SeqCst),
            1,
            "must not retry or start next batch after cancellation flag is set"
        );
    }
}
