"""Create synthetic, non-sensitive records used by documentation screenshots."""

from __future__ import annotations

import json
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "demo-data"
CATEGORY_COLORS = {
    "合同": "#087DFF",
    "清欠": "#159576",
    "标书": "#E8A138",
    "日常": "#D54B58",
    "志愿者服务": "#8B68D9",
    "活动": "#197FA8",
    "其他": "#657080",
}
DEFAULT_PROMPT = (
    "请根据以上记录撰写{label}工作总结。要求：\n"
    "1. 使用第一人称，正式、平实的中文表述；\n"
    "2. 分为“一、总体情况”“二、主要工作与成效”“三、存在不足”“四、下一步打算”"
    "四个部分，每部分用自然段落表述；\n"
    "3. 不得编造记录中没有的数据或事项；\n"
    "4. 全文 800 至 1200 字，不使用 Markdown 标记。"
)
ROWS = [
    ("业务培训活动", "2026-12-02", "2026-12-04", "活动", "完成培训签到与效果反馈汇总", True, "2026-12-04"),
    ("整理年度工作台账", "2026-12-03", "2026-12-06", "日常", "已完成台账核对与缺项补充", True, "2026-12-06"),
    ("会议纪要整理", "2026-12-07", "2026-12-08", "日常", "纪要已发送相关单位确认", True, "2026-12-08"),
    ("合作协议条款会签", "2026-12-09", "2026-12-12", "合同", "完成条款确认与用印登记", True, "2026-12-12"),
    ("社区志愿服务活动", "2026-12-14", "2026-12-17", "志愿者服务", "完成两场志愿服务并整理影像资料", True, "2026-12-17"),
    ("项目投标文件修订", "2026-12-18", "2026-12-25", "标书", "技术部分已修订，商务部分待复核", False, ""),
    ("应收账款清欠对接", "2026-12-11", "2026-12-16", "清欠", "完成对账并确认付款节点", True, "2026-12-16"),
    ("框架协议起草会签", "2026-12-15", "2026-12-20", "合同", "已收集意见并形成送审稿", True, "2026-12-20"),
    ("青年主题宣讲活动", "2026-12-19", "2026-12-24", "活动", "完成讲稿和场地确认，等待活动开展", False, ""),
    ("年度总结材料撰写", "2026-12-21", "2026-12-25", "日常", "已列提纲，正在补充数据", False, ""),
    ("资料归档与目录核对", "2026-12-22", "2026-12-25", "日常", "按年度目录归档纸质和电子材料", False, ""),
    ("招标文件准备", "2026-12-23", "2026-12-25", "标书", "待完成资格条件与评分办法初稿", False, ""),
]


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    records = []
    for index, (name, start, end, category, status, done, done_at) in enumerate(ROWS, 1):
        records.append(
            {
                "id": index,
                "name": name,
                "start": start,
                "end": end,
                "status": status,
                "category": category,
                "color": CATEGORY_COLORS[category],
                "done": done,
                "done_at": done_at,
            }
        )
    (OUT / "西部计划工作记录.json").write_text(
        json.dumps(records, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    (OUT / "西部计划工作记录器.settings.json").write_text(
        json.dumps({"api_key": "", "prompt": DEFAULT_PROMPT}, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    print(f"demo data written to {OUT}")


if __name__ == "__main__":
    main()
