# -*- coding: utf-8 -*-
"""西部计划工作记录器。

左侧输入记录（开始时间、截至时间、项目名称、完成情况、工作分类），右侧以甘特图展示，
支持 Ctrl + 滚轮缩放时间轴。条形颜色由工作分类决定，分类可在界面中新增并指定颜色。
顶部菜单提供：导入 / 导出 JSON、Excel 记录，以及“设置”（DeepSeek API Key、总结
提示词）。可导出本周 / 本季度 / 本年度工作总结（Excel 明细，或调用 DeepSeek 生成
正文的 Word 文档）。选中记录后可点击“确认完成”，系统会记录最终完成时间，并在
实际完成时间晚于原计划时把结束时间顺延到实际完成日。

依赖：tkwin11（同目录 tkwin11-main）、openpyxl、python-docx、requests。
API Key 优先读取设置文件 西部计划工作记录器.settings.json，其次环境变量
DEEPSEEK_API_KEY；都为空时，导出 Word 会提示输入。

记录保存在同目录的 西部计划工作记录.json：点击「添加」或「删除」时立即写入，
每次启动先读取该文件并显示到甘特图中。打包为 exe 后，数据与设置文件位于
exe 同目录。
"""

import json
import os
import queue
import re
import sys
import threading
import traceback
from datetime import date, datetime, timedelta
from pathlib import Path

import tkinter as tk
from tkinter import filedialog, ttk

if getattr(sys, 'frozen', False):
    BASE = Path(sys.executable).resolve().parent
else:
    BASE = Path(__file__).resolve().parent
    sys.path.insert(0, str(BASE / "tkwin11-main"))

import tkwin11 as ui
from tkwin11 import PALETTE

DATA_FILE = BASE / "西部计划工作记录.json"
SETTINGS_FILE = BASE / "西部计划工作记录器.settings.json"
LOG_FILE = BASE / "西部计划工作记录器.log"

PRESET_COLORS = ('#087DFF', '#159576', '#E8A138', '#D54B58', '#8B68D9', '#197FA8', '#657080')
# 工作分类及默认颜色；用户可在界面中新增分类并指定颜色
DEFAULT_CATEGORIES = {
    '合同': '#087DFF',
    '清欠': '#159576',
    '标书': '#E8A138',
    '日常': '#D54B58',
    '志愿者服务': '#8B68D9',
    '活动': '#197FA8',
    '其他': '#657080',
}
# 旧数据没有分类时，按名称关键词推断（按顺序匹配）
CATEGORY_KEYWORDS = (
    ('标书', ('标书', '投标', '招标')),
    ('清欠', ('清欠', '催款', '欠款', '案件', '受理费', '回款')),
    ('志愿者服务', ('志愿者', '志愿')),
    ('活动', ('活动', '比赛', '大会', '宣讲', '培训', '党日', '元旦', '视频', '唱歌')),
    ('合同', ('合同', '协议', '会签', '用印', '盖章', '经办会', '议题', '条款')),
)
DEEPSEEK_URL = 'https://api.deepseek.com/chat/completions'
DEFAULT_PROMPT = (
    "请根据以上记录撰写{label}工作总结。要求：\n"
    "1. 使用第一人称，正式、平实的中文表述；\n"
    "2. 分为“一、总体情况”“二、主要工作与成效”“三、存在不足”“四、下一步打算”"
    "四个部分，每部分用自然段落表述；\n"
    "3. 不得编造记录中没有的数据或事项；\n"
    "4. 全文 800 至 1200 字，不使用 Markdown 标记。"
)


# ---------------------------------------------------------------- 日期与周期
def _add_months(day, months):
    """返回 day 所在月份加 months 个月后的 1 号。"""
    month = day.month - 1 + months
    year = day.year + month // 12
    return date(year, month % 12 + 1, 1)


def week_bounds(day):
    monday = day - timedelta(days=day.weekday())
    return monday, monday + timedelta(days=6)


def work_year_bounds(day):
    """工作年度：每年 8 月 1 日起算。"""
    start = date(day.year if day.month >= 8 else day.year - 1, 8, 1)
    return start, _add_months(start, 12) - timedelta(days=1)


def quarter_bounds(day):
    """季度：每年 8 月 1 日为第一季度第一日，每季三个月。"""
    year_start, _ = work_year_bounds(day)
    months = (day.year - year_start.year) * 12 + day.month - 8
    quarter = months // 3
    start = _add_months(year_start, quarter * 3)
    return start, _add_months(start, 3) - timedelta(days=1), quarter + 1


def text_color(hex_color):
    try:
        r, g, b = (int(hex_color[i:i + 2], 16) for i in (1, 3, 5))
    except (ValueError, IndexError):
        return '#FFFFFF'
    return '#FFFFFF' if 0.299 * r + 0.587 * g + 0.114 * b < 150 else '#1A1A1A'


def parse_date(value):
    """把 JSON / Excel 中的日期值转成 date；无法识别时返回 None。"""
    if isinstance(value, datetime):
        return value.date()
    if isinstance(value, date):
        return value
    text = str(value).strip() if value is not None else ''
    if not text:
        return None
    try:
        return datetime.fromisoformat(text).date()
    except ValueError:
        pass
    for fmt in ('%Y-%m-%d', '%Y/%m/%d', '%Y.%m.%d', '%Y年%m月%d日'):
        try:
            return datetime.strptime(text, fmt).date()
        except ValueError:
            continue
    return None


def normalize_color(value):
    text = str(value).strip() if value is not None else ''
    return text.upper() if re.fullmatch(r'#[0-9A-Fa-f]{6}', text) else PRESET_COLORS[0]


def infer_category(name, categories=None):
    """按项目名称推断工作分类，用于旧数据迁移和导入。"""
    categories = categories or DEFAULT_CATEGORIES
    text = str(name or '')
    for category, keywords in CATEGORY_KEYWORDS:
        if any(word in text for word in keywords) and category in categories:
            return category
    return '日常' if '日常' in categories else next(iter(categories))


class GanttView(ttk.Frame):
    """左侧项目名称列 + 右侧时间轴的甘特图，两者滚动同步。"""

    def __init__(self, master, on_select):
        super().__init__(master, style='Workspace.TFrame')
        self.on_select = on_select
        scale = self.winfo_fpixels('1i') / 96
        self.px = lambda n: max(1, round(n * scale))
        self.label_w = self.px(190)
        self.header_h = self.px(56)
        self.row_h = self.px(44)
        self.day_w = float(self.px(26))
        self.min_day_w = float(self.px(4))
        self.max_day_w = float(self.px(160))
        self.records = []
        self.selected_id = None
        self.range_start = date.today()
        self.range_end = date.today()
        self.range_override = None
        self._resize_job = None

        self.columnconfigure(1, weight=1)
        self.rowconfigure(1, weight=1)
        self.corner = tk.Canvas(self, width=self.label_w, height=self.header_h,
                                background=PALETTE['sidebar'], highlightthickness=0)
        self.corner.grid(row=0, column=0, sticky='nsew')
        self.header = tk.Canvas(self, height=self.header_h,
                                background=PALETTE['sidebar'], highlightthickness=0)
        self.header.grid(row=0, column=1, sticky='ew')
        self.labels = tk.Canvas(self, width=self.label_w,
                                background=PALETTE['bg'], highlightthickness=0)
        self.labels.grid(row=1, column=0, sticky='ns')
        self.body = tk.Canvas(self, background=PALETTE['bg'], highlightthickness=0)
        self.body.grid(row=1, column=1, sticky='nsew')
        self.vbar = ttk.Scrollbar(self, orient='vertical', command=self._yscroll)
        self.vbar.grid(row=1, column=2, sticky='ns')
        self.hbar = ttk.Scrollbar(self, orient='horizontal', command=self._xscroll)
        self.hbar.grid(row=2, column=1, sticky='ew')
        self.body.configure(yscrollcommand=self._yset, xscrollcommand=self._xset)

        for canvas in (self.corner, self.header, self.labels, self.body):
            canvas.bind('<MouseWheel>', self._wheel)
            canvas.bind('<Shift-MouseWheel>', self._wheel)
            canvas.bind('<Control-MouseWheel>', self._wheel)
        self.labels.bind('<Button-1>', self._click)
        self.body.bind('<Button-1>', self._click)
        self.body.bind('<Configure>', self._schedule_render)

    # ------------------------------------------------------------ 数据
    def set_range(self, bounds):
        """bounds 为 (开始, 结束) 时固定时间轴范围；None 表示按记录自动适应。"""
        self.range_override = bounds

    def set_records(self, records, selected_id=None):
        self.records = sorted(records, key=lambda r: (r['start'], r['end'], r['name']))
        self.selected_id = selected_id
        self.render()

    def select(self, record_id):
        self.selected_id = record_id
        self.render()
        record = next((r for r in self.records if r['id'] == record_id), None)
        self.on_select(record)

    # ------------------------------------------------------------ 滚动与缩放
    def _yscroll(self, *args):
        self.body.yview(*args)
        self.labels.yview(*args)

    def _yset(self, first, last):
        self.vbar.set(first, last)
        self.labels.yview_moveto(first)

    def _xscroll(self, *args):
        self.body.xview(*args)
        self.header.xview(*args)

    def _xset(self, first, last):
        self.hbar.set(first, last)
        self.header.xview_moveto(first)

    def _wheel(self, event):
        if event.state & 0x0004:                      # Ctrl：缩放时间轴
            factor = 1.2 if event.delta > 0 else 1 / 1.2
            self.day_w = min(self.max_day_w, max(self.min_day_w, self.day_w * factor))
            self.render()
        elif event.state & 0x0001:                    # Shift：横向滚动
            self._xscroll('scroll', -int(event.delta / 120), 'units')
        else:
            self._yscroll('scroll', -int(event.delta / 120), 'units')
        return 'break'

    def _click(self, event):
        # 必须用点击位置换算画布坐标，canvasy(0) 只是视图顶部，会导致永远选中第一行
        y = event.widget.canvasy(event.y)
        index = int(y // self.row_h)
        if 0 <= index < len(self.records):
            self.select(self.records[index]['id'])
        else:
            self.select(None)

    def _schedule_render(self, _event=None):
        if self._resize_job is not None:
            self.after_cancel(self._resize_job)
        self._resize_job = self.after(60, self.render)

    # ------------------------------------------------------------ 绘制
    def _round_rect(self, x1, y1, x2, y2, radius, **kwargs):
        radius = min(radius, (x2 - x1) / 2, (y2 - y1) / 2)
        points = [x1 + radius, y1, x2 - radius, y1, x2, y1, x2, y1 + radius,
                  x2, y2 - radius, x2, y2, x2 - radius, y2, x1 + radius, y2,
                  x1, y2, x1, y2 - radius, x1, y1 + radius, x1, y1]
        return self.body.create_polygon(points, smooth=True, **kwargs)

    def render(self):
        self._resize_job = None
        today = date.today()
        records = self.records
        if self.range_override is not None:
            low, high = self.range_override
            pad = 1
        elif records:
            low = min(min(r['start'], r['end']) for r in records)
            high = max(max(r['start'], r['end']) for r in records)
            low, high = min(low, today), max(high, today)
            pad = None
        else:
            low = high = today
            pad = None
        if pad is None:
            low -= timedelta(days=4)
            high += timedelta(days=6)
        else:
            low -= timedelta(days=pad)
            high += timedelta(days=pad)
        self.range_start, self.range_end = low, high
        days = (high - low).days + 1
        total_w = days * self.day_w
        rows_h = max(len(records) * self.row_h, self.row_h)

        for canvas in (self.corner, self.header, self.labels, self.body):
            canvas.delete('all')
        self.body.configure(scrollregion=(0, 0, total_w, rows_h))
        self.labels.configure(scrollregion=(0, 0, self.label_w, rows_h))
        self.header.configure(scrollregion=(0, 0, total_w, self.header_h))

        band_h = self.px(28)
        font = ('Microsoft YaHei UI', 9)
        small = ('Microsoft YaHei UI', 8)

        # 月份分组
        month = low.replace(day=1)
        while month <= high:
            nxt = _add_months(month, 1)
            x1 = (max(month, low) - low).days * self.day_w
            x2 = (min(nxt - timedelta(days=1), high) - low).days * self.day_w + self.day_w
            self.header.create_rectangle(x1, 0, x2, band_h, fill=PALETTE['sidebar'],
                                         outline=PALETTE['border'])
            self.header.create_text(x1 + self.px(8), band_h / 2, anchor='w',
                                    text='{}年{}月'.format(month.year, month.month),
                                    font=font, fill=PALETTE['fg'])
            self.body.create_line(x1, 0, x1, rows_h, fill=PALETTE['border'])
            month = nxt

        # 日期刻度：缩小时按周显示
        step = 1 if self.day_w >= self.px(16) else 7
        cursor = low
        while cursor <= high:
            x = (cursor - low).days * self.day_w
            label = str(cursor.day) if step == 1 else '{}/{}'.format(cursor.month, cursor.day)
            self.header.create_text(x + self.day_w / 2, band_h + (self.header_h - band_h) / 2,
                                    text=label, font=small, fill=PALETTE['muted'])
            line_color = PALETTE['border'] if step == 1 else PALETTE['disabled']
            self.body.create_line(x, 0, x, rows_h, fill=line_color)
            cursor += timedelta(days=step)

        # 今天
        if low <= today <= high:
            x = ((today - low).days + 0.5) * self.day_w
            self.header.create_line(x, band_h, x, self.header_h, fill=PALETTE['accent'], width=2)
            self.body.create_line(x, 0, x, rows_h, fill=PALETTE['accent'], dash=(4, 4))

        self.corner.create_text(self.px(14), self.header_h - self.px(14), anchor='w',
                                text='项目名称', font=('Microsoft YaHei UI', 9, 'bold'),
                                fill=PALETTE['fg'])
        self.corner.create_line(self.label_w - 1, 0, self.label_w - 1, self.header_h,
                                fill=PALETTE['border'])

        if not records:
            self.body.create_text(20, 24, anchor='nw', text='暂无记录，请在左侧添加项目',
                                  font=('Microsoft YaHei UI', 11), fill=PALETTE['muted'])
            return

        for index, record in enumerate(records):
            top = index * self.row_h
            bottom = top + self.row_h
            selected = record['id'] == self.selected_id
            if selected:
                self.body.create_rectangle(0, top + 1, total_w, bottom - 1,
                                           fill=PALETTE['selected'], outline='')
                self.labels.create_rectangle(0, top + 1, self.label_w, bottom - 1,
                                             fill=PALETTE['selected'], outline='')
            self.body.create_line(0, bottom - 1, total_w, bottom - 1, fill=PALETTE['border'])
            self.labels.create_line(0, bottom - 1, self.label_w, bottom - 1, fill=PALETTE['border'])
            self.labels.create_text(self.px(14), (top + bottom) / 2, anchor='w',
                                    text=record['name'], font=font, fill=PALETTE['fg'],
                                    width=self.label_w - self.px(26))

            x1 = (record['start'] - low).days * self.day_w
            x2 = ((record['end'] - low).days + 1) * self.day_w
            bar_top = top + self.px(9)
            bar_bottom = bottom - self.px(9)
            self._round_rect(x1 + 1, bar_top, max(x2 - 1, x1 + 3), bar_bottom,
                             self.px(5), fill=record['color'],
                             outline=PALETTE['accent'] if selected else '',
                             width=2 if selected else 1)
            span = x2 - x1
            if span > self.px(70):
                self.body.create_text(x1 + self.px(8), (bar_top + bar_bottom) / 2, anchor='w',
                                      text=record['name'], font=small,
                                      fill=text_color(record['color']))
            if record.get('done') and span > self.px(18):
                self.body.create_text(x2 - self.px(6), (bar_top + bar_bottom) / 2, anchor='e',
                                      text='✓', font=('Microsoft YaHei UI', 9, 'bold'),
                                      fill=text_color(record['color']))


class WorkRecorder:
    def __init__(self, root):
        self.root = root
        root.title('西部计划工作记录器')
        scale = root.winfo_fpixels('1i') / 96
        self.px = lambda n: max(1, round(n * scale))
        self.settings = self._load_settings()
        self.categories = dict(self.settings.get('categories') or DEFAULT_CATEGORIES)
        self.records = self._load()
        self.selected_id = None
        self.editing_id = None
        self.category_var = tk.StringVar(value=next(iter(self.categories)))
        self.filter_var = tk.StringVar(value='all')
        self.result_queue = queue.Queue()

        self.titlebar = ui.FluentTitleBar(root, title='西部计划工作记录器')
        self.titlebar.pack(fill='x')
        self._build_menubar(root)

        body = ttk.Frame(root, style='Workspace.TFrame')
        body.pack(fill='both', expand=True)
        left = ttk.Frame(body, style='Workspace.TFrame', width=self.px(360))
        left.pack(side='left', fill='y')
        left.pack_propagate(False)
        right = ttk.Frame(body, style='Workspace.TFrame')
        right.pack(side='left', fill='both', expand=True)

        self._build_left(left)
        self._build_right(right)

        root.geometry('{}x{}'.format(self.px(1320), self.px(860)))
        root.minsize(self.px(1000), self.px(620))
        self._refresh()
        self.root.after(150, self._poll_results)

    # ------------------------------------------------------------ 顶部菜单
    def _build_menubar(self, parent):
        style = ttk.Style(parent)
        style.layout('MenuBar.TMenubutton', [
            ('TButton.surface', {'sticky': 'nsew', 'children': [
                ('Menubutton.padding', {'sticky': 'nsew', 'children': [
                    ('Menubutton.label', {'sticky': 'nsew'})]})]})])
        style.configure('MenuBar.TMenubutton', padding=(self.px(11), self.px(6)),
                        anchor='center')

        bar = ttk.Frame(parent, style='Workspace.TFrame',
                        padding=(self.px(8), self.px(4), self.px(8), self.px(2)))
        bar.pack(fill='x')
        self._add_menu(bar, '导入', (
            ('从 JSON 文件导入…', self.import_json),
            ('从 Excel 文件导入…', self.import_excel),
        ))
        self._add_menu(bar, '导出', (
            ('导出为 JSON 文件…', self.export_json),
            ('导出为 Excel 文件…', self.export_excel),
        ))
        self._add_menu(bar, '设置', (
            ('API Key 与提示词…', self.open_settings),
        ))
        ttk.Separator(parent).pack(fill='x')

    def _add_menu(self, parent, title, items):
        button = ui.MenuButton(parent, text=title, style='MenuBar.TMenubutton')
        menu = ui.ThemedMenu(button, tearoff=False)
        for label, command in items:
            menu.add_command(label=label, command=command)
        button.configure(menu=menu)
        button.pack(side='left', padx=(0, self.px(2)))
        return button

    # ------------------------------------------------------------ 左侧表单
    def _build_left(self, parent):
        area = ui.ScrollArea(parent)
        area.pack(fill='both', expand=True)
        panel = ttk.Frame(area.body, padding=(self.px(18), self.px(16)))
        panel.pack(fill='both', expand=True)

        ttk.Label(panel, text='记录项目', style='Strong.TLabel').pack(anchor='w')

        def label(text):
            ttk.Label(panel, text=text, style='Muted.TLabel').pack(
                anchor='w', pady=(self.px(10), self.px(4)))

        label('开始时间')
        self.start_entry = ui.DateEntry(panel, value=date.today())
        self.start_entry.pack(fill='x')

        label('截至时间')
        self.end_entry = ui.DateEntry(panel, value=date.today())
        self.end_entry.pack(fill='x')

        label('项目名称')
        self.name_entry = ui.PlaceholderEntry(panel, placeholder='例如：乡村青年志愿服务岗')
        self.name_entry.pack(fill='x')
        self.name_entry.bind('<Return>', lambda _e: self.add_record())

        label('完成情况')
        self.status_text = ui.RoundedText(panel, height=3, wrap='word')
        self.status_text.pack(fill='x')

        label('工作分类')
        self.category_row = ttk.Frame(panel)
        self.category_row.pack(fill='x')
        self.category_chip = tk.Label(self.category_row, width=2, height=1, borderwidth=0,
                                      relief='flat',
                                      background=self.categories[self.category_var.get()])
        self.category_chip.pack(side='left', padx=(0, self.px(8)))
        self.category_combo = ttk.Combobox(self.category_row, textvariable=self.category_var,
                                           state='readonly', values=list(self.categories))
        self.category_combo.pack(side='left', fill='x', expand=True)
        self.category_combo.bind('<<ComboboxSelected>>', self._on_category_change)
        ttk.Button(self.category_row, text='新建…', command=self.add_category).pack(
            side='left', padx=(self.px(8), 0))

        buttons = ttk.Frame(panel)
        buttons.pack(fill='x', pady=(self.px(16), 0))
        self.add_button = ui.FluentButton(buttons, text='添加', style='Primary.TButton',
                                          command=self.add_record)
        self.add_button.pack(side='left', fill='x', expand=True)
        self.edit_button = ui.FluentButton(buttons, text='修改', command=self.edit_selected)
        self.edit_button.pack(side='left', fill='x', expand=True, padx=(self.px(8), 0))
        ui.FluentButton(buttons, text='删除', style='Danger.Outline.TButton',
                        command=self.delete_selected).pack(side='left', fill='x', expand=True,
                                                          padx=(self.px(8), 0))

        self.done_button = ui.FluentButton(panel, text='确认完成', command=self.confirm_done)
        self.done_button.pack(fill='x', pady=(self.px(8), 0))

        ttk.Separator(panel).pack(fill='x', pady=self.px(16))
        ttk.Label(panel, text='选中记录', style='Strong.TLabel').pack(anchor='w')
        self.detail_name = tk.StringVar(value='未选中记录')
        self.detail_dates = tk.StringVar(value='点击右侧甘特图中的条目查看详情')
        self.detail_status = tk.StringVar(value='')
        details = ttk.Frame(panel)
        details.pack(fill='x', pady=(self.px(6), 0))
        head = ttk.Frame(details)
        head.pack(fill='x')
        self.detail_chip = tk.Label(head, width=2, height=1, borderwidth=0, relief='flat',
                                    background=PALETTE['disabled'])
        self.detail_chip.pack(side='left', padx=(0, self.px(8)))
        ttk.Label(head, textvariable=self.detail_name, style='Strong.TLabel').pack(
            side='left', anchor='w')
        ttk.Label(details, textvariable=self.detail_dates, style='Muted.TLabel').pack(
            anchor='w', pady=(self.px(4), 0))
        ttk.Label(details, textvariable=self.detail_status, style='Muted.TLabel',
                  wraplength=self.px(300), justify='left').pack(anchor='w',
                                                                pady=(self.px(2), 0))

        ttk.Separator(panel).pack(fill='x', pady=self.px(18))
        ttk.Label(panel, text='导出工作总结', style='Strong.TLabel').pack(anchor='w')
        ttk.Label(panel, text='导出时选择 Excel 明细或 DeepSeek 生成的 Word 总结。',
                  style='Muted.TLabel', wraplength=self.px(300), justify='left').pack(
            anchor='w', pady=(self.px(4), self.px(8)))

        ttk.Label(panel, text='选择季度', style='Muted.TLabel').pack(anchor='w')
        self.quarter_var = tk.StringVar()
        self.quarter_combo = ttk.Combobox(panel, textvariable=self.quarter_var,
                                          state='readonly', width=28)
        self.quarter_combo.pack(fill='x')
        self._refresh_quarter_options()

        ui.FluentButton(panel, text='导出选中季度总结',
                        command=self.export_selected_quarter).pack(
            fill='x', pady=(self.px(8), self.px(6)))
        ui.FluentButton(panel, text='导出本周工作总结',
                        command=lambda: self.export('week')).pack(fill='x', pady=(0, self.px(6)))
        ui.FluentButton(panel, text='导出本年度工作总结',
                        command=lambda: self.export('year')).pack(fill='x', pady=(0, self.px(6)))

    # ------------------------------------------------------------ 右侧甘特图
    def _build_right(self, parent):
        filters = ttk.Frame(parent, style='Workspace.TFrame',
                            padding=(self.px(16), self.px(10), self.px(16), 0))
        filters.pack(fill='x')
        ttk.Label(filters, text='显示范围', style='Muted.TLabel').pack(side='left')
        self.filter_control = ui.SegmentedControl(
            filters,
            [('week', '本周'), ('month', '本月'), ('quarter', '本季度'), ('all', '全部')],
            self.filter_var, command=lambda _value: self._refresh())
        self.filter_control.pack(side='left', padx=(self.px(10), 0))

        top = ttk.Frame(parent, style='Workspace.TFrame', padding=(self.px(16), self.px(10)))
        top.pack(fill='x')
        self.summary = tk.StringVar(value='共 0 条记录')
        ttk.Label(top, textvariable=self.summary, style='Strong.TLabel').pack(side='left')
        ttk.Label(top, text='按住 Ctrl + 滚轮缩放时间轴 · 点击条目查看详情并可修改',
                  style='Muted.TLabel').pack(side='right')
        self.gantt = GanttView(parent, self._on_select)
        self.gantt.pack(fill='both', expand=True, padx=(0, self.px(8)), pady=(0, self.px(8)))

    def _on_select(self, record):
        self.selected_id = record['id'] if record else None
        if self.editing_id is not None and self.editing_id != self.selected_id:
            self._exit_edit()
        self._update_detail()

    def _selected_record(self):
        return next((r for r in self.records if r['id'] == self.selected_id), None)

    def _update_detail(self):
        """把当前选中记录的信息显示到左侧详情区。"""
        record = self._selected_record()
        if record is None:
            self.detail_name.set('未选中记录')
            self.detail_dates.set('点击右侧甘特图中的条目查看详情')
            self.detail_status.set('')
            self.detail_chip.configure(background=PALETTE['disabled'])
            self.done_button.configure(text='确认完成')
            return
        days = (record['end'] - record['start']).days + 1
        category = self._category_of(record)
        self.detail_name.set('{} · {}'.format(category, record['name']))
        self.detail_dates.set('{} → {} · 共 {} 天'.format(
            record['start'].isoformat(), record['end'].isoformat(), days))
        if record.get('done'):
            done_text = '已完成（完成时间：{}）'.format(record.get('done_at') or record['end'])
        else:
            done_text = '未确认完成'
        self.detail_status.set('完成状态：{}\n完成情况：{}'.format(
            done_text, record['status'] or '未填写'))
        self.detail_chip.configure(background=self.categories.get(category, record['color']))
        self.done_button.configure(text='更新完成时间' if record.get('done') else '确认完成')

    def _category_of(self, record):
        """取记录的分类；旧记录没有分类时按名称推断。"""
        category = record.get('category')
        if category in self.categories:
            return category
        return infer_category(record.get('name'), self.categories)

    def _on_category_change(self, _event=None):
        category = self.category_var.get()
        color = self.categories.get(category, PRESET_COLORS[0])
        self.category_chip.configure(background=color)

    def _set_category(self, category):
        if category not in self.categories:
            category = '其他' if '其他' in self.categories else next(iter(self.categories))
        self.category_var.set(category)
        self.category_combo.set(category)
        self._on_category_change()

    # ------------------------------------------------------------ 记录操作
    def _filter_bounds(self):
        """当前显示范围对应的 (开始, 结束)；选择“全部”时返回 None。"""
        today = date.today()
        kind = self.filter_var.get()
        if kind == 'week':
            return week_bounds(today)
        if kind == 'month':
            start = today.replace(day=1)
            return start, _add_months(start, 1) - timedelta(days=1)
        if kind == 'quarter':
            start, end, _ = quarter_bounds(today)
            return start, end
        return None

    def _refresh(self, select=None):
        if select is not None:
            self.selected_id = select
        bounds = self._filter_bounds()
        if bounds is None:
            records = self.records
        else:
            low, high = bounds
            records = [r for r in self.records if r['start'] <= high and r['end'] >= low]
        self.gantt.set_range(bounds)
        self.gantt.set_records(records, self.selected_id)
        self._update_detail()
        label = {'week': '本周', 'month': '本月', 'quarter': '本季度'}.get(self.filter_var.get())
        if label is None:
            self.summary.set('共 {} 条记录'.format(len(records)))
        else:
            self.summary.set('{} · 共 {} 条记录'.format(label, len(records)))

    def _form_values(self):
        """校验左侧表单，返回记录字段；校验不通过返回 None。"""
        name = self.name_entry.get().strip()
        if not name:
            ui.notify(self.root, '请填写项目名称', kind='warning')
            return None
        try:
            start = self.start_entry.get_date()
            end = self.end_entry.get_date()
        except ValueError:
            ui.notify(self.root, '日期格式不正确，请选择有效日期', kind='warning')
            return None
        if start is None or end is None:
            ui.notify(self.root, '请填写开始时间和截至时间', kind='warning')
            return None
        if end < start:
            ui.notify(self.root, '截至时间不能早于开始时间', kind='warning')
            return None
        category = self.category_var.get().strip()
        if category not in self.categories:
            category = infer_category(name, self.categories)
        return {
            'name': name,
            'start': start,
            'end': end,
            'status': self.status_text.get('1.0', 'end-1c').strip(),
            'category': category,
            'color': self.categories.get(category, PRESET_COLORS[0]),
        }

    def _clear_form(self):
        self.name_entry.delete(0, 'end')
        self.status_text.delete('1.0', 'end')

    def add_record(self):
        values = self._form_values()
        if values is None:
            return
        record = {'id': max((r['id'] for r in self.records), default=0) + 1}
        record.update(values)
        record['done'] = False
        record['done_at'] = ''
        self.records.append(record)
        self._save()
        self._clear_form()
        bounds = self._filter_bounds()
        if bounds is not None and (record['end'] < bounds[0] or record['start'] > bounds[1]):
            self.filter_var.set('all')          # 新记录不在当前范围时切回“全部”
        self._refresh(select=record['id'])
        ui.notify(self.root, '已添加：' + record['name'], kind='success')

    def edit_selected(self):
        """选中记录后点击“修改”：把内容回填到左侧表单，再次点击则保存。"""
        if self.editing_id is not None:
            self.save_edit()
            return
        record = self._selected_record()
        if record is None:
            ui.notify(self.root, '请先在右侧甘特图中点击选中一条记录', kind='warning')
            return
        self.editing_id = record['id']
        self._clear_form()
        self.name_entry.insert(0, record['name'])
        self.start_entry.set_date(record['start'])
        self.end_entry.set_date(record['end'])
        if record['status']:
            self.status_text.insert('1.0', record['status'])
        self._set_category(self._category_of(record))
        self.edit_button.configure(text='保存修改')
        self.add_button.configure(text='取消修改', command=self.cancel_edit)
        ui.notify(self.root, '已载入“{}”，修改后点击“保存修改”'.format(record['name']), kind='info')

    def save_edit(self):
        record = self._selected_record()
        if record is None or self.editing_id != record['id']:
            self._exit_edit()
            return
        values = self._form_values()
        if values is None:
            return
        record.update(values)
        self._save()
        self._exit_edit()
        bounds = self._filter_bounds()
        if bounds is not None and (record['end'] < bounds[0] or record['start'] > bounds[1]):
            self.filter_var.set('all')
        self._refresh(select=record['id'])
        ui.notify(self.root, '已保存修改', kind='success')

    def cancel_edit(self):
        if self.editing_id is not None:
            self._exit_edit()

    def _exit_edit(self):
        """退出修改状态，恢复按钮与表单。"""
        self.editing_id = None
        self.edit_button.configure(text='修改')
        self.add_button.configure(text='添加', command=self.add_record)
        self._clear_form()

    def delete_selected(self):
        if self.selected_id is None:
            ui.notify(self.root, '请先在右侧甘特图中点击选中一条记录', kind='warning')
            return
        record = self._selected_record()
        if record is None:
            return
        if not ui.Dialogs.confirm(self.root, '确定删除“{}”吗？'.format(record['name']),
                                  danger=True):
            return
        self.records = [r for r in self.records if r['id'] != self.selected_id]
        if self.editing_id is not None:
            self._exit_edit()
        self.selected_id = None
        self._save()
        self._refresh()
        ui.notify(self.root, '已删除', kind='success')

    def add_category(self):
        """新增工作分类并指定颜色；同名分类视为修改颜色。"""
        dialog = ui.Modal(self.root, '新建工作分类', width=460, height=320)
        ttk.Label(dialog.body, text='分类名称', style='Muted.TLabel').pack(anchor='w')
        name_entry = ttk.Entry(dialog.body)
        name_entry.pack(fill='x', pady=(self.px(4), self.px(14)))
        name_entry.focus_set()

        ttk.Label(dialog.body, text='分类颜色', style='Muted.TLabel').pack(anchor='w')
        color = {'value': PRESET_COLORS[0]}
        chip = tk.Label(dialog.body, width=4, height=1, borderwidth=0, relief='flat',
                        background=color['value'])
        chip.pack(anchor='w', pady=(self.px(4), self.px(8)))

        def pick_color():
            value = ui.ColorDialog(self.root, color=color['value']).show_result()
            if value:
                color['value'] = normalize_color(value)
                chip.configure(background=color['value'])

        ttk.Button(dialog.body, text='选择颜色…', command=pick_color).pack(anchor='w')

        def save():
            name = name_entry.get().strip()
            if not name:
                ui.notify(self.root, '请填写分类名称', kind='warning')
                return
            self.categories[name] = color['value']
            for record in self.records:
                record['category'] = self._category_of(record)
                if record['category'] == name:
                    record['color'] = color['value']
            self.settings['categories'] = self.categories
            if not self._save_settings():
                return
            self._save()
            self.category_combo.configure(values=list(self.categories))
            self._set_category(name)
            self._refresh(select=self.selected_id)
            dialog.close()
            ui.notify(self.root, '已保存分类：' + name, kind='success')

        dialog.primary.configure(text='保存', command=save)
        dialog.secondary.configure(text='取消', command=dialog.close)
        dialog.secondary.pack(side='right', padx=(0, self.px(8)))

    def confirm_done(self):
        """把选中记录标记为完成：记录完成时间，超期时顺延计划结束时间。"""
        record = self._selected_record()
        if record is None:
            ui.notify(self.root, '请先在右侧甘特图中点击选中一条记录', kind='warning')
            return
        today = date.today()
        record['done'] = True
        record['done_at'] = today.isoformat()
        moved = today > record['end']
        if moved:
            record['end'] = today
        self._save()
        if self.editing_id is not None and self.editing_id != record['id']:
            self._exit_edit()
        self._refresh(select=record['id'])
        message = '已确认完成：{}（完成时间 {}）'.format(record['name'], record['done_at'])
        if moved:
            message += '，已按实际完成时间顺延结束日期'
        ui.notify(self.root, message, kind='success', duration=4200)

    # ------------------------------------------------------------ 存储
    def _load(self):
        try:
            raw = json.loads(DATA_FILE.read_text(encoding='utf-8'))
        except (OSError, ValueError):
            return []
        records = []
        for item in raw:
            try:
                name = str(item['name'])
                start = date.fromisoformat(item['start'])
                end = date.fromisoformat(item['end'])
                status = str(item.get('status', ''))
                category = str(item.get('category') or '').strip()
                if category not in self.categories:
                    category = infer_category(name, self.categories)
                done_at = parse_date(item.get('done_at') or item.get('完成时间'))
                records.append({
                    'id': int(item['id']),
                    'name': name,
                    'start': start,
                    'end': end,
                    'status': status,
                    'category': category,
                    'color': self.categories.get(category,
                                                 normalize_color(item.get('color'))),
                    'done': bool(item.get('done')) or bool(
                        re.search(r'完成|已办|结束', status)),
                    'done_at': done_at.isoformat() if done_at else '',
                })
            except (KeyError, TypeError, ValueError):
                continue
        return records

    def _save(self):
        data = [{'id': r['id'], 'name': r['name'], 'start': r['start'].isoformat(),
                 'end': r['end'].isoformat(), 'status': r['status'],
                 'category': r['category'], 'color': r['color'],
                 'done': bool(r.get('done')), 'done_at': r.get('done_at', '')}
                for r in self.records]
        try:
            DATA_FILE.write_text(json.dumps(data, ensure_ascii=False, indent=2),
                                 encoding='utf-8')
        except OSError as exc:
            ui.Dialogs.error(self.root, '保存记录失败：{}'.format(exc))

    # ------------------------------------------------------------ 设置
    def _load_settings(self):
        defaults = {'api_key': '', 'prompt': DEFAULT_PROMPT,
                    'categories': dict(DEFAULT_CATEGORIES)}
        try:
            raw = json.loads(SETTINGS_FILE.read_text(encoding='utf-8'))
        except (OSError, ValueError):
            return defaults
        if not isinstance(raw, dict):
            return defaults
        categories = dict(DEFAULT_CATEGORIES)
        raw_categories = raw.get('categories')
        if isinstance(raw_categories, dict):
            for name, color in raw_categories.items():
                name = str(name).strip()
                if name:
                    categories[name] = normalize_color(color)
        return {
            'api_key': str(raw.get('api_key') or ''),
            'prompt': str(raw.get('prompt') or '') or DEFAULT_PROMPT,
            'categories': categories,
        }

    def _save_settings(self):
        try:
            self.settings['categories'] = self.categories
            SETTINGS_FILE.write_text(
                json.dumps(self.settings, ensure_ascii=False, indent=2), encoding='utf-8')
            return True
        except OSError as exc:
            ui.Dialogs.error(self.root, '保存设置失败：{}'.format(exc))
            return False

    def _api_key(self):
        key = str(self.settings.get('api_key') or '').strip()
        return key or os.environ.get('DEEPSEEK_API_KEY', '').strip()

    def open_settings(self):
        dialog = ui.Modal(self.root, '设置', width=640, height=600)

        ttk.Label(dialog.body, text='DeepSeek API Key', style='Strong.TLabel').pack(anchor='w')
        ttk.Label(dialog.body,
                  text='仅保存在本机设置文件中；留空时读取环境变量 DEEPSEEK_API_KEY，'
                       '导出 Word 时若仍为空会再次提示。',
                  style='Muted.TLabel', wraplength=self.px(560),
                  justify='left').pack(anchor='w', pady=(self.px(2), self.px(6)))

        key_row = ttk.Frame(dialog.body)
        key_row.pack(fill='x')
        key_var = tk.StringVar(value=self.settings.get('api_key', ''))
        key_entry = ttk.Entry(key_row, textvariable=key_var, show='•')
        key_entry.pack(fill='x')
        show_var = tk.BooleanVar(value=False)

        def toggle_key():
            key_entry.configure(show='' if show_var.get() else '•')

        ttk.Checkbutton(dialog.body, text='显示 API Key', variable=show_var,
                        command=toggle_key).pack(anchor='w', pady=(self.px(4), 0))

        ttk.Separator(dialog.body).pack(fill='x', pady=self.px(14))
        ttk.Label(dialog.body, text='总结提示词', style='Strong.TLabel').pack(anchor='w')
        ttk.Label(dialog.body,
                  text='可用占位符：{label} 期间名称、{start} 开始日期、{end} 结束日期、'
                       '{count} 记录条数。记录清单会自动附在提示词之前。',
                  style='Muted.TLabel', wraplength=self.px(560),
                  justify='left').pack(anchor='w', pady=(self.px(2), self.px(6)))

        prompt_text = ui.RoundedText(dialog.body, height=12, wrap='char')
        prompt_text.pack(fill='x')
        prompt_text.insert('1.0', self.settings.get('prompt') or DEFAULT_PROMPT)

        def reset_prompt():
            prompt_text.delete('1.0', 'end')
            prompt_text.insert('1.0', DEFAULT_PROMPT)

        ttk.Button(dialog.body, text='恢复默认提示词', style='Quiet.TButton',
                   command=reset_prompt).pack(anchor='w', pady=(self.px(6), 0))
        ttk.Label(dialog.body, text='设置文件：{}'.format(SETTINGS_FILE),
                  style='Muted.TLabel', wraplength=self.px(560),
                  justify='left').pack(anchor='w', pady=(self.px(12), 0))

        def save():
            prompt = prompt_text.get('1.0', 'end-1c').strip()
            if not prompt:
                ui.notify(self.root, '提示词不能为空', kind='warning')
                prompt_text.focus_set()
                return
            self.settings['api_key'] = key_var.get().strip()
            self.settings['prompt'] = prompt
            if self._save_settings():
                dialog.close()
                ui.notify(self.root, '设置已保存', kind='success')

        dialog.primary.configure(text='保存', command=save)
        dialog.secondary.configure(text='取消', command=dialog.close)
        dialog.secondary.pack(side='right', padx=(0, self.px(8)))

    # ------------------------------------------------------------ 导入 / 导出记录
    def export_json(self):
        path = filedialog.asksaveasfilename(
            title='导出记录为 JSON', defaultextension='.json', initialdir=str(BASE),
            initialfile='西部计划工作记录-{}.json'.format(date.today().isoformat()),
            filetypes=[('JSON 文件', '*.json')])
        if not path:
            return
        try:
            self._write_records_json(path)
        except Exception as exc:
            ui.Dialogs.error(self.root, '导出 JSON 失败：{}'.format(exc))
            return
        ui.notify(self.root, '已导出：' + os.path.basename(path), kind='success')

    def export_excel(self):
        path = filedialog.asksaveasfilename(
            title='导出记录为 Excel', defaultextension='.xlsx', initialdir=str(BASE),
            initialfile='西部计划工作记录-{}.xlsx'.format(date.today().isoformat()),
            filetypes=[('Excel 工作簿', '*.xlsx')])
        if not path:
            return
        try:
            self._write_records_xlsx(path)
        except Exception as exc:
            ui.Dialogs.error(self.root, '导出 Excel 失败：{}'.format(exc))
            return
        ui.notify(self.root, '已导出：' + os.path.basename(path), kind='success')

    def import_json(self):
        path = filedialog.askopenfilename(
            title='导入 JSON 记录', initialdir=str(BASE),
            filetypes=[('JSON 文件', '*.json'), ('所有文件', '*.*')])
        if not path:
            return
        try:
            records, skipped = self._read_records_json(path)
        except Exception as exc:
            ui.Dialogs.error(self.root, '读取 JSON 失败：{}'.format(exc))
            return
        self._apply_import(records, skipped, Path(path).name)

    def import_excel(self):
        path = filedialog.askopenfilename(
            title='导入 Excel 记录', initialdir=str(BASE),
            filetypes=[('Excel 工作簿', '*.xlsx'), ('所有文件', '*.*')])
        if not path:
            return
        try:
            records, skipped = self._read_records_xlsx(path)
        except Exception as exc:
            ui.Dialogs.error(self.root, '读取 Excel 失败：{}'.format(exc))
            return
        self._apply_import(records, skipped, Path(path).name)

    def _record_dicts(self):
        return [{'id': record['id'], 'name': record['name'],
                 'start': record['start'].isoformat(), 'end': record['end'].isoformat(),
                 'status': record['status'], 'category': record['category'],
                 'color': record['color'], 'done': bool(record.get('done')),
                 'done_at': record.get('done_at', '')}
                for record in self.records]

    def _write_records_json(self, path):
        payload = {'app': '西部计划工作记录器', 'version': 2,
                   'exported_at': datetime.now().isoformat(timespec='seconds'),
                   'categories': self.categories,
                   'records': self._record_dicts()}
        Path(path).write_text(json.dumps(payload, ensure_ascii=False, indent=2),
                              encoding='utf-8')

    def _merge_categories(self, mapping):
        """合并外部 JSON 中的分类配置，返回是否有新增分类。"""
        if not isinstance(mapping, dict):
            return False
        changed = False
        for name, color in mapping.items():
            name = str(name).strip()
            if name and name not in self.categories:
                self.categories[name] = normalize_color(color)
                changed = True
        if changed:
            self.settings['categories'] = self.categories
            self._save_settings()
        return changed

    def _read_records_json(self, path):
        raw = json.loads(Path(path).read_text(encoding='utf-8-sig'))
        if isinstance(raw, dict):
            self._merge_categories(raw.get('categories'))
            items = raw.get('records')
        else:
            items = raw
        if not isinstance(items, list):
            raise ValueError('JSON 结构不正确：应为记录数组，或包含 records 数组的对象。')
        return self._normalize_records(items)

    def _write_records_xlsx(self, path):
        from openpyxl import Workbook
        from openpyxl.styles import Alignment, Border, Font, PatternFill, Side

        workbook = Workbook()
        sheet = workbook.active
        sheet.title = '工作记录'
        sheet.append(['西部计划工作记录'])
        sheet.append(['导出时间：{}'.format(datetime.now().strftime('%Y-%m-%d %H:%M'))])
        sheet.append(['记录数量：{}'.format(len(self.records))])
        sheet.append([])
        sheet.append(['序号', '项目名称', '工作分类', '开始时间', '截止时间', '持续天数',
                      '完成情况', '完成时间', '颜色'])

        sheet.merge_cells('A1:I1')
        sheet.merge_cells('A2:I2')
        sheet.merge_cells('A3:I3')
        sheet['A1'].font = Font(size=16, bold=True)
        sheet['A1'].alignment = Alignment(horizontal='center')
        for cell in ('A2', 'A3'):
            sheet[cell].font = Font(size=11, color='606060')

        thin = Side(style='thin', color='D0D5DD')
        border = Border(left=thin, right=thin, top=thin, bottom=thin)
        head_fill = PatternFill('solid', fgColor='EAF3FF')
        for cell in sheet[5]:
            cell.font = Font(bold=True)
            cell.fill = head_fill
            cell.alignment = Alignment(horizontal='center', vertical='center')
            cell.border = border

        for index, record in enumerate(self.records, 1):
            days = (record['end'] - record['start']).days + 1
            sheet.append([index, record['name'], record['category'],
                          record['start'].isoformat(), record['end'].isoformat(), days,
                          record['status'], record.get('done_at', ''), record['color']])
            row = sheet[5 + index]
            for cell in row:
                cell.border = border
                cell.alignment = Alignment(vertical='top', wrap_text=True)
            color_cell = row[8]
            color_cell.fill = PatternFill('solid', fgColor=record['color'].lstrip('#'))
            color_cell.font = Font(color=text_color(record['color']).lstrip('#'))
            color_cell.alignment = Alignment(horizontal='center', vertical='center')

        for column, width in zip('ABCDEFGHI', (8, 34, 12, 14, 14, 12, 44, 14, 12)):
            sheet.column_dimensions[column].width = width
        sheet.freeze_panes = 'A6'
        if self.records:
            sheet.auto_filter.ref = 'A5:I{}'.format(5 + len(self.records))
        workbook.save(path)

    def _read_records_xlsx(self, path):
        from openpyxl import load_workbook

        workbook = load_workbook(path, data_only=True, read_only=True)
        try:
            sheet = workbook.active
            rows = list(sheet.iter_rows(values_only=True))
        finally:
            workbook.close()

        header_index = None
        mapping = {}
        for index, row in enumerate(rows[:30]):
            values = [str(cell).strip() if cell is not None else '' for cell in row]
            if (any(value in ('项目名称', '工作内容') for value in values)
                    and any('开始' in value for value in values)):
                header_index = index
                mapping = {value: column for column, value in enumerate(values) if value}
                break
        if header_index is None:
            raise ValueError('未找到表头：Excel 需包含“项目名称”和“开始时间”列。')

        def find(*names):
            for name in names:
                if name in mapping:
                    return mapping[name]
            for label, column in mapping.items():
                if any(name in label for name in names):
                    return column
            return None

        columns = {
            'name': find('项目名称', '工作内容', '名称'),
            'category': find('工作分类', '分类'),
            'start': find('开始时间', '开始日期', '起始时间', '起始日期'),
            'end': find('截止时间', '截至时间', '结束时间', '截止日期', '截至日期', '结束日期'),
            'status': find('完成情况', '完成说明', '备注'),
            'done_at': find('完成时间', '确认完成时间'),
            'color': find('颜色', '条形颜色'),
        }
        if columns['name'] is None or columns['start'] is None or columns['end'] is None:
            raise ValueError('Excel 缺少“项目名称”“开始时间”“截止时间”中的必要列。')

        items = []
        for row in rows[header_index + 1:]:
            if row is None:
                continue
            values = {}
            for key, column in columns.items():
                values[key] = row[column] if column is not None and column < len(row) else None
            if not any(values[key] not in (None, '') for key in ('name', 'start', 'end')):
                continue
            items.append(values)
        return self._normalize_records(items)

    def _normalize_records(self, items):
        records = []
        skipped = 0
        for item in items:
            if not isinstance(item, dict):
                skipped += 1
                continue
            name = str(item.get('name') or item.get('项目名称') or '').strip()
            start = parse_date(item.get('start') or item.get('开始时间'))
            end = parse_date(item.get('end') or item.get('截止时间') or item.get('截至时间'))
            if not name or start is None or end is None or end < start:
                skipped += 1
                continue
            status = str(item.get('status') or item.get('完成情况') or '').strip()
            category = str(item.get('category') or item.get('工作分类')
                           or item.get('分类') or '').strip()
            if not category:
                category = infer_category(name, self.categories)
            if category in self.categories:
                color = self.categories[category]
            else:
                color = normalize_color(item.get('color') or item.get('颜色'))
            done_at = parse_date(item.get('done_at') or item.get('完成时间'))
            records.append({
                'name': name,
                'start': start,
                'end': end,
                'status': status,
                'category': category,
                'color': color,
                'done': bool(item.get('done')) or done_at is not None
                or bool(re.search(r'完成|已办|结束', status)),
                'done_at': done_at.isoformat() if done_at else '',
            })
        return records, skipped

    def _apply_import(self, records, skipped, source):
        if not records:
            ui.Dialogs.warning(self.root,
                               '“{}”中没有可导入的记录（{} 条无效）。'.format(source, skipped))
            return
        mode = self._ask_import_mode(len(records))
        if mode is None:
            return
        for record in records:
            if record['category'] not in self.categories:
                self.categories[record['category']] = record['color']
        self.settings['categories'] = self.categories
        self._save_settings()
        self.category_combo.configure(values=list(self.categories))
        if mode == 'replace' and self.records:
            if not ui.Dialogs.confirm(
                    self.root, '替换将删除现有 {} 条记录，确定继续吗？'.format(len(self.records)),
                    danger=True):
                return
        merged = ([] if mode == 'replace' else list(self.records)) + records
        for index, record in enumerate(merged, 1):
            record['id'] = index
        self.records = merged
        if self.editing_id is not None:
            self._exit_edit()
        self.selected_id = None
        self._save()
        self._refresh()
        message = '已从 {} 导入 {} 条记录'.format(source, len(records))
        if skipped:
            message += '，跳过 {} 条无效数据'.format(skipped)
        ui.notify(self.root, message, kind='success', duration=4500)

    def _ask_import_mode(self, count):
        dialog = ui.Modal(self.root, '导入记录', width=520, height=260)
        ttk.Label(dialog.body,
                  text='读取到 {} 条记录，当前已有 {} 条。'.format(count, len(self.records)),
                  style='Strong.TLabel').pack(anchor='w')
        ttk.Label(dialog.body,
                  text='追加：保留现有记录并合并导入；替换：清空现有记录后导入。',
                  style='Muted.TLabel', wraplength=self.px(430),
                  justify='left').pack(anchor='w', pady=(self.px(8), 0))
        choice = {'mode': None}

        def choose(mode):
            choice['mode'] = mode
            dialog.close()

        dialog.primary.configure(text='追加', command=lambda: choose('append'))
        dialog.secondary.configure(text='替换', command=lambda: choose('replace'))
        dialog.secondary.pack(side='right', padx=(0, self.px(8)))
        self.root.wait_window(dialog)
        return choice['mode']

    # ------------------------------------------------------------ 导出
    def _refresh_quarter_options(self):
        today = date.today()
        labels, values = [], []
        # 上一个工作年度 4 个季度 + 当前工作年度 4 个季度 + 下一年度 4 个季度
        base_year = today.year - 1 if today.month < 8 else today.year - 1
        for year in range(base_year, base_year + 4):
            year_start = date(year, 8, 1)
            for quarter in range(1, 5):
                start = _add_months(year_start, (quarter - 1) * 3)
                end = _add_months(start, 3) - timedelta(days=1)
                label = '{}年第{}季度（{} 至 {}）'.format(year, quarter, start, end)
                labels.append(label)
                values.append((label, start, end))
        self._quarter_values = values
        self.quarter_combo['values'] = labels
        target_start, target_end, _ = quarter_bounds(today)
        for idx, (_, s, e) in enumerate(values):
            if s == target_start and e == target_end:
                self.quarter_combo.current(idx)
                break
        else:
            self.quarter_combo.current(0)

    def export_selected_quarter(self):
        idx = self.quarter_combo.current()
        if idx < 0:
            ui.notify(self.root, '请先从下拉框中选择一个季度', kind='warning')
            return
        label, start, end = self._quarter_values[idx]
        self._export_range(label, start, end)

    def _period(self, kind):
        today = date.today()
        if kind == 'week':
            start, end = week_bounds(today)
            return '本周', start, end
        if kind == 'quarter':
            start, end, quarter = quarter_bounds(today)
            return '本年度第{}季度'.format(quarter), start, end
        start, end = work_year_bounds(today)
        return '本年度', start, end

    def export(self, kind):
        label, start, end = self._period(kind)
        self._export_range(label, start, end)

    def _export_range(self, label, start, end):
        records = [r for r in self.records if r['start'] <= end and r['end'] >= start]
        if not records:
            ui.notify(self.root, '{}（{} 至 {}）没有记录'.format(label, start, end),
                      kind='warning')
            return
        fmt = self._ask_format(label, start, end, len(records))
        if fmt is None:
            return
        if fmt == 'xlsx':
            path = filedialog.asksaveasfilename(
                title='保存 Excel', defaultextension='.xlsx',
                initialdir=str(BASE), initialfile='{}-工作总结.xlsx'.format(label),
                filetypes=[('Excel 工作簿', '*.xlsx')])
            if not path:
                return
            try:
                self._write_xlsx(path, label, start, end, records)
            except Exception as exc:
                ui.Dialogs.error(self.root, '导出 Excel 失败：{}'.format(exc))
                return
            ui.notify(self.root, '已导出：' + os.path.basename(path), kind='success')
            return

        api_key = self._api_key()
        if not api_key:
            api_key = ui.Dialogs.ask_string(self.root, '请输入 DeepSeek API Key',
                                            initial='')
            if not api_key:
                return
        path = filedialog.asksaveasfilename(
            title='保存 Word 文档', defaultextension='.docx',
            initialdir=str(BASE), initialfile='{}-工作总结.docx'.format(label),
            filetypes=[('Word 文档', '*.docx')])
        if not path:
            return

        self._show_progress()
        thread = threading.Thread(target=self._generate_docx,
                                  args=(api_key, path, label, start, end, records),
                                  daemon=True)
        thread.start()

    def _ask_format(self, label, start, end, count):
        dialog = ui.Modal(self.root, '选择导出格式', width=470, height=250)
        ttk.Label(dialog.body, text='{}：{} 至 {}（{} 个项目）'.format(label, start, end, count),
                  style='Strong.TLabel', wraplength=self.px(400),
                  justify='left').pack(anchor='w')
        ttk.Label(dialog.body, wraplength=self.px(400), justify='left',
                  style='Muted.TLabel',
                  text='Excel：输出项目明细表格。Word：调用 DeepSeek 生成总结正文，'
                       '并附项目明细表。').pack(anchor='w', pady=(self.px(10), 0))
        choice = {'format': None}

        def choose(fmt):
            choice['format'] = fmt
            dialog.close()

        dialog.primary.configure(text='Word（AI 生成）', command=lambda: choose('docx'))
        dialog.secondary.configure(text='Excel', command=lambda: choose('xlsx'))
        dialog.secondary.pack(side='right', padx=(0, self.px(8)))
        self.root.wait_window(dialog)
        return choice['format']

    # ------------------------------------------------------------ AI 与文档
    def _generate_docx(self, api_key, path, label, start, end, records):
        try:
            text = self._ask_deepseek(api_key, label, start, end, records)
            self._write_docx(path, label, start, end, text, records)
            self.result_queue.put(('done', path))
        except Exception as exc:
            self.result_queue.put(('error', str(exc)))

    def _ask_deepseek(self, api_key, label, start, end, records):
        import requests

        lines = ['统计周期：{} 至 {}'.format(start, end), '项目记录：']
        for index, record in enumerate(records, 1):
            lines.append('{}. 工作分类：{}；项目名称：{}；开始时间：{}；截至时间：{}；'
                         '完成情况：{}'.format(
                             index, record['category'], record['name'], record['start'],
                             record['end'], record['status'] or '（未填写）'))
        prompt = '\n'.join(lines)
        template = str(self.settings.get('prompt') or DEFAULT_PROMPT)
        instruction = (template.replace('{label}', label)
                       .replace('{start}', start.isoformat())
                       .replace('{end}', end.isoformat())
                       .replace('{count}', str(len(records))))
        prompt += '\n\n' + instruction
        response = requests.post(
            DEEPSEEK_URL,
            headers={'Authorization': 'Bearer ' + api_key,
                     'Content-Type': 'application/json'},
            json={'model': 'deepseek-chat',
                  'messages': [
                      {'role': 'system',
                       'content': '你是西部计划志愿者工作记录助手，擅长撰写规范、朴实的中文工作总结。'},
                      {'role': 'user', 'content': prompt}],
                  'temperature': 0.7, 'max_tokens': 2400, 'stream': False},
            timeout=180)
        response.raise_for_status()
        content = response.json()['choices'][0]['message']['content'].strip()
        if not content:
            raise RuntimeError('DeepSeek 返回了空内容')
        return content

    def _write_docx(self, path, label, start, end, text, records):
        from docx import Document
        from docx.enum.text import WD_ALIGN_PARAGRAPH
        from docx.oxml.ns import qn
        from docx.shared import Pt

        document = Document()
        normal = document.styles['Normal']
        normal.font.name = '宋体'
        normal.font.size = Pt(12)
        if normal.element.rPr is not None and normal.element.rPr.rFonts is not None:
            normal.element.rPr.rFonts.set(qn('w:eastAsia'), '宋体')

        title = document.add_heading('{}工作总结'.format(label), level=0)
        title.alignment = WD_ALIGN_PARAGRAPH.CENTER
        info = document.add_paragraph('统计周期：{} 至 {}'.format(start, end))
        info.alignment = WD_ALIGN_PARAGRAPH.CENTER

        for block in text.split('\n'):
            block = block.strip()
            if not block:
                continue
            paragraph = document.add_paragraph(block)
            paragraph.paragraph_format.first_line_indent = Pt(24)
            paragraph.paragraph_format.line_spacing = 1.5

        document.add_paragraph()
        document.add_paragraph('附表：项目记录').runs[0].bold = True
        table = document.add_table(rows=1, cols=6)
        table.style = 'Table Grid'
        for cell, value in zip(table.rows[0].cells,
                               ('序号', '项目名称', '工作分类', '开始时间', '截至时间', '完成情况')):
            cell.text = value
        for index, record in enumerate(records, 1):
            cells = table.add_row().cells
            cells[0].text = str(index)
            cells[1].text = record['name']
            cells[2].text = record['category']
            cells[3].text = record['start'].isoformat()
            cells[4].text = record['end'].isoformat()
            cells[5].text = record['status']
        document.save(path)

    def _write_xlsx(self, path, label, start, end, records):
        from openpyxl import Workbook
        from openpyxl.styles import Alignment, Border, Font, PatternFill, Side

        workbook = Workbook()
        sheet = workbook.active
        sheet.title = '工作总结'
        sheet.append(['{}工作总结'.format(label)])
        sheet.append(['统计周期：{} 至 {}'.format(start, end)])
        sheet.append(['项目数量：{}'.format(len(records))])
        sheet.append([])
        sheet.append(['序号', '项目名称', '工作分类', '开始时间', '截至时间', '持续天数',
                      '完成情况'])

        thin = Side(style='thin', color='D0D5DD')
        border = Border(left=thin, right=thin, top=thin, bottom=thin)
        head_fill = PatternFill('solid', fgColor='EAF3FF')
        sheet.merge_cells('A1:G1')
        sheet['A1'].font = Font(size=16, bold=True)
        sheet['A1'].alignment = Alignment(horizontal='center')
        sheet.merge_cells('A2:G2')
        sheet.merge_cells('A3:G3')
        for cell in ('A2', 'A3'):
            sheet[cell].font = Font(size=11, color='606060')
        for cell in sheet[5]:
            cell.font = Font(bold=True)
            cell.fill = head_fill
            cell.alignment = Alignment(horizontal='center', vertical='center')
            cell.border = border

        for index, record in enumerate(records, 1):
            days = (record['end'] - record['start']).days + 1
            sheet.append([index, record['name'], record['category'],
                          record['start'].isoformat(), record['end'].isoformat(), days,
                          record['status']])
            for cell in sheet[5 + index]:
                cell.border = border
                cell.alignment = Alignment(vertical='top', wrap_text=True)

        for column, width in zip('ABCDEFG', (8, 34, 12, 14, 14, 12, 46)):
            sheet.column_dimensions[column].width = width
        sheet.freeze_panes = 'A6'
        workbook.save(path)

    # ------------------------------------------------------------ 后台任务回调
    def _poll_results(self):
        try:
            while True:
                kind, payload = self.result_queue.get_nowait()
                if kind == 'done':
                    self._close_progress()
                    ui.notify(self.root, '已导出：' + os.path.basename(payload),
                              kind='success', duration=5000)
                elif kind == 'error':
                    self._close_progress()
                    ui.Dialogs.error(self.root, '生成工作总结失败：\n{}'.format(payload))
        except queue.Empty:
            pass
        self.root.after(150, self._poll_results)

    def _show_progress(self):
        dialog = ui.Modal(self.root, '正在生成工作总结', width=430, height=210)
        ttk.Label(dialog.body, text='正在调用 DeepSeek 生成总结正文，请稍候…',
                  style='Muted.TLabel', wraplength=self.px(360),
                  justify='left').pack(anchor='w')
        progress = ui.TextProgress(dialog.body, mode='indeterminate', text='生成中…')
        progress.pack(fill='x', pady=self.px(14))
        progress.start()
        dialog.primary.configure(text='后台运行', command=dialog.close)
        dialog.secondary.pack_forget()
        self.progress_dialog = dialog

    def _close_progress(self):
        dialog = getattr(self, 'progress_dialog', None)
        if dialog is not None and dialog.winfo_exists():
            dialog.close()
        self.progress_dialog = None


def report_exception(exc, value, tb):
    """把打包后（无控制台）的异常写入日志，便于排查。"""
    text = ''.join(traceback.format_exception(exc, value, tb))
    try:
        with LOG_FILE.open('a', encoding='utf-8') as handle:
            handle.write('[{:%Y-%m-%d %H:%M:%S}]\n{}\n'.format(datetime.now(), text))
    except OSError:
        pass
    if sys.stderr is not None:
        sys.stderr.write(text)


def main():
    ui.enable_dpi_awareness()
    root = tk.Tk()
    ui.apply_theme(root)
    ui.configure_fluent(root)
    root.report_callback_exception = report_exception
    WorkRecorder(root)
    root.mainloop()


if __name__ == '__main__':
    try:
        main()
    except Exception:
        report_exception(*sys.exc_info())
        raise
