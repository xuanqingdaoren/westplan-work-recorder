//! Process benchmarking primitives shared by the desktop UI and tests.
//!
//! Wall-clock time covers `CreateProcess` through process exit. All output is
//! discarded, stdin is closed, and on Windows each child is attached to a Job
//! Object so a timeout or cancellation also terminates any grandchildren.

use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProgramSpec {
    pub path: PathBuf,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub working_dir: Option<PathBuf>,
}

impl ProgramSpec {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            args: Vec::new(),
            working_dir: None,
        }
    }

    pub fn with_args(mut self, args: Vec<String>) -> Self {
        self.args = args;
        self
    }

    pub fn display_name(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| self.path.to_string_lossy().to_string())
    }

    /// Effective working directory: the explicit override, otherwise the
    /// directory containing the executable.
    pub fn effective_working_dir(&self) -> Option<PathBuf> {
        if let Some(dir) = &self.working_dir {
            if !dir.as_os_str().is_empty() {
                return Some(dir.clone());
            }
        }
        self.path.parent().map(|parent| {
            if parent.as_os_str().is_empty() {
                PathBuf::from(".")
            } else {
                parent.to_path_buf()
            }
        })
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.path.as_os_str().is_empty() {
            return Err("尚未选择程序文件".to_string());
        }
        let path = &self.path;
        if !path.is_file() {
            return Err(format!("找不到程序文件：{}", path.display()));
        }
        let cwd = self
            .working_dir
            .as_ref()
            .filter(|dir| !dir.as_os_str().is_empty())
            .cloned()
            .unwrap_or_else(|| {
                path.parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("."))
            });
        if !cwd.is_dir() {
            return Err(format!("工作目录不存在：{}", cwd.display()));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunConfig {
    pub rounds: u32,
    /// Run each program once without including it in the statistics.
    pub warmup: bool,
    pub timeout_ms: u64,
    /// Alternate A→B and B→A between measured rounds to reduce order bias.
    pub alternate_order: bool,
    /// CREATE_NO_WINDOW for console children.
    pub hide_window: bool,
}

impl Default for RunConfig {
    fn default() -> Self {
        Self {
            rounds: 5,
            warmup: true,
            timeout_ms: 60_000,
            alternate_order: true,
            hide_window: true,
        }
    }
}

impl RunConfig {
    pub fn timeout(&self) -> Duration {
        Duration::from_millis(self.timeout_ms)
    }

    pub fn validate(&self) -> Result<(), String> {
        if !(1..=100).contains(&self.rounds) {
            return Err("测试轮数需在 1 到 100 之间".to_string());
        }
        if !(100..=3_600_000).contains(&self.timeout_ms) {
            return Err("单次超时需在 0.1 秒到 3600 秒之间".to_string());
        }
        Ok(())
    }

    pub fn total_steps(&self) -> u32 {
        self.rounds * 2 + if self.warmup { 2 } else { 0 }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum ProgramSlot {
    A,
    B,
}

impl ProgramSlot {
    pub const ALL: [ProgramSlot; 2] = [ProgramSlot::A, ProgramSlot::B];

    pub fn label(self) -> &'static str {
        match self {
            ProgramSlot::A => "A",
            ProgramSlot::B => "B",
        }
    }

    pub fn other(self) -> Self {
        match self {
            ProgramSlot::A => ProgramSlot::B,
            ProgramSlot::B => ProgramSlot::A,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum RunPhase {
    Warmup,
    Measured,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RunSample {
    /// 1-based measured round; 0 for warm-up.
    pub round: u32,
    pub phase: RunPhase,
    pub slot: ProgramSlot,
    pub elapsed_ms: f64,
    pub success: bool,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub enum RunEvent {
    Started {
        phase: RunPhase,
        round: u32,
        slot: ProgramSlot,
        step: u32,
        total_steps: u32,
    },
    Completed(RunSample),
    Finished {
        cancelled: bool,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct BasicStats {
    pub runs: usize,
    pub mean_ms: f64,
    pub median_ms: f64,
    pub min_ms: f64,
    pub max_ms: f64,
    /// Population standard deviation of the successful samples.
    pub std_dev_ms: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ProgramSummary {
    pub stats: Option<BasicStats>,
    pub failures: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoundSummary {
    pub round: u32,
    pub a_ms: Option<f64>,
    pub b_ms: Option<f64>,
    /// A minus B. Negative means A was faster in this round.
    pub delta_ms: Option<f64>,
    pub faster: Option<ProgramSlot>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ComparisonReport {
    pub a: ProgramSummary,
    pub b: ProgramSummary,
    pub rounds: Vec<RoundSummary>,
    pub winner: Option<ProgramSlot>,
    pub tie: bool,
    /// Mean of the slower program divided by the mean of the faster one.
    pub speedup: Option<f64>,
    /// How much less time the faster program takes, relative to the slower mean.
    pub percent_faster: Option<f64>,
    pub mean_difference_ms: Option<f64>,
}

pub fn basic_stats(values: &[f64]) -> Option<BasicStats> {
    if values.is_empty() {
        return None;
    }
    let mut sorted: Vec<f64> = values
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(|left, right| left.total_cmp(right));
    let n = sorted.len();
    let mean = sorted.iter().sum::<f64>() / n as f64;
    let median = if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    };
    let variance = sorted
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / n as f64;
    Some(BasicStats {
        runs: n,
        mean_ms: mean,
        median_ms: median,
        min_ms: sorted[0],
        max_ms: sorted[n - 1],
        std_dev_ms: variance.sqrt(),
    })
}

/// Derive all statistics from raw samples. Warm-up samples and failed runs are
/// never included in timing statistics.
pub fn summarize(samples: &[RunSample]) -> ComparisonReport {
    let measured: Vec<&RunSample> = samples
        .iter()
        .filter(|sample| sample.phase == RunPhase::Measured)
        .collect();
    let summary_for = |slot: ProgramSlot| -> ProgramSummary {
        let slot_samples: Vec<&RunSample> = measured
            .iter()
            .copied()
            .filter(|sample| sample.slot == slot)
            .collect();
        let values: Vec<f64> = slot_samples
            .iter()
            .filter(|sample| sample.success)
            .map(|sample| sample.elapsed_ms)
            .collect();
        ProgramSummary {
            stats: basic_stats(&values),
            failures: slot_samples.iter().filter(|sample| !sample.success).count(),
        }
    };
    let a = summary_for(ProgramSlot::A);
    let b = summary_for(ProgramSlot::B);

    let mut round_numbers: Vec<u32> = measured.iter().map(|sample| sample.round).collect();
    round_numbers.sort_unstable();
    round_numbers.dedup();
    let mut rounds = Vec::new();
    for round in round_numbers {
        let find = |slot: ProgramSlot| -> Option<f64> {
            measured
                .iter()
                .find(|sample| sample.round == round && sample.slot == slot && sample.success)
                .map(|sample| sample.elapsed_ms)
        };
        let a_ms = find(ProgramSlot::A);
        let b_ms = find(ProgramSlot::B);
        let (delta_ms, faster) = match (a_ms, b_ms) {
            (Some(a_value), Some(b_value)) => {
                let delta = a_value - b_value;
                let faster = if (delta).abs() <= f64::EPSILON {
                    None
                } else if delta < 0.0 {
                    Some(ProgramSlot::A)
                } else {
                    Some(ProgramSlot::B)
                };
                (Some(delta), faster)
            }
            _ => (None, None),
        };
        rounds.push(RoundSummary {
            round,
            a_ms,
            b_ms,
            delta_ms,
            faster,
        });
    }

    let mut report = ComparisonReport {
        a,
        b,
        rounds,
        ..Default::default()
    };
    if let (Some(a_stats), Some(b_stats)) = (&report.a.stats, &report.b.stats) {
        let difference = a_stats.mean_ms - b_stats.mean_ms;
        report.mean_difference_ms = Some(difference);
        if difference.abs() <= 1e-9 {
            report.tie = true;
        } else if difference < 0.0 {
            report.winner = Some(ProgramSlot::A);
        } else {
            report.winner = Some(ProgramSlot::B);
        }
        if let Some(winner) = report.winner {
            let faster = if winner == ProgramSlot::A {
                a_stats.mean_ms
            } else {
                b_stats.mean_ms
            };
            let slower = if winner == ProgramSlot::A {
                b_stats.mean_ms
            } else {
                a_stats.mean_ms
            };
            if faster > 0.0 && slower > 0.0 {
                report.speedup = Some(slower / faster);
                report.percent_faster = Some((slower - faster) / slower * 100.0);
            }
        }
    }
    report
}

/// Split an argument string into a command line. Double and single quotes
/// group words. Backslash escapes a quote or backslash inside double quotes.
pub fn split_args(text: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match quote {
            Some('"') => {
                if ch == '\\' {
                    if let Some(next) = chars.peek().copied() {
                        if next == '"' || next == '\\' {
                            current.push(chars.next().unwrap());
                            continue;
                        }
                    }
                    current.push(ch);
                } else if ch == '"' {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            _ => {
                if ch.is_whitespace() {
                    if started {
                        args.push(std::mem::take(&mut current));
                        started = false;
                    }
                } else if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                    started = true;
                } else {
                    current.push(ch);
                    started = true;
                }
            }
        }
    }
    if quote.is_some() {
        return Err("参数中的引号未闭合".to_string());
    }
    if started {
        args.push(current);
    }
    Ok(args)
}

#[cfg(windows)]
mod tree {
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    /// Owns a Job Object configured to kill every assigned process when the
    /// handle is closed.
    pub struct ProcessTreeJob {
        handle: HANDLE,
        pub attached: bool,
    }

    // The handle is only used synchronously by the benchmarking thread.
    unsafe impl Send for ProcessTreeJob {}

    impl ProcessTreeJob {
        pub fn attach(child: &Child) -> Option<Self> {
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() {
                    return None;
                }
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let configured = SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const c_void,
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if configured == 0 {
                    CloseHandle(handle);
                    return None;
                }
                let attached = AssignProcessToJobObject(handle, child.as_raw_handle() as HANDLE);
                Some(Self {
                    handle,
                    attached: attached != 0,
                })
            }
        }

        pub fn terminate(&self) -> bool {
            if !self.attached {
                return false;
            }
            unsafe { TerminateJobObject(self.handle, 1) != 0 }
        }
    }

    impl Drop for ProcessTreeJob {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(windows)]
fn force_terminate(child: &mut Child, job: Option<&tree::ProcessTreeJob>) -> bool {
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
    let pid = child.id();
    let job_ok = job.map(tree::ProcessTreeJob::terminate).unwrap_or(false);
    if job_ok {
        return true;
    }
    // Fallback when the process could not be placed in a Job Object (for
    // example under a restricted parent job). taskkill /T terminates the tree.
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let _ = child.kill();
    let _ = child.wait();
    false
}

#[cfg(not(windows))]
fn force_terminate(child: &mut Child) -> bool {
    let _ = child.kill();
    let _ = child.wait();
    true
}

fn failure_sample(
    round: u32,
    phase: RunPhase,
    slot: ProgramSlot,
    elapsed: Duration,
    error: impl Into<String>,
    cancelled: bool,
) -> RunSample {
    RunSample {
        round,
        phase,
        slot,
        elapsed_ms: elapsed.as_secs_f64() * 1000.0,
        success: false,
        exit_code: None,
        error: Some(error.into()),
        cancelled,
    }
}

/// Run one program once, waiting for exit. This includes process creation in
/// the elapsed time. A timeout or cancellation terminates the whole process
/// tree on Windows.
pub fn execute_program(
    spec: &ProgramSpec,
    timeout: Duration,
    hide_window: bool,
    cancel: &AtomicBool,
    round: u32,
    phase: RunPhase,
    slot: ProgramSlot,
) -> RunSample {
    if cancel.load(Ordering::SeqCst) {
        return failure_sample(round, phase, slot, Duration::ZERO, "已取消", true);
    }
    if let Err(error) = spec.validate() {
        return failure_sample(round, phase, slot, Duration::ZERO, error, false);
    }
    let mut command = Command::new(&spec.path);
    command
        .args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(cwd) = spec.effective_working_dir() {
        command.current_dir(cwd);
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
        if hide_window {
            command.creation_flags(CREATE_NO_WINDOW);
        }
    }
    #[cfg(not(windows))]
    let _ = hide_window;

    let started = Instant::now();
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return failure_sample(
                round,
                phase,
                slot,
                started.elapsed(),
                format!("启动失败：{error}"),
                false,
            );
        }
    };
    #[cfg(windows)]
    let job = tree::ProcessTreeJob::attach(&child);

    let status = loop {
        if cancel.load(Ordering::SeqCst) {
            let elapsed = started.elapsed();
            #[cfg(windows)]
            let _ = force_terminate(&mut child, job.as_ref());
            #[cfg(not(windows))]
            let _ = force_terminate(&mut child);
            return failure_sample(round, phase, slot, elapsed, "已取消", true);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let elapsed = started.elapsed();
                    #[cfg(windows)]
                    let _ = force_terminate(&mut child, job.as_ref());
                    #[cfg(not(windows))]
                    let _ = force_terminate(&mut child);
                    return failure_sample(
                        round,
                        phase,
                        slot,
                        elapsed,
                        format!("运行超时（超过 {:.3} 秒）", timeout.as_secs_f64()),
                        false,
                    );
                }
                std::thread::sleep(Duration::from_millis(3));
            }
            Err(error) => {
                #[cfg(windows)]
                let _ = force_terminate(&mut child, job.as_ref());
                #[cfg(not(windows))]
                let _ = force_terminate(&mut child);
                return failure_sample(
                    round,
                    phase,
                    slot,
                    started.elapsed(),
                    format!("等待进程失败：{error}"),
                    false,
                );
            }
        }
    };
    // Query the final exit time before destroying the job (and its handle).
    let elapsed = started.elapsed();
    drop(job);
    let exit_code = status.code();
    if status.success() {
        RunSample {
            round,
            phase,
            slot,
            elapsed_ms: elapsed.as_secs_f64() * 1000.0,
            success: true,
            exit_code,
            error: None,
            cancelled: false,
        }
    } else {
        RunSample {
            round,
            phase,
            slot,
            elapsed_ms: elapsed.as_secs_f64() * 1000.0,
            success: false,
            exit_code,
            error: Some(match exit_code {
                Some(code) => format!("程序以退出码 {code} 结束（仅统计退出码 0 的运行）"),
                None => "程序被异常终止".to_string(),
            }),
            cancelled: false,
        }
    }
}

/// Execute the full warm-up and measured schedule, reporting progress through
/// `on_event`. Programs run strictly one at a time.
pub fn run_benchmark(
    a: &ProgramSpec,
    b: &ProgramSpec,
    config: &RunConfig,
    cancel: &AtomicBool,
    on_event: &mut dyn FnMut(RunEvent),
) {
    #[derive(Clone, Copy)]
    struct Task {
        phase: RunPhase,
        round: u32,
        slot: ProgramSlot,
    }
    let mut tasks = Vec::new();
    if config.warmup {
        for slot in ProgramSlot::ALL {
            tasks.push(Task {
                phase: RunPhase::Warmup,
                round: 0,
                slot,
            });
        }
    }
    for round in 1..=config.rounds {
        let order = if config.alternate_order && round % 2 == 0 {
            [ProgramSlot::B, ProgramSlot::A]
        } else {
            [ProgramSlot::A, ProgramSlot::B]
        };
        for slot in order {
            tasks.push(Task {
                phase: RunPhase::Measured,
                round,
                slot,
            });
        }
    }
    let total_steps = tasks.len() as u32;
    let mut stopped_early = false;
    for (index, task) in tasks.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            stopped_early = true;
            break;
        }
        on_event(RunEvent::Started {
            phase: task.phase,
            round: task.round,
            slot: task.slot,
            step: index as u32 + 1,
            total_steps,
        });
        let spec = match task.slot {
            ProgramSlot::A => a,
            ProgramSlot::B => b,
        };
        let sample = execute_program(
            spec,
            config.timeout(),
            config.hide_window,
            cancel,
            task.round,
            task.phase,
            task.slot,
        );
        let was_cancelled = sample.cancelled;
        on_event(RunEvent::Completed(sample));
        if was_cancelled {
            stopped_early = true;
            break;
        }
    }
    on_event(RunEvent::Finished {
        cancelled: stopped_early || cancel.load(Ordering::SeqCst),
    });
}

fn csv_escape(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn optional_number(value: Option<f64>, decimals: usize) -> String {
    value
        .map(|number| format!("{number:.decimals$}"))
        .unwrap_or_default()
}

/// Build an Excel-friendly UTF-8 (BOM included) CSV report.
pub fn build_report_csv(
    generated_at: &str,
    a: &ProgramSpec,
    b: &ProgramSpec,
    config: &RunConfig,
    samples: &[RunSample],
    report: &ComparisonReport,
) -> String {
    let mut out = String::from("\u{feff}");
    let mut row = |cells: &[String]| {
        out.push_str(
            &cells
                .iter()
                .map(|cell| csv_escape(cell))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push_str("\r\n");
    };
    row(&["程序速度对比报告".to_string()]);
    row(&["生成时间".to_string(), generated_at.to_string()]);
    row(&["测试轮数".to_string(), config.rounds.to_string()]);
    row(&[
        "预热".to_string(),
        if config.warmup {
            "1 次（不计入）"
        } else {
            "无"
        }
        .to_string(),
    ]);
    row(&["单次超时(ms)".to_string(), config.timeout_ms.to_string()]);
    row(&[
        "交替顺序".to_string(),
        if config.alternate_order { "是" } else { "否" }.to_string(),
    ]);
    row(&[
        "程序A".to_string(),
        a.path.to_string_lossy().to_string(),
        a.args.join(" "),
        a.effective_working_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default(),
    ]);
    row(&[
        "程序B".to_string(),
        b.path.to_string_lossy().to_string(),
        b.args.join(" "),
        b.effective_working_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default(),
    ]);
    row(&[]);
    row(&["指标".to_string(), "程序A".to_string(), "程序B".to_string()]);
    row(&[
        "有效次数".to_string(),
        report
            .a
            .stats
            .as_ref()
            .map(|s| s.runs.to_string())
            .unwrap_or_else(|| "0".to_string()),
        report
            .b
            .stats
            .as_ref()
            .map(|s| s.runs.to_string())
            .unwrap_or_else(|| "0".to_string()),
    ]);
    row(&[
        "失败次数".to_string(),
        report.a.failures.to_string(),
        report.b.failures.to_string(),
    ]);
    row(&[
        "平均耗时(ms)".to_string(),
        optional_number(report.a.stats.as_ref().map(|s| s.mean_ms), 3),
        optional_number(report.b.stats.as_ref().map(|s| s.mean_ms), 3),
    ]);
    row(&[
        "中位数(ms)".to_string(),
        optional_number(report.a.stats.as_ref().map(|s| s.median_ms), 3),
        optional_number(report.b.stats.as_ref().map(|s| s.median_ms), 3),
    ]);
    row(&[
        "最小值(ms)".to_string(),
        optional_number(report.a.stats.as_ref().map(|s| s.min_ms), 3),
        optional_number(report.b.stats.as_ref().map(|s| s.min_ms), 3),
    ]);
    row(&[
        "最大值(ms)".to_string(),
        optional_number(report.a.stats.as_ref().map(|s| s.max_ms), 3),
        optional_number(report.b.stats.as_ref().map(|s| s.max_ms), 3),
    ]);
    row(&[
        "标准差(ms)".to_string(),
        optional_number(report.a.stats.as_ref().map(|s| s.std_dev_ms), 3),
        optional_number(report.b.stats.as_ref().map(|s| s.std_dev_ms), 3),
    ]);
    let conclusion = if report.tie {
        "平均耗时持平".to_string()
    } else if let Some(winner) = report.winner {
        format!(
            "程序{}更快；加速比 {:.3}×；平均耗时减少 {:.2}%",
            winner.label(),
            report.speedup.unwrap_or(0.0),
            report.percent_faster.unwrap_or(0.0)
        )
    } else {
        "有效数据不足，无法比较".to_string()
    };
    row(&["结论".to_string(), conclusion]);
    row(&[]);
    row(&[
        "轮次".to_string(),
        "程序A耗时(ms)".to_string(),
        "程序B耗时(ms)".to_string(),
        "差值A-B(ms)".to_string(),
        "本轮较快".to_string(),
    ]);
    for round in &report.rounds {
        row(&[
            round.round.to_string(),
            optional_number(round.a_ms, 3),
            optional_number(round.b_ms, 3),
            optional_number(round.delta_ms, 3),
            round
                .faster
                .map(|slot| format!("程序{}", slot.label()))
                .unwrap_or_default(),
        ]);
    }
    let failures: Vec<&RunSample> = samples
        .iter()
        .filter(|sample| !sample.success && !sample.cancelled)
        .collect();
    if !failures.is_empty() {
        row(&[]);
        row(&["未计入统计的失败记录".to_string()]);
        row(&[
            "阶段".to_string(),
            "轮次".to_string(),
            "程序".to_string(),
            "原因".to_string(),
        ]);
        for sample in failures {
            row(&[
                match sample.phase {
                    RunPhase::Warmup => "预热".to_string(),
                    RunPhase::Measured => "测量".to_string(),
                },
                sample.round.to_string(),
                format!("程序{}", sample.slot.label()),
                sample.error.clone().unwrap_or_default(),
            ]);
        }
    }
    out
}

pub fn write_report_csv(
    path: &std::path::Path,
    generated_at: &str,
    a: &ProgramSpec,
    b: &ProgramSpec,
    config: &RunConfig,
    samples: &[RunSample],
    report: &ComparisonReport,
) -> io::Result<()> {
    std::fs::write(
        path,
        build_report_csv(generated_at, a, b, config, samples, report),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn sample(round: u32, slot: ProgramSlot, ms: f64) -> RunSample {
        RunSample {
            round,
            phase: RunPhase::Measured,
            slot,
            elapsed_ms: ms,
            success: true,
            exit_code: Some(0),
            error: None,
            cancelled: false,
        }
    }

    #[test]
    fn basic_statistics_include_median_and_population_std_dev() {
        let stats = basic_stats(&[120.0, 100.0, 110.0]).unwrap();
        assert_eq!(stats.runs, 3);
        assert!((stats.mean_ms - 110.0).abs() < 1e-9);
        assert!((stats.median_ms - 110.0).abs() < 1e-9);
        assert_eq!(stats.min_ms, 100.0);
        assert_eq!(stats.max_ms, 120.0);
        assert!((stats.std_dev_ms - 8.164965809).abs() < 1e-6);
        let even = basic_stats(&[1.0, 2.0, 3.0, 4.0]).unwrap();
        assert_eq!(even.median_ms, 2.5);
        assert!(basic_stats(&[]).is_none());
    }

    #[test]
    fn summary_ignores_warmups_and_failures_and_picks_the_winner() {
        let mut samples = vec![
            RunSample {
                round: 0,
                phase: RunPhase::Warmup,
                ..sample(0, ProgramSlot::A, 999.0)
            },
            sample(1, ProgramSlot::A, 100.0),
            sample(1, ProgramSlot::B, 150.0),
            sample(2, ProgramSlot::A, 110.0),
            sample(2, ProgramSlot::B, 140.0),
            sample(3, ProgramSlot::A, 120.0),
            sample(3, ProgramSlot::B, 130.0),
            RunSample {
                success: false,
                error: Some("exit 1".to_string()),
                exit_code: Some(1),
                ..sample(4, ProgramSlot::B, 1.0)
            },
        ];
        // A fourth partial round without B should not create a round comparison.
        samples.push(sample(4, ProgramSlot::A, 125.0));
        let report = summarize(&samples);
        assert_eq!(report.a.stats.as_ref().unwrap().runs, 4);
        assert_eq!(report.b.stats.as_ref().unwrap().runs, 3);
        assert_eq!(report.a.failures, 0);
        assert_eq!(report.b.failures, 1);
        assert_eq!(report.winner, Some(ProgramSlot::A));
        assert!(!report.tie);
        assert!((report.a.stats.as_ref().unwrap().mean_ms - 113.75).abs() < 1e-9);
        assert!((report.b.stats.as_ref().unwrap().mean_ms - 140.0).abs() < 1e-9);
        assert!((report.speedup.unwrap() - 140.0 / 113.75).abs() < 1e-9);
        assert_eq!(report.rounds.len(), 4);
        assert_eq!(report.rounds[0].faster, Some(ProgramSlot::A));
        assert_eq!(report.rounds[3].delta_ms, None);
        assert_eq!(report.rounds[3].faster, None);
    }

    #[test]
    fn equal_means_are_a_tie_without_speedup() {
        let samples = vec![
            sample(1, ProgramSlot::A, 101.0),
            sample(1, ProgramSlot::B, 100.0),
            sample(2, ProgramSlot::A, 99.0),
            sample(2, ProgramSlot::B, 100.0),
        ];
        let report = summarize(&samples);
        assert!(report.tie);
        assert_eq!(report.winner, None);
        assert_eq!(report.speedup, None);
        assert_eq!(report.mean_difference_ms, Some(0.0));
    }

    #[test]
    fn no_successful_samples_produce_an_empty_report() {
        let report = summarize(&[]);
        assert!(report.a.stats.is_none());
        assert!(report.b.stats.is_none());
        assert!(report.rounds.is_empty());
        assert_eq!(report.winner, None);
        assert!(!report.tie);
    }

    #[test]
    fn argument_parser_supports_quotes_and_escapes() {
        assert_eq!(
            split_args(r#"--input "a b.txt" -n 5 --tag='x y'"#).unwrap(),
            vec!["--input", "a b.txt", "-n", "5", "--tag=x y"]
        );
        assert_eq!(
            split_args(r#""quoted \"value\"" plain"#).unwrap(),
            vec![r#"quoted "value""#, "plain"]
        );
        assert_eq!(split_args("   ").unwrap(), Vec::<String>::new());
        assert_eq!(split_args(r#""""#).unwrap(), vec![""]);
        assert!(split_args(r#""unfinished"#).is_err());
    }

    #[test]
    fn config_validation_and_step_count() {
        let mut config = RunConfig::default();
        assert!(config.validate().is_ok());
        assert_eq!(config.total_steps(), 12);
        config.warmup = false;
        assert_eq!(config.total_steps(), 10);
        config.rounds = 0;
        assert!(config.validate().is_err());
        config.rounds = 5;
        config.timeout_ms = 10;
        assert!(config.validate().is_err());
    }

    #[test]
    fn csv_report_is_escaped_and_contains_raw_rounds() {
        let a = ProgramSpec::new("C:\\Program Files\\a.exe").with_args(vec!["--x".into()]);
        let b = ProgramSpec::new("b.exe");
        let config = RunConfig::default();
        let samples = vec![
            sample(1, ProgramSlot::A, 100.5),
            sample(1, ProgramSlot::B, 200.25),
        ];
        let report = summarize(&samples);
        let csv = build_report_csv("2026-12-23 17:00:00", &a, &b, &config, &samples, &report);
        assert!(csv.starts_with('\u{feff}'));
        assert!(csv.contains("C:\\Program Files\\a.exe"));
        assert!(csv.contains("100.500"));
        assert!(csv.contains("200.250"));
        assert!(csv.contains("程序A更快"));
        assert!(csv.contains("1,100.500,200.250,-99.750,程序A"));
    }

    #[cfg(windows)]
    fn cmd_spec(command: &str) -> ProgramSpec {
        let comspec = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".to_string());
        ProgramSpec::new(comspec).with_args(vec!["/C".to_string(), command.to_string()])
    }

    #[cfg(windows)]
    #[test]
    fn benchmark_runs_warmup_and_preserves_alternating_order() {
        let a = cmd_spec("exit 0");
        let b = cmd_spec("exit 0");
        let config = RunConfig {
            rounds: 2,
            warmup: true,
            timeout_ms: 10_000,
            alternate_order: true,
            hide_window: true,
        };
        let cancel = AtomicBool::new(false);
        let mut events = Vec::new();
        run_benchmark(&a, &b, &config, &cancel, &mut |event| events.push(event));
        let starts: Vec<(RunPhase, u32, ProgramSlot)> = events
            .iter()
            .filter_map(|event| match event {
                RunEvent::Started {
                    phase, round, slot, ..
                } => Some((*phase, *round, *slot)),
                _ => None,
            })
            .collect();
        assert_eq!(
            starts,
            vec![
                (RunPhase::Warmup, 0, ProgramSlot::A),
                (RunPhase::Warmup, 0, ProgramSlot::B),
                (RunPhase::Measured, 1, ProgramSlot::A),
                (RunPhase::Measured, 1, ProgramSlot::B),
                (RunPhase::Measured, 2, ProgramSlot::B),
                (RunPhase::Measured, 2, ProgramSlot::A),
            ]
        );
        let samples: Vec<RunSample> = events
            .iter()
            .filter_map(|event| match event {
                RunEvent::Completed(sample) => Some(sample.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(samples.len(), 6);
        assert!(samples.iter().all(|sample| sample.success));
        assert_eq!(summarize(&samples).rounds.len(), 2);
    }

    #[cfg(windows)]
    #[test]
    fn slower_program_is_measured_as_slower() {
        let fast = cmd_spec("exit 0");
        // A simple offline sleep avoids depending on network timing.
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        let slow = ProgramSpec::new(
            std::path::Path::new(&system_root)
                .join("System32\\WindowsPowerShell\\v1.0\\powershell.exe"),
        )
        .with_args(vec![
            "-NoProfile".to_string(),
            "-NonInteractive".to_string(),
            "-Command".to_string(),
            "Start-Sleep -Milliseconds 1000; exit 0".to_string(),
        ]);
        let config = RunConfig {
            rounds: 1,
            warmup: false,
            timeout_ms: 15_000,
            alternate_order: true,
            hide_window: true,
        };
        let cancel = AtomicBool::new(false);
        let mut samples = Vec::new();
        run_benchmark(&fast, &slow, &config, &cancel, &mut |event| {
            if let RunEvent::Completed(sample) = event {
                samples.push(sample);
            }
        });
        assert_eq!(samples.len(), 2);
        assert!(samples[0].success && samples[1].success, "{samples:?}");
        let report = summarize(&samples);
        assert_eq!(report.winner, Some(ProgramSlot::A));
        assert!(
            report.b.stats.as_ref().unwrap().mean_ms
                > report.a.stats.as_ref().unwrap().mean_ms + 300.0
        );
    }

    #[cfg(windows)]
    #[test]
    fn nonzero_exit_is_a_failed_sample() {
        let bad = cmd_spec("exit 7");
        let cancel = AtomicBool::new(false);
        let sample = execute_program(
            &bad,
            Duration::from_secs(5),
            true,
            &cancel,
            1,
            RunPhase::Measured,
            ProgramSlot::A,
        );
        assert!(!sample.success);
        assert_eq!(sample.exit_code, Some(7));
        assert!(sample.error.as_deref().unwrap().contains('7'));
        assert!(summarize(&[sample]).a.stats.is_none());
    }

    #[cfg(windows)]
    #[test]
    fn timeout_terminates_the_process_tree_promptly() {
        let slow = cmd_spec("ping -n 20 127.0.0.1 >nul");
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let sample = execute_program(
            &slow,
            Duration::from_millis(300),
            true,
            &cancel,
            1,
            RunPhase::Measured,
            ProgramSlot::A,
        );
        assert!(!sample.success);
        assert!(sample.error.as_deref().unwrap().contains("超时"));
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "took {:?}",
            started.elapsed()
        );
        assert!(sample.elapsed_ms >= 250.0);
    }

    #[cfg(windows)]
    #[test]
    fn cancel_flag_terminates_a_running_benchmark() {
        let slow = cmd_spec("ping -n 20 127.0.0.1 >nul");
        let fast = cmd_spec("exit 0");
        let config = RunConfig {
            rounds: 3,
            warmup: false,
            timeout_ms: 20_000,
            alternate_order: false,
            hide_window: true,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancel);
        let trigger = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(250));
            flag.store(true, Ordering::SeqCst);
        });
        let started = Instant::now();
        let mut samples = Vec::new();
        let mut finished_cancelled = false;
        run_benchmark(&slow, &fast, &config, &cancel, &mut |event| match event {
            RunEvent::Completed(sample) => samples.push(sample),
            RunEvent::Finished { cancelled } => finished_cancelled = cancelled,
            _ => {}
        });
        trigger.join().unwrap();
        assert!(finished_cancelled);
        assert_eq!(samples.len(), 1);
        assert!(samples[0].cancelled);
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "took {:?}",
            started.elapsed()
        );
    }
}
