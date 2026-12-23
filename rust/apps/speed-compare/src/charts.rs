//! Custom-painted comparison charts (no plotting dependency required).

use crate::theme;
use eframe::egui::{Align2, Color32, Pos2, Rect, Rounding, Sense, Stroke, Ui, Vec2};
use speed_core::{ComparisonReport, ProgramSlot, RunPhase, RunSample};

pub fn format_ms(milliseconds: f64) -> String {
    if !milliseconds.is_finite() {
        return "—".to_string();
    }
    let value = milliseconds.abs();
    if value >= 1000.0 {
        format!("{:.3} s", milliseconds / 1000.0)
    } else if value >= 10.0 {
        format!("{:.2} ms", milliseconds)
    } else if value >= 0.1 {
        format!("{:.3} ms", milliseconds)
    } else {
        format!("{:.4} ms", milliseconds)
    }
}

pub fn format_ms_exact(milliseconds: f64) -> String {
    if milliseconds.is_finite() {
        format!("{:.3} ms", milliseconds)
    } else {
        "—".to_string()
    }
}

pub fn format_delta(milliseconds: f64) -> String {
    if milliseconds > 0.0 {
        format!("+{:.3}", milliseconds)
    } else {
        format!("{:.3}", milliseconds)
    }
}

fn format_axis(milliseconds: f64) -> String {
    if milliseconds >= 1000.0 {
        format!("{:.1}s", milliseconds / 1000.0)
    } else if milliseconds >= 100.0 {
        format!("{:.0}", milliseconds)
    } else if milliseconds >= 10.0 {
        format!("{:.1}", milliseconds)
    } else {
        format!("{:.2}", milliseconds)
    }
}

fn successful_values(samples: &[RunSample], slot: ProgramSlot) -> Vec<f64> {
    samples
        .iter()
        .filter(|sample| {
            sample.phase == RunPhase::Measured && sample.slot == slot && sample.success
        })
        .map(|sample| sample.elapsed_ms)
        .collect()
}

/// Two horizontal mean bars with individual round observations overlaid as
/// white-centered dots. Scaling is shared so bar lengths are directly comparable.
pub fn mean_bars(ui: &mut Ui, report: &ComparisonReport, samples: &[RunSample]) {
    let height = 164.0;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    let values_a = successful_values(samples, ProgramSlot::A);
    let values_b = successful_values(samples, ProgramSlot::B);
    let mut max_value = 0.0_f64;
    for value in values_a.iter().chain(values_b.iter()) {
        max_value = max_value.max(*value);
    }
    if let Some(stats) = &report.a.stats {
        max_value = max_value.max(stats.mean_ms);
    }
    if let Some(stats) = &report.b.stats {
        max_value = max_value.max(stats.mean_ms);
    }
    max_value *= 1.06;
    let max_value = max_value.max(0.001);

    let track_left = rect.left() + 50.0;
    let track_right = (rect.right() - 98.0).max(track_left + 90.0);
    let track_width = track_right - track_left;
    for (row_index, slot) in ProgramSlot::ALL.iter().copied().enumerate() {
        let center_y = rect.top() + 47.0 + row_index as f32 * 70.0;
        let color = theme::slot_color(slot);
        let soft = theme::slot_soft(slot);
        let border = theme::slot_border(slot);
        let badge = Rect::from_center_size(
            Pos2::new(rect.left() + 16.0, center_y),
            Vec2::new(32.0, 26.0),
        );
        painter.rect(
            badge,
            Rounding::same(8.0),
            soft,
            Stroke::new(1.0_f32, border),
        );
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            slot.label(),
            theme::font(14.0, true),
            color,
        );
        let track = Rect::from_min_max(
            Pos2::new(track_left, center_y - 11.0),
            Pos2::new(track_right, center_y + 11.0),
        );
        painter.rect_filled(track, Rounding::same(11.0), theme::GRID);
        let stats = match slot {
            ProgramSlot::A => report.a.stats.as_ref(),
            ProgramSlot::B => report.b.stats.as_ref(),
        };
        let observations = match slot {
            ProgramSlot::A => &values_a,
            ProgramSlot::B => &values_b,
        };
        if let Some(stats) = stats {
            let mean_width = ((stats.mean_ms / max_value) as f32 * track_width).max(5.0);
            let bar = Rect::from_min_max(
                Pos2::new(track_left, center_y - 11.0),
                Pos2::new((track_left + mean_width).min(track_right), center_y + 11.0),
            );
            painter.rect_filled(bar, Rounding::same(11.0), color);
            // A subtle highlight gives the filled bar a little depth.
            let highlight = Rect::from_min_max(
                Pos2::new(bar.left() + 7.0, bar.top() + 3.0),
                Pos2::new((bar.right() - 5.0).max(bar.left() + 8.0), bar.top() + 5.0),
            );
            painter.rect_filled(
                highlight,
                Rounding::same(2.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, 70),
            );
            let jitter = [0.0_f32, -5.0, 5.0, -2.5, 2.5];
            for (index, value) in observations.iter().enumerate() {
                let x = track_left
                    + ((*value / max_value) as f32 * track_width).clamp(0.0, track_width);
                let y = center_y + jitter[index % jitter.len()];
                painter.circle_filled(Pos2::new(x, y), 4.2, theme::SURFACE);
                painter.circle_stroke(Pos2::new(x, y), 3.3, Stroke::new(1.7_f32, color));
            }
            painter.text(
                Pos2::new(track_right + 10.0, center_y),
                Align2::LEFT_CENTER,
                format_ms(stats.mean_ms),
                theme::font(14.0, true),
                color,
            );
        } else {
            painter.text(
                Pos2::new(track_left + 12.0, center_y),
                Align2::LEFT_CENTER,
                "无有效数据",
                theme::font(12.0, false),
                theme::MUTED,
            );
            painter.text(
                Pos2::new(track_right + 10.0, center_y),
                Align2::LEFT_CENTER,
                "—",
                theme::font(14.0, true),
                theme::FAINT,
            );
        }
    }
    let _ = response.on_hover_text("横条长度表示平均耗时，白色圆点表示各轮实际耗时。");
}

/// Round-by-round line chart with one point per successful measured run.
pub fn round_trend(ui: &mut Ui, report: &ComparisonReport) {
    let height = 166.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    if report.rounds.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "完成测试后，这里会显示逐轮耗时趋势",
            theme::font(12.5, false),
            theme::MUTED,
        );
        return;
    }
    let max_round = report
        .rounds
        .iter()
        .map(|round| round.round)
        .max()
        .unwrap_or(1)
        .max(1);
    let max_value = report
        .rounds
        .iter()
        .flat_map(|round| [round.a_ms, round.b_ms])
        .flatten()
        .fold(0.0_f64, f64::max);
    let y_max = (max_value * 1.12).max(0.01);
    let plot_left = rect.left() + 54.0;
    let plot_right = rect.right() - 12.0;
    let plot_top = rect.top() + 10.0;
    let plot_bottom = rect.bottom() - 28.0;
    let plot_width = (plot_right - plot_left).max(20.0);
    let plot_height = (plot_bottom - plot_top).max(20.0);
    let x_for = |round: u32| -> f32 {
        if max_round <= 1 {
            plot_left + plot_width * 0.5
        } else {
            plot_left + (round.saturating_sub(1) as f32 / (max_round - 1) as f32) * plot_width
        }
    };
    let y_for = |value: f64| -> f32 {
        plot_bottom - ((value / y_max).clamp(0.0, 1.0) as f32) * plot_height
    };

    // Horizontal grid and Y labels.
    let grid_steps = 4;
    for step in 0..=grid_steps {
        let value = y_max * step as f64 / grid_steps as f64;
        let y = y_for(value);
        painter.line_segment(
            [Pos2::new(plot_left, y), Pos2::new(plot_right, y)],
            Stroke::new(1.0_f32, theme::GRID),
        );
        painter.text(
            Pos2::new(plot_left - 8.0, y),
            Align2::RIGHT_CENTER,
            format_axis(value),
            theme::font(10.5, false),
            theme::MUTED,
        );
    }
    painter.line_segment(
        [
            Pos2::new(plot_left, plot_bottom),
            Pos2::new(plot_right, plot_bottom),
        ],
        Stroke::new(1.0_f32, theme::BORDER_STRONG),
    );

    // X labels: keep them readable when there are many rounds.
    let label_step = ((max_round as f32) / 8.0).ceil().max(1.0) as u32;
    for round in &report.rounds {
        let show = round.round == 1 || round.round == max_round || round.round % label_step == 0;
        if !show {
            continue;
        }
        let x = x_for(round.round);
        painter.line_segment(
            [Pos2::new(x, plot_bottom), Pos2::new(x, plot_bottom + 4.0)],
            Stroke::new(1.0_f32, theme::BORDER_STRONG),
        );
        painter.text(
            Pos2::new(x, plot_bottom + 15.0),
            Align2::CENTER_CENTER,
            round.round.to_string(),
            theme::font(10.5, false),
            theme::MUTED,
        );
    }
    for slot in ProgramSlot::ALL {
        let color = theme::slot_color(slot);
        let points: Vec<(u32, f64)> = report
            .rounds
            .iter()
            .filter_map(|round| {
                let value = match slot {
                    ProgramSlot::A => round.a_ms,
                    ProgramSlot::B => round.b_ms,
                };
                value.map(|value| (round.round, value))
            })
            .collect();
        // Lines only connect adjacent rounds so a failed round stays visible as
        // a gap instead of implying a measurement that never happened.
        for pair in points.windows(2) {
            if pair[1].0 == pair[0].0 + 1 {
                painter.line_segment(
                    [
                        Pos2::new(x_for(pair[0].0), y_for(pair[0].1)),
                        Pos2::new(x_for(pair[1].0), y_for(pair[1].1)),
                    ],
                    Stroke::new(2.0_f32, color),
                );
            }
        }
        for (round, value) in points {
            let center = Pos2::new(x_for(round), y_for(value));
            painter.circle_filled(center, 4.2, theme::SURFACE);
            painter.circle_stroke(center, 3.4, Stroke::new(2.0_f32, color));
        }
    }
}
