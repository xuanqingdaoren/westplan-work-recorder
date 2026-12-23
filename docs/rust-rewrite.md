# Rust 重写说明：记录器与程序速度对比工具

本文档记录把 Python「西部计划工作记录器」重写为 Rust 原生桌面程序的设计、兼容性、验证和已知边界，同时说明新增的「程序速度对比」工具。

## 1. 交付了什么

| 程序 | 所在位置 | 发布 |
|---|---|---|
| 西部计划工作记录器（Rust） | `rust/apps/recorder` | [rust-v2.0.0](https://github.com/xuanqingdaoren/westplan-work-recorder/releases/tag/rust-v2.0.0) |
| 程序速度对比（Rust） | `rust/apps/speed-compare` | 同上 |
| 核心业务库 | `rust/crates/recorder-core` | 记录器日期、存储、导入导出、DOCX、AI 请求 |
| 基准测试库 | `rust/crates/speed-core` | 进程执行、Job Object、统计与 CSV |
| 旧版 Python 桌面程序 | `python/` | [python-v1.0.0](https://github.com/xuanqingdaoren/westplan-work-recorder/releases/tag/python-v1.0.0) |
| Android / 网页版 | `android/`、`web/` | [android-v1.0.0](https://github.com/xuanqingdaoren/westplan-work-recorder/releases/tag/android-v1.0.0) |

原始 Python 版、Android/网页版仍然保留在同一个仓库；三者分别有独立的 Release，不互相覆盖。

## 2. 为什么重写

旧版已经可用，但继续加功能有几个阻力：Tkinter 自绘甘特图的刷新与高 DPI 细节需要大量手工处理；打包产物依赖 Python 运行时目录；想把“流程标杆测试”做成可视化工具时，Python 侧也需要额外运行时。

重写目标不是逐行翻译，而是保持用户可见行为，同时得到：

1. **绿色单文件**：Rust + egui 编译后各自一个 exe，无 Python 依赖。
2. **更清晰的分层**：业务规则进入 `recorder-core`，界面只负责状态、绘制和交互；后续可以被 CLI 或测试复用。
3. **原生运行**：不启动解释器，进程启动快，文件选择、字体和高 DPI 使用原生路径。
4. **可以测量速度**：用同一套 Rust 工程实践写一个子进程计时、统计和图表工具。

## 3. 记录器功能对照

| Python 原版 | Rust 版 |
|---|---|
| 工作记录新增、修改、删除 | 左侧表单 + 三按钮；删除二次确认，修改有回填和取消 |
| 起止日期校验、禁止倒挂 | `chrono` 解析多种旧日期格式；非法与倒挂提示 |
| 确认完成、写完成时间、超期顺延 | 保留；已完成后按钮变为“更新完成时间” |
| Tkinter 画布甘特图 | egui 自绘：固定项目列和日期表头、月分组、日期刻度、今日虚线、完成勾选 |
| Ctrl+滚轮缩放、Shift 横向、滚轮纵向 | 保留；缩放以指针位置为锚点，范围 4–160 px/天 |
| 本周 / 本月 / 本季度 / 全部筛选 | 保留，按 8 月 1 日起算的工作年度划分季度 |
| 工作分类、新建分类和颜色 | 内置调色盘 + HEX 输入 + 分类预览；同名分类更新颜色并同步记录 |
| DeepSeek Key、提示词、恢复默认 | 保留；Key 默认以圆点遮蔽，可切换显示；Key 优先取设置，其次环境变量 `DEEPSEEK_API_KEY` |
| JSON 导入（数组或 `{records,categories}`） | 保留，合并分类元数据，追加/替换前确认，重新编号 ID |
| Excel `.xlsx` 导入 | 保留：前 30 行按表头定位，兼容别名，支持文本和日期单元格 |
| 导出完整 JSON / 带样式 Excel | 保留；JSON 仍为 version 2 字段结构 |
| 周 / 年度 / 季度 Excel 总结 | 保留，输出“工作总结”工作表与冻结表头 |
| DeepSeek 生成 Word 总结 | 保留请求模型、请求体、`temperature`、`max_tokens`；`ureq` 在后台线程调用，进度窗口可后台运行 |
| 自动迁移分类、按关键词推断 | 保留，5 组关键词匹配顺序一致 |
| 异常日志 | 保留：panic hook 追加写到程序目录 `.log` |

### 数据兼容细节

- 主记录数组字段：`id/name/start/end/status/category/color/done/done_at`。日期写为 `YYYY-MM-DD`。
- 导出 JSON：`{app:"西部计划工作记录器", version:2, exported_at, categories, records}`。
- 设置文件：`api_key`、`prompt`，可选 `categories` 映射。
- 旧记录没有分类时按以下顺序推断：标书 → 清欠 → 志愿者服务 → 活动 → 合同 → 日常 → 其他。
- 工作年度：8 月 1 日至次年 7 月 31 日；季度：8–10、11–1、2–4、5–7 月。
- 主文件先写临时文件再原子替换，降低写一半时断电损坏的风险。

## 4. Rust 版界面实现

`apps/recorder` 使用 `eframe 0.29` 和 `egui 0.29`，纯 Rust 即时模式 GUI。界面由三部分组成：

- **顶部栏**：应用标记、导入/导出菜单、设置、后台 AI 任务状态。
- **左侧编辑滚动区**：记录表单、分类选择、操作按钮、选中详情、季度选择与总结导出。
- **右侧工作区**：筛选分段按钮、统计标题、`GanttView`。

甘特图没有用现成控件，而是自绘：

1. 用 `ScrollArea::both().show_viewport` 只接收当前可见矩形。
2. 时间轴按 `低日期 - 4 天` 到 `高日期 + 6 天` 展开；筛选时按周期边界加 1 天边距。
3. 先画背景、月份带、日期刻度与今日线，再只绘制可见行的条形。
4. 左侧标签列与表头在滚动后使用相同的屏幕坐标重新画，形成固定列和表头。
5. 鼠标缩放时把 `(指针位置 + 当前偏移) / 旧日宽` 换算成锚点日期，使指针下的日期保持不动。
6. 条形上的完成勾选用两段折线绘制，避免某些粗体字体没有 `✓` 字形时显示问号。

图标由 `rust/tools/make_icons.py` 生成多尺寸 ICO/PNG，构建脚本通过 `winresource` 写入 exe，并作为 egui 窗口图标加载。

## 5. 导入导出与 AI

### Excel

- `calamine 0.26` 读取第一个工作表，扫描前 30 行寻找同时含“项目名称/工作内容”和含“开始”的列。
- 支持的表头别名：项目名称、工作内容、名称；开始时间/日期；截止、截至、结束时间/日期；完成情况、完成说明、备注；完成时间、确认完成时间；颜色、条形颜色。
- `rust_xlsxwriter 0.79` 写出带标题、说明、表头样式、边框、列宽和冻结窗格的 `.xlsx`；记录表另加自动筛选与颜色填充。

### Word（OOXML）

`recorder-core::docx` 不依赖 Office：

- 生成 `[Content_Types].xml`、关系部件、`word/document.xml`、`word/styles.xml`、核心属性和应用属性，压缩成 `.docx`。
- 正文 12 pt 宋体、1.5 倍行距、首行缩进 24 pt；标题居中；日期信息居中。
- 文末附 6 列项目表（序号、项目名称、工作分类、开始时间、截至时间、完成情况）。
- 所有文本做 XML 转义，过滤非法控制字符；换行转换为 `<w:br/>`。
- 用 `python-docx` 打开生成文件校验段落、表格与样式，不只做 ZIP 完整性检查。

### DeepSeek

- 端点、请求体、模型、`temperature` 和 `max_tokens` 与旧版一致。
- 用户消息先列统计周期和项目清单，再拼接设置中的提示词；支持 `{label}`、`{start}`、`{end}`、`{count}` 占位符。
- 请求失败时显示 HTTP 状态与响应摘要，不把 API Key 写入日志或错误文本。
- **没有在自动化验证中发起真实的计费请求**；请在设置自己的 Key 后，从小到大周期实际试用。

## 6. 程序速度对比工具

### 交互

- A/B 两张程序卡片：路径、命令参数、工作目录；路径支持输入、原生文件对话框和拖拽。
- 参数解析支持单引号、双引号与双引号内的反斜杠转义；脚本类程序传入解释器 + 脚本路径。
- 测试参数：1–100 轮、单次超时 0.1–3600 秒、预热开关、交替顺序、隐藏子窗口。
- 运行中显示进度条、已结束项数、当前阶段/轮次/程序；`停止测试` 立即设置取消标志。
- 完成后自动滚动到结果区，含结论横幅、A/B 统计卡片、平均耗时对比、逐轮趋势与明细表；可导出 CSV。

### 计时口径与公平性

- 计时从 `Command::spawn` 前开始，到 `try_wait` 得到退出状态结束，覆盖进程创建开销。
- 两个程序严格串行；未开启交替时始终 A 后 B，开启后偶数轮 B 后 A。
- 预热默认 1 轮、每程序一次，不计入统计。
- 仅退出码为 0 的测量轮次进入统计；失败样本保留错误原因，但不进入均值与图表。
- `mean = sum/N`，`median` 为排序中位数，`std_dev` 为总体标准差（除以 N）。
- 加速比 = 较慢均值 / 较快均值；耗时减少百分比 =（较慢 − 较快）/ 较慢 × 100%。
- 表格差值为 `A − B`，负数表示 A 本轮更快。

### Windows 进程树控制

- `windows-sys` 创建 Job Object，设置 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`，将子进程加入。
- 超时或取消时调用 `TerminateJobObject`，关闭句柄时同样触发清理。
- 加入 Job 失败（例如受限制的父作业）时回退到 `taskkill /PID <pid> /T /F` 与 `Child::kill`。
- `stdin/stdout/stderr` 均重定向空设备，避免管道阻塞，也避免控制台输出干扰计时。
- `CREATE_NO_WINDOW` 可隐藏控制台窗口；GUI 程序的窗口行为仍由程序自身决定。

### 代码划分

- `speed-core` 不依赖 egui，`execute_program`、`run_benchmark`、`summarize`、`write_report_csv` 可以在测试或其他前端直接使用。
- `apps/speed-compare` 负责表单状态、事件轮询、卡片、统计表与图表。`charts.rs` 用 `Painter` 自绘两张图，不引入绘图库。
- CSV 带 UTF-8 BOM，字段做逗号/引号/换行转义，可直接用 Excel 打开。

## 7. 工程结构

```text
rust/
├─ Cargo.toml / Cargo.lock
├─ crates/
│  ├─ recorder-core/   日期、记录、设置、JSON、Excel、DOCX、DeepSeek
│  └─ speed-core/      子进程执行、Job Object、统计、CSV
├─ apps/
│  ├─ recorder/        RecorderApp、GanttView、主题与图标
│  └─ speed-compare/   SpeedApp、均值条图、逐轮折线、主题
├─ tools/
│  ├─ package.ps1      发布构建与打包
│  ├─ make_icons.py    图标生成
│  ├─ make_demo_data.py 合成演示数据
│  └─ fixtures/        fast / slow / sleepy 等测试辅助程序
├─ demo-data/          合成记录 + 空白 Key 设置
├─ packaging/          随包速查说明
└─ LICENSE             MIT（Rust 重写部分）
```

依赖：`eframe 0.29`、`rfd 0.15`、`calamine 0.26`、`rust_xlsxwriter 0.79`、`ureq 2.12`、`chrono`、`serde`、`serde_json`、`zip 0.6`、`windows-sys 0.59`、`winresource 0.1`。版本由 `Cargo.lock` 固定。

## 8. 构建、打包与测试

环境：Windows 10/11 x64、Rust stable（本次验证 1.100.1）、MSVC 链接器与 Windows SDK（`rc.exe` 用于 exe 图标，缺失时构建脚本警告并跳过图标）。

```powershell
cd rust
cargo test --workspace
cargo build --release -p westplan-recorder -p speed-compare
powershell -ExecutionPolicy Bypass -File .\tools\package.ps1 -SkipBuild
```

`package.ps1` 生成绿色目录与 zip 到仓库根目录的 `dist/`（该目录被 `.gitignore` 忽略），包含合成演示记录与空 `api_key` 设置，不读取任何真实个人数据。

验证记录：

- `cargo test --workspace` **30 项全部通过**：`recorder-core` 18 项、`speed-core` 12 项。
- 速度核心测试包含真实子进程：交替顺序、退出码非 0、较慢程序识别、超时终止、取消终止与耗时断言。
- 生成的两个 Excel 文件由 `openpyxl 3.1.5` 打开：工作表名、行列数量、冻结窗格 `A6`、自动筛选 `A5:I7` 均正确。
- 生成的 Word 由 `python-docx` 打开：标题、正文段落和 3 行 × 6 列的附表解析正确。
- 三个发布 ZIP 经过 `testzip` 与 SHA-256 检查。
- 发布可执行文件做过启动存活检查；UI 截图通过 Debug 构建内置截图钩子生成。

未执行或不保证：

- 未发起真实 DeepSeek 请求；实际 Key 权限、余额与网络需自行验证。
- 未进行逐按钮真实鼠标键盘自动化回放；交互逻辑主要靠业务测试、编译检查与界面渲染截图覆盖。
- 自动截图验证使用 Windows 微软雅黑；其它系统若缺少中文字体可能显示回退字形（发布包面向 Windows）。

## 9. 安全边界与公开仓库脱敏

- 本仓库不包含任何真实工作记录；`rust/demo-data` 和 `python/samples` 都是脚本合成的演示数据。
- 旧设置中的真实 DeepSeek API Key 未上传；发布包设置里 `api_key` 为空。
- Android 签名库 `westplan.jks` 未上传。公开的 APK 是 Debug 签名体验包；正式分发请使用你自己的发布签名并把凭据放进环境变量或密钥管理服务。
- 请不要把本地 `西部计划工作记录.json`、`西部计划工作记录器.settings.json`、keystore 或 `.env` 提交进版本库。
- AI 导出会把所选周期记录发送给 DeepSeek，涉密或敏感内容请先评估。

## 10. 已知边界与后续

- Excel 只处理 `.xlsx`，不支持旧 `.xls`；不支持复杂公式/合并表格的导入。
- 数据在多设备间不同步；Rust 版没有实现云同步，网页版数据在各自浏览器。
- Rust 版记录器默认界面为 Windows 字体，打包为 Windows x64；源代码在其他平台编译需要对应系统字体和平台适配。
- 速度对比比较的是实际墙钟时间，结果会受磁盘缓存、电源模式、后台负载影响；多次测量并看中位数、最小值与波动比单次结果更可靠。
- 后续可扩展：文档导入、统计图、项目附件、CSV 自定义列、批量导出和 CI 自动打包。
