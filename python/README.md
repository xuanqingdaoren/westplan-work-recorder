# Python 桌面版 v1.0.0

这是项目最初的 Windows 桌面实现：**Python 3 + Tkinter + tkwin11**。左侧录入工作记录，右侧用 Canvas 画甘特图，支持工作总结导出。Rust 版（`rust/`）是当前推荐版本；本目录保留原版，供学习、对照与旧环境使用。

## 目录

```text
python/
├─ requirements.txt
├─ samples/
│  ├─ 西部计划工作记录.json             合成演示记录
│  └─ 西部计划工作记录器.settings.json   空白 api_key
└─ src/
   ├─ 西部计划工作记录器.py
   ├─ 西部计划工作记录器.spec
   ├─ vertion.txt
   └─ tkwin11-main/tkwin11/              界面库（原 tkwin11）
```

## 从源码运行

环境：Windows 10/11 x64、Python 3.10+（原打包环境为 Python 3.14）。

```powershell
cd python
python -m pip install -r requirements.txt
# 首次运行可以在 src 中放一份空白/演示数据
Copy-Item .\samples\西部计划工作记录.json .\src\西部计划工作记录.json
Copy-Item .\samples\西部计划工作记录器.settings.json .\src\西部计划工作记录器.settings.json
python .\src\西部计划工作记录器.py
```

程序会读写脚本（打包后为 exe）同目录的 `西部计划工作记录.json` 和 `西部计划工作记录器.settings.json`。真实工作记录和 API Key 不要提交到仓库。

依赖：`tkwin11`（随 `src/tkwin11-main` 提供）、`openpyxl`、`python-docx`、`requests`。`requirements.txt` 列出 pip 依赖；tkwin11 不经过 pip 安装。

## 用 PyInstaller 重新打包

```powershell
cd python/src
python -m pip install pyinstaller
pyinstaller --noconfirm 西部计划工作记录器.spec
```

生成 `dist/西部计划工作记录器/`（exe + `_internal`）。打包后数据与设置放在 exe 同目录，不要放进 `_internal`。

## 功能

- 记录新增/修改/删除；开始、截至日期校验；工作分类可新增并自定义颜色；确认完成会写入完成日期，晚于计划时自动顺延截止日期。
- 甘特图支持 Ctrl + 滚轮缩放、普通滚轮上下滚动、Shift + 滚轮横向滚动；可按本周、本月、本季度、全部筛选。
- 工作年度从每年 8 月 1 日起算；可按季度、本周、本年度导出总结。
- JSON 导入支持旧式数组以及 `{records, categories}`；Excel `.xlsx` 导入在前 30 行内识别表头；支持追加或替换。
- 导出 JSON、带样式的 Excel 明细、周期总结 Excel，以及调用 DeepSeek 生成的 Word 总结。
- API Key 优先读取设置文件，其次环境变量 `DEEPSEEK_API_KEY`；两者均为空且需要 Word 导出时会弹窗询问。

## 数据与安全

- 原始私人记录和原设置文件中的 API Key **没有**进入本仓库。
- `samples/` 中全部是合成演示记录，`api_key` 为空。
- 运行时生成的日志、设置、真实记录文件已被仓库根 `.gitignore` 排除；提交前仍建议检查 `git status`。
- 只有主动点击 Word（AI 生成）时，所选周期的记录才会发送到 DeepSeek。

## Release

下载 [python-v1.0.0](https://github.com/xuanqingdaoren/westplan-work-recorder/releases/tag/python-v1.0.0) 中 `WestPlanRecorder-Python-Windows-v1.0.0.zip`，解压后运行 `西部计划工作记录器.exe`。

原始桌面版后续不再新增功能；新功能与修复在 `rust/` 版本进行。
