use bennovel_core::ai_kit::{AiError, Chat};
use bennovel_core::modules::llm::{is_local, normalize_base, LlmConfig};
use std::time::Duration;

/// An OpenAI-compatible chat API.
pub struct OpenAiChat {
    config: LlmConfig,
    agent: ureq::Agent,
}

impl OpenAiChat {
    pub fn new(config: LlmConfig) -> Self {
        let agent = ureq::AgentBuilder::new()
            // A model on this computer or the home network (Ollama, LM Studio) is
            // reached directly, not through the system proxy.
            .try_proxy_from_env(!is_local(&config.base_url))
            .timeout_connect(Duration::from_secs(20))
            // One request is a part of a chapter (about 3,500 characters); a slow
            // local model can take a few minutes to write it, but not more.
            .timeout_read(Duration::from_secs(300))
            .timeout_write(Duration::from_secs(60))
            .build();
        Self { config, agent }
    }

    /// A plain (not streamed) chat request's text.
    pub(super) fn post(&self, body: &serde_json::Value) -> Result<String, AiError> {
        reply_text(&self.post_to("chat/completions", body)?).ok_or(AiError::Empty)
    }

    /// POSTs `body` to `{base_url}/{path}` and returns the JSON answer.
    fn post_to(&self, path: &str, body: &serde_json::Value) -> Result<serde_json::Value, AiError> {
        let text = self.send(path, body)?.into_string().map_err(io_error)?;
        serde_json::from_str(&text).map_err(|e| AiError::Other(e.to_string()))
    }

    /// A chat request with `"stream": true`: the text comes in pieces as the model
    /// writes it, so a slow model keeps the connection busy and a gateway in between
    /// (Cloudflare cuts a silent request after about 100 s, some proxies after a few
    /// minutes) does not drop it; the read timeout counts from the last piece. A
    /// server that answers in one JSON anyway is read as such.
    fn post_stream(&self, body: &serde_json::Value) -> Result<String, AiError> {
        let mut body = body.clone();
        body["stream"] = serde_json::Value::Bool(true);
        let res = self.send("chat/completions", &body)?;
        if !res.content_type().contains("event-stream") {
            let text = res.into_string().map_err(io_error)?;
            let data: serde_json::Value =
                serde_json::from_str(&text).map_err(|e| AiError::Other(e.to_string()))?;
            let text = reply_text(&data).ok_or(AiError::Empty)?;
            if finish_reason(&data) == Some("length") {
                return Err(AiError::Truncated(text));
            }
            return Ok(text);
        }
        let (text, cut) = read_stream(std::io::BufReader::new(res.into_reader()))?;
        let text = text.trim();
        if text.is_empty() {
            return Err(AiError::Empty);
        }
        if cut {
            return Err(AiError::Truncated(text.to_string()));
        }
        Ok(text.to_string())
    }

    /// POSTs `body` to `{base_url}/{path}`; an answer other than 2xx is an error.
    fn send(&self, path: &str, body: &serde_json::Value) -> Result<ureq::Response, AiError> {
        let url = format!("{}/{path}", normalize_base(&self.config.base_url));
        let mut req = self
            .agent
            .post(&url)
            .set("Content-Type", "application/json");
        if !self.config.api_key.is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", self.config.api_key));
        }
        match req.send_string(&body.to_string()) {
            Ok(r) => Ok(r),
            Err(ureq::Error::Status(code, r)) => {
                let text = r.into_string().unwrap_or_default();
                let msg = error_message(&text);
                Err(match code {
                    401 | 403 => AiError::Auth(msg),
                    _ => AiError::Http(code, msg),
                })
            }
            Err(ureq::Error::Transport(t)) => {
                let msg = t.to_string();
                Err(if is_timeout(&msg) {
                    AiError::Timeout
                } else {
                    AiError::Network(msg)
                })
            }
        }
    }

    /// `send`, tried twice more when the server is busy or rate limits.
    fn retry<T>(&self, send: impl Fn() -> Result<T, AiError>) -> Result<T, AiError> {
        let mut wait = 4;
        for _ in 0..2 {
            match send() {
                Err(AiError::Http(429 | 500 | 502 | 503 | 504, _)) | Err(AiError::Network(_)) => {
                    std::thread::sleep(Duration::from_secs(wait));
                    wait *= 4;
                }
                other => return other,
            }
        }
        send()
    }
}

impl Chat for OpenAiChat {
    fn chat(&self, system: &str, user: &str) -> Result<String, AiError> {
        let body = serde_json::json!({
            "model": self.config.model,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user },
            ],
            "temperature": 0.3,
        });
        // Rate limits and busy servers pass; try twice more before giving up.
        self.retry(|| self.post_stream(&body))
    }

    fn model(&self) -> &str {
        &self.config.model
    }

    fn chat_tools(
        &self,
        messages: &[serde_json::Value],
        tools: &serde_json::Value,
    ) -> Result<serde_json::Value, AiError> {
        let body = serde_json::json!({
            "model": self.config.model,
            "messages": messages,
            "tools": tools,
            "tool_choice": "auto",
            "temperature": 0.2,
        });
        let data = self.retry(|| self.post_to("chat/completions", &body))?;
        data.get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("message"))
            .cloned()
            .ok_or(AiError::Empty)
    }

    fn chat_tools_with(
        &self,
        messages: &[serde_json::Value],
        tools: &serde_json::Value,
        choice: &serde_json::Value,
    ) -> Result<serde_json::Value, AiError> {
        let body = serde_json::json!({
            "model": self.config.model,
            "messages": messages,
            "tools": tools,
            "tool_choice": choice,
            "temperature": 0.3,
        });
        let data = self.retry(|| self.post_to("chat/completions", &body))?;
        let choice = data
            .get("choices")
            .and_then(|c| c.get(0))
            .ok_or(AiError::Empty)?;
        if choice.get("finish_reason").and_then(|f| f.as_str()) == Some("length") {
            return Err(AiError::Truncated(String::new()));
        }
        choice.get("message").cloned().ok_or(AiError::Empty)
    }
}

/// A read that failed while the answer came in.
fn io_error(e: std::io::Error) -> AiError {
    match e.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => AiError::Timeout,
        _ => AiError::Network(e.to_string()),
    }
}

/// The text of a streamed chat answer (server-sent events): every
/// `choices[0].delta.content` until `data: [DONE]` or the end. The model's thinking
/// (`reasoning_content`) is left out; an `error` sent mid-stream fails it. Also
/// whether the model stopped at its length limit (`finish_reason: length`).
fn read_stream(reader: impl std::io::BufRead) -> Result<(String, bool), AiError> {
    let mut text = String::new();
    let mut cut = false;
    for line in reader.lines() {
        let line = line.map_err(io_error)?;
        let Some(data) = line.strip_prefix("data:").map(str::trim) else {
            continue;
        };
        if data == "[DONE]" {
            break;
        }
        let Ok(event) = serde_json::from_str::<serde_json::Value>(data) else {
            continue;
        };
        if let Some(e) = event.get("error") {
            let msg = e
                .get("message")
                .and_then(|m| m.as_str())
                .map(String::from)
                .unwrap_or_else(|| e.to_string());
            return Err(AiError::Other(msg));
        }
        cut |= finish_reason(&event) == Some("length");
        if let Some(piece) = event
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("delta"))
            .and_then(|d| d.get("content"))
            .and_then(|c| c.as_str())
        {
            text.push_str(piece);
        }
    }
    Ok((text, cut))
}

/// `choices[0].finish_reason` of a reply or of a streamed event.
fn finish_reason(data: &serde_json::Value) -> Option<&str> {
    data.get("choices")?.get(0)?.get("finish_reason")?.as_str()
}

/// Whether a transport error is the read or write timeout running out.
fn is_timeout(msg: &str) -> bool {
    let msg = msg.to_ascii_lowercase();
    msg.contains("timed out") || msg.contains("timeout")
}

/// `choices[0].message.content` of a chat reply.
fn reply_text(data: &serde_json::Value) -> Option<String> {
    let text = data
        .get("choices")?
        .get(0)?
        .get("message")?
        .get("content")?
        .as_str()?
        .trim()
        .to_string();
    (!text.is_empty()).then_some(text)
}

/// `error.message` of an error reply, or the start of the body.
fn error_message(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            let e = v.get("error")?;
            e.get("message")
                .and_then(|m| m.as_str())
                .or_else(|| e.as_str())
                .map(String::from)
        })
        .unwrap_or_else(|| body.chars().take(300).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::serve_http;

    fn config(base_url: String) -> LlmConfig {
        LlmConfig {
            provider: "custom".into(),
            base_url,
            api_key: "sk-test".into(),
            model: "m-1".into(),
        }
    }

    #[test]
    fn talks_to_an_openai_compatible_api() {
        let (url, server) = serve_http(
            "200 OK",
            "application/json",
            r#"{"choices":[{"message":{"role":"assistant","content":"Xin chào"}}]}"#,
        );
        let reply = OpenAiChat::new(config(url))
            .chat("Translate", "Hello")
            .unwrap();
        assert_eq!(reply, "Xin chào");
        let req = server.join().unwrap();
        assert!(req.starts_with("POST /v1/chat/completions"));
        assert!(req.contains("Bearer sk-test"));
        assert!(req.contains(r#""model":"m-1""#));
    }

    #[test]
    fn sends_tools_and_returns_the_calls() {
        let (url, server) = serve_http(
            "200 OK",
            "application/json",
            r#"{"choices":[{"message":{"role":"assistant","content":null,"tool_calls":[{"id":"c1","type":"function","function":{"name":"wiki_search","arguments":"{\"query\":\"x\"}"}}]}}]}"#,
        );
        let msg = OpenAiChat::new(config(url))
            .chat_tools(
                &[serde_json::json!({ "role": "user", "content": "hi" })],
                &serde_json::json!([{ "type": "function", "function": { "name": "wiki_search" } }]),
            )
            .unwrap();
        assert_eq!(msg["tool_calls"][0]["function"]["name"], "wiki_search");
        let req = server.join().unwrap();
        assert!(req.contains(r#""tools":[{"#));
    }

    #[test]
    fn streams_the_reply() {
        let (url, server) = serve_http(
            "200 OK",
            "text/event-stream",
            "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"reasoning_content\":\"hmm\"}}]}\n\n: keep-alive\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"Xin \"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"chào\"}}]}\n\ndata: [DONE]\n\n",
        );
        let reply = OpenAiChat::new(config(url))
            .chat("Translate", "Hello")
            .unwrap();
        assert_eq!(reply, "Xin chào");
        let req = server.join().unwrap();
        assert!(req.contains(r#""stream":true"#));
    }

    #[test]
    fn an_error_in_the_stream_fails_the_reply() {
        let r = read_stream(std::io::Cursor::new(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Xin\"}}]}\n\ndata: {\"error\":{\"message\":\"upstream gone\"}}\n\n",
        ));
        match r {
            Err(AiError::Other(m)) => assert_eq!(m, "upstream gone"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_reply_cut_at_the_length_limit_is_told() {
        let (text, cut) = read_stream(std::io::Cursor::new(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Xin\"},\"finish_reason\":null}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n",
        ))
        .unwrap();
        assert_eq!((text.as_str(), cut), ("Xin", true));
        let (_, cut) = read_stream(std::io::Cursor::new(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Xin\"},\"finish_reason\":\"stop\"}]}\n\n",
        ))
        .unwrap();
        assert!(!cut);
    }

    #[test]
    fn timeouts_are_told_apart() {
        assert!(is_timeout(
            "http://localhost:11434/v1/chat/completions: Network Error: timed out reading response"
        ));
        assert!(!is_timeout(
            "Dns Failed: resolve dns name 'api.example.com:443'"
        ));
        assert_eq!(AiError::Timeout.to_string(), "llm-timeout");
    }

    #[test]
    fn reads_replies_and_errors() {
        let ok = serde_json::json!({ "choices": [{ "message": { "content": " Xin chào \n" } }] });
        assert_eq!(reply_text(&ok).as_deref(), Some("Xin chào"));
        assert_eq!(reply_text(&serde_json::json!({ "choices": [] })), None);
        assert_eq!(
            error_message(r#"{"error":{"message":"bad model"}}"#),
            "bad model"
        );
        assert_eq!(error_message("nope"), "nope");
    }
}
