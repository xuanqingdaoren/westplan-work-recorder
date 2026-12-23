//! Main window for the dual-program runtime comparison tool.

use crate::charts;
use crate::theme::{self, ButtonKind};
use chrono::Local;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Id, Label, Layout, Margin, Order, Pos2, RichText,
    Rounding, ScrollArea, Sense, Stroke, Ui, Vec2,
};
use speed_core::{
    run_benchmark, split_args, summarize, write_report_csv, ComparisonReport, ProgramSlot,
    ProgramSpec, ProgramSummary, RunConfig, RunEvent, RunPhase, RunSample,
};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct ProgramForm {
    path: String,
    args: String,
    working_dir: String,
}

impl ProgramForm {
    fn empty() -> Self {
        Self {
            path: String::new(),
            args: String::new(),
            working_dir: String::new(),
        }
    }

    fn to_spec(&self, slot: ProgramSlot) -> Result<ProgramSpec, String> {
        let path = self.path.trim();
        if path.is_empty() {
            return Err(format!("程序 {}：尚未选择程序文件", slot.label()));
        }
        let args =
            split_args(&self.args).map_err(|error| format!("程序 {}：{error}", slot.label()))?;
        let working_dir = self.working_dir.trim();
        Ok(ProgramSpec {
            path: PathBuf::from(path),
            args,
            working_dir: if working_dir.is_empty() {
                None
            } else {
                Some(PathBuf::from(working_dir))
            },
        })
    }
}

#[derive(Clone)]
struct LastMeta {
    a: ProgramSpec,
    b: ProgramSpec,
    config: RunConfig,
}

struct CurrentRun {
    phase: RunPhase,
    round: u32,
    slot: ProgramSlot,
}

#[derive(Clone, Copy)]
enum ToastKind {
    Success,
    Info,
    Warning,
    Error,
}

struct Toast {
    message: String,
    kind: ToastKind,
    created: Instant,
    duration: Duration,
}

impl Toast {
    fn new(message: impl Into<String>, kind: ToastKind) -> Self {
        let duration = match kind {
            ToastKind::Success => Duration::from_millis(3800),
            ToastKind::Info => Duration::from_millis(4200),
            ToastKind::Warning => Duration::from_millis(4600),
            ToastKind::Error => Duration::from_millis(5600),
        };
        Self {
            message: message.into(),
            kind,
            created: Instant::now(),
            duration,
        }
    }
}

#[cfg(debug_assertions)]
struct DebugShot {
    path: Option<PathBuf>,
    frame: u32,
    requested: bool,
    autorun: bool,
    auto_started: bool,
    scroll: Option<f32>,
    wait_running: bool,
}

pub struct SpeedApp {
    form_a: ProgramForm,
    form_b: ProgramForm,
    rounds: u32,
    timeout_secs: f64,
    warmup: bool,
    alternate_order: bool,
    hide_window: bool,
    running: bool,
    cancelling: bool,
    cancel_flag: Option<Arc<AtomicBool>>,
    events: Option<Receiver<RunEvent>>,
    current: Option<CurrentRun>,
    samples: Vec<RunSample>,
    report: Option<ComparisonReport>,
    last_meta: Option<LastMeta>,
    total_started: Option<Instant>,
    total_elapsed: Option<Duration>,
    stopped_early: bool,
    pending_scroll: Option<f32>,
    last_results_top: Option<f32>,
    toast: Option<Toast>,
    #[cfg(debug_assertions)]
    debug_shot: DebugShot,
}

impl SpeedApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::setup(&cc.egui_ctx);
        #[cfg(debug_assertions)]
        let debug_autorun = std::env::var_os("SPEED_COMPARE_DEBUG_RUN").is_some();
        let mut app = Self {
            form_a: ProgramForm::empty(),
            form_b: ProgramForm::empty(),
            rounds: 5,
            timeout_secs: 60.0,
            warmup: true,
            alternate_order: true,
            hide_window: true,
            running: false,
            cancelling: false,
            cancel_flag: None,
            events: None,
            current: None,
            samples: Vec::new(),
            report: None,
            last_meta: None,
            total_started: None,
            total_elapsed: None,
            stopped_early: false,
            pending_scroll: None,
            last_results_top: None,
            toast: None,
            #[cfg(debug_assertions)]
            debug_shot: DebugShot {
                path: std::env::var_os("SPEED_COMPARE_DEBUG_SHOT").map(PathBuf::from),
                frame: 0,
                requested: false,
                autorun: debug_autorun,
                auto_started: false,
                scroll: std::env::var("SPEED_COMPARE_DEBUG_SCROLL")
                    .ok()
                    .and_then(|value| value.parse::<f32>().ok()),
                wait_running: std::env::var_os("SPEED_COMPARE_DEBUG_WAIT_RUNNING").is_some(),
            },
        };
        #[cfg(debug_assertions)]
        if app.debug_shot.autorun {
            app.rounds = std::env::var("SPEED_COMPARE_DEBUG_ROUNDS")
                .ok()
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(2)
                .clamp(1, 5);
            app.warmup = false;
            app.timeout_secs = 20.0;
        }
        // Optional convenience: prefill A and B when launched as
        // `speed-compare.exe <program-a> <program-b>`.
        let args: Vec<String> = std::env::args_os()
            .skip(1)
            .map(|value| value.to_string_lossy().to_string())
            .collect();
        if let Some(first) = args.first() {
            if Path::new(first).is_file() {
                app.form_a.path = first.clone();
            }
        }
        if let Some(second) = args.get(1) {
            if Path::new(second).is_file() {
                app.form_b.path = second.clone();
            }
        }
        app
    }

    fn notify(&mut self, message: impl Into<String>, kind: ToastKind) {
        self.toast = Some(Toast::new(message, kind));
    }

    fn make_config(&self) -> Result<RunConfig, String> {
        let config = RunConfig {
            rounds: self.rounds,
            warmup: self.warmup,
            timeout_ms: (self.timeout_secs.max(0.1) * 1000.0).round() as u64,
            alternate_order: self.alternate_order,
            hide_window: self.hide_window,
        };
        config.validate()?;
        Ok(config)
    }

    fn start_benchmark(&mut self, ctx: &egui::Context) {
        if self.running {
            return;
        }
        let a = match self.form_a.to_spec(ProgramSlot::A).and_then(|spec| {
            spec.validate()
                .map(|()| spec)
                .map_err(|error| format!("程序 A：{error}"))
        }) {
            Ok(spec) => spec,
            Err(error) => {
                self.notify(error, ToastKind::Error);
                return;
            }
        };
        let b = match self.form_b.to_spec(ProgramSlot::B).and_then(|spec| {
            spec.validate()
                .map(|()| spec)
                .map_err(|error| format!("程序 B：{error}"))
        }) {
            Ok(spec) => spec,
            Err(error) => {
                self.notify(error, ToastKind::Error);
                return;
            }
        };
        let config = match self.make_config() {
            Ok(config) => config,
            Err(error) => {
                self.notify(error, ToastKind::Error);
                return;
            }
        };
        self.samples.clear();
        self.report = None;
        self.current = None;
        self.stopped_early = false;
        self.cancelling = false;
        self.total_elapsed = None;
        self.toast = None;
        self.pending_scroll = Some(0.0);
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let worker_a = a.clone();
        let worker_b = b.clone();
        let worker_config = config.clone();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let mut emit = |event: RunEvent| {
                let _ = sender.send(event);
            };
            run_benchmark(
                &worker_a,
                &worker_b,
                &worker_config,
                &worker_cancel,
                &mut emit,
            );
        });
        self.last_meta = Some(LastMeta { a, b, config });
        self.cancel_flag = Some(cancel);
        self.events = Some(receiver);
        self.running = true;
        self.total_started = Some(Instant::now());
        ctx.request_repaint();
    }

    fn request_cancel(&mut self) {
        if !self.running || self.cancelling {
            return;
        }
        self.cancelling = true;
        if let Some(flag) = &self.cancel_flag {
            flag.store(true, Ordering::SeqCst);
        }
        // Wake the UI even if the worker is currently between events.
    }

    fn handle_event(&mut self, event: RunEvent, saw_finished: &mut bool) {
        match event {
            RunEvent::Started {
                phase,
                round,
                slot,
                step: _,
                total_steps: _,
            } => {
                self.current = Some(CurrentRun { phase, round, slot });
            }
            RunEvent::Completed(sample) => {
                self.current = None;
                self.samples.push(sample);
                self.report = Some(summarize(&self.samples));
            }
            RunEvent::Finished { cancelled } => {
                *saw_finished = true;
                self.running = false;
                self.cancelling = false;
                self.cancel_flag = None;
                self.events = None;
                self.current = None;
                self.stopped_early = cancelled;
                self.total_elapsed = self.total_started.take().map(|started| started.elapsed());
                self.report = Some(summarize(&self.samples));
                self.pending_scroll = Some(self.last_results_top.unwrap_or(470.0));
                let report = self.report.clone().unwrap_or_default();
                let valid = report.a.stats.as_ref().map(|s| s.runs).unwrap_or(0)
                    + report.b.stats.as_ref().map(|s| s.runs).unwrap_or(0);
                if cancelled {
                    self.notify(
                        format!("测试已停止，保留已完成的有效测量 {valid} 条"),
                        ToastKind::Info,
                    );
                } else if valid == 0 {
                    self.notify(
                        "测试完成，但没有有效测量；请确认程序能正常退出（退出码 0）",
                        ToastKind::Warning,
                    );
                } else {
                    let failures = report.a.failures + report.b.failures;
                    if failures > 0 {
                        self.notify(
                            format!("测试完成，{failures} 次运行失败且未计入统计"),
                            ToastKind::Warning,
                        );
                    } else {
                        self.notify(
                            format!("测试完成，共完成 {} 轮有效对比", self.rounds),
                            ToastKind::Success,
                        );
                    }
                }
            }
        }
    }

    fn poll_events(&mut self, ctx: &egui::Context) {
        if self.events.is_none() {
            return;
        }
        let mut events = Vec::new();
        let mut disconnected = false;
        if let Some(receiver) = &self.events {
            loop {
                match receiver.try_recv() {
                    Ok(event) => events.push(event),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        let mut saw_finished = false;
        for event in events {
            self.handle_event(event, &mut saw_finished);
        }
        if disconnected && self.running {
            self.running = false;
            self.cancelling = false;
            self.cancel_flag = None;
            self.events = None;
            self.current = None;
            self.total_elapsed = self.total_started.take().map(|started| started.elapsed());
            self.report = Some(summarize(&self.samples));
            self.notify("测试线程意外结束，已保留已完成的结果", ToastKind::Error);
        }
        let _ = saw_finished;
        if self.running {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    fn reset_results(&mut self) {
        if self.running {
            return;
        }
        self.samples.clear();
        self.report = None;
        self.last_meta = None;
        self.total_elapsed = None;
        self.current = None;
        self.stopped_early = false;
        self.pending_scroll = Some(0.0);
        self.toast = Some(Toast::new(
            "已清空测试结果，可重新设置并开始测试",
            ToastKind::Info,
        ));
    }

    fn export_report(&mut self) {
        let (Some(report), Some(meta)) = (self.report.clone(), self.last_meta.clone()) else {
            self.notify("还没有可导出的测试结果", ToastKind::Warning);
            return;
        };
        let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
        let Some(path) = rfd::FileDialog::new()
            .set_title("导出速度对比报告")
            .set_directory(base_dir())
            .set_file_name(format!("速度对比报告-{stamp}.csv"))
            .add_filter("CSV 表格", &["csv"])
            .save_file()
        else {
            return;
        };
        let path = if path.extension().is_some() {
            path
        } else {
            path.with_extension("csv")
        };
        let generated_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        match write_report_csv(
            &path,
            &generated_at,
            &meta.a,
            &meta.b,
            &meta.config,
            &self.samples,
            &report,
        ) {
            Ok(()) => {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string());
                self.notify(format!("已导出报告：{name}"), ToastKind::Success);
            }
            Err(error) => self.notify(format!("导出报告失败：{error}"), ToastKind::Error),
        }
    }

    // ------------------------------------------------------------ header

    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("speed_top_bar")
            .exact_height(74.0)
            .frame(
                egui::Frame::none()
                    .fill(theme::SURFACE)
                    .inner_margin(Margin::symmetric(24.0, 12.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    theme::draw_logo(ui, 38.0);
                    ui.add_space(3.0);
                    ui.vertical(|ui| {
                        ui.add_space(4.0);
                        ui.label(theme::rich_bold("程序速度对比", 20.0, theme::TEXT));
                        ui.label(theme::rich(
                            "在同一台电脑上，公平测量两个程序的端到端运行耗时",
                            11.5,
                            theme::MUTED,
                        ));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.running {
                            let label = if self.cancelling {
                                "正在停止…"
                            } else {
                                "停止测试"
                            };
                            if theme::button(
                                ui,
                                label,
                                ButtonKind::DangerSolid,
                                Vec2::new(118.0, 38.0),
                                !self.cancelling,
                            )
                            .clicked()
                            {
                                self.request_cancel();
                            }
                        } else if theme::button(
                            ui,
                            "开始测试",
                            ButtonKind::Primary,
                            Vec2::new(118.0, 38.0),
                            true,
                        )
                        .clicked()
                        {
                            self.start_benchmark(ctx);
                        }
                        if self.report.is_some()
                            && theme::button(
                                ui,
                                "导出报告",
                                ButtonKind::Secondary,
                                Vec2::new(94.0, 36.0),
                                !self.running,
                            )
                            .clicked()
                        {
                            self.export_report();
                        }
                        if self.report.is_some()
                            && theme::button(
                                ui,
                                "清空结果",
                                ButtonKind::Ghost,
                                Vec2::new(74.0, 34.0),
                                !self.running,
                            )
                            .clicked()
                        {
                            self.reset_results();
                        }
                    });
                });
            });
        let divider = egui::Rect::from_min_size(
            egui::Pos2::new(ctx.screen_rect().left(), 73.0),
            Vec2::new(ctx.screen_rect().width(), 1.0),
        );
        ctx.layer_painter(egui::LayerId::new(
            Order::Foreground,
            Id::new("speed_top_divider"),
        ))
        .rect_filled(divider, 0.0, theme::BORDER);
    }

    // ------------------------------------------------------------ configuration

    fn config_area(&mut self, ui: &mut Ui) {
        ui.columns(2, |columns| {
            program_card(
                &mut columns[0],
                ProgramSlot::A,
                &mut self.form_a,
                !self.running,
            );
            program_card(
                &mut columns[1],
                ProgramSlot::B,
                &mut self.form_b,
                !self.running,
            );
        });
        ui.add_space(12.0);
        self.settings_card(ui);
    }

    fn settings_card(&mut self, ui: &mut Ui) {
        theme::card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(theme::rich_bold("测试参数", 15.5, theme::TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(theme::rich(
                        "两个程序每轮串行运行，交替先后顺序以减少顺序偏差",
                        11.5,
                        theme::MUTED,
                    ));
                });
            });
            ui.add_space(6.0);
            ui.add_enabled_ui(!self.running, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.vertical(|ui| {
                        ui.label(theme::rich("测量轮数", 12.0, theme::MUTED));
                        ui.add(
                            egui::DragValue::new(&mut self.rounds)
                                .range(1..=100)
                                .speed(0.2)
                                .suffix(" 轮"),
                        );
                    });
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(theme::rich("单次超时", 12.0, theme::MUTED));
                        ui.add(
                            egui::DragValue::new(&mut self.timeout_secs)
                                .range(0.1..=3600.0)
                                .speed(1.0)
                                .max_decimals(1)
                                .suffix(" 秒"),
                        );
                    });
                    ui.add_space(14.0);
                    ui.vertical(|ui| {
                        ui.add_space(20.0);
                        ui.checkbox(
                            &mut self.warmup,
                            theme::rich("预热 1 轮（不计入结果）", 12.5, theme::TEXT_SECONDARY),
                        );
                    });
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.add_space(20.0);
                        ui.checkbox(
                            &mut self.alternate_order,
                            theme::rich("交替先后顺序", 12.5, theme::TEXT_SECONDARY),
                        );
                    });
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.add_space(20.0);
                        ui.checkbox(
                            &mut self.hide_window,
                            theme::rich("隐藏子程序窗口", 12.5, theme::TEXT_SECONDARY),
                        );
                    });
                });
            });
            ui.add_space(4.0);
            ui.add(
                Label::new(theme::rich(
                    "测量范围：从启动子进程到退出（含启动开销）；仅统计退出码为 0 的有效轮次；输出与输入流不参与测量。",
                    11.5,
                    theme::MUTED,
                ))
                .wrap(),
            );
        });
    }

    // ------------------------------------------------------------ results

    fn progress_card(&mut self, ui: &mut Ui) {
        let total_steps = self
            .last_meta
            .as_ref()
            .map(|meta| meta.config.total_steps())
            .unwrap_or_else(|| self.rounds * 2 + if self.warmup { 2 } else { 0 });
        let done = self.samples.len() as f32;
        let fraction = (done / total_steps.max(1) as f32).clamp(0.0, 1.0);
        let elapsed = self
            .total_started
            .map(|started| started.elapsed())
            .unwrap_or_default();
        let current = self
            .current
            .as_ref()
            .map(|run| (run.phase, run.round, run.slot));
        let fill = current
            .map(|(_, _, slot)| theme::slot_color(slot))
            .unwrap_or(theme::ACCENT);
        egui::Frame::none()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0_f32, theme::A_BORDER))
            .rounding(Rounding::same(14.0))
            .inner_margin(Margin::same(18.0))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(22.0));
                    ui.label(theme::rich_bold("测试进行中", 16.0, theme::TEXT));
                    if self.cancelling {
                        ui.label(theme::rich("正在停止当前进程…", 12.0, theme::DANGER));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(theme::rich(
                            format!("已用时 {:.1} 秒", elapsed.as_secs_f64()),
                            12.5,
                            theme::MUTED,
                        ));
                    });
                });
                ui.add_space(8.0);
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .desired_width(ui.available_width())
                        .fill(fill)
                        .animate(true)
                        .text(format!("{:.0}%", fraction * 100.0)),
                );
                ui.add_space(8.0);
                if let Some((phase, round, slot)) = current {
                    let phase_text = match phase {
                        RunPhase::Warmup => "预热阶段（不计入统计）".to_string(),
                        RunPhase::Measured => {
                            format!("测量 · 第 {}/{} 轮", round, self.rounds)
                        }
                    };
                    let name = self
                        .last_meta
                        .as_ref()
                        .map(|meta| match slot {
                            ProgramSlot::A => program_stem(&meta.a),
                            ProgramSlot::B => program_stem(&meta.b),
                        })
                        .unwrap_or_default();
                    ui.horizontal(|ui| {
                        theme::slot_badge(ui, slot, 23.0);
                        ui.label(theme::rich(
                            format!("正在运行程序 {} · {}　|　{}", slot.label(), name, phase_text),
                            13.0,
                            theme::TEXT_SECONDARY,
                        ));
                    });
                } else {
                    ui.label(theme::rich("准备下一项测量…", 13.0, theme::MUTED));
                }
                let valid = self
                    .report
                    .as_ref()
                    .map(|report| {
                        report.a.stats.as_ref().map(|s| s.runs).unwrap_or(0)
                            + report.b.stats.as_ref().map(|s| s.runs).unwrap_or(0)
                    })
                    .unwrap_or(0);
                ui.label(theme::rich(
                    format!(
                        "已结束 {} / {} 项 · 当前有效测量 {} 条；测试过程中可随时停止并保留已有结果。",
                        self.samples.len(),
                        total_steps,
                        valid
                    ),
                    11.5,
                    theme::MUTED,
                ));
            });
    }

    fn report_sections(&mut self, ui: &mut Ui) {
        let Some(report) = self.report.clone() else {
            return;
        };
        let names = self
            .last_meta
            .as_ref()
            .map(|meta| (program_stem(&meta.a), program_stem(&meta.b)))
            .unwrap_or_else(|| ("程序 A".to_string(), "程序 B".to_string()));

        // 1. Summary banner.
        let (fill, border, accent) = match report.winner {
            Some(ProgramSlot::A) => (theme::A_SOFT, theme::A_BORDER, theme::A_COLOR),
            Some(ProgramSlot::B) => (theme::B_SOFT, theme::B_BORDER, theme::B_COLOR),
            None if report.tie => (theme::SURFACE, theme::BORDER, theme::TEXT_SECONDARY),
            None => (
                theme::WARNING_BG,
                Color32::from_rgb(253, 230, 138),
                theme::WARNING,
            ),
        };
        egui::Frame::none()
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, border))
            .rounding(Rounding::same(14.0))
            .inner_margin(Margin::symmetric(20.0, 16.0))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        let (title, subtitle) = match (report.winner, report.tie) {
                            (Some(winner), _) => {
                                let loser = winner.other();
                                let faster = if winner == ProgramSlot::A {
                                    report.a.stats.as_ref().map(|s| s.mean_ms).unwrap_or(0.0)
                                } else {
                                    report.b.stats.as_ref().map(|s| s.mean_ms).unwrap_or(0.0)
                                };
                                let percent = report.percent_faster.unwrap_or(0.0);
                                let difference = report.mean_difference_ms.unwrap_or(0.0).abs();
                                (
                                    format!("程序 {} 更快", winner.label()),
                                    format!(
                                        "平均耗时 {}，比程序 {} 少 {:.1}%（{}）。",
                                        charts::format_ms(faster),
                                        loser.label(),
                                        percent,
                                        charts::format_ms(difference)
                                    ),
                                )
                            }
                            (None, true) => (
                                "平均耗时基本持平".to_string(),
                                "两个程序的有效测量均值几乎相同。".to_string(),
                            ),
                            (None, false) => {
                                let valid_a = report.a.stats.is_some();
                                let valid_b = report.b.stats.is_some();
                                if valid_a || valid_b {
                                    let valid_slot = if valid_a { "A" } else { "B" };
                                    let other_slot = if valid_a { "B" } else { "A" };
                                    (
                                        format!("仅程序 {valid_slot} 有有效测量结果"),
                                        format!(
                                            "程序 {other_slot} 没有成功完成的测量，暂时无法比较速度。"
                                        ),
                                    )
                                } else {
                                    (
                                        "本次测试没有有效测量结果".to_string(),
                                        "请确认两个程序都能正常启动并以退出码 0 结束。".to_string(),
                                    )
                                }
                            }
                        };
                        ui.label(theme::rich_bold(title, 19.0, if report.winner.is_some() { accent } else { theme::TEXT }));
                        ui.add(Label::new(theme::rich(subtitle, 12.5, theme::TEXT_SECONDARY)).wrap());
                        if self.stopped_early {
                            ui.label(theme::rich(
                                "已手动停止，以下仅展示已完成的轮次。",
                                11.5,
                                theme::MUTED,
                            ));
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new(250.0, 62.0),
                            Layout::top_down(Align::Max),
                            |ui| {
                                let speedup = report
                                    .speedup
                                    .unwrap_or(if report.tie { 1.0 } else { 0.0 });
                                ui.label(theme::rich_bold(
                                    if report.winner.is_some() || report.tie {
                                        format!("{speedup:.2}×")
                                    } else {
                                        "—".to_string()
                                    },
                                    27.0,
                                    accent,
                                ));
                                ui.label(theme::rich(
                                    "平均耗时加速比（较慢 / 较快）",
                                    11.0,
                                    theme::MUTED,
                                ));
                            },
                        );
                    });
                });
            });
        ui.add_space(14.0);

        // 2. Side-by-side statistics cards.
        ui.columns(2, |columns| {
            stat_card(
                &mut columns[0],
                ProgramSlot::A,
                &report.a,
                &names.0,
                report.winner,
            );
            stat_card(
                &mut columns[1],
                ProgramSlot::B,
                &report.b,
                &names.1,
                report.winner,
            );
        });
        ui.add_space(14.0);

        // 3. Charts card.
        theme::card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(theme::rich_bold("耗时图表", 16.0, theme::TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(theme::rich("程序 B", 12.5, theme::B_COLOR));
                    ui.label(theme::rich("程序 A", 12.5, theme::A_COLOR));
                });
            });
            ui.add_space(4.0);
            ui.columns(2, |columns| {
                columns[0].label(theme::rich_bold(
                    "平均耗时对比",
                    13.5,
                    theme::TEXT_SECONDARY,
                ));
                charts::mean_bars(&mut columns[0], &report, &self.samples);
                columns[0].add(
                    Label::new(theme::rich(
                        "横条 = 平均耗时 · 圆点 = 每轮实际耗时",
                        11.0,
                        theme::MUTED,
                    ))
                    .wrap(),
                );
                columns[1].label(theme::rich_bold(
                    "每轮耗时趋势",
                    13.5,
                    theme::TEXT_SECONDARY,
                ));
                charts::round_trend(&mut columns[1], &report);
                columns[1].add(
                    Label::new(theme::rich(
                        "圆点 = 单轮有效测量值；断开表示该轮没有有效数据",
                        11.0,
                        theme::MUTED,
                    ))
                    .wrap(),
                );
            });
        });
        ui.add_space(14.0);

        // 4. Per-round detail table.
        if !report.rounds.is_empty() {
            theme::card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(theme::rich_bold("逐轮明细", 16.0, theme::TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(theme::rich("差值 = A − B，负数代表 A 本轮更快", 11.5, theme::MUTED));
                    });
                });
                ui.add_space(4.0);
                let row_width = ui.available_width();
                egui::Frame::none()
                    .inner_margin(Margin::symmetric(8.0, 6.0))
                    .show(ui, |ui| {
                        ui.set_min_width((row_width - 16.0).max(100.0));
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let widths = column_widths(ui.available_width());
                        ui.horizontal(|ui| {
                            header_cell(ui, widths[0], "轮次");
                            header_cell(ui, widths[1], "程序 A 耗时");
                            header_cell(ui, widths[2], "程序 B 耗时");
                            header_cell(ui, widths[3], "差值（A − B）");
                            header_cell(ui, widths[4], "本轮较快");
                        });
                    });
                for (index, round) in report.rounds.iter().enumerate() {
                    let bg = if index % 2 == 1 {
                        theme::SURFACE_ALT
                    } else {
                        Color32::TRANSPARENT
                    };
                    egui::Frame::none()
                        .fill(bg)
                        .inner_margin(Margin::symmetric(8.0, 6.0))
                        .show(ui, |ui| {
                            ui.set_min_width((row_width - 16.0).max(100.0));
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let widths = column_widths(ui.available_width());
                            ui.horizontal(|ui| {
                                paint_cell(
                                    ui,
                                    widths[0],
                                    &format!("#{}", round.round),
                                    theme::font(12.5, false),
                                    theme::TEXT_SECONDARY,
                                );
                                time_cell(ui, widths[1], round.a_ms, theme::A_COLOR, "本轮未完成");
                                time_cell(ui, widths[2], round.b_ms, theme::B_COLOR, "本轮未完成");
                                let (delta_color, delta_text) = match round.delta_ms {
                                    Some(delta) => (
                                        if delta < 0.0 {
                                            theme::A_COLOR
                                        } else if delta > 0.0 {
                                            theme::B_COLOR
                                        } else {
                                            theme::MUTED
                                        },
                                        format!("{} ms", charts::format_delta(delta)),
                                    ),
                                    None => (theme::MUTED, "—".to_string()),
                                };
                                paint_cell(
                                    ui,
                                    widths[3],
                                    &delta_text,
                                    theme::font(12.5, false),
                                    delta_color,
                                );
                                match round.faster {
                                    Some(slot) => paint_cell(
                                        ui,
                                        widths[4],
                                        &format!("程序 {}", slot.label()),
                                        theme::font(12.5, true),
                                        theme::slot_color(slot),
                                    ),
                                    None if round.a_ms.is_none() || round.b_ms.is_none() => {
                                        paint_cell(
                                            ui,
                                            widths[4],
                                            "—",
                                            theme::font(12.5, false),
                                            theme::FAINT,
                                        );
                                    }
                                    None => paint_cell(
                                        ui,
                                        widths[4],
                                        "持平",
                                        theme::font(12.5, false),
                                        theme::MUTED,
                                    ),
                                }
                            });
                        });
                }
                ui.add_space(5.0);
                ui.add(
                    Label::new(theme::rich(
                        "统计只包含退出码为 0 的测量轮次；预热、超时、非零退出与失败启动不计入均值、中位数和图表。",
                        11.5,
                        theme::MUTED,
                    ))
                    .wrap(),
                );
            });
        }
    }

    fn empty_state(&mut self, ui: &mut Ui) {
        theme::card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add_space(4.0);
            ui.label(theme::rich_bold("还没有测试结果", 19.0, theme::TEXT));
            ui.label(theme::rich(
                "选择两个程序、填好必要参数，然后点击右上角的“开始测试”。",
                13.0,
                theme::MUTED,
            ));
            ui.add_space(14.0);
            ui.columns(3, |columns| {
                step_card(
                    &mut columns[0],
                    "1",
                    "选择两个程序",
                    "选择 .exe，或把可执行文件直接拖入程序卡片。",
                    theme::A_COLOR,
                    theme::A_SOFT,
                );
                step_card(
                    &mut columns[1],
                    "2",
                    "设置测量轮次",
                    "可启用预热、超时保护与交替顺序，默认 5 轮。",
                    theme::B_COLOR,
                    theme::B_SOFT,
                );
                step_card(
                    &mut columns[2],
                    "3",
                    "查看并导出结果",
                    "对比均值、中位数、波动和逐轮趋势，可导出 CSV。",
                    theme::ACCENT,
                    theme::ACCENT_SOFT,
                );
            });
            ui.add_space(12.0);
            ui.add(
                Label::new(theme::rich(
                    "小提示：测试前请关闭无关应用并保持接通电源；两个程序按顺序逐个运行，不会并行争抢 CPU。",
                    12.0,
                    theme::MUTED,
                ))
                .wrap(),
            );
        });
    }

    // ------------------------------------------------------------ toast

    fn show_toast(&mut self, ctx: &egui::Context) {
        let Some(toast) = self.toast.take() else {
            return;
        };
        if toast.created.elapsed() >= toast.duration {
            return;
        }
        let (bg, border, fg, dot) = match toast.kind {
            ToastKind::Success => (
                theme::SUCCESS_BG,
                theme::SUCCESS_BORDER,
                theme::SUCCESS,
                theme::SUCCESS,
            ),
            ToastKind::Info => (
                theme::ACCENT_SOFT,
                theme::A_BORDER,
                theme::ACCENT_DARK,
                theme::ACCENT,
            ),
            ToastKind::Warning => (
                theme::WARNING_BG,
                Color32::from_rgb(251, 211, 141),
                theme::WARNING,
                Color32::from_rgb(217, 119, 6),
            ),
            ToastKind::Error => (
                theme::DANGER_BG,
                theme::DANGER_BORDER,
                theme::DANGER,
                theme::DANGER,
            ),
        };
        egui::Area::new(Id::new("speed_toast_area"))
            .order(Order::Tooltip)
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-24.0, -20.0))
            .movable(false)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(bg)
                    .stroke(Stroke::new(1.0_f32, border))
                    .rounding(Rounding::same(11.0))
                    .inner_margin(Margin::symmetric(14.0, 11.0))
                    .show(ui, |ui| {
                        ui.set_max_width(460.0);
                        ui.horizontal(|ui| {
                            let (dot_rect, _) =
                                ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                            ui.painter().circle_filled(dot_rect.center(), 4.5, dot);
                            ui.add(
                                Label::new(theme::rich_bold(toast.message.clone(), 13.0, fg))
                                    .wrap(),
                            );
                        });
                    });
            });
        self.toast = Some(toast);
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    #[cfg(debug_assertions)]
    fn debug_tick(&mut self, ctx: &egui::Context) {
        use eframe::egui::Event;
        if self.debug_shot.autorun
            && !self.debug_shot.auto_started
            && !self.running
            && self.report.is_none()
        {
            self.debug_shot.auto_started = true;
            self.start_benchmark(ctx);
        }
        if self.debug_shot.path.is_none() {
            return;
        }
        // In autorun mode wait for the complete result screen before capturing.
        if self.debug_shot.autorun
            && !self.debug_shot.wait_running
            && (self.running || self.report.is_none())
        {
            ctx.request_repaint_after(Duration::from_millis(40));
            return;
        }
        // For clean documentation captures, let the completion toast expire
        // before taking an autorun screenshot.
        if self.debug_shot.autorun && !self.debug_shot.wait_running && self.toast.is_some() {
            ctx.request_repaint_after(Duration::from_millis(80));
            return;
        }
        let Some(path) = self.debug_shot.path.clone() else {
            return;
        };
        let screenshot = ctx.input(|input| {
            input.events.iter().find_map(|event| {
                if let Event::Screenshot { image, .. } = event {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });
        if let Some(image) = screenshot {
            let mut rgba = Vec::with_capacity(image.pixels.len() * 4);
            for pixel in &image.pixels {
                let [red, green, blue, alpha] = pixel.to_srgba_unmultiplied();
                rgba.extend_from_slice(&[red, green, blue, alpha]);
            }
            let icon = egui::IconData {
                rgba,
                width: image.size[0] as u32,
                height: image.size[1] as u32,
            };
            use eframe::icon_data::IconDataExt;
            match icon.to_png_bytes() {
                Ok(bytes) => {
                    if let Err(error) = std::fs::write(&path, bytes) {
                        eprintln!("debug screenshot write failed: {error}");
                    }
                }
                Err(error) => eprintln!("debug screenshot encode failed: {error}"),
            }
            self.debug_shot.path = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.debug_shot.frame += 1;
        if self.debug_shot.frame >= 20 && !self.debug_shot.requested {
            self.debug_shot.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }
}

impl eframe::App for SpeedApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events(ctx);
        self.top_bar(ctx);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(theme::BG)
                    .inner_margin(Margin::symmetric(24.0, 0.0)),
            )
            .show(ctx, |ui| {
                let mut scroll = ScrollArea::vertical()
                    .id_salt("speed_main_scroll")
                    .auto_shrink([false, false]);
                let forced_scroll = self.pending_scroll.take();
                #[cfg(debug_assertions)]
                let forced_scroll = self.debug_shot.scroll.or(forced_scroll);
                if let Some(offset) = forced_scroll {
                    scroll = scroll.vertical_scroll_offset(offset);
                }
                scroll.show(ui, |ui| {
                    let content_start = ui.cursor().top();
                    ui.add_space(16.0);
                    self.config_area(ui);
                    ui.add_space(14.0);
                    // Scroll offsets are relative to the scroll content's
                    // origin, not to screen coordinates (which include the
                    // top bar). Subtract the content start so "jump to
                    // results" aligns the summary with the viewport top.
                    self.last_results_top = Some(ui.cursor().top() - content_start);
                    if self.running {
                        self.progress_card(ui);
                        ui.add_space(14.0);
                        // Only show the live comparison once both programs
                        // have at least one successful measurement. Before
                        // that, a one-sided "cannot compare" warning would
                        // be misleading while the other program is still
                        // being measured.
                        let both_measured = self
                            .report
                            .as_ref()
                            .map(|report| report.a.stats.is_some() && report.b.stats.is_some())
                            .unwrap_or(false);
                        if both_measured {
                            self.report_sections(ui);
                        }
                    } else if self.report.is_some() {
                        self.report_sections(ui);
                    } else {
                        self.empty_state(ui);
                    }
                    ui.add_space(24.0);
                });
            });
        self.show_toast(ctx);
        #[cfg(debug_assertions)]
        self.debug_tick(ctx);
        if self.running || self.toast.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(flag) = &self.cancel_flag {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

impl Drop for SpeedApp {
    fn drop(&mut self) {
        if let Some(flag) = &self.cancel_flag {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

fn program_stem(spec: &ProgramSpec) -> String {
    spec.path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| spec.display_name())
}

fn base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn program_card(ui: &mut Ui, slot: ProgramSlot, form: &mut ProgramForm, enabled: bool) {
    let frame = egui::Frame::none()
        .fill(theme::SURFACE)
        .stroke(Stroke::new(1.0_f32, theme::BORDER))
        .rounding(Rounding::same(14.0))
        .inner_margin(Margin::same(18.0));
    let response = frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let (soft, color) = match slot {
            ProgramSlot::A => (theme::A_SOFT, theme::A_COLOR),
            ProgramSlot::B => (theme::B_SOFT, theme::B_COLOR),
        };
        ui.horizontal(|ui| {
            theme::slot_badge(ui, slot, 24.0);
            ui.label(theme::rich_bold(
                format!("程序 {}", slot.label()),
                16.5,
                theme::TEXT,
            ));
            ui.label(theme::rich(
                if slot == ProgramSlot::A {
                    "基准 A"
                } else {
                    "对手 B"
                },
                11.5,
                color,
            ));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(theme::rich("支持拖入可执行文件", 11.0, theme::FAINT));
            });
        });
        ui.add_space(4.0);
        ui.add_enabled_ui(enabled, |ui| {
            theme::field_label(ui, "程序文件");
            let row_width = ui.available_width();
            let button_width = 80.0;
            let input_width = (row_width - button_width - 8.0).max(100.0);
            ui.horizontal(|ui| {
                theme::singleline(ui, &mut form.path, "选择或拖入 .exe 文件", input_width);
                if theme::button(
                    ui,
                    "选择…",
                    ButtonKind::Soft,
                    Vec2::new(button_width, 34.0),
                    enabled,
                )
                .clicked()
                {
                    let mut dialog = rfd::FileDialog::new()
                        .set_title(format!("选择程序 {}", slot.label()))
                        .add_filter("可执行文件", &["exe", "com"])
                        .add_filter("所有文件", &["*"]);
                    let path = Path::new(form.path.trim());
                    if let Some(parent) = path.parent() {
                        if !path.as_os_str().is_empty() && parent.is_dir() {
                            dialog = dialog.set_directory(parent);
                        }
                    }
                    if let Some(chosen) = dialog.pick_file() {
                        form.path = chosen.to_string_lossy().to_string();
                    }
                }
            });
            theme::field_label(ui, "命令参数（可选）");
            theme::singleline(
                ui,
                &mut form.args,
                "例如 --input \"数据 文件.csv\" -n 5",
                ui.available_width(),
            );
            ui.label(theme::rich(
                "支持单引号或双引号；脚本类项目请把解释器选为程序，把脚本路径写入参数。",
                11.0,
                theme::FAINT,
            ));
            theme::field_label(ui, "工作目录（可选）");
            theme::singleline(
                ui,
                &mut form.working_dir,
                "留空 = 程序所在目录",
                ui.available_width(),
            );
        });
        // A faint accent stripe at the bottom identifies this card even when
        // looking at many settings controls.
        let (line, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
        ui.painter().rect_filled(line, Rounding::same(1.0), soft);
    });
    if enabled {
        let dropped: Vec<PathBuf> = ui.ctx().input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            let pointer = ui.ctx().pointer_interact_pos();
            if let Some(pointer) = pointer {
                if response.response.rect.contains(pointer) {
                    form.path = dropped[0].to_string_lossy().to_string();
                }
            }
        }
    }
}

fn stat_card(
    ui: &mut Ui,
    slot: ProgramSlot,
    summary: &ProgramSummary,
    display_name: &str,
    winner: Option<ProgramSlot>,
) {
    theme::card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::slot_badge(ui, slot, 23.0);
            ui.add(Label::new(theme::rich_bold(display_name, 15.0, theme::TEXT)).truncate());
            if winner == Some(slot) {
                pill(ui, "更快", theme::slot_soft(slot), theme::slot_color(slot));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if summary.failures > 0 {
                    pill(
                        ui,
                        &format!("{} 次失败", summary.failures),
                        theme::WARNING_BG,
                        theme::WARNING,
                    );
                }
            });
        });
        ui.add_space(7.0);
        match &summary.stats {
            Some(stats) => {
                ui.label(theme::rich("平均耗时", 12.0, theme::MUTED));
                ui.horizontal(|ui| {
                    ui.label(theme::rich_bold(
                        charts::format_ms(stats.mean_ms),
                        29.0,
                        theme::slot_color(slot),
                    ));
                    ui.add_space(6.0);
                    ui.label(theme::rich(
                        format!("有效 {} 次", stats.runs),
                        11.5,
                        theme::MUTED,
                    ));
                });
                theme::separator(ui, 6.0, 8.0);
                egui::Grid::new(format!("stat_grid_{}", slot.label()))
                    .num_columns(4)
                    .spacing([12.0, 7.0])
                    .show(ui, |ui| {
                        stat_pair(
                            ui,
                            "中位数",
                            &charts::format_ms_exact(stats.median_ms),
                            "最小值",
                            &charts::format_ms_exact(stats.min_ms),
                        );
                        ui.end_row();
                        stat_pair(
                            ui,
                            "最大值",
                            &charts::format_ms_exact(stats.max_ms),
                            "标准差",
                            &charts::format_ms_exact(stats.std_dev_ms),
                        );
                        ui.end_row();
                    });
            }
            None => {
                ui.label(theme::rich("平均耗时", 12.0, theme::MUTED));
                ui.label(theme::rich_bold("—", 29.0, theme::FAINT));
                ui.add(
                    Label::new(theme::rich(
                        "没有成功完成的测量，未纳入对比统计。",
                        12.0,
                        theme::MUTED,
                    ))
                    .wrap(),
                );
            }
        }
    });
}

fn stat_pair(ui: &mut Ui, label_one: &str, value_one: &str, label_two: &str, value_two: &str) {
    ui.label(theme::rich(label_one, 11.5, theme::MUTED));
    ui.label(theme::rich(value_one, 12.5, theme::TEXT));
    ui.label(theme::rich(label_two, 11.5, theme::MUTED));
    ui.label(theme::rich(value_two, 12.5, theme::TEXT));
}

fn pill(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) {
    egui::Frame::none()
        .fill(bg)
        .rounding(Rounding::same(20.0))
        .inner_margin(Margin::symmetric(9.0, 3.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(theme::font(11.5, true)).color(fg));
        });
}

fn step_card(
    ui: &mut Ui,
    number: &str,
    title: &str,
    description: &str,
    color: Color32,
    soft: Color32,
) {
    egui::Frame::none()
        .fill(theme::SURFACE_ALT)
        .stroke(Stroke::new(1.0_f32, theme::BORDER))
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(14.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (circle, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                ui.painter().circle_filled(circle.center(), 15.0, soft);
                ui.painter().text(
                    circle.center(),
                    Align2::CENTER_CENTER,
                    number,
                    theme::font(13.5, true),
                    color,
                );
                ui.vertical(|ui| {
                    ui.label(theme::rich_bold(title, 13.5, theme::TEXT));
                    ui.add(Label::new(theme::rich(description, 11.5, theme::MUTED)).wrap());
                });
            });
        });
}

fn column_widths(total: f32) -> [f32; 5] {
    let fixed_round = 64.0;
    let fixed_faster = 138.0;
    let each_time = ((total - fixed_round - fixed_faster) / 3.0).max(60.0);
    [fixed_round, each_time, each_time, each_time, fixed_faster]
}

fn header_cell(ui: &mut Ui, width: f32, text: &str) {
    paint_cell(ui, width, text, theme::font(11.5, true), theme::MUTED);
}

fn time_cell(ui: &mut Ui, width: f32, value: Option<f64>, color: Color32, missing: &str) {
    match value {
        Some(value) => paint_cell(
            ui,
            width,
            &charts::format_ms_exact(value),
            theme::font(12.5, false),
            color,
        ),
        None => paint_cell(ui, width, missing, theme::font(11.0, false), theme::FAINT),
    }
}

fn paint_cell(ui: &mut Ui, width: f32, text: &str, font: FontId, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width.max(1.0), 24.0), Sense::hover());
    if rect.width() > 2.0 {
        ui.painter().text(
            Pos2::new(rect.left(), rect.center().y),
            Align2::LEFT_CENTER,
            text,
            font,
            color,
        );
    }
}

/// Install a panic hook writing crashes to a log next to the executable.
pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Ok(mut handle) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(base_dir().join("程序速度对比.log"))
        {
            let _ = writeln!(
                handle,
                "[{}]\n{}\n",
                Local::now().format("%Y-%m-%d %H:%M:%S"),
                info
            );
        }
        default_hook(info);
    }));
}
