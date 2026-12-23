//! A small, dependency-light WordprocessingML writer used for AI work summaries.
//!
//! The generated OOXML package opens in Microsoft Word and WPS. Report body
//! paragraphs use 12 pt 宋体, 1.5 line spacing and a two-character first-line
//! indent; an appendix table mirrors the records included in the period.

use crate::model::Record;
use anyhow::Context;
use chrono::{Local, NaiveDate, Utc};
use std::fs::File;
use std::io::Write;
use std::path::Path;
use zip::write::FileOptions;
use zip::{CompressionMethod, ZipWriter};

fn xml_escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\t' | '\n' | '\r' => escaped.push(ch),
            c if c >= '\u{20}' => escaped.push(c),
            _ => {}
        }
    }
    escaped
}

fn run_xml(text: &str, bold: bool, size: u32, color: Option<&str>) -> String {
    let parts: Vec<String> = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .map(|line| format!("<w:t xml:space=\"preserve\">{}</w:t>", xml_escape(line)))
        .collect();
    format!(
        "<w:r><w:rPr><w:rFonts w:ascii=\"宋体\" w:hAnsi=\"宋体\" w:eastAsia=\"宋体\" w:cs=\"宋体\"/>{}{}{}<w:sz w:val=\"{}\"/><w:szCs w:val=\"{}\"/></w:rPr>{}</w:r>",
        if bold { "<w:b/><w:bCs/>" } else { "" },
        color
            .map(|value| format!("<w:color w:val=\"{value}\"/>"))
            .unwrap_or_default(),
        "",
        size,
        size,
        parts.join("<w:br/>")
    )
}

fn paragraph_xml(properties: &str, runs: &str) -> String {
    format!("<w:p><w:pPr>{properties}</w:pPr>{runs}</w:p>")
}

fn table_cell_xml(width: u32, text: &str, bold: bool, centered: bool, shaded: bool) -> String {
    let fill = if shaded {
        "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"EAF3FF\"/>"
    } else {
        ""
    };
    format!(
        "<w:tc><w:tcPr><w:tcW w:w=\"{}\" w:type=\"dxa\"/>{}</w:tcPr>{}</w:tc>",
        width,
        fill,
        paragraph_xml(
            &format!(
                "<w:spacing w:before=\"0\" w:after=\"0\" w:line=\"260\" w:lineRule=\"auto\"/><w:jc w:val=\"{}\"/><w:rPr><w:rFonts w:ascii=\"宋体\" w:hAnsi=\"宋体\" w:eastAsia=\"宋体\"/><w:sz w:val=\"21\"/></w:rPr>",
                if centered { "center" } else { "left" }
            ),
            &run_xml(text, bold, 21, None)
        )
    )
}

fn build_document_xml(
    label: &str,
    start: NaiveDate,
    end: NaiveDate,
    text: &str,
    records: &[Record],
) -> String {
    let mut body = String::new();
    body.push_str(&paragraph_xml(
        "<w:spacing w:after=\"180\"/><w:jc w:val=\"center\"/>",
        &run_xml(&format!("{}工作总结", label), true, 44, None),
    ));
    body.push_str(&paragraph_xml(
        "<w:spacing w:after=\"240\"/><w:jc w:val=\"center\"/>",
        &run_xml(
            &format!("统计周期：{} 至 {}", start, end),
            false,
            21,
            Some("606060"),
        ),
    ));
    for block in text.lines() {
        let block = block.trim();
        if block.is_empty() {
            continue;
        }
        body.push_str(&paragraph_xml(
            "<w:spacing w:line=\"360\" w:lineRule=\"auto\"/><w:ind w:firstLine=\"480\"/>",
            &run_xml(block, false, 24, None),
        ));
    }
    // One blank paragraph separates the report and its appendix.
    body.push_str("<w:p/>");
    body.push_str(&paragraph_xml(
        "<w:spacing w:before=\"120\" w:after=\"100\"/><w:keepNext/>",
        &run_xml("附表：项目记录", true, 24, None),
    ));

    let widths: [u32; 6] = [620, 2500, 1100, 1280, 1280, 2260];
    let headers = [
        "序号",
        "项目名称",
        "工作分类",
        "开始时间",
        "截至时间",
        "完成情况",
    ];
    let border = "<w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>\
<w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>\
<w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>\
<w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>\
<w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>\
<w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>";
    body.push_str("<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblBorders>");
    body.push_str(border);
    body.push_str("</w:tblBorders><w:tblLayout w:type=\"fixed\"/></w:tblPr><w:tblGrid>");
    for width in widths {
        body.push_str(&format!("<w:gridCol w:w=\"{width}\"/>"));
    }
    body.push_str("</w:tblGrid><w:tr><w:trPr><w:tblHeader/></w:trPr>");
    for (index, header) in headers.iter().enumerate() {
        body.push_str(&table_cell_xml(widths[index], header, true, true, true));
    }
    body.push_str("</w:tr>");

    for (index, record) in records.iter().enumerate() {
        body.push_str("<w:tr>");
        let values = [
            (index + 1).to_string(),
            record.name.clone(),
            record.category.clone(),
            record.start.format("%Y-%m-%d").to_string(),
            record.end.format("%Y-%m-%d").to_string(),
            record.status.clone(),
        ];
        for (column, value) in values.iter().enumerate() {
            let centered = matches!(column, 0 | 2 | 3 | 4);
            body.push_str(&table_cell_xml(
                widths[column],
                value,
                false,
                centered,
                false,
            ));
        }
        body.push_str("</w:tr>");
    }
    body.push_str("</w:tbl>");
    body.push_str(
        "<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr>",
    );
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{}</w:body></w:document>",
        body
    )
}

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
  <Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>
</Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/>
</Relationships>"#;

const DOCUMENT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="宋体" w:hAnsi="宋体" w:eastAsia="宋体" w:cs="宋体"/><w:sz w:val="24"/><w:szCs w:val="24"/><w:lang w:val="en-US" w:eastAsia="zh-CN"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>
</w:styles>"#;

fn build_core_xml(label: &str) -> String {
    let timestamp = Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:dcmitype=\"http://purl.org/dc/dcmitype/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{}工作总结</dc:title><dc:creator>西部计划工作记录器</dc:creator><cp:lastModifiedBy>西部计划工作记录器</cp:lastModifiedBy><dcterms:created xsi:type=\"dcterms:W3CDTF\">{}</dcterms:created><dcterms:modified xsi:type=\"dcterms:W3CDTF\">{}</dcterms:modified></cp:coreProperties>",
        xml_escape(label),
        timestamp,
        timestamp
    )
}

const APP_PROPS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes">
  <Application>西部计划工作记录器</Application>
  <AppVersion>2.0000</AppVersion>
</Properties>"#;

/// Write a complete `.docx` summary. `text` is the AI-generated body; every
/// non-empty line becomes an indented body paragraph.
pub fn write_summary_docx(
    path: &Path,
    label: &str,
    start: NaiveDate,
    end: NaiveDate,
    text: &str,
    records: &[Record],
) -> anyhow::Result<()> {
    let file =
        File::create(path).with_context(|| format!("无法创建 Word 文件：{}", path.display()))?;
    let mut zip = ZipWriter::new(file);
    let options = FileOptions::default().compression_method(CompressionMethod::Deflated);
    let files: [(&str, Vec<u8>); 7] = [
        ("[Content_Types].xml", CONTENT_TYPES.as_bytes().to_vec()),
        ("_rels/.rels", ROOT_RELS.as_bytes().to_vec()),
        (
            "word/document.xml",
            build_document_xml(label, start, end, text, records).into_bytes(),
        ),
        ("word/styles.xml", STYLES.as_bytes().to_vec()),
        (
            "word/_rels/document.xml.rels",
            DOCUMENT_RELS.as_bytes().to_vec(),
        ),
        ("docProps/core.xml", build_core_xml(label).into_bytes()),
        ("docProps/app.xml", APP_PROPS.as_bytes().to_vec()),
    ];
    for (name, bytes) in files {
        zip.start_file(name, options)
            .with_context(|| format!("写入 Word 部件失败：{name}"))?;
        zip.write_all(&bytes)?;
    }
    zip.finish()?;
    // Record the local-time export in the log only through the file timestamp.
    let _ = Local::now();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::parse_date;
    use std::io::Read;

    fn read_part(path: &Path, part: &str) -> String {
        let file = File::open(path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut content = String::new();
        archive
            .by_name(part)
            .unwrap()
            .read_to_string(&mut content)
            .unwrap();
        content
    }

    #[test]
    fn generated_docx_has_report_body_and_appendix_table() {
        let dir = std::env::temp_dir().join(format!("westplan-docx-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("report.docx");
        let record = Record {
            id: 1,
            name: "含有<特殊> & 字符的项目".to_string(),
            start: parse_date("2026-08-01").unwrap(),
            end: parse_date("2026-08-03").unwrap(),
            status: "完成".to_string(),
            category: "合同".to_string(),
            color: "#087DFF".to_string(),
            done: true,
            done_at: "2026-08-03".to_string(),
        };
        write_summary_docx(
            &path,
            "本周",
            record.start,
            record.end,
            "一、总体情况\n\n本周围绕重点工作扎实推进。\n二、下一步打算",
            &[record],
        )
        .unwrap();
        let document = read_part(&path, "word/document.xml");
        assert!(document.contains("本周工作总结"));
        assert!(document.contains("一、总体情况"));
        assert!(document.contains("本周围绕重点工作扎实推进。"));
        assert!(!document.contains("三、不存在的段落"));
        assert!(document.contains("<w:tbl>"));
        assert!(document.contains("附表：项目记录"));
        assert!(document.contains("含有&lt;特殊&gt; &amp; 字符的项目"));
        assert!(document.contains("w:firstLine=\"480\""));
        let archive_file = File::open(&path).unwrap();
        let mut archive = zip::ZipArchive::new(archive_file).unwrap();
        for name in [
            "[Content_Types].xml",
            "_rels/.rels",
            "word/document.xml",
            "word/styles.xml",
            "word/_rels/document.xml.rels",
            "docProps/core.xml",
            "docProps/app.xml",
        ] {
            assert!(archive.by_name(name).is_ok(), "missing {name}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
