//! Record, category, settings and import normalization models.

use crate::dates::parse_date;
use chrono::{Local, NaiveDate};
use serde_json::{Map, Value};
use std::fs;
use std::path::Path;

pub const APP_NAME: &str = "西部计划工作记录器";
pub const PRESET_COLORS: [&str; 7] = [
    "#087DFF", "#159576", "#E8A138", "#D54B58", "#8B68D9", "#197FA8", "#657080",
];
pub const DEFAULT_CATEGORIES: [(&str, &str); 7] = [
    ("合同", "#087DFF"),
    ("清欠", "#159576"),
    ("标书", "#E8A138"),
    ("日常", "#D54B58"),
    ("志愿者服务", "#8B68D9"),
    ("活动", "#197FA8"),
    ("其他", "#657080"),
];
pub const CATEGORY_KEYWORDS: [(&str, &[&str]); 5] = [
    ("标书", &["标书", "投标", "招标"]),
    ("清欠", &["清欠", "催款", "欠款", "案件", "受理费", "回款"]),
    ("志愿者服务", &["志愿者", "志愿"]),
    (
        "活动",
        &[
            "活动", "比赛", "大会", "宣讲", "培训", "党日", "元旦", "视频", "唱歌",
        ],
    ),
    (
        "合同",
        &[
            "合同",
            "协议",
            "会签",
            "用印",
            "盖章",
            "经办会",
            "议题",
            "条款",
        ],
    ),
];
pub const DEFAULT_PROMPT: &str = "请根据以上记录撰写{label}工作总结。要求：\n1. 使用第一人称，正式、平实的中文表述；\n2. 分为“一、总体情况”“二、主要工作与成效”“三、存在不足”“四、下一步打算”四个部分，每部分用自然段落表述；\n3. 不得编造记录中没有的数据或事项；\n4. 全文 800 至 1200 字，不使用 Markdown 标记。";

pub const DATA_FILE_NAME: &str = "西部计划工作记录.json";
pub const SETTINGS_FILE_NAME: &str = "西部计划工作记录器.settings.json";
pub const LOG_FILE_NAME: &str = "西部计划工作记录器.log";

/// Data-location helper: portable files live next to the executable. Tests and
/// development launches can override the location with WESTPLAN_DATA_DIR.
pub fn base_dir() -> std::path::PathBuf {
    if let Ok(value) = std::env::var("WESTPLAN_DATA_DIR") {
        if !value.trim().is_empty() {
            return std::path::PathBuf::from(value);
        }
    }
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    pub name: String,
    pub color: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Categories {
    pub items: Vec<Category>,
}

impl Default for Categories {
    fn default() -> Self {
        Self {
            items: DEFAULT_CATEGORIES
                .iter()
                .map(|(name, color)| Category {
                    name: (*name).to_string(),
                    color: (*color).to_string(),
                })
                .collect(),
        }
    }
}

impl Categories {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.items
            .iter()
            .find(|category| category.name == name)
            .map(|category| category.color.as_str())
    }

    pub fn contains(&self, name: &str) -> bool {
        self.items.iter().any(|category| category.name == name)
    }

    /// Insert or recolor an existing category while preserving order.
    pub fn insert(&mut self, name: &str, color: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let color = normalize_color(color);
        if let Some(category) = self.items.iter_mut().find(|item| item.name == name) {
            category.color = color;
        } else {
            self.items.push(Category {
                name: name.to_string(),
                color,
            });
        }
    }

    pub fn names(&self) -> Vec<String> {
        self.items.iter().map(|item| item.name.clone()).collect()
    }

    pub fn first_color(&self) -> &str {
        self.items
            .first()
            .map(|category| category.color.as_str())
            .unwrap_or(PRESET_COLORS[0])
    }

    /// Merge categories from an exported JSON payload. Existing names keep
    /// their configured color; only new names are added.
    pub fn merge_new(&mut self, other: &Categories) {
        for category in &other.items {
            if !self.contains(&category.name) {
                self.items.push(category.clone());
            }
        }
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        let mapping = value.as_object()?;
        let mut categories = Categories::default();
        for (name, color) in mapping {
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            categories.insert(name, &value_text(Some(color)));
        }
        Some(categories)
    }

    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        for category in &self.items {
            map.insert(category.name.clone(), Value::String(category.color.clone()));
        }
        Value::Object(map)
    }
}

pub fn normalize_color(value: &str) -> String {
    let text = value.trim();
    if text.len() == 7
        && text.starts_with('#')
        && text[1..].chars().all(|ch| ch.is_ascii_hexdigit())
    {
        text.to_ascii_uppercase()
    } else {
        PRESET_COLORS[0].to_string()
    }
}

pub fn text_color(hex_color: &str) -> &'static str {
    let parse = || -> Option<(f32, f32, f32)> {
        if hex_color.len() != 7 || !hex_color.starts_with('#') {
            return None;
        }
        let r = u8::from_str_radix(&hex_color[1..3], 16).ok()? as f32;
        let g = u8::from_str_radix(&hex_color[3..5], 16).ok()? as f32;
        let b = u8::from_str_radix(&hex_color[5..7], 16).ok()? as f32;
        Some((r, g, b))
    };
    match parse() {
        Some((r, g, b)) if 0.299 * r + 0.587 * g + 0.114 * b < 150.0 => "#FFFFFF",
        Some(_) => "#1A1A1A",
        None => "#FFFFFF",
    }
}

/// Guess a category from a project name when old records lack one.
pub fn infer_category(name: &str, categories: &Categories) -> String {
    for (category, keywords) in CATEGORY_KEYWORDS {
        if keywords.iter().any(|word| name.contains(word)) && categories.contains(category) {
            return category.to_string();
        }
    }
    if categories.contains("日常") {
        "日常".to_string()
    } else {
        categories
            .items
            .first()
            .map(|category| category.name.clone())
            .unwrap_or_else(|| "其他".to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Record {
    pub id: i64,
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub status: String,
    pub category: String,
    pub color: String,
    pub done: bool,
    pub done_at: String,
}

impl Record {
    pub fn duration_days(&self) -> i64 {
        (self.end - self.start).num_days() + 1
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewRecord {
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub status: String,
    pub category: String,
    pub color: String,
    pub done: bool,
    pub done_at: String,
}

impl NewRecord {
    pub fn with_id(self, id: i64) -> Record {
        Record {
            id,
            name: self.name,
            start: self.start,
            end: self.end,
            status: self.status,
            category: self.category,
            color: self.color,
            done: self.done,
            done_at: self.done_at,
        }
    }
}

/// Settings are stored in a format readable by both the Rust and Python apps.
#[derive(Clone)]
pub struct Settings {
    pub api_key: String,
    pub prompt: String,
    pub categories: Categories,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            prompt: DEFAULT_PROMPT.to_string(),
            categories: Categories::default(),
        }
    }
}

impl Settings {
    pub fn to_value(&self) -> Value {
        serde_json::json!({
            "api_key": self.api_key,
            "prompt": self.prompt,
            "categories": self.categories.to_value(),
        })
    }

    /// Settings-file key wins; DEEPSEEK_API_KEY is the documented fallback.
    pub fn resolve_api_key(&self) -> String {
        let trimmed = self.api_key.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
        std::env::var("DEEPSEEK_API_KEY")
            .unwrap_or_default()
            .trim()
            .to_string()
    }
}

pub fn load_settings(path: &Path) -> Settings {
    let mut settings = Settings::default();
    let Ok(text) = fs::read_to_string(path) else {
        return settings;
    };
    let Ok(raw) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return settings;
    };
    let Some(object) = raw.as_object() else {
        return settings;
    };
    settings.api_key = value_text(object.get("api_key"));
    let prompt = value_text(object.get("prompt"));
    if !prompt.is_empty() {
        settings.prompt = prompt;
    }
    if let Some(mapping) = object.get("categories").and_then(Value::as_object) {
        for (name, color) in mapping {
            let name = name.trim();
            if !name.is_empty() {
                settings.categories.insert(name, &value_text(Some(color)));
            }
        }
    }
    settings
}

pub fn save_settings(path: &Path, settings: &Settings) -> anyhow::Result<()> {
    let text = serde_json::to_string_pretty(&settings.to_value())?;
    atomic_write(path, text.as_bytes())
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(".tmp");
    let temporary = std::path::PathBuf::from(temporary);
    fs::write(&temporary, bytes)?;
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error.into());
    }
    Ok(())
}

/// Convert a JSON value to the string Python's `str(value)` would produce for
/// the simple scalar fields used by this app.
pub fn value_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(true)) => "True".to_string(),
        Some(Value::Bool(false)) => "False".to_string(),
        Some(Value::Number(number)) => number.to_string(),
        Some(other) => other.to_string(),
    }
}

fn value_bool(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64().map(|n| n != 0.0).unwrap_or(false),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
    }
}

fn value_date(value: Option<&Value>) -> Option<NaiveDate> {
    match value {
        Some(Value::String(text)) => parse_date(text),
        _ => None,
    }
}

fn first_nonempty<'a>(object: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a Value> {
    for key in keys {
        if let Some(value) = object.get(*key) {
            if !value_is_empty(value) {
                return Some(value);
            }
        }
    }
    None
}

fn value_is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.is_empty(),
        Value::Bool(flag) => !*flag,
        Value::Number(number) => number.as_f64().map(|n| n == 0.0).unwrap_or(false),
        _ => false,
    }
}

/// Load the main record file. Invalid entries are skipped just like the
/// original application did, so one damaged row cannot hide the rest.
pub fn load_records(path: &Path, categories: &Categories) -> Vec<Record> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(raw) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return Vec::new();
    };
    let Some(items) = raw.as_array() else {
        return Vec::new();
    };
    let mut records = Vec::new();
    for item in items {
        let Some(object) = item.as_object() else {
            continue;
        };
        let Some(id) = object
            .get("id")
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
        else {
            continue;
        };
        let Some(name_value) = object.get("name") else {
            continue;
        };
        let name = value_text(Some(name_value));
        let Some(start) = value_date(object.get("start")) else {
            continue;
        };
        let Some(end) = value_date(object.get("end")) else {
            continue;
        };
        let status = value_text(object.get("status"));
        let mut category = value_text(object.get("category")).trim().to_string();
        if !categories.contains(&category) {
            category = infer_category(&name, categories);
        }
        let color = categories
            .get(&category)
            .map(str::to_string)
            .unwrap_or_else(|| normalize_color(&value_text(object.get("color"))));
        let done_at = value_date(object.get("done_at"))
            .or_else(|| value_date(object.get("完成时间")))
            .map(|date| date.format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        let done = value_bool(object.get("done")) || status_implies_done(&status);
        records.push(Record {
            id,
            name,
            start,
            end,
            status,
            category,
            color,
            done,
            done_at,
        });
    }
    records
}

pub fn records_to_value(records: &[Record]) -> Value {
    Value::Array(
        records
            .iter()
            .map(|record| {
                serde_json::json!({
                    "id": record.id,
                    "name": record.name,
                    "start": record.start.format("%Y-%m-%d").to_string(),
                    "end": record.end.format("%Y-%m-%d").to_string(),
                    "status": record.status,
                    "category": record.category,
                    "color": record.color,
                    "done": record.done,
                    "done_at": record.done_at,
                })
            })
            .collect(),
    )
}

pub fn save_records(path: &Path, records: &[Record]) -> anyhow::Result<()> {
    let text = serde_json::to_string_pretty(&records_to_value(records))?;
    atomic_write(path, text.as_bytes())
}

#[derive(Debug)]
pub struct ImportPreview {
    pub records: Vec<NewRecord>,
    pub skipped: usize,
    /// The categories after merging any metadata from the imported file.
    pub categories: Categories,
}

pub fn status_implies_done(status: &str) -> bool {
    ["完成", "已办", "结束"]
        .iter()
        .any(|word| status.contains(word))
}

/// Shared normalization for JSON and Excel rows.
pub fn normalize_items(items: Vec<RawFields>, categories: &Categories) -> (Vec<NewRecord>, usize) {
    let mut records = Vec::new();
    let mut skipped = 0usize;
    for item in items {
        let name = item.name.unwrap_or_default().trim().to_string();
        let Some(start) = item.start else {
            skipped += 1;
            continue;
        };
        let Some(end) = item.end else {
            skipped += 1;
            continue;
        };
        if name.is_empty() || end < start {
            skipped += 1;
            continue;
        }
        let status = item.status.unwrap_or_default().trim().to_string();
        let mut category = item.category.unwrap_or_default().trim().to_string();
        if category.is_empty() {
            category = infer_category(&name, categories);
        }
        let color = if let Some(color) = categories.get(&category) {
            color.to_string()
        } else {
            normalize_color(&item.color.unwrap_or_default())
        };
        let done_at = item.done_at;
        let done_at = done_at
            .map(|date| date.format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        let done = item.done || item.done_at.is_some() || status_implies_done(&status);
        records.push(NewRecord {
            name,
            start,
            end,
            status,
            category,
            color,
            done,
            done_at,
        });
    }
    (records, skipped)
}

#[derive(Clone, Debug, Default)]
pub struct RawFields {
    pub name: Option<String>,
    pub start: Option<NaiveDate>,
    pub end: Option<NaiveDate>,
    pub status: Option<String>,
    pub category: Option<String>,
    pub color: Option<String>,
    pub done: bool,
    pub done_at: Option<NaiveDate>,
}

impl RawFields {
    pub fn from_json(object: &Map<String, Value>) -> Self {
        let name = first_nonempty(object, &["name", "项目名称"])
            .map(|value| value_text(Some(value)))
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty());
        let start = value_date(first_nonempty(object, &["start", "开始时间"]));
        let end = value_date(first_nonempty(object, &["end", "截止时间", "截至时间"]));
        let status =
            first_nonempty(object, &["status", "完成情况"]).map(|value| value_text(Some(value)));
        let category = first_nonempty(object, &["category", "工作分类", "分类"])
            .map(|value| value_text(Some(value)));
        let color = first_nonempty(object, &["color", "颜色"]).map(|value| value_text(Some(value)));
        let done_at = value_date(first_nonempty(object, &["done_at", "完成时间"]));
        let done = value_bool(object.get("done"));
        Self {
            name,
            start,
            end,
            status,
            category,
            color,
            done,
            done_at,
        }
    }
}

/// Export payload: `{app, version, exported_at, categories, records}`.
pub fn export_records_json(
    path: &Path,
    records: &[Record],
    categories: &Categories,
) -> anyhow::Result<()> {
    let payload = serde_json::json!({
        "app": APP_NAME,
        "version": 2,
        "exported_at": Local::now().naive_local().format("%Y-%m-%dT%H:%M:%S").to_string(),
        "categories": categories.to_value(),
        "records": records_to_value(records),
    });
    let text = serde_json::to_string_pretty(&payload)?;
    atomic_write(path, text.as_bytes())
}

/// Parse an exported JSON file (or a legacy plain record array).
pub fn import_json(path: &Path, categories: &Categories) -> anyhow::Result<ImportPreview> {
    let text = fs::read_to_string(path)?;
    let raw: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    let mut merged = categories.clone();
    let items = if let Some(object) = raw.as_object() {
        if let Some(mapping) = object.get("categories").and_then(Value::as_object) {
            for (name, color) in mapping {
                let name = name.trim();
                if !name.is_empty() && !merged.contains(name) {
                    merged.insert(name, &value_text(Some(color)));
                }
            }
        }
        object.get("records")
    } else {
        Some(&raw)
    };
    let Some(items) = items.and_then(Value::as_array) else {
        anyhow::bail!("JSON 结构不正确：应为记录数组，或包含 records 数组的对象。");
    };
    let mut fields = Vec::with_capacity(items.len());
    let mut invalid = 0usize;
    for item in items {
        if let Some(object) = item.as_object() {
            fields.push(RawFields::from_json(object));
        } else {
            invalid += 1;
        }
    }
    let (records, skipped) = normalize_items(fields, &merged);
    Ok(ImportPreview {
        records,
        skipped: skipped + invalid,
        categories: merged,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::parse_date;
    use serde_json::json;

    fn d(value: &str) -> NaiveDate {
        parse_date(value).unwrap()
    }

    #[test]
    fn colors_are_normalized_like_the_python_app() {
        assert_eq!(normalize_color("#a1b2c3"), "#A1B2C3");
        assert_eq!(normalize_color("red"), PRESET_COLORS[0]);
        assert_eq!(text_color("#000000"), "#FFFFFF");
        assert_eq!(text_color("#E8A138"), "#1A1A1A");
    }

    #[test]
    fn category_inference_uses_ordered_keywords() {
        let categories = Categories::default();
        assert_eq!(infer_category("志愿者服务活动", &categories), "志愿者服务");
        assert_eq!(infer_category("合同条款会签", &categories), "合同");
        assert_eq!(infer_category("随手整理资料", &categories), "日常");
        let mut only_other = Categories {
            items: vec![Category {
                name: "其他".to_string(),
                color: "#657080".to_string(),
            }],
        };
        assert_eq!(infer_category("投标", &only_other), "其他");
        only_other.insert("标书", "#E8A138");
        assert_eq!(infer_category("投标", &only_other), "标书");
    }

    #[test]
    fn settings_load_merges_categories_and_falls_back_to_default_prompt() {
        let dir = std::env::temp_dir().join(format!("westplan-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("settings.json");
        fs::write(
            &path,
            r##"{"api_key":"test-key","prompt":"","categories":{"合同":"#112233","自定义":" #aabbcc "}}"##,
        )
        .unwrap();
        let settings = load_settings(&path);
        assert_eq!(settings.api_key, "test-key");
        assert_eq!(settings.prompt, DEFAULT_PROMPT);
        assert_eq!(settings.categories.get("合同"), Some("#112233"));
        assert_eq!(settings.categories.get("自定义"), Some("#AABBCC"));
        assert_eq!(settings.categories.get("清欠"), Some("#159576"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn import_payload_merges_new_categories_and_skips_invalid_rows() {
        let dir = std::env::temp_dir().join(format!("westplan-import-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("input.json");
        fs::write(
            &path,
            serde_json::to_string(&json!({
                "categories": {"新分类": "#123456", "合同": "#FFFFFF"},
                "records": [
                    {"name": "测试项目", "start": "2026-08-01", "end": "2026-08-03", "status": "完成", "category": "新分类"},
                    {"name": "旧格式", "start": "2026/8/2", "截至时间": "2026-08-04", "完成情况": "待处理", "分类": "合同"},
                    {"name": "", "start": "2026-08-01", "end": "2026-08-02"},
                    {"name": "倒日期", "start": "2026-08-05", "end": "2026-08-02"},
                    "bad-row"
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let base = Categories::default();
        let preview = import_json(&path, &base).unwrap();
        assert_eq!(preview.skipped, 3);
        assert_eq!(preview.records.len(), 2);
        assert_eq!(preview.records[0].category, "新分类");
        assert_eq!(preview.records[0].color, "#123456");
        assert!(preview.records[0].done);
        assert_eq!(preview.records[1].category, "合同");
        // = Import keeps the existing category colour.
        assert_eq!(preview.records[1].color, "#087DFF");
        assert_eq!(preview.categories.get("合同"), Some("#087DFF"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn main_file_loads_legacy_and_infers_missing_fields() {
        let dir = std::env::temp_dir().join(format!("westplan-load-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("records.json");
        fs::write(&path, r##"[
          {"id": 7, "name": "服务志愿者活动", "start": "2026-08-01", "end": "2026-08-02", "status": "已办", "done_at": "2026-08-02"},
          {"id": 8, "name": "坏记录", "start": "bad", "end": "2026-08-02"},
          {"id": 9, "name": "合同会签", "start": "2026-08-02", "end": "2026-08-05", "status": "进行中", "category": "合同", "color": "#000000", "done": false, "done_at": ""}
        ]"##).unwrap();
        let records = load_records(&path, &Categories::default());
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].category, "志愿者服务");
        assert_eq!(records[0].color, "#8B68D9");
        assert!(records[0].done);
        assert_eq!(records[0].done_at, "2026-08-02");
        assert_eq!(records[1].color, "#087DFF");
        assert!(!records[1].done);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn export_roundtrip_preserves_records() {
        let dir = std::env::temp_dir().join(format!("westplan-export-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let records = vec![Record {
            id: 1,
            name: "测试".to_string(),
            start: d("2026-08-01"),
            end: d("2026-08-02"),
            status: "完成".to_string(),
            category: "合同".to_string(),
            color: "#087DFF".to_string(),
            done: true,
            done_at: "2026-08-02".to_string(),
        }];
        let categories = Categories::default();
        let path = dir.join("export.json");
        export_records_json(&path, &records, &categories).unwrap();
        let raw: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["version"], 2);
        assert_eq!(raw["app"], APP_NAME);
        assert_eq!(raw["records"][0]["start"], "2026-08-01");
        let preview = import_json(&path, &categories).unwrap();
        assert_eq!(preview.records.len(), 1);
        assert_eq!(
            preview.records[0],
            NewRecord {
                name: "测试".to_string(),
                start: d("2026-08-01"),
                end: d("2026-08-02"),
                status: "完成".to_string(),
                category: "合同".to_string(),
                color: "#087DFF".to_string(),
                done: true,
                done_at: "2026-08-02".to_string(),
            }
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_serialization_contains_expected_keys() {
        use std::collections::BTreeMap;
        let settings = Settings::default();
        let value = settings.to_value();
        assert!(value.get("api_key").is_some());
        assert!(value.get("prompt").is_some());
        assert!(value["categories"].get("合同").is_some());
        let map: BTreeMap<String, Value> = serde_json::from_value(value).unwrap();
        assert_eq!(map.len(), 3);
    }
}
