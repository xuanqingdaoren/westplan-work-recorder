//! Custom-painted sticky gantt chart built on egui's two-axis scroll area.

use crate::theme;
use chrono::{Datelike, Duration, Local, NaiveDate};
use eframe::egui::{
    Align2, Color32, CursorIcon, Pos2, Rect, Rounding, ScrollArea, Sense, Stroke, Ui, Vec2,
};
use recorder_core::{add_months, text_color, Record};

const LABEL_W: f32 = 214.0;
const HEADER_H: f32 = 54.0;
const ROW_H: f32 = 44.0;
const BAND_H: f32 = 27.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GanttAction {
    None,
    Select(Option<i64>),
}

pub struct GanttView {
    pub day_width: f32,
    last_offset: Vec2,
}

impl Default for GanttView {
    fn default() -> Self {
        Self {
            day_width: 26.0,
            last_offset: Vec2::ZERO,
        }
    }
}

impl GanttView {
    fn visible_date_range(
        records: &[Record],
        range_override: Option<(NaiveDate, NaiveDate)>,
        today: NaiveDate,
    ) -> (NaiveDate, NaiveDate) {
        if let Some((low, high)) = range_override {
            return (low - Duration::days(1), high + Duration::days(1));
        }
        let (mut low, mut high) = if records.is_empty() {
            (today, today)
        } else {
            let mut low = records[0].start.min(records[0].end);
            let mut high = records[0].start.max(records[0].end);
            for record in records.iter().skip(1) {
                low = low.min(record.start).min(record.end);
                high = high.max(record.start).max(record.end);
            }
            (low.min(today), high.max(today))
        };
        low -= Duration::days(4);
        high += Duration::days(6);
        (low, high)
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        records: &[Record],
        selected_id: Option<i64>,
        range_override: Option<(NaiveDate, NaiveDate)>,
    ) -> GanttAction {
        let today = Local::now().date_naive();
        let (low, high) = Self::visible_date_range(records, range_override, today);
        let days = (high - low).num_days() + 1;
        let rows = records.len();
        let scroll_rect = ui.available_rect_before_wrap();
        let pointer_before = ui.input(|input| input.pointer.hover_pos());
        let ctrl = ui.input(|input| input.modifiers.ctrl);

        // Ctrl + wheel zooms around the pointer position. Positive delta zooms
        // in, and the date under the pointer stays in place.
        let mut offset_override: Option<Vec2> = None;
        if ctrl {
            if let Some(pointer) = pointer_before {
                if scroll_rect.contains(pointer) {
                    let (raw, smooth) =
                        ui.input(|input| (input.raw_scroll_delta.y, input.smooth_scroll_delta.y));
                    let delta = if smooth.abs() > 0.01 { smooth } else { raw };
                    if delta.abs() > 0.01 {
                        let factor = 1.0018_f32.powf(delta.clamp(-240.0, 240.0));
                        let old_width = self.day_width;
                        let new_width = (old_width * factor).clamp(4.0, 160.0);
                        if (new_width - old_width).abs() > 0.005 {
                            let body_left = scroll_rect.left() + LABEL_W;
                            let local_x = (pointer.x - body_left).max(0.0);
                            let timeline_x = (local_x + self.last_offset.x) / old_width;
                            self.day_width = new_width;
                            let new_offset_x = (timeline_x * new_width - local_x).max(0.0);
                            offset_override = Some(Vec2::new(new_offset_x, self.last_offset.y));
                        }
                    }
                }
            }
        }

        let day_w = self.day_width;
        let total_w = days as f32 * day_w;
        let rows_h = rows.max(1) as f32 * ROW_H;
        let content_size = Vec2::new(LABEL_W + total_w, HEADER_H + rows_h);
        let mut area = ScrollArea::both()
            .id_salt("gantt_scroll")
            .auto_shrink([false, false]);
        if let Some(offset) = offset_override {
            area = area.scroll_offset(offset);
        }
        let mut action = GanttAction::None;
        let output = area.show_viewport(ui, |ui, viewport| {
            let (_content_rect, response) = ui.allocate_exact_size(content_size, Sense::click());
            let clip = ui.clip_rect();
            let painter = ui.painter().clone();
            let body_left = clip.left() + LABEL_W;
            let body_top = clip.top() + HEADER_H;
            let body_clip = Rect::from_min_max(Pos2::new(body_left, body_top), clip.max);
            let header_clip = Rect::from_min_max(Pos2::new(body_left, clip.top()), clip.max);
            let labels_clip = Rect::from_min_max(
                Pos2::new(clip.left(), body_top),
                Pos2::new(body_left, clip.bottom()),
            );
            let header_painter = painter.with_clip_rect(header_clip);
            let body_painter = painter.with_clip_rect(body_clip);
            let labels_painter = painter.with_clip_rect(labels_clip);
            let body_width = (clip.right() - body_left).max(1.0);
            let body_height = (clip.bottom() - body_top).max(1.0);
            let sx = |timeline_x: f32| body_left + timeline_x - viewport.min.x;
            let sy = |row_index: usize| body_top + row_index as f32 * ROW_H - viewport.min.y;

            // Base surfaces.
            painter.rect_filled(clip, 0.0, theme::SURFACE);
            body_painter.rect_filled(body_clip, 0.0, theme::SURFACE);
            header_painter.rect_filled(header_clip, 0.0, theme::SURFACE_ALT);

            let first_row = ((viewport.min.y - ROW_H).max(0.0) / ROW_H).floor() as usize;
            let last_row = (((viewport.min.y + body_height) / ROW_H).ceil() as usize + 1).min(rows);
            let visible_rows = first_row.min(rows)..last_row;

            // Row backgrounds, selection tint and separators.
            for index in visible_rows.clone() {
                let top = sy(index).max(body_top);
                let bottom = (sy(index) + ROW_H).min(clip.bottom());
                if bottom <= top {
                    continue;
                }
                let record = &records[index];
                let selected = selected_id == Some(record.id);
                if selected {
                    body_painter.rect_filled(
                        Rect::from_min_max(
                            Pos2::new(body_left, top),
                            Pos2::new(clip.right(), bottom),
                        ),
                        0.0,
                        theme::SELECTED,
                    );
                } else if index % 2 == 1 {
                    body_painter.rect_filled(
                        Rect::from_min_max(
                            Pos2::new(body_left, top),
                            Pos2::new(clip.right(), bottom),
                        ),
                        0.0,
                        Color32::from_rgb(250, 252, 254),
                    );
                }
                body_painter.line_segment(
                    [
                        Pos2::new(body_left, bottom - 0.5),
                        Pos2::new(clip.right(), bottom - 0.5),
                    ],
                    Stroke::new(1.0_f32, theme::BORDER),
                );
            }

            // Vertical month boundaries, date ticks and grid lines.
            let mut month =
                NaiveDate::from_ymd_opt(low.year(), low.month(), 1).expect("valid month");
            while month <= high {
                let next = add_months(month, 1);
                let first = month.max(low);
                let last = (next - Duration::days(1)).min(high);
                let dx1 = (first - low).num_days() as f32 * day_w;
                let dx2 = ((last - low).num_days() + 1) as f32 * day_w;
                let x1 = sx(dx1);
                let x2 = sx(dx2);
                if x2 > body_left && x1 < clip.right() {
                    let band = Rect::from_min_max(
                        Pos2::new(x1.max(body_left), clip.top()),
                        Pos2::new(x2.min(clip.right()), clip.top() + BAND_H),
                    );
                    header_painter.rect_filled(band, 0.0, theme::SURFACE_ALT);
                    header_painter.line_segment(
                        [
                            Pos2::new(band.left(), band.bottom() - 0.5),
                            Pos2::new(band.right(), band.bottom() - 0.5),
                        ],
                        Stroke::new(1.0_f32, theme::BORDER),
                    );
                    // Only label a month when its visible part is wide enough
                    // to show the complete label; otherwise a partial band at
                    // the left edge would render a clipped "2026年" fragment.
                    if band.width() > 86.0 {
                        let month_clip = Rect::from_min_max(
                            Pos2::new(x1.max(body_left), clip.top()),
                            Pos2::new(x2.min(clip.right()), clip.top() + BAND_H),
                        );
                        painter.with_clip_rect(month_clip).text(
                            Pos2::new(x1.max(body_left) + 9.0, clip.top() + BAND_H * 0.5),
                            Align2::LEFT_CENTER,
                            format!("{}年{}月", month.year(), month.month()),
                            theme::font(12.0, true),
                            theme::TEXT,
                        );
                    }
                    if x1 >= body_left && x1 <= clip.right() {
                        body_painter.line_segment(
                            [Pos2::new(x1, body_top), Pos2::new(x1, clip.bottom())],
                            Stroke::new(1.0_f32, theme::BORDER_STRONG),
                        );
                    }
                }
                month = next;
            }

            let step: i64 = if day_w >= 16.0 { 1 } else { 7 };
            let first_tick = ((viewport.min.x.max(0.0) / day_w).floor() as i64 / step) * step;
            let last_tick = (((viewport.min.x + body_width) / day_w).ceil() as i64).min(days - 1);
            let mut tick = first_tick;
            while tick <= last_tick && tick < days {
                let date = low + Duration::days(tick);
                let dx = tick as f32 * day_w;
                let x = sx(dx);
                let x_center = sx(dx + day_w * 0.5);
                if x_center >= body_left - 18.0 && x_center <= clip.right() + 18.0 {
                    let label = if step == 1 {
                        date.day().to_string()
                    } else {
                        format!("{}/{}", date.month(), date.day())
                    };
                    header_painter.text(
                        Pos2::new(x_center, clip.top() + BAND_H + (HEADER_H - BAND_H) * 0.5),
                        Align2::CENTER_CENTER,
                        label,
                        theme::font(11.0, false),
                        theme::MUTED,
                    );
                }
                if x >= body_left && x <= clip.right() {
                    let color = if step == 1 {
                        Color32::from_rgb(238, 242, 247)
                    } else {
                        theme::BORDER_STRONG
                    };
                    body_painter.line_segment(
                        [Pos2::new(x, body_top), Pos2::new(x, clip.bottom())],
                        Stroke::new(1.0_f32, color),
                    );
                }
                tick += step;
            }

            // Today marker.
            if low <= today && today <= high {
                let dx = ((today - low).num_days() as f32 + 0.5) * day_w;
                let x = sx(dx);
                if x >= body_left - 1.0 && x <= clip.right() + 1.0 {
                    header_painter.line_segment(
                        [
                            Pos2::new(x, clip.top() + BAND_H),
                            Pos2::new(x, clip.top() + HEADER_H),
                        ],
                        Stroke::new(2.0_f32, theme::TODAY),
                    );
                    let mut y = body_top;
                    while y < clip.bottom() {
                        let end = (y + 5.0).min(clip.bottom());
                        body_painter.line_segment(
                            [Pos2::new(x, y), Pos2::new(x, end)],
                            Stroke::new(1.4_f32, theme::TODAY.gamma_multiply(0.62)),
                        );
                        y += 9.0;
                    }
                }
            }

            // Bars for visible rows only.
            for index in visible_rows.clone() {
                let record = &records[index];
                let row_top = sy(index);
                let dx1 = (record.start.min(record.end) - low).num_days() as f32 * day_w + 1.0;
                let dx2 =
                    ((record.start.max(record.end) - low).num_days() + 1) as f32 * day_w - 1.0;
                let left = sx(dx1);
                let right = sx(dx2).max(left + 4.0);
                if right < body_left - 2.0 || left > clip.right() + 2.0 {
                    continue;
                }
                let bar = Rect::from_min_max(
                    Pos2::new(left, row_top + 9.0),
                    Pos2::new(right, row_top + ROW_H - 9.0),
                );
                let color = theme::parse_hex(&record.color);
                let selected = selected_id == Some(record.id);
                let rounding = Rounding::same(6.0);
                body_painter.rect_filled(bar, rounding, color);
                body_painter.rect_stroke(
                    bar,
                    rounding,
                    if selected {
                        Stroke::new(2.0_f32, theme::ACCENT_DARK)
                    } else {
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(15, 23, 42, 28))
                    },
                );
                let span = right - left;
                let foreground = theme::parse_hex(text_color(&record.color));
                if span > 64.0 {
                    let reserved = if record.done { 24.0 } else { 8.0 };
                    let text_width = (span - 16.0 - reserved).max(12.0);
                    let text_clip = Rect::from_min_max(
                        Pos2::new(bar.left() + 7.0, bar.top() + 1.0),
                        Pos2::new(bar.right() - reserved, bar.bottom() - 1.0),
                    )
                    .intersect(body_clip);
                    let galley = ui.fonts(|fonts| {
                        fonts.layout(
                            record.name.clone(),
                            theme::font(11.0, true),
                            foreground,
                            text_width,
                        )
                    });
                    body_painter.with_clip_rect(text_clip).galley(
                        Pos2::new(bar.left() + 8.0, bar.center().y - galley.size().y * 0.5),
                        galley,
                        foreground,
                    );
                }
                if record.done && span > 30.0 {
                    // Draw the tick instead of relying on a font glyph: the
                    // bold YaHei face does not include U+2713 on every system.
                    let tip = Pos2::new(bar.right() - 9.0, bar.center().y);
                    let check_left = Pos2::new(tip.x - 8.0, tip.y + 1.0);
                    let check_mid = Pos2::new(tip.x - 4.5, tip.y + 4.5);
                    let stroke = Stroke::new(1.7_f32, foreground);
                    body_painter.line_segment([check_left, check_mid], stroke);
                    body_painter.line_segment([check_mid, tip], stroke);
                }
            }

            // Empty state within the timeline body.
            if rows == 0 {
                let center = Pos2::new(body_left + body_width * 0.5, body_top + body_height * 0.38);
                body_painter.text(
                    center,
                    Align2::CENTER_CENTER,
                    "暂无记录",
                    theme::font(19.0, true),
                    theme::TEXT_SECONDARY,
                );
                body_painter.text(
                    center + Vec2::new(0.0, 29.0),
                    Align2::CENTER_CENTER,
                    "请在左侧添加项目，时间轴会随记录自动展开",
                    theme::font(13.0, false),
                    theme::MUTED,
                );
            }

            // Sticky label column.
            labels_painter.rect_filled(labels_clip, 0.0, theme::SURFACE);
            for index in visible_rows.clone() {
                let top = sy(index);
                let bottom = top + ROW_H;
                let record = &records[index];
                let selected = selected_id == Some(record.id);
                if selected {
                    labels_painter.rect_filled(
                        Rect::from_min_max(
                            Pos2::new(clip.left(), top.max(body_top)),
                            Pos2::new(body_left, bottom.min(clip.bottom())),
                        ),
                        0.0,
                        theme::SELECTED,
                    );
                    labels_painter.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(clip.left(), top + 8.0),
                            Vec2::new(3.0, ROW_H - 16.0),
                        ),
                        Rounding::same(2.0),
                        theme::ACCENT,
                    );
                }
                labels_painter.line_segment(
                    [
                        Pos2::new(clip.left(), bottom - 0.5),
                        Pos2::new(body_left, bottom - 0.5),
                    ],
                    Stroke::new(1.0_f32, theme::BORDER),
                );
                let galley = ui.fonts(|fonts| {
                    fonts.layout(
                        record.name.clone(),
                        theme::font(13.0, false),
                        if selected {
                            theme::TEXT
                        } else {
                            theme::TEXT_SECONDARY
                        },
                        LABEL_W - 32.0,
                    )
                });
                let text_y = top + (ROW_H - galley.size().y).max(0.0) * 0.5;
                let row_clip = Rect::from_min_max(
                    Pos2::new(clip.left(), top.max(body_top)),
                    Pos2::new(body_left, bottom.min(clip.bottom())),
                );
                labels_painter.with_clip_rect(row_clip).galley(
                    Pos2::new(clip.left() + 15.0, text_y),
                    galley,
                    theme::TEXT,
                );
            }
            labels_painter.line_segment(
                [
                    Pos2::new(body_left - 0.5, body_top),
                    Pos2::new(body_left - 0.5, clip.bottom()),
                ],
                Stroke::new(1.0_f32, theme::BORDER),
            );

            // Sticky timeline header border and corner title. The month bands
            // and date ticks were already painted into `header_painter` above;
            // this clip layer sits above the rows, so they remain sticky.
            header_painter.line_segment(
                [
                    Pos2::new(body_left, body_top - 0.5),
                    Pos2::new(clip.right(), body_top - 0.5),
                ],
                Stroke::new(1.0_f32, theme::BORDER),
            );
            header_painter.line_segment(
                [
                    Pos2::new(body_left - 0.5, clip.top()),
                    Pos2::new(body_left - 0.5, body_top),
                ],
                Stroke::new(1.0_f32, theme::BORDER),
            );
            let corner = Rect::from_min_size(clip.min, Vec2::new(LABEL_W, HEADER_H));
            let corner_painter = painter.with_clip_rect(corner);
            corner_painter.rect_filled(corner, 0.0, theme::SURFACE_ALT);
            corner_painter.text(
                Pos2::new(clip.left() + 16.0, clip.top() + 10.0),
                Align2::LEFT_TOP,
                "项目 / 时间轴",
                theme::font(11.0, false),
                theme::FAINT,
            );
            corner_painter.text(
                Pos2::new(clip.left() + 16.0, clip.top() + HEADER_H - 12.0),
                Align2::LEFT_BOTTOM,
                "项目名称",
                theme::font(13.0, true),
                theme::TEXT,
            );

            // Clicking either the sticky labels or the bars selects the row.
            let pointer = ui.input(|input| input.pointer.interact_pos());
            if response.clicked() {
                if let Some(pointer) = pointer {
                    if pointer.y >= body_top && pointer.y <= clip.bottom() {
                        let row =
                            ((pointer.y - body_top + viewport.min.y) / ROW_H).floor() as isize;
                        if row >= 0 && (row as usize) < rows {
                            action = GanttAction::Select(Some(records[row as usize].id));
                        } else {
                            action = GanttAction::Select(None);
                        }
                    }
                }
            }
            if let Some(pointer) = pointer {
                if pointer.y >= body_top && pointer.y <= clip.bottom() && rows > 0 {
                    let row = ((pointer.y - body_top + viewport.min.y) / ROW_H).floor() as isize;
                    if row >= 0 && (row as usize) < rows && response.hovered() {
                        ui.output_mut(|output| output.cursor_icon = CursorIcon::PointingHand);
                    }
                }
            }
        });
        self.last_offset = output.state.offset;
        action
    }
}
