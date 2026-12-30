// SPDX-License-Identifier: GPL-2.0-only
// Copyright (c) 2026 KekkoTech Software
//
// settings.rs: which products update by themselves, and the login item that
// starts SPARK in the background. The login item is its own setting: it is on
// when it exists.

use crate::system::{self, home, io, output};
use crate::{Res, cache};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The products that update by themselves, and whether to test versions too.
pub type Auto = BTreeMap<String, bool>;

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

/// What the last run in the background did.
pub fn log() -> PathBuf {
    cache::dir().join("autorun.log")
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
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key><string>tech.kekko.spark</string>
    <key>ProgramArguments</key><array><string>{me}</string><string>autorun</string></array>
    <key>RunAtLoad</key><true/>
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

pub fn autorun() -> bool {
    if cfg!(windows) { output("reg", &["query", RUN_KEY, "/v", "SPARK"]).is_some() } else { login_file().exists() }
}

pub fn set_autorun(on: bool) -> Res<()> {
    if on {
        let me = io("executable", std::env::current_exe())?;
        let me = me.to_string_lossy();
        if cfg!(windows) {
            let command = format!("\"{me}\" autorun");
            return output("reg", &["add", RUN_KEY, "/v", "SPARK", "/t", "REG_SZ", "/d", &command, "/f"])
                .map(drop)
                .ok_or("cannot write the Windows registry".into());
        }
        let file = login_file();
        io("login item", fs::create_dir_all(file.parent().unwrap()))?;
        return io("login item", fs::write(file, login_text(&me)));
    }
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

/// Starts SPARK again with no window, writing to the log.
pub fn start_background() -> Res<()> {
    let log = log();
    io("log", fs::create_dir_all(log.parent().unwrap_or(Path::new("."))))?;
    let out = io("log", File::create(&log))?;
    let mut c = Command::new(io("executable", std::env::current_exe())?);
    c.args(["autorun", "now"]).env(system::BACKGROUND, "1").stdin(Stdio::null());
    c.stderr(io("log", out.try_clone())?).stdout(out);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
        // Not waiting closes at once the console Windows opened for this one.
        io("cannot start SPARK", c.spawn()).map(drop)
    }
    // Waits: launchd kills what a login item leaves behind.
    #[cfg(not(windows))]
    system::run(&mut c)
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
        assert!(login_text("/a b/spark").contains("/a b/spark"));
        assert!(login_text("/a b/spark").contains("autorun"));
    }
}
