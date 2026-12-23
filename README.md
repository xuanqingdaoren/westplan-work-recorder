# 西部计划工作记录器 · WestPlan Work Recorder

> 把杂乱的志愿服务工作记录，变成时间轴上清晰可见的甘特图与一份可交付的总结。

这是一个面向西部计划志愿者的工作台账工具：录入项目名称、起止日期、完成情况和分类，用甘特图查看工作节奏，再按周、季度或工作年度导出工作总结。项目包含 **Python 桌面版、Android / 网页版、Rust 原生重写版**，以及配套的 **程序速度对比工具**。

[![Rust 重写版](https://img.shields.io/badge/Rust-v2.0.0-2563eb?style=flat-square&logo=rust)](https://github.com/xuanqingdaoren/westplan-work-recorder/releases/tag/rust-v2.0.0)
[![Python 版](https://img.shields.io/badge/Python-v1.0.0-3776ab?style=flat-square&logo=python)](https://github.com/xuanqingdaoren/westplan-work-recorder/releases/tag/python-v1.0.0)
[![Android / Web 版](https://img.shields.io/badge/Android%20%2F%20Web-v1.0.0-3ddc84?style=flat-square&logo=android)](https://github.com/xuanqingdaoren/westplan-work-recorder/releases/tag/android-v1.0.0)
[![Rust License](https://img.shields.io/badge/Rust%20License-MIT-22c55e?style=flat-square)](rust/LICENSE)

博客文章：[把 Python 工作记录器重写成 Rust，还顺手做了一个双程序速度对比工具](https://xuanqingdaoren.github.io/2026/12/23/westplan-rust-speed-compare/)

## 选择哪个版本

同一个仓库，三种发布，按需下载：

| 版本 | Release | 平台 | 推荐资产 |
|---|---|---|---|
| **Rust 重写版**（推荐） | [rust-v2.0.0](https://github.com/xuanqingdaoren/westplan-work-recorder/releases/tag/rust-v2.0.0) | Windows 10/11 x64，绿色便携 | `WestPlanRecorder-Rust-Windows-v2.0.0.zip` |
| 程序速度对比工具 | 同上 | Windows 10/11 x64 | `SpeedCompare-Rust-Windows-v2.0.0.zip` |
| Rust 工具套件 | 同上 | 记录器 + 速度对比 + 文档 + 示例程序 | `WestPlanToolkit-Rust-Windows-v2.0.0.zip` |
| **Python 桌面版** | [python-v1.0.0](https://github.com/xuanqingdaoren/westplan-work-recorder/releases/tag/python-v1.0.0) | Windows x64 | `WestPlanRecorder-Python-Windows-v1.0.0.zip` |
| **Android / 网页版** | [android-v1.0.0](https://github.com/xuanqingdaoren/westplan-work-recorder/releases/tag/android-v1.0.0) | Android 7.0+（API 24+）；网页版任意现代浏览器 | `WestPlanRecorder-Android-v1.0.0.apk`、`WestPlanRecorder-Web-v1.0.0.html` |

所有发布包内的记录均为**合成演示数据**，`api_key` 为空。正式使用时可以直接编辑、导入自己的 JSON，或在设置里填入自己的 DeepSeek API Key。**本仓库不包含任何真实工作记录、API Key 或安卓签名凭据。**

## 界面截图

截图使用合成演示数据采集。

![记录器主界面：左侧记录编辑，右侧甘特图](screenshots/recorder-overview.png)

![程序速度对比结果：结论、统计卡片、折线与逐轮明细](screenshots/speed-result.png)

## 功能亮点

### 西部计划工作记录器

- **录入与校验**：开始时间、截至时间、项目名称、完成情况、工作分类；禁止截至日期早于开始日期。
- **甘特图工作台**：项目列固定、表头固定；普通滚轮纵向滚动，`Shift + 滚轮` 横向滚动，`Ctrl + 滚轮` 缩放时间轴；蓝色虚线标记今天。
- **筛选与周期**：本周、本月、本季度、全部；工作年度从每年 8 月 1 日起算，季度按三个月划分。
- **分类与颜色**：内置合同、清欠、标书、日常、志愿者服务、活动、其他 7 个分类，也可以新建并自选颜色。
- **完成确认**：记录实际完成时间；如果晚于原计划，自动把结束日期顺延到实际完成日。
- **数据迁移**：读取旧版 JSON；支持带 `records/categories` 元数据的导出文件，也支持旧式记录数组。导入可选追加或替换，自动跳过无效行。
- **Excel 导入导出**：表头可在前 30 行内，兼容旧表头别名；导出带样式的记录工作簿或按周期汇总的明细表。
- **工作总结**：本周 / 本年度 / 指定季度（16 个季度选项），可导出 Excel，也可调用 DeepSeek 生成正文后导出 Word 文档（含项目附表）。
- **离线优先**：Python 桌面版和 Rust 版只读写本机 JSON；只有主动点击 Word AI 导出时才会发送所选周期的记录到 DeepSeek。

### 程序速度对比工具

- 选择两个 `.exe`（或直接拖入卡片），可选填命令参数与工作目录。
- 测量两个程序**从进程启动到退出**的墙钟耗时，包含启动开销；严格串行，避免互相抢占 CPU。
- 可设置 1–100 轮，默认 5 轮 + 1 轮预热，支持超时保护、交替先后顺序、隐藏控制台窗口。
- 结果包含平均值、中位数、最小值、最大值、总体标准差、差值、加速比与耗时减少百分比。
- 两张自绘图表：**平均耗时对比**（横条 + 每轮原始点）与**逐轮耗时趋势**（断点表示该轮无有效数据）。
- 仅退出码为 0 的测量轮进入统计；超时、非零退出和失败启动会被标注但不计入均值。
- 停止测试或超时时，Windows Job Object 会终止整个子进程树，并保留已完成的结果。
- 可导出带 BOM 的 CSV 报告，包含参数、汇总指标、逐轮原始数据与失败原因。

## 仓库结构

```text
westplan-work-recorder/
├─ python/                 Python 1.0 桌面版源代码、tkwin11 依赖、打包说明
├─ android/                Android WebView 横屏版源码与 APK 构建脚本（不含签名库）
├─ web/                    单文件离线网页版
├─ rust/                   Rust 工作区：recorder-core / speed-core / 两个 egui 桌面程序
├─ docs/
│  ├─ rust-rewrite.md      Rust 重写、架构、指标口径、构建测试与验证说明
│  └─ release-notes/       三个 Release 的发布说明
├─ screenshots/            合成演示数据截图
└─ README.md
```

## 快速开始

### Rust 版（推荐）

1. 从 [rust-v2.0.0](https://github.com/xuanqingdaoren/westplan-work-recorder/releases/tag/rust-v2.0.0) 下载并解压 `WestPlanRecorder-Rust-Windows-v2.0.0.zip`。
2. 双击 `西部计划工作记录器.exe`。首次打开会带 12 条合成演示记录，可直接修改、删除或导入自己的数据。
3. 数据文件与设置文件位于 exe 同目录；备份、迁移时复制整个文件夹即可。
4. 从设置中填入自己的 DeepSeek API Key（或设置 `DEEPSEEK_API_KEY` 环境变量），再导出 Word 总结。

速度对比工具同理：解压 `SpeedCompare-Rust-Windows-v2.0.0.zip`，双击 `程序速度对比.exe`，选择两个程序后开始测试。随包 `示例程序/fast.exe` 与 `slow.exe` 可直接体验。

从源码构建需要 Rust stable 与 Windows MSVC 工具链：

```powershell
cd rust
cargo test --workspace
cargo build --release -p westplan-recorder -p speed-compare
powershell -ExecutionPolicy Bypass -File .\tools\package.ps1 -SkipBuild
```

### Python 桌面版

解压 [python-v1.0.0](https://github.com/xuanqingdaoren/westplan-work-recorder/releases/tag/python-v1.0.0) 的 `WestPlanRecorder-Python-Windows-v1.0.0.zip`，运行其中的 `西部计划工作记录器.exe`。源码位于 [`python/src/`](python/src/)，使用 tkwin11、openpyxl、python-docx、requests，可用 PyInstaller 按 [`python/src/西部计划工作记录器.spec`](python/src/西部计划工作记录器.spec) 重新打包。详见 [python/README.md](python/README.md)。

### Android / 网页版

- **Android**：下载安装 `WestPlanRecorder-Android-v1.0.0.apk`（API 24+，横屏 WebView 外壳，Debug 签名，仅用于体验和个人使用）。源码在 [`android/AndroidApp`](android/AndroidApp)，无需 Gradle；准备好 Android build-tools 34、platform 34 和 JDK 17+ 后运行 `python build_apk.py`。构建脚本在缺少签名库时会自动生成一个本地 debug keystore，**请勿把自己的 release keystore 提交到仓库**。详见 [android/README.md](android/README.md)。
- **网页版**：双击 `WestPlanRecorder-Web-v1.0.0.html` 即可离线使用；数据只保存在当前浏览器的 `localStorage`。仓库源码在 [`web/`](web/)。

## Rust 工程概览

```text
rust/
├─ Cargo.toml / Cargo.lock
├─ crates/
│  ├─ recorder-core/     日期与周期、记录/设置、JSON/Excel、DOCX、DeepSeek 请求
│  └─ speed-core/        子进程基准引擎、Job Object、超时/取消、统计汇总、CSV
├─ apps/
│  ├─ recorder/          eframe/egui 桌面界面（自绘甘特图 + 编辑/设置/导出）
│  └─ speed-compare/     eframe/egui 速度对比界面（进度 + 统计卡片 + 双图表）
├─ tools/
│  ├─ package.ps1        生成 Windows 绿色发布包
│  ├─ make_icons.py      应用图标
│  ├─ make_demo_data.py  合成演示数据
│  └─ fixtures/          fast / slow / sleepy 验证用确定性子进程
├─ packaging/            随包速查说明
└─ demo-data/            合成演示记录与空白 API Key 设置
```

### 技术栈与设计

| 模块 | 实现 |
|---|---|
| 桌面 GUI | `eframe 0.29` / `egui 0.29`（`glow` 渲染），中文使用系统微软雅黑，DPI 感知 |
| 甘特图 | 原生 egui 自绘，不依赖画布控件；固定项目列与日期表头，仅绘制可视行与日期刻度的范围 |
| 文件对话框 | `rfd 0.15` 原生 Windows 文件选择器 |
| JSON | `serde` / `serde_json`，UTF-8、原子写入，兼容旧 Python 数据 |
| Excel | `calamine 0.26` 读取，`rust_xlsxwriter 0.79` 写样式化工作簿 |
| Word | `recorder-core::docx` 直接组装 WordprocessingML + ZIP，无需安装 Office |
| AI | `ureq 2.12`，模型 `deepseek-chat`，后台线程请求，界面显示进度并可后台运行 |
| 基准引擎 | `std::process` + `windows-sys` Job Object；严格的串行调度与交替顺序 |
| 测试 | 30 项 Rust 单元/集成测试；导出文件额外用 `openpyxl` 与 `python-docx` 交叉校验 |

更多细节见 [docs/rust-rewrite.md](docs/rust-rewrite.md)。

## 数据格式与互操作

主数据文件：[`西部计划工作记录.json`](rust/demo-data/西部计划工作记录.json)（演示版），顶层是记录数组：

```json
[
  {
    "id": 1,
    "name": "整理年度工作台账",
    "start": "2026-12-03",
    "end": "2026-12-06",
    "status": "已完成台账核对与缺项补充",
    "category": "日常",
    "color": "#D54B58",
    "done": true,
    "done_at": "2026-12-06"
  }
]
```

设置文件：[`西部计划工作记录器.settings.json`](rust/demo-data/西部计划工作记录器.settings.json)，包含 `api_key`、`prompt` 和可选 `categories`。

Python 桌面版、Android/网页版与 Rust 记录器的导出 JSON 可以互相导入。Rust 与 Python 桌面版读取相同的记录字段；Rust 版本的导入逻辑同时支持 `records` 包装格式与旧式数组。

## 隐私与安全

- **本仓库是脱敏后的公开源码**：不含原始私人工作记录，不含旧设置文件中的 DeepSeek API Key，也不含安卓签名 keystore。
- 截图中的记录、姓名和日期全部由脚本合成。发布包只带 12 条演示记录与空 `api_key` 的设置文件。
- 桌面版的 API Key 保存在本机设置文件中（与旧版 Python 程序一致），不会上传到本仓库。也可以用环境变量 `DEEPSEEK_API_KEY` 避免落盘。
- 只有主动使用“Word（AI 生成）”时，所选周期内的项目名称、分类、起止时间和完成情况才会通过 HTTPS 发给 DeepSeek。敏感工作记录请自行评估。
- Android 的调试 APK 使用公开的 debug 签名，仅适合个人安装体验；正式分发请使用自己的发布签名，且不要把 keystore、口令或真实记录提交到公开仓库。

## 验证与已知边界

- `cargo test --workspace`：30 项通过（`recorder-core` 18 项、`speed-core` 12 项），覆盖日期周期、分类推断、JSON/Excel/DOCX、AI 请求构造、交替执行、超时终止与取消。
- 发布包用 `openpyxl 3.1.5`、`python-docx` 验证工作表/表格/样式，三个 ZIP 均做过完整性和 SHA-256 校验。
- 两个 Rust 程序的最终发布可执行文件做过进程级启动检查；更细的界面截图来自 Debug 构建的内置无头截图钩子，未进行逐按钮鼠标自动化回放。
- 未发起真实 DeepSeek 请求（避免消耗 API 额度）；请求体格式、响应解析和提示词占位符由单元测试覆盖。实际 AI 导出请填入自己的 Key 后先小周期试用。
- Excel 导入针对 `.xlsx`（不做旧 `.xls`）；网页版是单文件离线应用，多设备同步和多人协作不在当前范围内。

## 发布记录

- [Rust v2.0.0 发布说明](docs/release-notes/rust-v2.0.0.md) — 记录器 Rust 重写 + 程序速度对比工具
- [Python v1.0.0 发布说明](docs/release-notes/python-v1.0.0.md) — 原始 Python 桌面版
- [Android / Web v1.0.0 发布说明](docs/release-notes/android-v1.0.0.md) — 横屏 Android APK 与网页离线版

## 许可

- Rust 重写版代码：MIT License，见 [rust/LICENSE](rust/LICENSE)。
- 原始 Python、Android、网页版代码及文档：版权归原作者所有；本仓库用于公开展示与个人使用，未额外声明开源许可。
- 博客主题来自 [Hux](https://github.com/Huxpro/huxpro.github.io)，遵循其原许可。

---

如果这个工具对你的志愿服务工作有帮助，欢迎在博客 [查无此人_WZH 的博客](https://xuanqingdaoren.github.io/) 查看更多记录。
