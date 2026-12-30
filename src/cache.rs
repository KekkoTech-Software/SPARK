// SPDX-License-Identifier: GPL-2.0-only
// Copyright (c) 2026 KekkoTech Software
//
// cache.rs: remembers the published versions for a few minutes, because GitHub
// counts the requests. Checksums never come from here.

use crate::{Res, system};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const LIFE: Duration = Duration::from_secs(5 * 60);

static REFRESH: AtomicBool = AtomicBool::new(false);

/// From now on asks the network, and remembers the new answers.
pub fn refresh() {
    REFRESH.store(true, Ordering::Relaxed);
}

pub fn dir() -> PathBuf {
    match std::env::var_os("LOCALAPPDATA") {
        Some(local) if cfg!(windows) => PathBuf::from(local).join("SPARK-cache"),
        _ if cfg!(target_os = "macos") => system::home().join("Library/Caches/kts-spark"),
        _ => system::home().join(".cache/kts-spark"),
    }
}

/// The remembered text for `key`, or the one `fetch` gives.
pub fn text(key: &str, fetch: impl FnOnce() -> Res<String>) -> Res<String> {
    text_in(&dir(), key, REFRESH.load(Ordering::Relaxed), fetch)
}

fn text_in(dir: &Path, key: &str, refresh: bool, fetch: impl FnOnce() -> Res<String>) -> Res<String> {
    let file = dir.join(key);
    if !refresh && is_recent(&file) && let Ok(text) = fs::read_to_string(&file) {
        return Ok(text);
    }
    let text = fetch()?;
    // Without a cache SPARK works all the same: errors do not matter. The rename
    // keeps another SPARK from reading half a file.
    let new = dir.join(format!("{key}.{}", std::process::id()));
    let _ = fs::create_dir_all(dir).and_then(|()| fs::write(&new, &text)).and_then(|()| fs::rename(&new, &file));
    Ok(text)
}

fn is_recent(file: &Path) -> bool {
    // A date in the future is an error too: the clock changed.
    let age = fs::metadata(file).and_then(|m| m.modified()).map(|t| t.elapsed());
    matches!(age, Ok(Ok(age)) if age < LIFE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn remembers_for_a_while() {
        let dir = std::env::temp_dir().join(format!("spark-cache-test-{}", std::process::id()));
        let ask = |refresh, answer: &str| text_in(&dir, "k", refresh, || Ok(answer.into())).unwrap();
        assert_eq!(ask(false, "1"), "1");
        assert_eq!(ask(false, "2"), "1");
        assert_eq!(ask(true, "3"), "3");
        assert_eq!(ask(false, "4"), "3");
        let set = |time| fs::File::options().write(true).open(dir.join("k")).unwrap().set_modified(time).unwrap();
        set(SystemTime::now() - LIFE);
        assert_eq!(ask(false, "5"), "5");
        set(SystemTime::now() + LIFE);
        assert_eq!(ask(false, "6"), "6");
        // An error is not remembered.
        assert!(text_in(&dir, "other", false, || Err("x".into())).is_err());
        assert!(!dir.join("other").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
