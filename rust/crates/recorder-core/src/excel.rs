//! Excel import and export.

use crate::dates::{excel_serial_date, parse_date};
use crate::model::{normalize_items, text_color, Categories, ImportPreview, RawFields, Record};
use anyhow::{anyhow, Context};
use calamine::{open_workbook_auto, Data, Reader};
use chrono::{Local, NaiveDate};
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook};
use std::path::Path;

fn rgb(hex: &str) -> Color {
    Color::RGB(u32::from_str_radix(hex.trim().trim_start_matches('#'), 16).unwrap_or(0))
}

fn header_format() -> Format {
    Format::new()
        .set_bold()
        .set_font_name("Microsoft YaHei")
        .set_font_size(10.5)
        .set_font_color(rgb("1F2937"))
        .set_background_color(rgb("EAF3FF"))
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
        .set_text_wrap()
        .set_border(FormatBorder::Thin)
        .set_border_color(rgb("D0D5DD"))
}

fn body_format() -> Format {
    Format::new()
        .set_font_name("Microsoft YaHei")
        .set_font_size(10.5)
        .set_align(FormatAlign::Top)
        .set_text_wrap()
        .set_border(FormatBorder::Thin)
        .set_border_color(rgb("D0D5DD"))
}

fn title_format() -> Format {
    Format::new()
        .set_bold()
        .set_font_name("Microsoft YaHei")
        .set_font_size(16)
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
}

fn meta_format() -> Format {
    Format::new()
        .set_font_name("Microsoft YaHei")
        .set_font_size(11)
        .set_font_color(rgb("606060"))
}

/// Write all records into the styled `工作记录` workbook.
pub fn write_records_xlsx(path: &Path, records: &[Record]) -> anyhow::Result<()> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("工作记录")?;

    let title = title_format();
    let meta = meta_format();
    let header = header_format();
    let body = body_format();

    sheet.merge_range(0, 0, 0, 8, "西部计划工作记录", &title)?;
    sheet.merge_range(
        1,
        0,
        1,
        8,
        &format!("导出时间：{}", Local::now().format("%Y-%m-%d %H:%M")),
        &meta,
    )?;
    sheet.merge_range(2, 0, 2, 8, &format!("记录数量：{}", records.len()), &meta)?;

    let headers = [
        "序号",
        "项目名称",
        "工作分类",
        "开始时间",
        "截止时间",
        "持续天数",
        "完成情况",
        "完成时间",
        "颜色",
    ];
    for (column, label) in headers.iter().enumerate() {
        sheet.write_string_with_format(4, column as u16, *label, &header)?;
    }
    sheet.set_row_height(0, 28.0)?;
    sheet.set_row_height(1, 20.0)?;
    sheet.set_row_height(2, 20.0)?;
    sheet.set_row_height(4, 26.0)?;

    for (offset, record) in records.iter().enumerate() {
        let row = 5 + offset as u32;
        let values = [
            (offset + 1).to_string(),
            record.name.clone(),
            record.category.clone(),
            record.start.format("%Y-%m-%d").to_string(),
            record.end.format("%Y-%m-%d").to_string(),
            record.duration_days().to_string(),
            record.status.clone(),
            record.done_at.clone(),
            record.color.clone(),
        ];
        for (column, value) in values.iter().enumerate() {
            if column == 8 {
                continue;
            }
            let cell_format = if matches!(column, 0 | 3 | 4 | 5 | 7) {
                body.clone().set_align(FormatAlign::Center)
            } else {
                body.clone()
            };
            sheet.write_string_with_format(row, column as u16, value, &cell_format)?;
        }
        let color_cell = body
            .clone()
            .set_background_color(rgb(&record.color))
            .set_font_color(rgb(text_color(&record.color)))
            .set_align(FormatAlign::Center)
            .set_align(FormatAlign::VerticalCenter);
        sheet.write_string_with_format(row, 8, &record.color, &color_cell)?;
    }

    for (column, width) in [8.0, 34.0, 12.0, 14.0, 14.0, 12.0, 44.0, 14.0, 12.0]
        .iter()
        .enumerate()
    {
        sheet.set_column_width(column as u16, *width)?;
    }
    sheet.set_freeze_panes(5, 0)?;
    if !records.is_empty() {
        sheet.autofilter(4, 0, 4 + records.len() as u32, 8)?;
    }
    workbook.save(path)?;
    Ok(())
}

/// Write the period summary workbook (`工作总结`).
pub fn write_summary_xlsx(
    path: &Path,
    label: &str,
    start: NaiveDate,
    end: NaiveDate,
    records: &[Record],
) -> anyhow::Result<()> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("工作总结")?;

    let title = title_format();
    let meta = meta_format();
    let header = header_format();
    let body = body_format();

    sheet.merge_range(0, 0, 0, 6, &format!("{}工作总结", label), &title)?;
    sheet.merge_range(
        1,
        0,
        1,
        6,
        &format!("统计周期：{} 至 {}", start, end),
        &meta,
    )?;
    sheet.merge_range(2, 0, 2, 6, &format!("项目数量：{}", records.len()), &meta)?;
    for (column, label) in [
        "序号",
        "项目名称",
        "工作分类",
        "开始时间",
        "截至时间",
        "持续天数",
        "完成情况",
    ]
    .iter()
    .enumerate()
    {
        sheet.write_string_with_format(4, column as u16, *label, &header)?;
    }
    sheet.set_row_height(0, 28.0)?;
    sheet.set_row_height(4, 26.0)?;

    for (offset, record) in records.iter().enumerate() {
        let row = 5 + offset as u32;
        let values = [
            (offset + 1).to_string(),
            record.name.clone(),
            record.category.clone(),
            record.start.format("%Y-%m-%d").to_string(),
            record.end.format("%Y-%m-%d").to_string(),
            record.duration_days().to_string(),
            record.status.clone(),
        ];
        for (column, value) in values.iter().enumerate() {
            let cell_format = if matches!(column, 0 | 3 | 4 | 5) {
                body.clone().set_align(FormatAlign::Center)
            } else {
                body.clone()
            };
            sheet.write_string_with_format(row, column as u16, value, &cell_format)?;
        }
    }

    for (column, width) in [8.0, 34.0, 12.0, 14.0, 14.0, 12.0, 46.0].iter().enumerate() {
        sheet.set_column_width(column as u16, *width)?;
    }
    sheet.set_freeze_panes(5, 0)?;
    workbook.save(path)?;
    Ok(())
}

fn cell_text(cell: &Data) -> String {
    match cell {
        Data::Empty | Data::Error(_) => String::new(),
        Data::String(text) => text.clone(),
        Data::Int(value) => value.to_string(),
        Data::Float(value) => {
            if value.fract() == 0.0 {
                format!("{value:.0}")
            } else {
                value.to_string()
            }
        }
        Data::Bool(value) => {
            if *value {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Data::DateTime(datetime) => datetime
            .as_datetime()
            .map(|value| value.date().format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
        Data::DateTimeIso(text) => parse_date(text)
            .map(|date| date.format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| text.clone()),
        Data::DurationIso(text) => text.clone(),
    }
}

fn cell_date(cell: &Data) -> Option<NaiveDate> {
    match cell {
        Data::DateTime(datetime) => datetime.as_datetime().map(|value| value.date()),
        Data::DateTimeIso(text) | Data::String(text) => parse_date(text),
        Data::Float(value) => excel_serial_date(*value),
        Data::Int(value) => excel_serial_date(*value as f64),
        _ => None,
    }
}

/// Import a `.xlsx` workbook. The header may be inside the first 30 rows and
/// is located by name, exactly as the original application did.
pub fn import_xlsx(path: &Path, categories: &Categories) -> anyhow::Result<ImportPreview> {
    let mut workbook = open_workbook_auto(path)
        .with_context(|| format!("无法打开 Excel 文件：{}", path.display()))?;
    let range = workbook
        .worksheet_range_at(0)
        .ok_or_else(|| anyhow!("Excel 文件中没有任何工作表"))?
        .map_err(|error| anyhow!("读取 Excel 失败：{error}"))?;
    let rows: Vec<Vec<Data>> = range.rows().map(|row| row.to_vec()).collect();
    let scan_count = rows.len().min(30);
    let mut header_index = None;
    let mut labels: Vec<(String, usize)> = Vec::new();
    for (index, row) in rows.iter().take(scan_count).enumerate() {
        let values: Vec<String> = row
            .iter()
            .map(|cell| cell_text(cell).trim().to_string())
            .collect();
        let has_name = values
            .iter()
            .any(|value| value == "项目名称" || value == "工作内容");
        let has_start = values.iter().any(|value| value.contains("开始"));
        if has_name && has_start {
            header_index = Some(index);
            // A later occurrence overwrites the earlier column mapping; a
            // simple ordered list and a lookup function mirror that behaviour.
            labels = values
                .iter()
                .enumerate()
                .filter(|(_, value)| !value.is_empty())
                .map(|(column, value)| (value.clone(), column))
                .collect();
            break;
        }
    }
    let Some(header_index) = header_index else {
        anyhow::bail!("未找到表头：Excel 需包含“项目名称”和“开始时间”列。");
    };

    let find = |names: &[&str]| -> Option<usize> {
        for name in names {
            if let Some((_, column)) = labels.iter().rev().find(|(label, _)| label == name) {
                return Some(*column);
            }
        }
        for name in names {
            if let Some((_, column)) = labels.iter().find(|(label, _)| label.contains(name)) {
                return Some(*column);
            }
        }
        None
    };

    let name_col = find(&["项目名称", "工作内容", "名称"]);
    let category_col = find(&["工作分类", "分类"]);
    let start_col = find(&["开始时间", "开始日期", "起始时间", "起始日期"]);
    let end_col = find(&[
        "截止时间",
        "截至时间",
        "结束时间",
        "截止日期",
        "截至日期",
        "结束日期",
    ]);
    let status_col = find(&["完成情况", "完成说明", "备注"]);
    let done_at_col = find(&["完成时间", "确认完成时间"]);
    let color_col = find(&["颜色", "条形颜色"]);
    if name_col.is_none() || start_col.is_none() || end_col.is_none() {
        anyhow::bail!("Excel 缺少“项目名称”“开始时间”“截止时间”中的必要列。");
    }

    let get_text = |row: &[Data], column: Option<usize>| -> Option<String> {
        column
            .and_then(|column| row.get(column))
            .map(cell_text)
            .filter(|value| !value.is_empty())
    };
    let get_date = |row: &[Data], column: Option<usize>| -> Option<NaiveDate> {
        column
            .and_then(|column| row.get(column))
            .and_then(cell_date)
    };

    let mut fields = Vec::new();
    for row in rows.iter().skip(header_index + 1) {
        let name = get_text(row, name_col);
        let start = get_date(row, start_col);
        let end = get_date(row, end_col);
        if name.as_deref().map(str::trim).unwrap_or("").is_empty()
            && start.is_none()
            && end.is_none()
        {
            continue;
        }
        fields.push(RawFields {
            name,
            start,
            end,
            status: get_text(row, status_col),
            category: get_text(row, category_col),
            color: get_text(row, color_col),
            done: false,
            done_at: get_date(row, done_at_col),
        });
    }
    let (records, skipped) = normalize_items(fields, categories);
    Ok(ImportPreview {
        records,
        skipped,
        categories: categories.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::parse_date;
    use crate::model::{Categories, DEFAULT_CATEGORIES};

    fn d(value: &str) -> NaiveDate {
        parse_date(value).unwrap()
    }

    fn sample_records() -> Vec<Record> {
        vec![
            Record {
                id: 1,
                name: "测试项目 A".to_string(),
                start: d("2026-08-01"),
                end: d("2026-08-03"),
                status: "已完成".to_string(),
                category: "合同".to_string(),
                color: "#087DFF".to_string(),
                done: true,
                done_at: "2026-08-03".to_string(),
            },
            Record {
                id: 2,
                name: "测试项目 B".to_string(),
                start: d("2026-08-05"),
                end: d("2026-08-05"),
                status: "进行中".to_string(),
                category: "日常".to_string(),
                color: "#D54B58".to_string(),
                done: false,
                done_at: String::new(),
            },
        ]
    }

    #[test]
    fn records_workbook_roundtrips() {
        let dir =
            std::env::temp_dir().join(format!("westplan-xlsx-records-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("records.xlsx");
        let records = sample_records();
        write_records_xlsx(&path, &records).unwrap();
        let preview = import_xlsx(&path, &Categories::default()).unwrap();
        assert_eq!(preview.skipped, 0);
        assert_eq!(preview.records.len(), 2);
        assert_eq!(preview.records[0].name, "测试项目 A");
        assert_eq!(preview.records[0].start, d("2026-08-01"));
        assert_eq!(preview.records[0].end, d("2026-08-03"));
        assert_eq!(preview.records[0].category, "合同");
        assert_eq!(preview.records[0].color, DEFAULT_CATEGORIES[0].1);
        assert!(preview.records[0].done);
        assert_eq!(preview.records[0].done_at, "2026-08-03");
        assert!(!preview.records[1].done);
        assert_eq!(preview.records[1].done_at, "");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn summary_workbook_contains_expected_sheet_and_dates() {
        let dir =
            std::env::temp_dir().join(format!("westplan-xlsx-summary-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("summary.xlsx");
        let records = sample_records();
        write_summary_xlsx(&path, "本周", d("2026-08-01"), d("2026-08-07"), &records).unwrap();
        let mut workbook = open_workbook_auto(&path).unwrap();
        let names = workbook.sheet_names();
        assert_eq!(names, vec!["工作总结"]);
        let range = workbook.worksheet_range("工作总结").unwrap();
        let title = cell_text(&range[(0, 0)]);
        assert_eq!(title, "本周工作总结");
        assert_eq!(cell_text(&range[(5, 1)]), "测试项目 A");
        assert_eq!(cell_text(&range[(5, 5)]), "3");
        let _ = std::fs::remove_dir_all(dir);
    }
}
