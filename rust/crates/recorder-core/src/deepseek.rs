//! DeepSeek chat completion request construction and HTTP call.

use crate::model::{Record, Settings, DEFAULT_PROMPT};
use anyhow::{anyhow, bail, Context};
use chrono::NaiveDate;
use serde_json::{json, Value};
use std::time::Duration;

pub const DEEPSEEK_URL: &str = "https://api.deepseek.com/chat/completions";
pub const SYSTEM_PROMPT: &str =
    "你是西部计划志愿者工作记录助手，擅长撰写规范、朴实的中文工作总结。";

pub fn render_prompt(
    template: &str,
    label: &str,
    start: NaiveDate,
    end: NaiveDate,
    count: usize,
) -> String {
    template
        .replace("{label}", label)
        .replace("{start}", &start.format("%Y-%m-%d").to_string())
        .replace("{end}", &end.format("%Y-%m-%d").to_string())
        .replace("{count}", &count.to_string())
}

/// Build the user message: record list first, settings instruction afterwards.
pub fn build_user_message(
    settings: &Settings,
    label: &str,
    start: NaiveDate,
    end: NaiveDate,
    records: &[Record],
) -> String {
    let mut lines = vec![
        format!("统计周期：{} 至 {}", start, end),
        "项目记录：".to_string(),
    ];
    for (index, record) in records.iter().enumerate() {
        let status = if record.status.is_empty() {
            "（未填写）"
        } else {
            &record.status
        };
        lines.push(format!(
            "{}. 工作分类：{}；项目名称：{}；开始时间：{}；截至时间：{}；完成情况：{}",
            index + 1,
            record.category,
            record.name,
            record.start,
            record.end,
            status
        ));
    }
    let template = if settings.prompt.is_empty() {
        DEFAULT_PROMPT
    } else {
        &settings.prompt
    };
    let instruction = render_prompt(template, label, start, end, records.len());
    format!("{}\n\n{}", lines.join("\n"), instruction)
}

/// The exact JSON request body sent to DeepSeek.
pub fn build_request_body(
    settings: &Settings,
    label: &str,
    start: NaiveDate,
    end: NaiveDate,
    records: &[Record],
) -> Value {
    json!({
        "model": "deepseek-chat",
        "messages": [
            {"role": "system", "content": SYSTEM_PROMPT},
            {"role": "user", "content": build_user_message(settings, label, start, end, records)},
        ],
        "temperature": 0.7,
        "max_tokens": 2400,
        "stream": false,
    })
}

pub fn parse_response(value: &Value) -> anyhow::Result<String> {
    let content = value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("DeepSeek 返回格式不正确（缺少 choices[0].message.content）"))?
        .trim();
    if content.is_empty() {
        bail!("DeepSeek 返回了空内容");
    }
    Ok(content.to_string())
}

fn truncate(text: &str, limit: usize) -> String {
    let mut result: String = text.chars().take(limit).collect();
    if text.chars().count() > limit {
        result.push('…');
    }
    result
}

/// Synthesize a summary through DeepSeek. This call blocks up to three minutes
/// and is intended to be invoked from a background thread in the desktop app.
pub fn ask_deepseek(
    api_key: &str,
    settings: &Settings,
    label: &str,
    start: NaiveDate,
    end: NaiveDate,
    records: &[Record],
) -> anyhow::Result<String> {
    let api_key = api_key.trim();
    if api_key.is_empty() {
        bail!("未配置 DeepSeek API Key");
    }
    let body = build_request_body(settings, label, start, end, records);
    let body_text = serde_json::to_string(&body)?;
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout(Duration::from_secs(180))
        .build();
    let response = agent
        .post(DEEPSEEK_URL)
        .set("Authorization", &format!("Bearer {api_key}"))
        .set("Content-Type", "application/json")
        .send_string(&body_text);
    let response = match response {
        Ok(response) => response,
        Err(ureq::Error::Status(code, response)) => {
            let detail = response.into_string().unwrap_or_default();
            bail!(
                "DeepSeek 请求失败（HTTP {}）：{}",
                code,
                truncate(detail.trim(), 500)
            );
        }
        Err(error) => return Err(error).context("无法连接 DeepSeek API"),
    };
    let text = response.into_string().context("读取 DeepSeek 响应失败")?;
    let value: Value = serde_json::from_str(&text).context("DeepSeek 返回的不是有效 JSON")?;
    parse_response(&value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::parse_date;
    use crate::model::{Categories, Settings};

    fn sample_record() -> Record {
        Record {
            id: 1,
            name: "测试项目".to_string(),
            start: parse_date("2026-08-01").unwrap(),
            end: parse_date("2026-08-03").unwrap(),
            status: String::new(),
            category: "合同".to_string(),
            color: "#087DFF".to_string(),
            done: false,
            done_at: String::new(),
        }
    }

    #[test]
    fn placeholders_and_record_list_are_rendered() {
        let settings = Settings {
            api_key: "unused".to_string(),
            prompt: "{label}|{start}|{end}|{count}".to_string(),
            categories: Categories::default(),
        };
        let message = build_user_message(
            &settings,
            "本年度第2季度",
            parse_date("2026-11-01").unwrap(),
            parse_date("2027-01-31").unwrap(),
            &[sample_record()],
        );
        assert!(message
            .starts_with("统计周期：2026-11-01 至 2027-01-31\n项目记录：\n1. 工作分类：合同"));
        assert!(message.ends_with("本年度第2季度|2026-11-01|2027-01-31|1"));
        assert!(message.contains("完成情况：（未填写）"));
    }

    #[test]
    fn request_body_matches_the_expected_api_contract() {
        let settings = Settings {
            api_key: "unused".to_string(),
            prompt: "测试提示词 {count}".to_string(),
            categories: Categories::default(),
        };
        let record = sample_record();
        let body = build_request_body(
            &settings,
            "本周",
            record.start,
            record.end,
            std::slice::from_ref(&record),
        );
        assert_eq!(body["model"], "deepseek-chat");
        assert_eq!(body["temperature"], 0.7);
        assert_eq!(body["max_tokens"], 2400);
        assert_eq!(body["stream"], false);
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["role"], "user");
        assert!(body["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains("测试提示词 1"));
    }

    #[test]
    fn response_parser_extracts_content_and_rejects_empty_payloads() {
        let good = json!({"choices": [{"message": {"content": " 正文内容 "}}]});
        assert_eq!(parse_response(&good).unwrap(), "正文内容");
        assert!(parse_response(&json!({"choices": []})).is_err());
        assert!(parse_response(&json!({"choices": [{"message": {"content": "  "}}]})).is_err());
    }
}
