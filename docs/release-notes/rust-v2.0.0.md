# Rust 重构版 v2.0.0

这是「西部计划工作记录器」的 Rust 原生重写版本，并首次包含独立的 **程序速度对比** 可视化工具。此 Release 对应 tag `rust-v2.0.0`。

## 下载资产

| 文件 | 内容 |
|---|---|
| `WestPlanRecorder-Rust-Windows-v2.0.0.zip` | Rust 记录器 exe + 演示记录 + 空白 API Key 设置 + 使用说明 |
| `SpeedCompare-Rust-Windows-v2.0.0.zip` | 程序速度对比 exe + fast/slow 演示程序 + 使用说明 |
| `WestPlanToolkit-Rust-Windows-v2.0.0.zip` | 以上两个程序、README、说明文档与截图 |

运行环境：Windows 10/11 x64，无需安装 Python 或 .NET。

## 记录器更新

- Python 版全部功能迁移到 Rust：记录增删改、确认完成及超期顺延、分类与自选颜色、周/月/季度/全部筛选、16 个季度选项与周/年度总结。
- egui 原生自绘甘特图：固定项目列和日期表头，Ctrl+滚轮缩放、Shift 横向滚动、今日虚线与完成勾选。
- JSON、Excel `.xlsx` 导入导出；兼容旧数据字段与分类推断规则。
- 本周 / 本年度 / 指定季度总结：Excel 明细，或 DeepSeek 生成正文后导出 Word（正文 + 附表）。
- 绿色单文件 exe，通常 6 MB 左右，启动不依赖 Python 解释器。

## 新增：程序速度对比

- 选择或拖入两个 `.exe`，可选命令参数、工作目录，测量从启动到退出的端到端耗时。
- 1–100 轮，默认 5 轮测量 + 1 轮预热；交替 A/B 顺序；超时保护；可随时停止。
- 统计平均值、中位数、最小值、最大值、总体标准差、加速比与减少百分比。
- 平均耗时横向对比图、逐轮趋势折线图、逐轮明细表、带 BOM 的 CSV 报告。
- Windows Job Object 在超时/取消时终止完整子进程树；仅退出码 0 的轮次计入统计。
- 随包附带确定性的 `fast.exe` / `slow.exe` 示例，可直接体验。

## 隐私与说明

- 本 Release 的所有包只包含合成演示记录；设置文件中的 `api_key` 为空。不会包含原始真实记录或原设置文件中的 API Key。
- 首次使用 AI 总结前，请在“设置”填入自己的 DeepSeek API Key，或设置环境变量 `DEEPSEEK_API_KEY`。
- 为保证公开仓库安全，Android 的原始签名库和本地私人记录均未上传。
- 自动化测试 30 项通过；生成的 Excel 通过 `openpyxl`，Word 通过 `python-docx` 交叉校验。未发起真实 DeepSeek 请求，也未逐按钮进行桌面鼠标回放，建议首次用小周期数据试导出。

## 相关链接

- 仓库主页：<https://github.com/xuanqingdaoren/westplan-work-recorder>
- 技术说明：[docs/rust-rewrite.md](https://github.com/xuanqingdaoren/westplan-work-recorder/blob/main/docs/rust-rewrite.md)
- 博客文章：<https://xuanqingdaoren.github.io/2026/12/23/westplan-rust-speed-compare/>
- 旧版 Python：Release `python-v1.0.0`；Android / 网页版：Release `android-v1.0.0`

许可证：Rust 重写部分为 MIT License；原始 Python / Android / 网页版权归原作者。
