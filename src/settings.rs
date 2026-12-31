// SPDX-License-Identifier: GPL-2.0-only
// Copyright (c) 2026 KekkoTech Software
//
// settings.rs: which products update by themselves, and the login item that
// starts SPARK in the background. The login item is its own setting: it is on
// when it exists.

use crate::system::{self, home, io, output};
use crate::{Res, cache};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The products that update by themselves, and whether to test versions too.
pub type Auto = BTreeMap<String, bool>;

/// How often SPARK checks for updates in the background (30 minutes).
pub const INTERVAL: Duration = Duration::from_secs(30 * 60);
const LOG_LIMIT: u64 = 64 * 1024;
const LAUNCHD_LABEL: &str = "tech.kekko.spark";
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

fn config() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()).map_or_else(|| home().join(".config"), PathBuf::from)
}

fn dir() -> PathBuf {
    match std::env::var_os("LOCALAPPDATA") {
        Some(local) if cfg!(windows) => PathBuf::from(local).join("SPARK-settings"),
        _ if cfg!(target_os = "macos") => home().join("Library/Application Support/kts-spark"),
        _ => config().join("kts-spark"),
    }
}

/// What the last runs in the background did.
pub fn log() -> PathBuf {
    cache::dir().join("autorun.log")
}

fn pid_file() -> PathBuf {
    cache::dir().join("autorun.pid")
}

fn lock_file() -> PathBuf {
    cache::dir().join("autorun.lock")
}

fn open_log() -> Res<File> {
    let log = log();
    io("log", fs::create_dir_all(log.parent().unwrap_or(Path::new("."))))?;
    if fs::metadata(&log).is_ok_and(|m| m.len() > LOG_LIMIT) {
        let _ = fs::remove_file(&log);
    }
    io("log", OpenOptions::new().create(true).append(true).open(&log))
}

/// Current UTC time as `YYYY-MM-DD HH:MM:SS UTC`.
pub fn timestamp() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    format_utc(secs)
}

fn format_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let tod = secs % 86_400;
    let hour = tod / 3_600;
    let min = (tod % 3_600) / 60;
    let sec = tod % 60;
    // Howard Hinnant's civil-from-days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{min:02}:{sec:02} UTC")
}

/// One product for each line: `blueprint`, or `blueprint beta`.
fn read(text: &str) -> Auto {
    let line = |l: &str| {
        let mut words = l.split_whitespace();
        Some((words.next()?.to_string(), words.next() == Some("beta")))
    };
    text.lines().filter_map(line).collect()
}

fn write(auto: &Auto) -> String {
    auto.iter().map(|(id, beta)| format!("{id}{}\n", if *beta { " beta" } else { "" })).collect()
}

pub fn auto() -> Res<Auto> {
    let file = dir().join("autoupdate");
    if file.exists() { io("settings", fs::read_to_string(file)).map(|t| read(&t)) } else { Ok(Auto::new()) }
}

/// `None` turns the automatic update off, `Some(beta)` turns it on.
pub fn set_auto(id: &str, beta: Option<bool>) -> Res<()> {
    let mut all = auto()?;
    let before = all.clone();
    match beta {
        Some(beta) => all.insert(id.into(), beta),
        None => all.remove(id),
    };
    if all == before {
        return Ok(());
    }
    io("settings", fs::create_dir_all(dir()))?;
    io("settings", fs::write(dir().join("autoupdate"), write(&all)))
}

/// The login item of macOS and Linux. On Windows it is in the registry.
fn login_file() -> PathBuf {
    if cfg!(target_os = "macos") {
        home().join("Library/LaunchAgents/tech.kekko.spark.plist")
    } else {
        config().join("autostart/kts-spark.desktop")
    }
}

fn login_text(me: &str) -> String {
    if cfg!(target_os = "macos") {
        let me = me.replace('&', "&amp;").replace('<', "&lt;");
        let interval = INTERVAL.as_secs();
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key><string>{LAUNCHD_LABEL}</string>
    <key>ProgramArguments</key><array><string>{me}</string><string>autorun</string></array>
    <key>RunAtLoad</key><true/>
    <key>StartInterval</key><integer>{interval}</integer>
    <key>ProcessType</key><string>Background</string>
</dict>
</plist>
"#
        )
    } else {
        let me = me.replace('%', "%%");
        format!("[Desktop Entry]\nType=Application\nName=SPARK\nExec=\"{me}\" autorun\nTerminal=false\nNoDisplay=true\n")
    }
}

fn exe_path() -> Res<PathBuf> {
    let me = io("executable", std::env::current_exe())?;
    if cfg!(windows) { Ok(me) } else { io("executable", fs::canonicalize(me)) }
}

fn launchd_domain() -> Option<String> {
    let uid = output("id", &["-u"])?;
    let uid = uid.trim();
    (!uid.is_empty()).then(|| format!("gui/{uid}"))
}

fn launchd_unload() {
    if !cfg!(target_os = "macos") {
        return;
    }
    if let Some(domain) = launchd_domain() {
        let target = format!("{domain}/{LAUNCHD_LABEL}");
        if output("launchctl", &["print", &target]).is_some() {
            let _ = output("launchctl", &["bootout", &target]);
        }
    }
}

fn launchd_reload(file: &Path) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let Some(domain) = launchd_domain() else {
        return;
    };
    let target = format!("{domain}/{LAUNCHD_LABEL}");
    if output("launchctl", &["print", &target]).is_some() {
        let _ = output("launchctl", &["bootout", &target]);
        std::thread::sleep(Duration::from_millis(200));
    }
    let path = file.to_string_lossy();
    if output("launchctl", &["bootstrap", &domain, &path]).is_none() {
        std::thread::sleep(Duration::from_millis(500));
        let _ = output("launchctl", &["bootstrap", &domain, &path]);
    }
}

fn process_alive(pid: u32) -> bool {
    if cfg!(windows) {
        let filter = format!("PID eq {pid}");
        output("tasklist", &["/NH", "/FO", "CSV", "/FI", &filter])
            .is_some_and(|t| t.to_ascii_lowercase().contains("spark.exe"))
    } else {
        output("ps", &["-p", &pid.to_string(), "-o", "comm="])
            .is_some_and(|t| t.to_ascii_lowercase().contains("spark"))
    }
}

fn kill_process(pid: u32) {
    if cfg!(windows) {
        let _ = output("taskkill", &["/PID", &pid.to_string(), "/F"]);
    } else {
        let _ = output("kill", &[&pid.to_string()]);
    }
    for _ in 0..30 {
        if !process_alive(pid) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn read_live_pid(path: &Path) -> Option<u32> {
    let pid: u32 = fs::read_to_string(path).ok()?.trim().parse().ok()?;
    (pid != std::process::id() && process_alive(pid)).then_some(pid)
}

/// Removes the lock or PID file when dropped.
pub struct RunLock(PathBuf);

impl Drop for RunLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub fn try_lock() -> Option<RunLock> {
    try_lock_with(&lock_file(), process_alive)
}

fn try_lock_with(path: &Path, alive: impl Fn(u32) -> bool) -> Option<RunLock> {
    let _ = fs::create_dir_all(path.parent().unwrap_or(Path::new(".")));
    for _ in 0..2 {
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(mut f) => {
                let _ = f.write_all(std::process::id().to_string().as_bytes());
                return Some(RunLock(path.to_path_buf()));
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                let existing = fs::read_to_string(path).ok().and_then(|s| s.trim().parse::<u32>().ok());
                if let Some(pid) = existing
                    && pid != std::process::id()
                    && alive(pid)
                {
                    return None;
                }
                let _ = fs::remove_file(path);
            }
            Err(_) => return None,
        }
    }
    None
}

pub fn autorun() -> bool {
    if cfg!(windows) { output("reg", &["query", RUN_KEY, "/v", "SPARK"]).is_some() } else { login_file().exists() }
}

pub fn set_autorun(on: bool) -> Res<()> {
    if on {
        let me = exe_path()?;
        let me = me.to_string_lossy();
        if cfg!(windows) {
            let command = format!("\"{me}\" autorun");
            output("reg", &["add", RUN_KEY, "/v", "SPARK", "/t", "REG_SZ", "/d", &command, "/f"])
                .ok_or("cannot write the Windows registry")?;
            let _ = start_background();
            return Ok(());
        }
        let file = login_file();
        io("login item", fs::create_dir_all(file.parent().unwrap()))?;
        io("login item", fs::write(&file, login_text(&me)))?;
        if cfg!(target_os = "macos") {
            launchd_reload(&file);
        } else {
            let _ = start_background();
        }
        return Ok(());
    }
    stop_background();
    if !autorun() {
        return Ok(());
    }
    if cfg!(windows) {
        return output("reg", &["delete", RUN_KEY, "/v", "SPARK", "/f"])
            .map(drop)
            .ok_or("cannot write the Windows registry".into());
    }
    io("login item", fs::remove_file(login_file()))
}

/// Upgrades an existing login item to the 30-minute format without touching
/// entries pointing to another SPARK executable (such as a dev build).
pub fn sync_autorun() {
    if !autorun() || std::env::var_os(system::BACKGROUND).is_some() {
        return;
    }
    let Ok(me) = exe_path() else {
        return;
    };
    let me = me.to_string_lossy();
    if cfg!(target_os = "macos") {
        let file = login_file();
        let Ok(existing) = fs::read_to_string(&file) else {
            return;
        };
        let escaped = me.replace('&', "&amp;").replace('<', "&lt;");
        let wanted = login_text(&me);
        if existing.contains(&format!("<string>{escaped}</string>")) && existing != wanted {
            if fs::write(&file, wanted).is_ok() {
                launchd_reload(&file);
            }
        }
    } else if !cfg!(windows) {
        let file = login_file();
        let Ok(existing) = fs::read_to_string(&file) else {
            return;
        };
        let escaped = me.replace('%', "%%");
        if existing.contains(&format!("\"{escaped}\"")) {
            let wanted = login_text(&me);
            if existing != wanted {
                let _ = fs::write(&file, wanted);
            }
            if read_live_pid(&pid_file()).is_none() {
                let _ = start_background();
            }
        }
    }
}

fn run_once(exe: &Path) -> Res<()> {
    let out = open_log()?;
    let mut c = Command::new(exe);
    c.args(["autorun", "now"]).env(system::BACKGROUND, "1").stdin(Stdio::null());
    c.stderr(io("log", out.try_clone())?).stdout(out);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
    }
    system::run(&mut c)
}

fn spawn_loop(exe: &Path, wait_first: bool) -> Res<()> {
    let mut c = Command::new(exe);
    c.args(["autorun", "loop"]).env(system::BACKGROUND, "1");
    if wait_first {
        c.env("SPARK_LOOP_WAIT", "1");
    }
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    io("cannot start SPARK", c.spawn()).map(drop)
}

fn version_changed(exe: &Path) -> bool {
    output(exe, &["--version"]).is_some_and(|out| out.trim() != format!("spark {}", env!("CARGO_PKG_VERSION")))
}

/// Sleeps up to `INTERVAL` in 60-second wall-clock steps so sleep/wake and
/// uninstall/disable take effect promptly. Returns `false` if stopped early.
fn sleep_interval(exe: &Path) -> bool {
    let started = SystemTime::now();
    loop {
        std::thread::sleep(Duration::from_secs(60));
        if !exe.exists() || !autorun() {
            return false;
        }
        match started.elapsed() {
            Ok(elapsed) if elapsed < INTERVAL => {}
            _ => return true,
        }
    }
}

/// Starts SPARK in the background. On macOS, launchd handles the 30-minute
/// interval; on Linux and Windows, this launches the detached loop.
pub fn start_background() -> Res<()> {
    let exe = exe_path()?;
    if cfg!(target_os = "macos") {
        // Waits: launchd kills what a login item leaves behind.
        return run_once(&exe);
    }
    if read_live_pid(&pid_file()).is_some() {
        return Ok(());
    }
    spawn_loop(&exe, false)
}

/// Keeps SPARK checking for updates every 30 minutes on Linux and Windows.
pub fn run_loop() -> Res<()> {
    let exe = exe_path()?;
    let Some(guard) = try_lock_with(&pid_file(), process_alive) else {
        return Ok(());
    };
    if std::env::var_os("SPARK_LOOP_WAIT").is_some() && !sleep_interval(&exe) {
        return Ok(());
    }
    loop {
        let _ = run_once(&exe);
        if !exe.exists() || !autorun() {
            break;
        }
        if version_changed(&exe) {
            drop(guard);
            let _ = spawn_loop(&exe, true);
            break;
        }
        if !sleep_interval(&exe) {
            break;
        }
    }
    Ok(())
}

pub fn stop_background() {
    launchd_unload();
    if let Some(pid) = read_live_pid(&pid_file()) {
        kill_process(pid);
    }
    if let Some(pid) = read_live_pid(&lock_file()) {
        kill_process(pid);
    }
    let _ = fs::remove_file(pid_file());
    let _ = fs::remove_file(lock_file());
}

/// For who uninstalls SPARK.
pub fn forget() -> Res<()> {
    set_autorun(false)?;
    let _ = fs::remove_dir_all(dir());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_round_trip() {
        let all = Auto::from([("arianna".into(), false), ("blueprint".into(), true)]);
        assert_eq!(write(&all), "arianna\nblueprint beta\n");
        assert_eq!(read(&write(&all)), all);
        assert_eq!(read("\n  \narianna \r\n"), Auto::from([("arianna".into(), false)]));
    }

    #[test]
    fn login_item_starts_this_program() {
        let text = login_text("/a b/spark");
        assert!(text.contains("/a b/spark"));
        assert!(text.contains("autorun"));
        if cfg!(target_os = "macos") {
            assert!(text.contains("<key>StartInterval</key><integer>1800</integer>"));
        }
    }

    #[test]
    fn formats_utc_timestamps() {
        assert_eq!(format_utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_utc(1_735_689_600), "2025-01-01 00:00:00 UTC");
    }

    #[test]
    fn lock_prevents_concurrent_runs() {
        let path = std::env::temp_dir().join(format!("spark-lock-test-{}", std::process::id()));
        let _ = fs::remove_file(&path);
        let first = try_lock_with(&path, |_| true).expect("first lock");
        assert!(path.exists());
        // Simulate another live process holding the lock.
        fs::write(&path, "9999999").unwrap();
        assert!(try_lock_with(&path, |_| true).is_none());
        // A dead PID is treated as stale and replaced.
        let recovered = try_lock_with(&path, |_| false).expect("stale lock recovered");
        drop(recovered);
        assert!(!path.exists());
        drop(first);
    }
}
