//! Main desktop application: record editor, gantt chart, imports/exports.

use crate::gantt::{GanttAction, GanttView};
use crate::theme::{self, ButtonKind};
use chrono::{Datelike, Local, NaiveDate};
use eframe::egui::{
    self, Align, Align2, Color32, Id, Label, Layout, Margin, Order, RichText, Rounding, ScrollArea,
    Sense, Stroke, TextEdit, Ui, Vec2,
};
use recorder_core::{
    self as core, add_months, current_quarter_option_index, export_records_json, import_json,
    import_xlsx, infer_category, load_records, load_settings, normalize_color, parse_date,
    quarter_bounds, quarter_options, save_records, save_settings, week_bounds, work_year_bounds,
    write_records_xlsx, write_summary_docx, write_summary_xlsx, Categories, ImportPreview,
    NewRecord, QuarterOption, Record, Settings, DATA_FILE_NAME, DEFAULT_PROMPT, LOG_FILE_NAME,
    PRESET_COLORS, SETTINGS_FILE_NAME,
};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterKind {
    Week,
    Month,
    Quarter,
    All,
}

impl FilterKind {
    fn label(self) -> &'static str {
        match self {
            FilterKind::Week => "本周",
            FilterKind::Month => "本月",
            FilterKind::Quarter => "本季度",
            FilterKind::All => "全部",
        }
    }

    fn bounds(self, today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
        match self {
            FilterKind::Week => Some(week_bounds(today)),
            FilterKind::Month => {
                let start = today.with_day(1).expect("valid first day");
                Some((start, add_months(start, 1) - chrono::Duration::days(1)))
            }
            FilterKind::Quarter => {
                let (start, end, _) = quarter_bounds(today);
                Some((start, end))
            }
            FilterKind::All => None,
        }
    }
}

#[derive(Clone, Copy)]
enum ToastKind {
    Success,
    Info,
    Warning,
    Error,
}

struct Toast {
    message: String,
    kind: ToastKind,
    created: Instant,
    duration: Duration,
}

impl Toast {
    fn new(message: impl Into<String>, kind: ToastKind) -> Self {
        let duration = match kind {
            ToastKind::Success => Duration::from_millis(3600),
            ToastKind::Info => Duration::from_millis(4200),
            ToastKind::Warning => Duration::from_millis(4200),
            ToastKind::Error => Duration::from_millis(5200),
        };
        Self {
            message: message.into(),
            kind,
            created: Instant::now(),
            duration,
        }
    }
}

struct FormState {
    name: String,
    start_text: String,
    end_text: String,
    status: String,
    category: String,
}

impl FormState {
    fn new(today: NaiveDate, category: String) -> Self {
        let iso = today.format("%Y-%m-%d").to_string();
        Self {
            name: String::new(),
            start_text: iso.clone(),
            end_text: iso,
            status: String::new(),
            category,
        }
    }
}

enum Modal {
    Settings {
        api_key: String,
        prompt: String,
        show_key: bool,
    },
    NewCategory {
        name: String,
        color: String,
    },
    ImportMode {
        preview: ImportPreview,
        source: String,
    },
    ConfirmReplace {
        preview: ImportPreview,
        source: String,
    },
    ConfirmDelete {
        id: i64,
        name: String,
    },
    ExportFormat {
        label: String,
        start: NaiveDate,
        end: NaiveDate,
        records: Vec<Record>,
    },
    ApiKey {
        key: String,
        show_key: bool,
        label: String,
        start: NaiveDate,
        end: NaiveDate,
        records: Vec<Record>,
    },
    Progress,
    Message {
        title: String,
        message: String,
    },
}

type TaskResult = Result<PathBuf, String>;

#[cfg(debug_assertions)]
struct DebugShot {
    path: Option<PathBuf>,
    frame: u32,
    requested: bool,
}

pub struct RecorderApp {
    base_dir: PathBuf,
    data_path: PathBuf,
    settings_path: PathBuf,
    settings: Settings,
    records: Vec<Record>,
    selected_id: Option<i64>,
    editing_id: Option<i64>,
    form: FormState,
    filter: FilterKind,
    gantt: GanttView,
    quarter_options: Vec<QuarterOption>,
    quarter_index: usize,
    modal: Option<Modal>,
    toast: Option<Toast>,
    pending_task: Option<Receiver<TaskResult>>,
    task_label: String,
    progress_visible: bool,
    #[cfg(debug_assertions)]
    debug_shot: DebugShot,
}

impl RecorderApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::setup(&cc.egui_ctx);
        let base_dir = core::base_dir();
        let settings_path = base_dir.join(SETTINGS_FILE_NAME);
        let data_path = base_dir.join(DATA_FILE_NAME);
        let settings = load_settings(&settings_path);
        let records = load_records(&data_path, &settings.categories);
        let today = Local::now().date_naive();
        let options = quarter_options(today);
        let quarter_index = current_quarter_option_index(today);
        let default_category = if settings.categories.contains("其他") {
            "其他".to_string()
        } else {
            settings
                .categories
                .items
                .first()
                .map(|category| category.name.clone())
                .unwrap_or_else(|| "其他".to_string())
        };
        #[cfg_attr(not(debug_assertions), allow(unused_mut))]
        let mut app = Self {
            base_dir,
            data_path,
            settings_path,
            form: FormState::new(today, default_category),
            settings,
            records,
            selected_id: None,
            editing_id: None,
            filter: FilterKind::All,
            gantt: GanttView::default(),
            quarter_options: options,
            quarter_index,
            modal: None,
            toast: None,
            pending_task: None,
            task_label: String::new(),
            progress_visible: false,
            #[cfg(debug_assertions)]
            debug_shot: DebugShot {
                path: std::env::var_os("WESTPLAN_DEBUG_SHOT").map(PathBuf::from),
                frame: 0,
                requested: false,
            },
        };
        #[cfg(debug_assertions)]
        if app.debug_shot.path.is_some() && std::env::var_os("WESTPLAN_DEBUG_SELECT").is_some() {
            let today = Local::now().date_naive();
            if let Some(record) = app
                .records
                .iter()
                .find(|record| record.start <= today && record.end >= today)
                .or_else(|| app.records.first())
                .cloned()
            {
                app.selected_id = Some(record.id);
            }
        }
        #[cfg(debug_assertions)]
        if let Ok(kind) = std::env::var("WESTPLAN_DEBUG_MODAL") {
            match kind.as_str() {
                "settings" => app.open_settings(),
                "category" => {
                    app.modal = Some(Modal::NewCategory {
                        name: "培训学习".to_string(),
                        color: "#2563EB".to_string(),
                    });
                }
                "import" => {
                    let records: Vec<NewRecord> = app
                        .records
                        .iter()
                        .take(3)
                        .map(|record| NewRecord {
                            name: record.name.clone(),
                            start: record.start,
                            end: record.end,
                            status: record.status.clone(),
                            category: record.category.clone(),
                            color: record.color.clone(),
                            done: record.done,
                            done_at: record.done_at.clone(),
                        })
                        .collect();
                    app.modal = Some(Modal::ImportMode {
                        preview: ImportPreview {
                            records,
                            skipped: 2,
                            categories: app.settings.categories.clone(),
                        },
                        source: "西部计划工作记录-导入示例.json".to_string(),
                    });
                }
                "export" => {
                    let today = Local::now().date_naive();
                    let (start, end) = week_bounds(today);
                    let mut records: Vec<Record> = app
                        .records
                        .iter()
                        .filter(|record| record.start <= end && record.end >= start)
                        .cloned()
                        .collect();
                    if records.is_empty() {
                        records = app.records.iter().take(3).cloned().collect();
                    }
                    app.modal = Some(Modal::ExportFormat {
                        label: "本周".to_string(),
                        start,
                        end,
                        records,
                    });
                }
                _ => {}
            }
        }
        #[cfg(debug_assertions)]
        if let Ok(filter) = std::env::var("WESTPLAN_DEBUG_FILTER") {
            app.filter = match filter.as_str() {
                "week" => FilterKind::Week,
                "month" => FilterKind::Month,
                "quarter" => FilterKind::Quarter,
                _ => FilterKind::All,
            };
        }
        app
    }

    fn notify(&mut self, message: impl Into<String>, kind: ToastKind) {
        self.toast = Some(Toast::new(message, kind));
    }

    fn error_modal(&mut self, title: impl Into<String>, message: impl Into<String>) {
        self.modal = Some(Modal::Message {
            title: title.into(),
            message: message.into(),
        });
    }

    fn category_of(&self, record: &Record) -> String {
        if self.settings.categories.contains(&record.category) {
            record.category.clone()
        } else {
            infer_category(&record.name, &self.settings.categories)
        }
    }

    fn selected_record(&self) -> Option<&Record> {
        self.selected_id
            .and_then(|id| self.records.iter().find(|record| record.id == id))
    }

    fn filter_bounds(&self) -> Option<(NaiveDate, NaiveDate)> {
        self.filter.bounds(Local::now().date_naive())
    }

    fn visible_sorted_records(&self, bounds: Option<(NaiveDate, NaiveDate)>) -> Vec<Record> {
        let mut visible: Vec<Record> = self
            .records
            .iter()
            .filter(|record| match bounds {
                Some((low, high)) => record.start <= high && record.end >= low,
                None => true,
            })
            .cloned()
            .collect();
        visible.sort_by(|left, right| {
            left.start
                .cmp(&right.start)
                .then(left.end.cmp(&right.end))
                .then_with(|| left.name.cmp(&right.name))
        });
        visible
    }

    fn persist_records(&self) -> Result<(), String> {
        save_records(&self.data_path, &self.records).map_err(|error| format!("{error:#}"))
    }

    fn persist_settings(&self) -> Result<(), String> {
        save_settings(&self.settings_path, &self.settings).map_err(|error| format!("{error:#}"))
    }

    fn save_records_or_modal(&mut self) -> bool {
        match self.persist_records() {
            Ok(()) => true,
            Err(error) => {
                self.error_modal("保存记录失败", error);
                false
            }
        }
    }

    fn form_values(&mut self) -> Option<NewRecord> {
        let name = self.form.name.trim().to_string();
        if name.is_empty() {
            self.notify("请填写项目名称", ToastKind::Warning);
            return None;
        }
        let Some(start) = parse_date(&self.form.start_text) else {
            self.notify("日期格式不正确，请使用 YYYY-MM-DD 格式", ToastKind::Warning);
            return None;
        };
        let Some(end) = parse_date(&self.form.end_text) else {
            self.notify("日期格式不正确，请使用 YYYY-MM-DD 格式", ToastKind::Warning);
            return None;
        };
        if end < start {
            self.notify("截至时间不能早于开始时间", ToastKind::Warning);
            return None;
        }
        let mut category = self.form.category.trim().to_string();
        if !self.settings.categories.contains(&category) {
            category = infer_category(&name, &self.settings.categories);
        }
        let color = self
            .settings
            .categories
            .get(&category)
            .unwrap_or(PRESET_COLORS[0])
            .to_string();
        Some(NewRecord {
            name,
            start,
            end,
            status: self.form.status.trim().to_string(),
            category,
            color,
            done: false,
            done_at: String::new(),
        })
    }

    fn clear_form_content(&mut self) {
        self.form.name.clear();
        self.form.status.clear();
    }

    fn exit_edit(&mut self) {
        self.editing_id = None;
        self.clear_form_content();
    }

    fn add_record(&mut self) {
        let Some(values) = self.form_values() else {
            return;
        };
        let id = self
            .records
            .iter()
            .map(|record| record.id)
            .max()
            .unwrap_or(0)
            + 1;
        let record = values.with_id(id);
        self.records.push(record.clone());
        let _ = self.save_records_or_modal();
        self.clear_form_content();
        if let Some((low, high)) = self.filter_bounds() {
            if record.end < low || record.start > high {
                self.filter = FilterKind::All;
            }
        }
        self.selected_id = Some(id);
        self.notify(format!("已添加：{}", record.name), ToastKind::Success);
    }

    fn edit_selected(&mut self) {
        if self.editing_id.is_some() {
            self.save_edit();
            return;
        }
        let Some(record) = self.selected_record().cloned() else {
            self.notify("请先在右侧甘特图中点击选中一条记录", ToastKind::Warning);
            return;
        };
        let category = self.category_of(&record);
        self.editing_id = Some(record.id);
        self.form.name = record.name.clone();
        self.form.start_text = record.start.format("%Y-%m-%d").to_string();
        self.form.end_text = record.end.format("%Y-%m-%d").to_string();
        self.form.status = record.status.clone();
        self.form.category = category;
        self.notify(
            format!("已载入“{}”，修改后点击“保存修改”", record.name),
            ToastKind::Info,
        );
    }

    fn save_edit(&mut self) {
        let Some(selected) = self.selected_id else {
            self.exit_edit();
            return;
        };
        if self.editing_id != Some(selected) {
            self.exit_edit();
            return;
        }
        let Some(values) = self.form_values() else {
            return;
        };
        if let Some(record) = self.records.iter_mut().find(|record| record.id == selected) {
            record.name = values.name.clone();
            record.start = values.start;
            record.end = values.end;
            record.status = values.status.clone();
            record.category = values.category.clone();
            record.color = values.color.clone();
        }
        let _ = self.save_records_or_modal();
        let record = self
            .records
            .iter()
            .find(|record| record.id == selected)
            .cloned();
        self.exit_edit();
        if let Some(record) = record {
            if let Some((low, high)) = self.filter_bounds() {
                if record.end < low || record.start > high {
                    self.filter = FilterKind::All;
                }
            }
            self.selected_id = Some(selected);
            self.notify("已保存修改", ToastKind::Success);
        }
    }

    fn cancel_edit(&mut self) {
        if self.editing_id.is_some() {
            self.exit_edit();
        }
    }

    fn request_delete(&mut self) {
        let Some(record) = self.selected_record().cloned() else {
            self.notify("请先在右侧甘特图中点击选中一条记录", ToastKind::Warning);
            return;
        };
        self.modal = Some(Modal::ConfirmDelete {
            id: record.id,
            name: record.name,
        });
    }

    fn confirm_delete(&mut self, id: i64) {
        self.records.retain(|record| record.id != id);
        if self.editing_id.is_some() {
            self.exit_edit();
        }
        self.selected_id = None;
        let _ = self.save_records_or_modal();
        self.notify("已删除", ToastKind::Success);
    }

    fn request_done(&mut self) {
        let Some(id) = self.selected_id else {
            self.notify("请先在右侧甘特图中点击选中一条记录", ToastKind::Warning);
            return;
        };
        let Some(record) = self.records.iter_mut().find(|record| record.id == id) else {
            return;
        };
        let today = Local::now().date_naive();
        record.done = true;
        record.done_at = today.format("%Y-%m-%d").to_string();
        let moved = today > record.end;
        if moved {
            record.end = today;
        }
        let name = record.name.clone();
        let done_at = record.done_at.clone();
        let _ = self.save_records_or_modal();
        if let Some(editing) = self.editing_id {
            if editing != id {
                self.exit_edit();
            }
        }
        self.selected_id = Some(id);
        let mut message = format!("已确认完成：{}（完成时间 {}）", name, done_at);
        if moved {
            message.push_str("，已按实际完成时间顺延结束日期");
        }
        self.notify(message, ToastKind::Success);
    }

    fn open_new_category(&mut self) {
        self.modal = Some(Modal::NewCategory {
            name: String::new(),
            color: PRESET_COLORS[0].to_string(),
        });
    }

    fn save_category(&mut self, name: &str, color: &str) -> bool {
        let color = normalize_color(color);
        self.settings.categories.insert(name, &color);
        let resolved: Vec<String> = self
            .records
            .iter()
            .map(|record| self.category_of(record))
            .collect();
        for (record, category) in self.records.iter_mut().zip(resolved) {
            record.category = category;
            if record.category == name {
                record.color = color.clone();
            }
        }
        if let Err(error) = self.persist_settings() {
            self.notify(format!("保存设置失败：{error}"), ToastKind::Error);
            return false;
        }
        if let Err(error) = self.persist_records() {
            self.notify(format!("保存记录失败：{error}"), ToastKind::Error);
            return false;
        }
        self.form.category = name.to_string();
        self.notify(format!("已保存分类：{name}"), ToastKind::Success);
        true
    }

    fn select_record(&mut self, id: Option<i64>) {
        self.selected_id = id;
        if let Some(editing) = self.editing_id {
            if Some(editing) != id {
                self.exit_edit();
            }
        }
    }

    fn open_settings(&mut self) {
        self.modal = Some(Modal::Settings {
            api_key: self.settings.api_key.clone(),
            prompt: self.settings.prompt.clone(),
            show_key: false,
        });
    }

    // ------------------------------------------------------------ file actions

    fn begin_import_json(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("导入 JSON 记录")
            .set_directory(&self.base_dir)
            .add_filter("JSON 文件", &["json", "JSON"])
            .add_filter("所有文件", &["*"])
            .pick_file()
        else {
            return;
        };
        match import_json(&path, &self.settings.categories) {
            Ok(preview) => self.preview_import(preview, &path),
            Err(error) => self.error_modal("读取 JSON 失败", format!("{error:#}")),
        }
    }

    fn begin_import_excel(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("导入 Excel 记录")
            .set_directory(&self.base_dir)
            .add_filter("Excel 工作簿", &["xlsx", "XLSX"])
            .pick_file()
        else {
            return;
        };
        match import_xlsx(&path, &self.settings.categories) {
            Ok(preview) => self.preview_import(preview, &path),
            Err(error) => self.error_modal("读取 Excel 失败", format!("{error:#}")),
        }
    }

    fn preview_import(&mut self, preview: ImportPreview, path: &Path) {
        let source = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        if preview.records.is_empty() {
            let message = format!(
                "“{}”中没有可导入的记录（{} 条无效）。",
                source, preview.skipped
            );
            self.error_modal("没有可导入的记录", message);
            return;
        }
        self.modal = Some(Modal::ImportMode { preview, source });
    }

    fn commit_import(&mut self, preview: ImportPreview, replace: bool) {
        let ImportPreview {
            records,
            skipped,
            mut categories,
        } = preview;
        for record in &records {
            if !categories.contains(&record.category) {
                categories.insert(&record.category, &record.color);
            }
        }
        self.settings.categories = categories;
        if let Err(error) = self.persist_settings() {
            self.notify(format!("保存设置失败：{error}"), ToastKind::Error);
        }
        let mut merged: Vec<Record> = if replace {
            Vec::new()
        } else {
            self.records.clone()
        };
        let imported_count = records.len();
        for record in records {
            merged.push(record.with_id((merged.len() + 1) as i64));
        }
        for (index, record) in merged.iter_mut().enumerate() {
            record.id = index as i64 + 1;
        }
        self.records = merged;
        if self.editing_id.is_some() {
            self.exit_edit();
        }
        self.selected_id = None;
        if self.save_records_or_modal() {
            let source = "";
            let _ = source;
            let mut message = format!("已导入 {imported_count} 条记录");
            if skipped > 0 {
                message.push_str(&format!("，跳过 {skipped} 条无效数据"));
            }
            self.notify(message, ToastKind::Success);
        }
    }

    fn begin_export_json(&mut self) {
        let today = Local::now().date_naive();
        let Some(path) = rfd::FileDialog::new()
            .set_title("导出记录为 JSON")
            .set_directory(&self.base_dir)
            .set_file_name(format!("西部计划工作记录-{}.json", today))
            .add_filter("JSON 文件", &["json"])
            .save_file()
        else {
            return;
        };
        let path = ensure_extension(path, "json");
        match export_records_json(&path, &self.records, &self.settings.categories) {
            Ok(()) => {
                let name = file_name(&path);
                self.notify(format!("已导出：{name}"), ToastKind::Success);
            }
            Err(error) => self.error_modal("导出 JSON 失败", format!("{error:#}")),
        }
    }

    fn begin_export_excel(&mut self) {
        let today = Local::now().date_naive();
        let Some(path) = rfd::FileDialog::new()
            .set_title("导出记录为 Excel")
            .set_directory(&self.base_dir)
            .set_file_name(format!("西部计划工作记录-{}.xlsx", today))
            .add_filter("Excel 工作簿", &["xlsx"])
            .save_file()
        else {
            return;
        };
        let path = ensure_extension(path, "xlsx");
        match write_records_xlsx(&path, &self.records) {
            Ok(()) => {
                let name = file_name(&path);
                self.notify(format!("已导出：{name}"), ToastKind::Success);
            }
            Err(error) => self.error_modal("导出 Excel 失败", format!("{error:#}")),
        }
    }

    fn begin_export_range(&mut self, label: String, start: NaiveDate, end: NaiveDate) {
        let records: Vec<Record> = self
            .records
            .iter()
            .filter(|record| record.start <= end && record.end >= start)
            .cloned()
            .collect();
        if records.is_empty() {
            self.notify(
                format!("{}（{} 至 {}）没有记录", label, start, end),
                ToastKind::Warning,
            );
            return;
        }
        self.modal = Some(Modal::ExportFormat {
            label,
            start,
            end,
            records,
        });
    }

    fn export_selected_quarter(&mut self) {
        let Some(option) = self.quarter_options.get(self.quarter_index).cloned() else {
            self.notify("请先从下拉框中选择一个季度", ToastKind::Warning);
            return;
        };
        self.begin_export_range(option.label, option.start, option.end);
    }

    fn export_week(&mut self) {
        let today = Local::now().date_naive();
        let (start, end) = week_bounds(today);
        self.begin_export_range("本周".to_string(), start, end);
    }

    fn export_year(&mut self) {
        let today = Local::now().date_naive();
        let (start, end) = work_year_bounds(today);
        self.begin_export_range("本年度".to_string(), start, end);
    }

    fn export_summary_excel(
        &mut self,
        label: &str,
        start: NaiveDate,
        end: NaiveDate,
        records: Vec<Record>,
    ) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("保存 Excel")
            .set_directory(&self.base_dir)
            .set_file_name(format!("{label}-工作总结.xlsx"))
            .add_filter("Excel 工作簿", &["xlsx"])
            .save_file()
        else {
            return;
        };
        let path = ensure_extension(path, "xlsx");
        match write_summary_xlsx(&path, label, start, end, &records) {
            Ok(()) => {
                let name = file_name(&path);
                self.notify(format!("已导出：{name}"), ToastKind::Success);
            }
            Err(error) => self.error_modal("导出 Excel 失败", format!("{error:#}")),
        }
    }

    fn start_word_export(
        &mut self,
        api_key: String,
        label: String,
        start: NaiveDate,
        end: NaiveDate,
        records: Vec<Record>,
    ) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("保存 Word 文档")
            .set_directory(&self.base_dir)
            .set_file_name(format!("{label}-工作总结.docx"))
            .add_filter("Word 文档", &["docx"])
            .save_file()
        else {
            return;
        };
        let path = ensure_extension(path, "docx");
        let settings = self.settings.clone();
        let task_label = label.clone();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let result = core::ask_deepseek(&api_key, &settings, &label, start, end, &records)
                .and_then(|text| {
                    write_summary_docx(&path, &label, start, end, &text, &records)
                        .map(|()| path.clone())
                })
                .map_err(|error| format!("{error:#}"));
            let _ = sender.send(result);
        });
        self.pending_task = Some(receiver);
        self.task_label = format!("正在生成「{}」工作总结…", task_label);
        self.progress_visible = true;
        self.modal = Some(Modal::Progress);
    }

    fn poll_task(&mut self, ctx: &egui::Context) {
        let Some(receiver) = self.pending_task.as_ref() else {
            return;
        };
        let outcome: Option<TaskResult> = match receiver.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("后台生成任务意外终止".to_string())),
        };
        if let Some(result) = outcome {
            self.pending_task = None;
            self.progress_visible = false;
            if matches!(self.modal, Some(Modal::Progress)) {
                self.modal = None;
            }
            match result {
                Ok(path) => {
                    let name = file_name(&path);
                    self.notify(format!("已导出：{name}"), ToastKind::Success);
                }
                Err(error) => self.error_modal("生成工作总结失败", error),
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    // ------------------------------------------------------------ top bar

    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_bar")
            .exact_height(70.0)
            .frame(
                egui::Frame::none()
                    .fill(theme::SURFACE)
                    .inner_margin(Margin::symmetric(22.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    theme::draw_logo(ui, 34.0);
                    ui.add_space(3.0);
                    ui.vertical(|ui| {
                        ui.add_space(3.0);
                        ui.label(theme::rich_bold("西部计划工作记录器", 19.0, theme::TEXT));
                        ui.label(theme::rich(
                            "项目进度 · 甘特图 · 智能总结",
                            11.5,
                            theme::MUTED,
                        ));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::button(
                            ui,
                            "设置",
                            ButtonKind::Secondary,
                            Vec2::new(64.0, 34.0),
                            true,
                        )
                        .clicked()
                        {
                            self.open_settings();
                        }
                        if self.pending_task.is_some() {
                            ui.add_space(4.0);
                            ui.add(egui::Spinner::new().size(14.0));
                            ui.label(theme::rich("AI 总结生成中", 12.0, theme::ACCENT_DARK));
                            if !self.progress_visible
                                && ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("查看进度")
                                                .font(theme::font(12.0, true))
                                                .color(theme::ACCENT_DARK),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                            {
                                self.modal = Some(Modal::Progress);
                                self.progress_visible = true;
                            }
                        }
                        ui.separator();
                        ui.menu_button(
                            RichText::new("导出记录")
                                .font(theme::font(13.5, true))
                                .color(theme::TEXT_SECONDARY),
                            |ui| {
                                if ui.button("导出为 JSON 文件…").clicked() {
                                    ui.close_menu();
                                    self.begin_export_json();
                                }
                                if ui.button("导出为 Excel 文件…").clicked() {
                                    ui.close_menu();
                                    self.begin_export_excel();
                                }
                            },
                        );
                        ui.menu_button(
                            RichText::new("导入记录")
                                .font(theme::font(13.5, true))
                                .color(theme::TEXT_SECONDARY),
                            |ui| {
                                if ui.button("从 JSON 文件导入…").clicked() {
                                    ui.close_menu();
                                    self.begin_import_json();
                                }
                                if ui.button("从 Excel 文件导入…").clicked() {
                                    ui.close_menu();
                                    self.begin_import_excel();
                                }
                            },
                        );
                    });
                });
            });
        // One-pixel divider below the header.
        let divider = egui::Rect::from_min_size(
            egui::Pos2::new(ctx.screen_rect().left(), 69.0),
            Vec2::new(ctx.screen_rect().width(), 1.0),
        );
        ctx.layer_painter(egui::LayerId::new(
            Order::Foreground,
            Id::new("top_divider"),
        ))
        .rect_filled(divider, 0.0, theme::BORDER);
    }

    // ------------------------------------------------------------ left editor

    fn editor_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("editor_panel")
            .resizable(false)
            .exact_width(360.0)
            .frame(
                egui::Frame::none()
                    .fill(theme::SURFACE)
                    .inner_margin(Margin::symmetric(18.0, 14.0)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .id_salt("editor_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.editor_contents(ui);
                    });
            });
    }

    fn editor_contents(&mut self, ui: &mut Ui) {
        ui.add_space(2.0);
        ui.label(theme::rich_bold("记录项目", 17.0, theme::TEXT));
        ui.label(theme::rich(
            "填写周期与进展，保存后立即写入本机",
            12.0,
            theme::MUTED,
        ));
        ui.add_space(5.0);

        let width = ui.available_width();
        theme::field_label(ui, "开始时间");
        theme::singleline(ui, &mut self.form.start_text, "YYYY-MM-DD", width);
        theme::field_label(ui, "截至时间");
        theme::singleline(ui, &mut self.form.end_text, "YYYY-MM-DD", width);
        theme::field_label(ui, "项目名称");
        theme::singleline(ui, &mut self.form.name, "例如：乡村青年志愿服务岗", width);
        theme::field_label(ui, "完成情况");
        theme::multiline(
            ui,
            &mut self.form.status,
            "补充当前进展、成果或待办事项…",
            3,
        );
        theme::field_label(ui, "工作分类");

        let selected_category = self.form.category.clone();
        let selected_color = theme::parse_hex(
            self.settings
                .categories
                .get(&selected_category)
                .unwrap_or(PRESET_COLORS[0]),
        );
        let category_choices = self.settings.categories.items.clone();
        ui.horizontal(|ui| {
            let (chip, _) = ui.allocate_exact_size(Vec2::new(16.0, 16.0), Sense::hover());
            ui.painter()
                .rect_filled(chip, Rounding::same(5.0), selected_color);
            egui::ComboBox::from_id_salt("category_combo")
                .selected_text(theme::rich(selected_category.clone(), 13.0, theme::TEXT))
                .width((ui.available_width() - 70.0).max(110.0))
                .show_ui(ui, |ui| {
                    for category in &category_choices {
                        let response = ui.selectable_label(
                            category.name == selected_category,
                            theme::rich(category.name.clone(), 13.0, theme::TEXT),
                        );
                        if response.clicked() {
                            self.form.category = category.name.clone();
                            ui.close_menu();
                        }
                    }
                });
            if theme::button(
                ui,
                "新建…",
                ButtonKind::Secondary,
                Vec2::new(60.0, 32.0),
                true,
            )
            .clicked()
            {
                self.open_new_category();
            }
        });
        ui.add_space(8.0);

        let editing = self.editing_id.is_some();
        let gaps = 8.0;
        let button_w = ((ui.available_width() - gaps * 2.0) / 3.0).max(60.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gaps;
            let primary_label = if editing { "取消修改" } else { "添加" };
            if theme::button(
                ui,
                primary_label,
                ButtonKind::Primary,
                Vec2::new(button_w, 36.0),
                true,
            )
            .clicked()
            {
                if editing {
                    self.cancel_edit();
                } else {
                    self.add_record();
                }
            }
            let edit_label = if editing { "保存修改" } else { "修改" };
            if theme::button(
                ui,
                edit_label,
                ButtonKind::Secondary,
                Vec2::new(button_w, 36.0),
                true,
            )
            .clicked()
            {
                if editing {
                    self.save_edit();
                } else {
                    self.edit_selected();
                }
            }
            if theme::button(
                ui,
                "删除",
                ButtonKind::Danger,
                Vec2::new(button_w, 36.0),
                true,
            )
            .clicked()
            {
                self.request_delete();
            }
        });
        ui.add_space(6.0);
        let done_label = match self.selected_record() {
            Some(record) if record.done => "更新完成时间",
            _ => "确认完成",
        };
        if theme::button(
            ui,
            done_label,
            ButtonKind::Soft,
            Vec2::new(ui.available_width(), 36.0),
            self.selected_id.is_some(),
        )
        .clicked()
        {
            self.request_done();
        }

        theme::separator(ui, 16.0, 14.0);
        ui.label(theme::rich_bold("选中记录", 17.0, theme::TEXT));
        ui.add_space(2.0);
        let selected = self.selected_record().cloned();
        let card_width = ui.available_width();
        egui::Frame::none()
            .fill(theme::SURFACE_ALT)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .rounding(Rounding::same(11.0))
            .inner_margin(Margin::same(14.0))
            .show(ui, |ui| {
                ui.set_width((card_width - 28.0).max(100.0));
                match selected {
                    Some(record) => {
                        let category = self.category_of(&record);
                        let color = theme::parse_hex(
                            self.settings
                                .categories
                                .get(&category)
                                .unwrap_or(&record.color),
                        );
                        ui.horizontal(|ui| {
                            let (dot, _) =
                                ui.allocate_exact_size(Vec2::new(12.0, 12.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 6.0, color);
                            ui.add(
                                Label::new(theme::rich_bold(
                                    format!("{} · {}", category, record.name),
                                    14.0,
                                    theme::TEXT,
                                ))
                                .wrap(),
                            );
                        });
                        ui.add_space(4.0);
                        ui.label(theme::rich(
                            format!(
                                "{} → {} · 共 {} 天",
                                record.start,
                                record.end,
                                record.duration_days()
                            ),
                            12.0,
                            theme::MUTED,
                        ));
                        let done_text = if record.done {
                            let done_at = if record.done_at.is_empty() {
                                record.end.format("%Y-%m-%d").to_string()
                            } else {
                                record.done_at.clone()
                            };
                            format!("已完成（完成时间：{}）", done_at)
                        } else {
                            "未确认完成".to_string()
                        };
                        ui.label(theme::rich(
                            done_text,
                            12.5,
                            if record.done {
                                theme::SUCCESS
                            } else {
                                theme::MUTED
                            },
                        ));
                        let status = if record.status.is_empty() {
                            "未填写".to_string()
                        } else {
                            record.status.clone()
                        };
                        ui.add(
                            Label::new(theme::rich(
                                format!("完成情况：{}", status),
                                12.5,
                                theme::TEXT_SECONDARY,
                            ))
                            .wrap(),
                        );
                    }
                    None => {
                        ui.horizontal(|ui| {
                            let (dot, _) =
                                ui.allocate_exact_size(Vec2::new(12.0, 12.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 6.0, theme::FAINT);
                            ui.label(theme::rich_bold("未选中记录", 14.0, theme::TEXT));
                        });
                        ui.add(
                            Label::new(theme::rich(
                                "点击右侧甘特图中的条目查看详情、修改或确认完成。",
                                12.0,
                                theme::MUTED,
                            ))
                            .wrap(),
                        );
                    }
                }
            });

        theme::separator(ui, 16.0, 14.0);
        ui.label(theme::rich_bold("导出工作总结", 17.0, theme::TEXT));
        ui.label(theme::rich(
            "按周期汇总记录，可导出 Excel 明细或由 DeepSeek 生成 Word 总结。",
            12.0,
            theme::MUTED,
        ));
        ui.add_space(2.0);
        theme::field_label(ui, "选择季度");
        let selected_label = self
            .quarter_options
            .get(self.quarter_index)
            .map(|option| option.label.clone())
            .unwrap_or_default();
        let quarter_labels: Vec<String> = self
            .quarter_options
            .iter()
            .map(|option| option.label.clone())
            .collect();
        egui::ComboBox::from_id_salt("quarter_combo")
            .selected_text(theme::rich(selected_label, 12.0, theme::TEXT))
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for (index, label) in quarter_labels.iter().enumerate() {
                    if ui
                        .selectable_label(
                            self.quarter_index == index,
                            theme::rich(label.clone(), 12.0, theme::TEXT),
                        )
                        .clicked()
                    {
                        self.quarter_index = index;
                        ui.close_menu();
                    }
                }
            });
        ui.add_space(6.0);
        let full_width = ui.available_width();
        if theme::button(
            ui,
            "导出选中季度总结",
            ButtonKind::Soft,
            Vec2::new(full_width, 36.0),
            true,
        )
        .clicked()
        {
            self.export_selected_quarter();
        }
        if theme::button(
            ui,
            "导出本周工作总结",
            ButtonKind::Secondary,
            Vec2::new(full_width, 34.0),
            true,
        )
        .clicked()
        {
            self.export_week();
        }
        if theme::button(
            ui,
            "导出本年度工作总结",
            ButtonKind::Secondary,
            Vec2::new(full_width, 34.0),
            true,
        )
        .clicked()
        {
            self.export_year();
        }
        ui.add_space(12.0);
        ui.add(
            Label::new(theme::rich(
                format!("本机数据文件：{}", DATA_FILE_NAME),
                11.0,
                theme::FAINT,
            ))
            .wrap(),
        );
        ui.add_space(4.0);
    }

    // ------------------------------------------------------------ gantt workspace

    fn workspace_panel(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme::BG).inner_margin(Margin {
                left: 18.0,
                right: 18.0,
                top: 14.0,
                bottom: 16.0,
            }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::rich("显示范围", 12.5, theme::MUTED));
                    ui.add_space(2.0);
                    for filter in [
                        FilterKind::Week,
                        FilterKind::Month,
                        FilterKind::Quarter,
                        FilterKind::All,
                    ] {
                        let selected = self.filter == filter;
                        let text_color = if selected {
                            theme::ACCENT_DARK
                        } else {
                            theme::TEXT_SECONDARY
                        };
                        let button = egui::Button::new(
                            RichText::new(filter.label())
                                .font(theme::font(12.5, selected))
                                .color(text_color),
                        )
                        .fill(if selected {
                            theme::ACCENT_SOFT
                        } else {
                            theme::SURFACE
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if selected {
                                Color32::from_rgb(170, 212, 255)
                            } else {
                                theme::BORDER
                            },
                        ))
                        .rounding(Rounding::same(8.0))
                        .min_size(Vec2::new(66.0, 30.0));
                        if ui.add(button).clicked() {
                            self.filter = filter;
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(theme::rich("Ctrl + 滚轮缩放", 11.5, theme::MUTED));
                        ui.add_space(8.0);
                        ui.label(theme::rich("滚轮滚动 · Shift 横向", 11.5, theme::MUTED));
                    });
                });
                ui.add_space(6.0);

                let bounds = self.filter_bounds();
                let visible = self.visible_sorted_records(bounds);
                let count = visible.len();
                ui.horizontal(|ui| {
                    let title = match self.filter {
                        FilterKind::All => format!("全部记录 · 共 {} 条项目", count),
                        _ => format!("{} · 共 {} 条记录", self.filter.label(), count),
                    };
                    ui.label(theme::rich_bold(title, 19.0, theme::TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(theme::rich("今天", 11.5, theme::MUTED));
                        let (line, _) =
                            ui.allocate_exact_size(Vec2::new(3.0, 15.0), Sense::hover());
                        ui.painter()
                            .rect_filled(line, Rounding::same(1.5), theme::TODAY);
                    });
                });
                ui.add_space(8.0);

                let mut gantt_action = GanttAction::None;
                egui::Frame::none()
                    .fill(theme::SURFACE)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(Margin::same(1.0))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        gantt_action = self.gantt.show(ui, &visible, self.selected_id, bounds);
                    });
                if let GanttAction::Select(id) = gantt_action {
                    self.select_record(id);
                }
            });
    }

    // ------------------------------------------------------------ modal windows

    fn modal_window(ctx: &egui::Context, title: &str, width: f32) -> egui::Window<'static> {
        let frame = egui::Frame::window(&ctx.style())
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .rounding(Rounding::same(14.0))
            .inner_margin(Margin::same(20.0));
        egui::Window::new(theme::rich_bold(title, 19.0, theme::TEXT))
            .collapsible(false)
            .resizable(false)
            .default_width(width)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(frame)
    }

    fn modal_buttons(
        ui: &mut Ui,
        cancel_label: &str,
        confirm_label: &str,
        confirm_kind: ButtonKind,
    ) -> (bool, bool) {
        let mut cancel = false;
        let mut confirm = false;
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::button(
                    ui,
                    confirm_label,
                    confirm_kind,
                    Vec2::new(108.0, 36.0),
                    true,
                )
                .clicked()
                {
                    confirm = true;
                }
                if theme::button(
                    ui,
                    cancel_label,
                    ButtonKind::Secondary,
                    Vec2::new(82.0, 36.0),
                    true,
                )
                .clicked()
                {
                    cancel = true;
                }
            });
        });
        (cancel, confirm)
    }

    fn show_modal(&mut self, ctx: &egui::Context) {
        if self.modal.is_some() {
            let screen = ctx.screen_rect();
            egui::Area::new(Id::new("modal_backdrop"))
                .order(Order::Middle)
                .fixed_pos(screen.min)
                .movable(false)
                .show(ctx, |ui| {
                    let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
                    ui.painter()
                        .rect_filled(rect, 0.0, Color32::from_black_alpha(64));
                });
        }
        let Some(mut modal) = self.modal.take() else {
            return;
        };
        let mut keep = true;
        let mut next_modal: Option<Modal> = None;
        let mut after: Option<Box<dyn FnOnce(&mut RecorderApp)>> = None;

        match &mut modal {
            Modal::Settings {
                api_key,
                prompt,
                show_key,
            } => {
                let mut save = false;
                let mut close = false;
                Self::modal_window(ctx, "设置", 610.0).show(ctx, |ui| {
                    ui.set_width(560.0);
                    ui.label(theme::rich_bold("DeepSeek API Key", 13.5, theme::TEXT));
                    ui.add(
                        Label::new(theme::rich(
                            "仅保存在本机设置文件中；留空时读取环境变量 DEEPSEEK_API_KEY。导出 Word 时若仍为空，会再次询问。",
                            12.0,
                            theme::MUTED,
                        ))
                        .wrap(),
                    );
                    ui.add_space(2.0);
                    ui.add(
                        TextEdit::singleline(api_key)
                            .password(!*show_key)
                            .hint_text("sk-…")
                            .font(theme::font(14.0, false))
                            .desired_width(f32::INFINITY)
                            .margin(Margin::symmetric(10.0, 8.0)),
                    );
                    ui.checkbox(show_key, theme::rich("显示 API Key", 12.0, theme::MUTED));
                    theme::separator(ui, 8.0, 10.0);
                    ui.label(theme::rich_bold("总结提示词", 13.5, theme::TEXT));
                    ui.add(
                        Label::new(theme::rich(
                            "可用占位符：{label} 期间名称、{start} 开始日期、{end} 结束日期、{count} 记录条数。记录清单会自动附在提示词之前。",
                            12.0,
                            theme::MUTED,
                        ))
                        .wrap(),
                    );
                    ui.add_space(2.0);
                    ui.add(
                        TextEdit::multiline(prompt)
                            .font(theme::font(13.0, false))
                            .text_color(theme::TEXT)
                            .desired_width(f32::INFINITY)
                            .desired_rows(10)
                            .margin(Margin::symmetric(10.0, 8.0)),
                    );
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("恢复默认提示词")
                                    .font(theme::font(12.0, true))
                                    .color(theme::ACCENT_DARK),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        *prompt = DEFAULT_PROMPT.to_string();
                    }
                    ui.add_space(6.0);
                    ui.add(
                        Label::new(theme::rich(
                            format!("设置文件：{}", self.settings_path.display()),
                            11.0,
                            theme::FAINT,
                        ))
                        .wrap(),
                    );
                    let (cancel, confirm) = Self::modal_buttons(ui, "取消", "保存", ButtonKind::Primary);
                    close = cancel;
                    save = confirm;
                });
                if save {
                    let trimmed = prompt.trim();
                    if trimmed.is_empty() {
                        self.notify("提示词不能为空", ToastKind::Warning);
                    } else {
                        let new_key = api_key.trim().to_string();
                        let new_prompt = trimmed.to_string();
                        let old_key = std::mem::replace(&mut self.settings.api_key, new_key);
                        let old_prompt = std::mem::replace(&mut self.settings.prompt, new_prompt);
                        match self.persist_settings() {
                            Ok(()) => {
                                close = true;
                                self.notify("设置已保存", ToastKind::Success);
                            }
                            Err(error) => {
                                self.settings.api_key = old_key;
                                self.settings.prompt = old_prompt;
                                self.notify(format!("保存设置失败：{error}"), ToastKind::Error);
                            }
                        }
                    }
                }
                if close {
                    keep = false;
                }
            }

            Modal::NewCategory { name, color } => {
                let mut save = false;
                let mut close = false;
                let mut selected_swatch: Option<String> = None;
                Self::modal_window(ctx, "新建工作分类", 488.0).show(ctx, |ui| {
                    ui.set_width(436.0);
                    ui.add(
                        Label::new(theme::rich(
                            "为工作分类设置名称和识别颜色；同名分类会更新颜色，已使用该分类的记录会同步更新。",
                            12.0,
                            theme::MUTED,
                        ))
                        .wrap(),
                    );
                    theme::field_label(ui, "分类名称");
                    theme::singleline(ui, name, "例如：培训学习", ui.available_width());
                    theme::field_label(ui, "分类颜色");
                    ui.horizontal(|ui| {
                        let (preview, _) = ui.allocate_exact_size(Vec2::new(48.0, 34.0), Sense::hover());
                        ui.painter()
                            .rect_filled(preview, Rounding::same(8.0), theme::parse_hex(color));
                        ui.add(
                            TextEdit::singleline(color)
                                .font(theme::font(14.0, false))
                                .desired_width(108.0)
                                .margin(Margin::symmetric(10.0, 8.0)),
                        );
                        ui.label(theme::rich("HEX 颜色，例如 #087DFF", 11.5, theme::MUTED));
                    });
                    ui.add_space(4.0);
                    let swatches: Vec<String> = PRESET_COLORS
                        .iter()
                        .copied()
                        .chain([
                            "#2563EB", "#7C3AED", "#DB2777", "#0D9488", "#D97706",
                            "#475569", "#111827",
                        ])
                        .map(String::from)
                        .collect();
                    ui.horizontal_wrapped(|ui| {
                        for hex in &swatches {
                            let selected = color.eq_ignore_ascii_case(hex);
                            let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                            ui.painter()
                                .rect_filled(rect.shrink(2.0), Rounding::same(7.0), theme::parse_hex(hex));
                            if selected {
                                ui.painter().rect_stroke(
                                    rect.shrink(1.0),
                                    Rounding::same(8.0),
                                    Stroke::new(2.0_f32, theme::TEXT),
                                );
                            } else if response.hovered() {
                                ui.painter().rect_stroke(
                                    rect.shrink(1.0),
                                    Rounding::same(8.0),
                                    Stroke::new(1.5_f32, theme::BORDER_STRONG),
                                );
                            }
                            if response.clicked() {
                                selected_swatch = Some(hex.clone());
                            }
                        }
                    });
                    ui.add_space(6.0);
                    let preview_name = if name.trim().is_empty() {
                        "分类预览".to_string()
                    } else {
                        name.trim().to_string()
                    };
                    egui::Frame::none()
                        .fill(theme::SURFACE_ALT)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(Margin::symmetric(12.0, 10.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (dot, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
                                ui.painter().circle_filled(dot.center(), 7.0, theme::parse_hex(color));
                                ui.label(theme::rich(&preview_name, 13.5, theme::TEXT));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(theme::rich(color.to_uppercase(), 11.5, theme::MUTED));
                                });
                            });
                        });
                    let (cancel, confirm) = Self::modal_buttons(ui, "取消", "保存", ButtonKind::Primary);
                    close = cancel;
                    save = confirm;
                });
                if let Some(hex) = selected_swatch {
                    *color = hex;
                }
                if save {
                    let category_name = name.trim().to_string();
                    if category_name.is_empty() {
                        self.notify("请填写分类名称", ToastKind::Warning);
                    } else {
                        let normalized = normalize_color(color);
                        if self.save_category(&category_name, &normalized) {
                            close = true;
                        }
                    }
                }
                if close {
                    keep = false;
                }
            }

            Modal::ImportMode { preview, source } => {
                let mut choice = 0u8;
                let source_name = source.clone();
                Self::modal_window(ctx, "导入记录", 520.0).show(ctx, |ui| {
                    ui.set_width(466.0);
                    ui.label(theme::rich_bold(
                        format!(
                            "读取到 {} 条记录，当前已有 {} 条。",
                            preview.records.len(),
                            self.records.len()
                        ),
                        14.5,
                        theme::TEXT,
                    ));
                    ui.add(
                        Label::new(theme::rich(
                            format!(
                                "来源：{source_name}。读取时发现 {} 条无效数据，将被跳过。",
                                preview.skipped
                            ),
                            12.0,
                            theme::MUTED,
                        ))
                        .wrap(),
                    );
                    ui.add(
                        Label::new(theme::rich(
                            "追加：保留现有记录并合并导入；替换：清空现有记录后导入。",
                            12.5,
                            theme::TEXT_SECONDARY,
                        ))
                        .wrap(),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::button(
                                ui,
                                "取消",
                                ButtonKind::Secondary,
                                Vec2::new(78.0, 36.0),
                                true,
                            )
                            .clicked()
                            {
                                choice = 3;
                            }
                            if theme::button(
                                ui,
                                "替换现有",
                                ButtonKind::Danger,
                                Vec2::new(98.0, 36.0),
                                true,
                            )
                            .clicked()
                            {
                                choice = 2;
                            }
                            if theme::button(
                                ui,
                                "追加导入",
                                ButtonKind::Primary,
                                Vec2::new(98.0, 36.0),
                                true,
                            )
                            .clicked()
                            {
                                choice = 1;
                            }
                        });
                    });
                });
                match choice {
                    1 => {
                        let preview = std::mem::replace(
                            preview,
                            ImportPreview {
                                records: Vec::new(),
                                skipped: 0,
                                categories: Categories::default(),
                            },
                        );
                        keep = false;
                        after = Some(Box::new(move |app| app.commit_import(preview, false)));
                    }
                    2 => {
                        let preview = std::mem::replace(
                            preview,
                            ImportPreview {
                                records: Vec::new(),
                                skipped: 0,
                                categories: Categories::default(),
                            },
                        );
                        if self.records.is_empty() {
                            keep = false;
                            after = Some(Box::new(move |app| app.commit_import(preview, true)));
                        } else {
                            keep = false;
                            next_modal = Some(Modal::ConfirmReplace {
                                preview,
                                source: source.clone(),
                            });
                        }
                    }
                    3 => keep = false,
                    _ => {}
                }
            }

            Modal::ConfirmReplace { preview, source } => {
                let mut confirm = false;
                let mut close = false;
                let count = self.records.len();
                let source_name = source.clone();
                let preview_count = preview.records.len();
                Self::modal_window(ctx, "确认替换", 500.0).show(ctx, |ui| {
                    ui.set_width(446.0);
                    ui.label(theme::rich_bold(
                        format!("替换将删除现有 {count} 条记录，确定继续吗？"),
                        14.5,
                        theme::TEXT,
                    ));
                    ui.add(
                        Label::new(theme::rich(
                            format!("将改用“{source_name}”中的 {preview_count} 条记录。此操作无法撤销，但不会修改原导入文件。"),
                            12.5,
                            theme::MUTED,
                        ))
                        .wrap(),
                    );
                    let (cancel, ok) = Self::modal_buttons(ui, "取消", "确认替换", ButtonKind::Danger);
                    close = cancel;
                    confirm = ok;
                });
                if confirm {
                    let preview = std::mem::replace(
                        preview,
                        ImportPreview {
                            records: Vec::new(),
                            skipped: 0,
                            categories: Categories::default(),
                        },
                    );
                    keep = false;
                    after = Some(Box::new(move |app| app.commit_import(preview, true)));
                } else if close {
                    keep = false;
                }
            }

            Modal::ConfirmDelete { id, name } => {
                let mut confirm = false;
                let mut close = false;
                let target_name = name.clone();
                Self::modal_window(ctx, "确认删除", 470.0).show(ctx, |ui| {
                    ui.set_width(416.0);
                    ui.label(theme::rich_bold(
                        format!("确定删除“{target_name}”吗？"),
                        14.5,
                        theme::TEXT,
                    ));
                    ui.add(
                        Label::new(theme::rich(
                            "删除后无法恢复，记录会立即从本机数据文件中移除。",
                            12.5,
                            theme::MUTED,
                        ))
                        .wrap(),
                    );
                    let (cancel, ok) =
                        Self::modal_buttons(ui, "取消", "确认删除", ButtonKind::Danger);
                    close = cancel;
                    confirm = ok;
                });
                if confirm {
                    let target = *id;
                    keep = false;
                    after = Some(Box::new(move |app| app.confirm_delete(target)));
                } else if close {
                    keep = false;
                }
            }

            Modal::ExportFormat {
                label,
                start,
                end,
                records,
            } => {
                let mut choice = 0u8;
                Self::modal_window(ctx, "选择导出格式", 520.0).show(ctx, |ui| {
                    ui.set_width(466.0);
                    ui.label(theme::rich_bold(
                        format!("{}：{} 至 {}（{} 个项目）", label, start, end, records.len()),
                        14.5,
                        theme::TEXT,
                    ));
                    ui.add(
                        Label::new(theme::rich(
                            "Excel：输出项目明细表格。Word：调用 DeepSeek 生成总结正文，并附项目明细表。",
                            12.5,
                            theme::MUTED,
                        ))
                        .wrap(),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::button(ui, "取消", ButtonKind::Secondary, Vec2::new(78.0, 36.0), true).clicked() {
                                choice = 3;
                            }
                            if theme::button(ui, "Excel 明细", ButtonKind::Secondary, Vec2::new(112.0, 36.0), true).clicked() {
                                choice = 2;
                            }
                            if theme::button(ui, "Word（AI 生成）", ButtonKind::Primary, Vec2::new(158.0, 36.0), true).clicked() {
                                choice = 1;
                            }
                        });
                    });
                });
                match choice {
                    1 => {
                        let api_key = self.settings.resolve_api_key();
                        let label_value = label.clone();
                        let start_value = *start;
                        let end_value = *end;
                        let records_value = records.clone();
                        keep = false;
                        if api_key.is_empty() {
                            next_modal = Some(Modal::ApiKey {
                                key: String::new(),
                                show_key: false,
                                label: label_value,
                                start: start_value,
                                end: end_value,
                                records: records_value,
                            });
                        } else {
                            after = Some(Box::new(move |app| {
                                app.start_word_export(
                                    api_key,
                                    label_value,
                                    start_value,
                                    end_value,
                                    records_value,
                                );
                            }));
                        }
                    }
                    2 => {
                        let label_value = label.clone();
                        let start_value = *start;
                        let end_value = *end;
                        let records_value = records.clone();
                        keep = false;
                        after = Some(Box::new(move |app| {
                            app.export_summary_excel(
                                &label_value,
                                start_value,
                                end_value,
                                records_value,
                            );
                        }));
                    }
                    3 => keep = false,
                    _ => {}
                }
            }

            Modal::ApiKey {
                key,
                show_key,
                label,
                start,
                end,
                records,
            } => {
                let mut submit = false;
                let mut close = false;
                Self::modal_window(ctx, "输入 DeepSeek API Key", 530.0).show(ctx, |ui| {
                    ui.set_width(476.0);
                    ui.add(
                        Label::new(theme::rich(
                            "设置文件中没有 API Key。请输入本次生成要使用的 Key；它只用于本次请求，不会写入设置文件。",
                            12.5,
                            theme::MUTED,
                        ))
                        .wrap(),
                    );
                    ui.add_space(4.0);
                    ui.add(
                        TextEdit::singleline(key)
                            .password(!*show_key)
                            .hint_text("sk-…")
                            .font(theme::font(14.0, false))
                            .desired_width(f32::INFINITY)
                            .margin(Margin::symmetric(10.0, 8.0)),
                    );
                    ui.checkbox(show_key, theme::rich("显示 API Key", 12.0, theme::MUTED));
                    let (cancel, confirm) =
                        Self::modal_buttons(ui, "取消", "生成 Word", ButtonKind::Primary);
                    close = cancel;
                    submit = confirm;
                });
                if submit {
                    let value = key.trim().to_string();
                    if value.is_empty() {
                        self.notify("请输入 DeepSeek API Key", ToastKind::Warning);
                    } else {
                        let label_value = label.clone();
                        let start_value = *start;
                        let end_value = *end;
                        let records_value = records.clone();
                        keep = false;
                        after = Some(Box::new(move |app| {
                            app.start_word_export(
                                value,
                                label_value,
                                start_value,
                                end_value,
                                records_value,
                            );
                        }));
                    }
                } else if close {
                    keep = false;
                }
            }

            Modal::Progress => {
                let mut background = false;
                Self::modal_window(ctx, "正在生成工作总结", 460.0).show(ctx, |ui| {
                    ui.set_width(406.0);
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(28.0));
                        ui.vertical(|ui| {
                            ui.label(theme::rich(&self.task_label, 14.5, theme::TEXT));
                            ui.add(
                                Label::new(theme::rich(
                                    "正在调用 DeepSeek 生成正文并组装 Word 文档，通常需要 10–60 秒。",
                                    12.0,
                                    theme::MUTED,
                                ))
                                .wrap(),
                            );
                        });
                    });
                    ui.add_space(8.0);
                    ui.add(
                        Label::new(theme::rich(
                            "可以先关闭此窗口，让任务在后台继续；完成后会在右下角提示。",
                            12.0,
                            theme::MUTED,
                        ))
                        .wrap(),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::button(ui, "后台运行", ButtonKind::Soft, Vec2::new(104.0, 36.0), true).clicked() {
                                background = true;
                            }
                        });
                    });
                });
                if background {
                    self.progress_visible = false;
                    keep = false;
                }
            }

            Modal::Message { title, message } => {
                let mut close = false;
                Self::modal_window(ctx, title, 540.0).show(ctx, |ui| {
                    ui.set_width(486.0);
                    ui.add(
                        Label::new(theme::rich(message.as_str(), 13.5, theme::TEXT_SECONDARY))
                            .wrap(),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::button(
                                ui,
                                "知道了",
                                ButtonKind::Primary,
                                Vec2::new(96.0, 36.0),
                                true,
                            )
                            .clicked()
                            {
                                close = true;
                            }
                        });
                    });
                });
                if close {
                    keep = false;
                }
            }
        }

        if keep {
            self.modal = Some(modal);
        } else if let Some(next) = next_modal {
            self.modal = Some(next);
        }
        if let Some(action) = after {
            action(self);
        }
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let Some(toast) = self.toast.take() else {
            return;
        };
        if toast.created.elapsed() >= toast.duration {
            return;
        }
        let (bg, border, fg, dot) = match toast.kind {
            ToastKind::Success => (
                theme::SUCCESS_BG,
                theme::SUCCESS_BORDER,
                theme::SUCCESS,
                theme::SUCCESS,
            ),
            ToastKind::Info => (
                theme::ACCENT_SOFT,
                Color32::from_rgb(177, 215, 255),
                theme::ACCENT_DARK,
                theme::ACCENT,
            ),
            ToastKind::Warning => (
                theme::WARNING_BG,
                Color32::from_rgb(251, 211, 141),
                theme::WARNING,
                Color32::from_rgb(217, 119, 6),
            ),
            ToastKind::Error => (
                theme::DANGER_BG,
                theme::DANGER_BORDER,
                theme::DANGER,
                theme::DANGER,
            ),
        };
        egui::Area::new(Id::new("toast_area"))
            .order(Order::Tooltip)
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-24.0, -20.0))
            .movable(false)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(bg)
                    .stroke(Stroke::new(1.0_f32, border))
                    .rounding(Rounding::same(11.0))
                    .inner_margin(Margin::symmetric(14.0, 11.0))
                    .show(ui, |ui| {
                        ui.set_max_width(400.0);
                        ui.horizontal(|ui| {
                            let (dot_rect, _) =
                                ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                            ui.painter().circle_filled(dot_rect.center(), 4.5, dot);
                            ui.add(
                                Label::new(theme::rich_bold(toast.message.clone(), 13.0, fg))
                                    .wrap(),
                            );
                        });
                    });
            });
        self.toast = Some(toast);
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    #[cfg(debug_assertions)]
    fn debug_tick(&mut self, ctx: &egui::Context) {
        use eframe::egui::Event;
        let Some(path) = self.debug_shot.path.clone() else {
            return;
        };
        let screenshot = ctx.input(|input| {
            input.events.iter().find_map(|event| {
                if let Event::Screenshot { image, .. } = event {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });
        if let Some(image) = screenshot {
            let mut rgba = Vec::with_capacity(image.pixels.len() * 4);
            for pixel in &image.pixels {
                let [red, green, blue, alpha] = pixel.to_srgba_unmultiplied();
                rgba.extend_from_slice(&[red, green, blue, alpha]);
            }
            let icon = egui::IconData {
                rgba,
                width: image.size[0] as u32,
                height: image.size[1] as u32,
            };
            use eframe::icon_data::IconDataExt;
            match icon.to_png_bytes() {
                Ok(bytes) => {
                    if let Err(error) = std::fs::write(&path, bytes) {
                        eprintln!("debug screenshot write failed: {error}");
                    }
                }
                Err(error) => eprintln!("debug screenshot encode failed: {error}"),
            }
            self.debug_shot.path = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.debug_shot.frame += 1;
        if self.debug_shot.frame >= 20 && !self.debug_shot.requested {
            self.debug_shot.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }
}

impl eframe::App for RecorderApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_task(ctx);
        self.top_bar(ctx);
        self.editor_panel(ctx);
        self.workspace_panel(ctx);
        self.show_modal(ctx);
        self.show_toast(ctx);
        #[cfg(debug_assertions)]
        self.debug_tick(ctx);
        if self.pending_task.is_some() || self.toast.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Nothing to flush: records and settings are written after each edit.
    }
}

fn ensure_extension(path: PathBuf, extension: &str) -> PathBuf {
    if path.extension().is_some() {
        path
    } else {
        path.with_extension(extension)
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string())
}

/// Install a panic hook writing crashes to the portable log file.
pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let base = core::base_dir();
        if let Ok(mut handle) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(base.join(LOG_FILE_NAME))
        {
            let _ = writeln!(
                handle,
                "[{}]\n{}\n",
                Local::now().format("%Y-%m-%d %H:%M:%S"),
                info
            );
        }
        default_hook(info);
    }));
}
