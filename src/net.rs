// SPDX-License-Identifier: GPL-2.0-only
// Copyright (c) 2026 KekkoTech Software
//
// net.rs: published versions and verified downloads. The network is the job of
// the system's curl, already there on macOS, Windows 10+ and Linux: proxies and
// certificates are the ones set on the computer.

use crate::catalog::{Kind, Product};
use crate::{Res, cache, parse, ui};
use semver::Version;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const API: &str = "https://api.github.com/repos/KekkoTech-Software";

fn curl() -> Command {
    let mut c = Command::new("curl");
    // No --retry: with it, the curl of some macOS versions exits with 0 on errors.
    c.args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "20"]);
    c.args(["-A", concat!("spark/", env!("CARGO_PKG_VERSION"))]);
    c.stdin(Stdio::null()).stderr(Stdio::piped());
    c
}

const DOWNLOAD_TRIES: usize = 3;

fn retryable(err: &str) -> bool {
    !["rate limit", "403", "404", "429"].iter().any(|s| err.contains(s))
}

fn get(url: &str) -> Res<String> {
    match request(url, "60") {
        Err(e) if retryable(&e) => {
            std::thread::sleep(Duration::from_secs(2));
            request(url, "60")
        }
        other => other,
    }
}

/// For what SPARK can do without: does not make anyone wait.
pub fn quick(url: &str) -> Res<String> {
    request(url, "5")
}

fn request(url: &str, seconds: &str) -> Res<String> {
    let mut c = curl();
    c.args(["--max-time", seconds]);
    // Optional, raises GitHub's rate limit. It goes through stdin, to stay out
    // of the process list.
    let token = std::env::var("GITHUB_TOKEN").ok().filter(|t| !t.is_empty() && url.starts_with(API));
    if token.is_some() {
        c.args(["-H", "@-"]).stdin(Stdio::piped());
    }
    let mut child = c.arg(url).stdout(Stdio::piped()).spawn().map_err(|e| format!("cannot run curl: {e}"))?;
    if let (Some(token), Some(mut stdin)) = (token, child.stdin.take()) {
        let _ = writeln!(stdin, "Authorization: Bearer {token}");
    }
    let r = child.wait_with_output().map_err(|e| e.to_string())?;
    if r.status.success() {
        return String::from_utf8(r.stdout).map_err(|e| e.to_string());
    }
    let e = String::from_utf8_lossy(&r.stderr);
    Err(if url.starts_with(API) && (e.contains("403") || e.contains("429")) {
        "GitHub's rate limit is over for this network, try again in an hour".into()
    } else {
        e.trim().to_string()
    })
}

pub fn versions(p: &Product) -> Res<Vec<Version>> {
    let text = cache::text(&p.id, || {
        let all: Vec<_> = published(p)?.iter().map(Version::to_string).collect();
        Ok(all.join("\n"))
    })?;
    Ok(text.lines().filter_map(parse).collect())
}

fn published(p: &Product) -> Res<Vec<Version>> {
    if p.kind == Kind::Crate {
        let n = &p.source;
        return Ok(from_crates(&get(&format!("https://index.crates.io/{}/{}/{n}", &n[..2], &n[2..4]))?));
    }
    // ponytail: the latest 100 releases only, add pages if a product goes beyond.
    from_github(&get(&format!("{API}/{}/releases?per_page=100", p.source))?)
}

fn from_crates(text: &str) -> Vec<Version> {
    text.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|v| v["yanked"] == false)
        .filter_map(|v| parse(v["vers"].as_str()?))
        .collect()
}

fn from_github(text: &str) -> Res<Vec<Version>> {
    let j: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let all = j.as_array().ok_or("unexpected answer from GitHub")?;
    Ok(all.iter().filter(|r| r["draft"] != true).filter_map(|r| parse(r["tag_name"].as_str()?)).collect())
}

fn release(p: &Product, v: &Version) -> Res<String> {
    get(&format!("{API}/{}/releases/tags/v{v}", p.source))
}

/// The names of the files of a release.
pub fn files(p: &Product, v: &Version) -> Res<Vec<String>> {
    let j: Value = serde_json::from_str(&release(p, v)?).map_err(|e| e.to_string())?;
    let all = j["assets"].as_array().ok_or("unexpected answer from GitHub")?;
    Ok(all.iter().filter_map(|a| a["name"].as_str().map(String::from)).collect())
}

#[derive(Debug, PartialEq)]
struct Asset {
    url: String,
    sha256: String,
    size: u64,
}

fn asset(release: &str, name: &str) -> Res<Asset> {
    let j: Value = serde_json::from_str(release).map_err(|e| e.to_string())?;
    let a = j["assets"]
        .as_array()
        .and_then(|all| all.iter().find(|a| a["name"] == name))
        .ok_or_else(|| format!("this version has no package for your system ({name})"))?;
    let sha256 = a["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .ok_or_else(|| format!("GitHub gives no checksum for {name}: refusing to install it"))?;
    Ok(Asset {
        url: a["browser_download_url"].as_str().ok_or("missing address")?.into(),
        sha256: sha256.into(),
        size: a["size"].as_u64().unwrap_or(0),
    })
}

fn sha256(file: &Path) -> Res<String> {
    let mut f = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 1 << 16];
    loop {
        match f.read(&mut buf).map_err(|e| e.to_string())? {
            0 => break,
            n => hash.update(&buf[..n]),
        }
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Downloads a file of the release into `dir` and verifies its checksum.
pub fn download(p: &Product, v: &Version, name: &str, dir: &Path) -> Res<PathBuf> {
    let text = ui::spin("Looking for the package", || release(p, v))?;
    let a = asset(&text, name)?;
    ui::step(name);
    let path = dir.join(name);
    for attempt in 1..=DOWNLOAD_TRIES {
        if attempt > 1 {
            ui::step(&format!("Retrying download ({attempt}/{DOWNLOAD_TRIES})"));
        }
        let mut child = curl()
            .args(["--speed-limit", "1024", "--speed-time", "60"])
            .arg("-o")
            .arg(&path)
            .arg(&a.url)
            .spawn()
            .map_err(|e| format!("cannot run curl: {e}"))?;
        let wait_err = ui::progress(
            a.size,
            || std::fs::metadata(&path).map_or(0, |m| m.len()),
            || child.try_wait().map_err(|e| e.to_string()).transpose(),
        );
        let result: Result<(), (String, bool)> = match wait_err {
            Err(e) => Err((e, true)),
            Ok(_) => {
                let r = child.wait_with_output().map_err(|e| e.to_string())?;
                if !r.status.success() {
                    let msg = format!("download failed: {}", String::from_utf8_lossy(&r.stderr).trim());
                    let can_retry = retryable(&msg);
                    Err((msg, can_retry))
                } else if ui::spin("Verifying the checksum", || sha256(&path))? != a.sha256 {
                    Err((format!("{name} arrived damaged (wrong checksum): refusing to install it"), true))
                } else {
                    ui::ok(&format!("Downloaded and verified, {:.1} MB", a.size as f64 / 1e6));
                    return Ok(path);
                }
            }
        };
        if let Err((msg, can_retry)) = result {
            let _ = std::fs::remove_file(&path);
            if attempt < DOWNLOAD_TRIES && can_retry {
                ui::step(&msg);
                std::thread::sleep(Duration::from_secs(3 * attempt as u64));
                continue;
            }
            return Err(msg);
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_versions() {
        let g = r#"[{"tag_name":"v1.2.0","draft":false},{"tag_name":"notes","draft":false},{"tag_name":"v9.0.0","draft":true}]"#;
        assert_eq!(from_github(g).unwrap(), [Version::new(1, 2, 0)]);
        assert!(from_github(r#"{"message":"x"}"#).is_err());
        let c = "{\"vers\":\"0.1.0\",\"yanked\":false}\n{\"vers\":\"0.2.0\",\"yanked\":true}\n";
        assert_eq!(from_crates(c), [Version::new(0, 1, 0)]);
    }

    #[test]
    fn no_checksum_no_install() {
        let r = r#"{"assets":[{"name":"a","browser_download_url":"https://x/a","digest":"sha256:ab","size":3},{"name":"b","browser_download_url":"https://x/b","digest":null}]}"#;
        assert_eq!(asset(r, "a").unwrap(), Asset { url: "https://x/a".into(), sha256: "ab".into(), size: 3 });
        assert!(asset(r, "b").is_err());
        assert!(asset(r, "c").is_err());
    }

    #[test]
    fn checksum() {
        let f = std::env::temp_dir().join(format!("spark-test-{}", std::process::id()));
        std::fs::write(&f, "abc").unwrap();
        let sum = sha256(&f).unwrap();
        std::fs::remove_file(&f).unwrap();
        assert_eq!(sum, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn retryable_errors() {
        assert!(retryable("download failed: curl: (56) Recv failure: Connection reset by peer"));
        assert!(!retryable("GitHub's rate limit is over for this network, try again in an hour"));
        assert!(!retryable("curl: (22) The requested URL returned error: 403"));
        assert!(!retryable("curl: (22) The requested URL returned error: 404"));
        assert!(!retryable("curl: (22) The requested URL returned error: 429"));
    }
}
