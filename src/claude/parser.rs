use serde_json::Value;

use crate::agent::types::TokenUsage;

/// High-level parsed output from `claude --output-format stream-json --verbose`
#[derive(Debug, Clone)]
pub enum OutputChunk {
    Text(String),
    ToolCall { name: String, input: Value },
    ToolResult { name: String },
    Usage(TokenUsage),
    Done,
    Error(String),
}

pub struct StreamParser;

impl StreamParser {
    pub fn new() -> Self {
        Self
    }

    /// Feed a raw line from claude stdout. Returns parsed chunks.
    ///
    /// Claude Code CLI stream-json format (different from Anthropic API):
    ///   {"type":"system","subtype":"init",...}
    ///   {"type":"assistant","message":{"content":[{"type":"text","text":"..."}],"usage":{...}},...}
    ///   {"type":"tool","name":"...","input":{...},...}
    ///   {"type":"result","subtype":"success","total_cost_usd":...,"usage":{...},...}
    pub fn feed_line(&mut self, line: &str) -> Vec<OutputChunk> {
        let line = line.trim();
        if line.is_empty() {
            return vec![];
        }

        let Ok(val) = serde_json::from_str::<Value>(line) else {
            // Plain text (shouldn't happen in stream-json mode)
            return vec![OutputChunk::Text(format!("{}\n", line))];
        };

        let event_type = val.get("type").and_then(|t| t.as_str()).unwrap_or("");

        match event_type {
            "assistant" => self.parse_assistant(&val),
            "result" => self.parse_result(&val),
            // "system", "user", "rate_limit_event" → ignore
            _ => vec![],
        }
    }

    fn parse_assistant(&self, val: &Value) -> Vec<OutputChunk> {
        let mut chunks = Vec::new();

        let content = val
            .pointer("/message/content")
            .and_then(|c| c.as_array());

        if let Some(blocks) = content {
            for block in blocks {
                match block.get("type").and_then(|t| t.as_str()) {
                    Some("text") => {
                        if let Some(text) = block.get("text").and_then(|t| t.as_str()) {
                            if !text.is_empty() {
                                chunks.push(OutputChunk::Text(text.to_string()));
                            }
                        }
                    }
                    Some("tool_use") => {
                        let name = block
                            .get("name")
                            .and_then(|n| n.as_str())
                            .unwrap_or("unknown")
                            .to_string();
                        let input = block.get("input").cloned().unwrap_or(Value::Null);
                        chunks.push(OutputChunk::ToolCall { name, input });
                    }
                    _ => {}
                }
            }
        }

        // Usage is on the message, not on the event root
        if let Some(usage) = val.pointer("/message/usage") {
            if let Some(u) = parse_usage(usage) {
                chunks.push(OutputChunk::Usage(u));
            }
        }

        chunks
    }

    fn parse_result(&self, val: &Value) -> Vec<OutputChunk> {
        let mut chunks = Vec::new();

        // Final usage summary (more accurate than per-message usage)
        if let Some(usage) = val.get("usage") {
            if let Some(u) = parse_usage(usage) {
                chunks.push(OutputChunk::Usage(u));
            }
        }

        let subtype = val.get("subtype").and_then(|s| s.as_str()).unwrap_or("");
        if subtype == "error" {
            if let Some(err) = val.get("result").and_then(|r| r.as_str()) {
                chunks.push(OutputChunk::Error(err.to_string()));
            }
        }

        chunks.push(OutputChunk::Done);
        chunks
    }
}

pub(crate) fn parse_usage_pub(u: &Value) -> Option<TokenUsage> {
    parse_usage(u)
}

fn parse_usage(u: &Value) -> Option<TokenUsage> {
    let input = u.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
    let output = u.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
    let cache_write = u
        .get("cache_creation_input_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let cache_read = u
        .get("cache_read_input_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    if input == 0 && output == 0 && cache_write == 0 && cache_read == 0 {
        return None;
    }

    Some(TokenUsage {
        input_tokens: input,
        output_tokens: output,
        cache_write_tokens: cache_write,
        cache_read_tokens: cache_read,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::types::TokenUsage;

    #[test]
    fn parse_assistant_text() {
        let mut parser = StreamParser::new();
        let line = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Hello"}],"usage":{"input_tokens":0,"output_tokens":0,"cache_creation_input_tokens":0,"cache_read_input_tokens":0}}}"#;
        let chunks = parser.feed_line(line);
        let has_text = chunks.iter().any(|c| matches!(c, OutputChunk::Text(t) if t == "Hello"));
        assert!(has_text, "should parse text content from assistant message");
    }

    #[test]
    fn parse_result_done() {
        let mut parser = StreamParser::new();
        let line = r#"{"type":"result","subtype":"success","usage":{"input_tokens":10,"output_tokens":5,"cache_creation_input_tokens":0,"cache_read_input_tokens":0}}"#;
        let chunks = parser.feed_line(line);
        let has_done = chunks.iter().any(|c| matches!(c, OutputChunk::Done));
        assert!(has_done, "result event should emit a Done chunk");
    }

    #[test]
    fn parse_result_usage() {
        let mut parser = StreamParser::new();
        let line = r#"{"type":"result","subtype":"success","usage":{"input_tokens":10,"output_tokens":5,"cache_creation_input_tokens":0,"cache_read_input_tokens":0}}"#;
        let chunks = parser.feed_line(line);
        let has_usage = chunks.iter().any(|c| {
            if let OutputChunk::Usage(u) = c {
                u.output_tokens == 5
            } else {
                false
            }
        });
        assert!(has_usage, "result event should emit a Usage chunk with output_tokens == 5");
    }

    #[test]
    fn parse_unknown_type() {
        let mut parser = StreamParser::new();
        let line = r#"{"type":"system","subtype":"init"}"#;
        let chunks = parser.feed_line(line);
        assert!(chunks.is_empty(), "unknown event types should produce no chunks");
    }

    #[test]
    fn parse_empty_line() {
        let mut parser = StreamParser::new();
        let chunks = parser.feed_line("");
        assert!(chunks.is_empty(), "empty line should produce no chunks");
    }

    #[test]
    fn cost_calculation() {
        let usage = TokenUsage {
            input_tokens: 1000,
            output_tokens: 500,
            cache_write_tokens: 10000,
            cache_read_tokens: 0,
        };
        let cost = usage.estimated_cost_usd();
        assert!(cost > 0.0, "estimated cost should be positive for non-zero token counts");
    }
}
