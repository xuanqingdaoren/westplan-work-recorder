//! Generate small, synthetic exports for inspecting Excel/Word compatibility.
//!
//! Usage: cargo run -p recorder-core --example export_demo -- <output-dir>

use chrono::NaiveDate;
use recorder_core::{
    export_records_json, write_records_xlsx, write_summary_docx, write_summary_xlsx, Categories,
    Record,
};
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let output = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("demo-exports"));
    std::fs::create_dir_all(&output)?;
    let categories = Categories::default();
    let records = vec![
        Record {
            id: 1,
            name: "示例：项目资料整理".to_string(),
            start: NaiveDate::from_ymd_opt(2026, 8, 3).unwrap(),
            end: NaiveDate::from_ymd_opt(2026, 8, 5).unwrap(),
            status: "已完成资料归档与目录核对".to_string(),
            category: "日常".to_string(),
            color: "#D54B58".to_string(),
            done: true,
            done_at: "2026-08-05".to_string(),
        },
        Record {
            id: 2,
            name: "示例：合作协议会签".to_string(),
            start: NaiveDate::from_ymd_opt(2026, 8, 4).unwrap(),
            end: NaiveDate::from_ymd_opt(2026, 8, 7).unwrap(),
            status: "正在征求相关单位意见".to_string(),
            category: "合同".to_string(),
            color: "#087DFF".to_string(),
            done: false,
            done_at: String::new(),
        },
    ];
    export_records_json(&output.join("demo-records.json"), &records, &categories)?;
    write_records_xlsx(&output.join("demo-records.xlsx"), &records)?;
    write_summary_xlsx(
        &output.join("demo-summary.xlsx"),
        "本周",
        NaiveDate::from_ymd_opt(2026, 8, 3).unwrap(),
        NaiveDate::from_ymd_opt(2026, 8, 9).unwrap(),
        &records,
    )?;
    let body = "一、总体情况\n本周围绕资料整理和协议会签两项工作，按计划扎实推进各项任务。\n二、主要工作与成效\n完成项目资料归档，并按流程推进合作协议征求意见。\n三、存在不足\n个别沟通环节还可以进一步提前。\n四、下一步打算\n继续跟进未完成事项，及时更新工作记录。";
    write_summary_docx(
        &output.join("demo-summary.docx"),
        "本周",
        NaiveDate::from_ymd_opt(2026, 8, 3).unwrap(),
        NaiveDate::from_ymd_opt(2026, 8, 9).unwrap(),
        body,
        &records,
    )?;
    println!("demo exports written to {}", output.display());
    Ok(())
}
