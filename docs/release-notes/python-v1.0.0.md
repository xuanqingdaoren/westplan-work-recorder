# Python 桌面版 v1.0.0

「西部计划工作记录器」的原始 Python + Tkinter + tkwin11 桌面版，对应 tag `python-v1.0.0`。这是 Rust 重写之前的稳定旧版本，保留给需要与旧数据、旧环境配合使用的场景。

## 下载资产

- `WestPlanRecorder-Python-Windows-v1.0.0.zip`：Windows x64 绿色包，包含 PyInstaller 打包的 exe、`_internal` 运行时、合成演示记录、空白 API Key 设置、Python 版使用说明。

## 主要功能

- 左侧录入开始时间、截至时间、项目名称、完成情况和工作分类；右侧 Tkinter 画布甘特图展示时间跨度。
- 支持甘特图 Ctrl + 滚轮缩放、横向/纵向滚动、分类色条、今日标记和完成勾选。
- 本周 / 本月 / 本季度 / 全部筛选，按 8 月 1 日起算工作年度。
- 工作分类管理（自定义颜色）、确认完成（超期自动顺延截止日期）。
- JSON 与 Excel `.xlsx` 导入导出；JSON 支持记录数组或包含 `records/categories` 的包装格式。
- 按本周、本年度、指定季度导出 Excel 总结或 DeepSeek 生成的 Word 总结。
- API Key 读取顺序：程序目录设置文件 → 环境变量 `DEEPSEEK_API_KEY`。

## 技术栈

Python 3.14、Tkinter、tkwin11、openpyxl、python-docx、requests；Windows 构建使用 PyInstaller。源码与打包 spec 在仓库 `python/` 目录。

## 安全与兼容性

- 包内只有脚本合成的演示数据和 `api_key` 为空的设置文件；不包含任何真实工作记录或原始 API Key。
- 旧版与 Rust v2.0.0 读写相同的主记录字段，两版数据可互相迁移；Rust 版的导入同时兼容 Python 版导出 JSON。
- 原始 Python 版仍使用 Windows 字体与 Tk 控件，需要 Windows x64 桌面环境。

## 相关链接

- 仓库主页：<https://github.com/xuanqingdaoren/westplan-work-recorder>
- Python 说明：[python/README.md](https://github.com/xuanqingdaoren/westplan-work-recorder/blob/main/python/README.md)
- Rust 重构版（推荐）：Release `rust-v2.0.0`
- Android / 网页版：Release `android-v1.0.0`
