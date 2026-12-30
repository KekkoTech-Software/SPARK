// SPDX-License-Identifier: GPL-2.0-only
// Copyright (c) 2026 KekkoTech Software
//
// ui.rs: everything SPARK draws. Colors and animations appear only on a real
// terminal: in a pipe, in CI or with NO_COLOR the output is plain text.

use std::io::{IsTerminal, Write, stdout};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const SPARK: [&str; 6] = [
    "███████╗██████╗  █████╗ ██████╗ ██╗  ██╗",
    "██╔════╝██╔══██╗██╔══██╗██╔══██╗██║ ██╔╝",
    "███████╗██████╔╝███████║██████╔╝█████╔╝ ",
    "╚════██║██╔═══╝ ██╔══██║██╔══██╗██╔═██╗ ",
    "███████║██║     ██║  ██║██║  ██║██║  ██╗",
    "╚══════╝╚═╝     ╚═╝  ╚═╝╚═╝  ╚═╝╚═╝  ╚═╝",
];

const KEKKOTECH: [&str; 6] = [
    "██╗  ██╗███████╗██╗  ██╗██╗  ██╗ ██████╗ ████████╗███████╗ ██████╗██╗  ██╗",
    "██║ ██╔╝██╔════╝██║ ██╔╝██║ ██╔╝██╔═══██╗╚══██╔══╝██╔════╝██╔════╝██║  ██║",
    "█████╔╝ █████╗  █████╔╝ █████╔╝ ██║   ██║   ██║   █████╗  ██║     ███████║",
    "██╔═██╗ ██╔══╝  ██╔═██╗ ██╔═██╗ ██║   ██║   ██║   ██╔══╝  ██║     ██╔══██║",
    "██║  ██╗███████╗██║  ██╗██║  ██╗╚██████╔╝   ██║   ███████╗╚██████╗██║  ██║",
    "╚═╝  ╚═╝╚══════╝╚═╝  ╚═╝╚═╝  ╚═╝ ╚═════╝    ╚═╝   ╚══════╝ ╚═════╝╚═╝  ╚═╝",
];

/// Ember to spark, in the 256 colors every terminal has.
const FIRE: [u8; 6] = [196, 202, 208, 214, 220, 226];

pub const RED: u8 = 203;
pub const GREEN: u8 = 114;
pub const YELLOW: u8 = 220;
pub const ORANGE: u8 = 208;
pub const GRAY: u8 = 244;
/// The default text color, readable on dark and light terminals.
pub const TEXT: u8 = 0;

const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const TICK: Duration = Duration::from_millis(80);

/// Whether colors and animations can be used.
fn fancy() -> bool {
    static FANCY: OnceLock<bool> = OnceLock::new();
    *FANCY.get_or_init(|| {
        stdout().is_terminal()
            && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
            && std::env::var_os("TERM").is_none_or(|t| t != "dumb")
            && enable_ansi()
    })
}

/// The classic Windows console understands colors only after being asked.
#[cfg(windows)]
fn enable_ansi() -> bool {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetConsoleMode(handle: *mut std::ffi::c_void, mode: *mut u32) -> i32;
        fn SetConsoleMode(handle: *mut std::ffi::c_void, mode: u32) -> i32;
    }
    const VIRTUAL_TERMINAL: u32 = 4;
    let handle = stdout().as_raw_handle();
    let mut mode = 0;
    // SAFETY: the handle is this process's stdout, `mode` outlives both calls.
    unsafe { GetConsoleMode(handle, &mut mode) != 0 && SetConsoleMode(handle, mode | VIRTUAL_TERMINAL) != 0 }
}

#[cfg(not(windows))]
fn enable_ansi() -> bool {
    true
}

pub fn paint(color: u8, text: &str) -> String {
    match color {
        _ if !fancy() => text.into(),
        TEXT => text.into(),
        _ => format!("\x1b[38;5;{color}m{text}\x1b[0m"),
    }
}

pub fn bold(color: u8, text: &str) -> String {
    if fancy() { format!("\x1b[1m{}\x1b[0m", paint(color, text)) } else { text.into() }
}

/// Text that goes from red to yellow, left to right.
fn fire(text: &str) -> String {
    let len = text.chars().count().max(1);
    text.chars().enumerate().map(|(i, c)| paint(FIRE[i * FIRE.len() / len], &c.to_string())).collect()
}

pub fn banner() {
    let width = KEKKOTECH[0].chars().count();
    let center = |text: &str| " ".repeat(2 + (width - text.chars().count()) / 2);
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    let about = "Copyright © 2026 KekkoTech Software · kekko.tech/spark";
    println!();
    if !fancy() {
        println!("  SPARK {version}\n  Software Packages And Releases Keeper for KekkoTech\n  {about}\n");
        return;
    }
    SPARK.iter().for_each(|line| println!("{}{}", center(line), fire(line)));
    let tagline = "Software Packages And Releases Keeper";
    println!("\n{}{}", center(tagline), bold(TEXT, tagline));
    println!("{}{}\n", center("for"), paint(GRAY, "for"));
    KEKKOTECH.iter().for_each(|line| println!("{}{}", center(line), fire(line)));
    println!("{}{}", center(&version), paint(GRAY, &version));
    println!("{}{}\n", center(about), paint(GRAY, about));
}

pub fn title(text: &str, detail: &str) {
    println!("\n  {}  {}", bold(ORANGE, text), paint(YELLOW, detail));
}

pub fn ok(text: &str) {
    println!("  {} {text}", bold(GREEN, "✓"));
}

pub fn step(text: &str) {
    println!("  {} {text}", bold(ORANGE, "▸"));
}

pub fn error(text: &str) {
    // stderr can be a terminal while stdout is not, and the other way round.
    if fancy() && std::io::stderr().is_terminal() {
        eprintln!("  {} {text}", bold(RED, "✗"));
    } else {
        eprintln!("error: {text}");
    }
}

fn redraw(line: &str) {
    let mut out = stdout().lock();
    let _ = write!(out, "\r\x1b[2K{line}");
    let _ = out.flush();
}

/// Runs `work` while a spinner turns next to `label`.
pub fn spin<T: Send>(label: &str, work: impl FnOnce() -> T + Send) -> T {
    if !fancy() {
        return work();
    }
    std::thread::scope(|scope| {
        let job = scope.spawn(work);
        for frame in FRAMES.iter().cycle() {
            if job.is_finished() {
                break;
            }
            redraw(&format!("  {} {}", bold(ORANGE, frame), paint(GRAY, label)));
            std::thread::sleep(TICK);
        }
        redraw("");
        job.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

/// Draws a download until `done` answers, reading the progress from `bytes`.
pub fn progress<T>(total: u64, bytes: impl Fn() -> u64, mut done: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        let result = done();
        if fancy() {
            redraw(&if result.is_some() { String::new() } else { bar(bytes(), total, start.elapsed()) });
        }
        if let Some(result) = result {
            return result;
        }
        std::thread::sleep(TICK);
    }
}

fn bar(now: u64, total: u64, elapsed: Duration) -> String {
    const WIDTH: usize = 30;
    let part = if total == 0 { 0.0 } else { (now as f64 / total as f64).min(1.0) };
    let full = (part * WIDTH as f64) as usize;
    let fill: String = (0..full).map(|i| paint(FIRE[i * FIRE.len() / WIDTH], "█")).collect();
    let mb = |b: f64| b / 1e6;
    let speed = mb(now as f64) / elapsed.as_secs_f64().max(0.001);
    format!(
        "  {fill}{} {} {}",
        paint(238, &"░".repeat(WIDTH - full)),
        bold(TEXT, &format!("{:>3.0}%", part * 100.0)),
        paint(GRAY, &format!("{:.1} of {:.1} MB, {speed:.1} MB/s", mb(now as f64), mb(total as f64)))
    )
}

/// A cell: its text and its color.
pub type Cell = (String, u8);

pub fn table<const N: usize>(head: [&str; N], rows: &[[Cell; N]]) {
    let widths: [usize; N] =
        std::array::from_fn(|i| rows.iter().map(|r| r[i].0.chars().count()).chain([head[i].len()]).max().unwrap_or(0));
    let edge = |left: &str, middle: &str, right: &str| {
        let line = widths.map(|w| "─".repeat(w + 2)).join(middle);
        println!("  {}", paint(GRAY, &format!("{left}{line}{right}")));
    };
    let wall = paint(GRAY, "│");
    let row = |cells: [String; N]| println!("  {wall}{}{wall}", cells.join(&wall));
    // Padding goes inside the color: escape codes would count as width.
    let pad = |text: &str, i: usize| format!(" {text:<w$} ", w = widths[i]);
    edge("╭", "┬", "╮");
    row(std::array::from_fn(|i| bold(ORANGE, &pad(head[i], i))));
    edge("├", "┼", "┤");
    for cells in rows {
        row(std::array::from_fn(|i| paint(cells[i].1, &pad(&cells[i].0, i))));
    }
    edge("╰", "┴", "╯");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_never_overflows() {
        let second = Duration::from_secs(1);
        assert!(bar(0, 0, Duration::ZERO).contains("  0%"));
        assert!(bar(50, 100, second).contains(" 50%"));
        assert!(bar(200, 100, second).contains("100%"));
    }
}
