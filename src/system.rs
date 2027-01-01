// SPDX-License-Identifier: GPL-2.0-only
// Copyright (c) 2026 KekkoTech Software
//
// system.rs: what is installed and how to install it, system by system.
// Every branch compiles everywhere (`cfg!`, not `#[cfg]`), so a mistake in the
// Windows one shows up on a Mac too.

use crate::catalog::{Kind, Product};
use crate::{Res, cache, net, parse, settings, ui};
use semver::Version;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const ARM: bool = cfg!(target_arch = "aarch64");
const VERSION_FILE: &str = ".spark-version";
/// Set when nobody is there to type a password.
pub const BACKGROUND: &str = "SPARK_BACKGROUND";

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default())
}

/// The output of a command, if it succeeded.
pub fn output(program: impl AsRef<OsStr>, args: &[&str]) -> Option<String> {
    let r = Command::new(program).args(args).output().ok()?;
    r.status.success().then(|| String::from_utf8_lossy(&r.stdout).into_owned())
}

/// Runs a command that can talk to the user.
pub fn run(c: &mut Command) -> Res<()> {
    let name = c.get_program().to_string_lossy().into_owned();
    match c.status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("{name} failed ({s})")),
        Err(e) => Err(format!("cannot run {name}: {e}")),
    }
}

pub fn io<T>(what: &str, r: std::io::Result<T>) -> Res<T> {
    r.map_err(|e| format!("{what}: {e}"))
}

/// A temporary folder only we can read, deleted at the end.
struct Temp(PathBuf);

impl Temp {
    fn new() -> Res<Self> {
        let dir = std::env::temp_dir().join(format!("spark-{}", std::process::id()));
        #[cfg_attr(windows, allow(unused_mut))]
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        // Fails if it exists: nobody can prepare it for us.
        io("temporary folder", builder.create(&dir))?;
        Ok(Self(dir))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn package(p: &Product) -> String {
    format!("kts-{}", p.id)
}

fn cargo() -> PathBuf {
    let c = home().join(".cargo/bin").join(if cfg!(windows) { "cargo.exe" } else { "cargo" });
    if c.exists() { c } else { "cargo".into() }
}

fn uses_deb() -> bool {
    Path::new("/usr/bin/dpkg").exists() && Path::new("/usr/bin/apt-get").exists()
}

fn mac_app(p: &Product) -> PathBuf {
    let name = format!("{}.app", p.name);
    let mine = home().join("Applications").join(&name);
    let shared = Path::new("/Applications").join(&name);
    let writable = || output("test", &["-w", "/Applications"]).is_some();
    if shared.exists() || (!mine.exists() && writable()) { shared } else { mine }
}

/// Where applications go on the Linux systems without .deb packages.
fn linux_dir(p: &Product) -> PathBuf {
    home().join(".local/share/spark").join(&p.id)
}

pub fn installed(p: &Product) -> Res<Option<Version>> {
    let text = match p.kind {
        Kind::Spark => Some(env!("CARGO_PKG_VERSION").to_string()),
        Kind::Crate => output(cargo(), &["install", "--list"]).and_then(|t| from_cargo(&t, &p.source)),
        Kind::App if cfg!(target_os = "macos") => {
            let info = mac_app(p).join("Contents/Info.plist");
            output("plutil", &["-extract", "CFBundleShortVersionString", "raw", &info.to_string_lossy()])
        }
        Kind::App if cfg!(windows) => output("powershell", &["-NoProfile", "-Command", REGISTRY])
            .ok_or("cannot read the Windows registry")
            .map(|t| from_registry(&t, &p.name).map(|(version, _)| version))?,
        // The "-" of a version is "~" in a .deb package.
        Kind::App => output("dpkg-query", &["-W", "-f=${db:Status-Status} ${Version}", &package(p)])
            .and_then(|t| t.strip_prefix("installed ").map(|v| v.replace('~', "-")))
            .or_else(|| fs::read_to_string(linux_dir(p).join(VERSION_FILE)).ok()),
    };
    match text {
        None => Ok(None),
        Some(t) => parse(&t).map(Some).ok_or_else(|| format!("unreadable installed version ({})", t.trim())),
    }
}

fn from_cargo(text: &str, name: &str) -> Option<String> {
    let rest = text.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(" v"))?;
    Some(rest.split([' ', ':']).next()?.to_string())
}

const REGISTRY: &str = r"$ErrorActionPreference='SilentlyContinue'
Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*,HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*,HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\* | Where-Object { $_.DisplayName } | ForEach-Object { $_.DisplayName + '|' + $_.DisplayVersion + '|' + $_.QuietUninstallString }
exit 0";

/// Version and uninstall command of an application. electron-builder writes
/// "Blueprint 2026.2.1" as the name, and the version apart.
fn from_registry(text: &str, name: &str) -> Option<(String, String)> {
    text.lines().find_map(|line| {
        let mut fields = line.trim().splitn(3, '|');
        let (n, v, command) = (fields.next()?, fields.next()?, fields.next()?);
        (n == name || n.strip_prefix(name)? == format!(" {v}")).then(|| (v.to_string(), command.to_string()))
    })
}

/// `"C:\\a b\\x.exe" /S` becomes the program and its arguments.
fn split_command(command: &str) -> Option<(&str, Vec<&str>)> {
    let (program, args) = command.strip_prefix('"')?.split_once('"')?;
    Some((program, args.split_whitespace().collect()))
}

/// An open application is left alone: there could be a match going on.
fn is_open(p: &Product) -> bool {
    if cfg!(windows) {
        let filter = format!("IMAGENAME eq {}.exe", p.name);
        return output("tasklist", &["/NH", "/FO", "CSV", "/FI", &filter]).is_some_and(|t| t.contains(".exe"));
    }
    let dirs = if cfg!(target_os = "macos") {
        vec![format!("{}/Contents/MacOS/", mac_app(p).display())]
    } else {
        vec![format!("/opt/{}/", p.name), format!("{}/", linux_dir(p).display())]
    };
    dirs.iter().any(|d| output("pgrep", &["-f", &format!("^{d}")]).is_some())
}

/// Every system and its package. These names are the convention a new product
/// follows, and the only place where they are written.
pub fn packages(p: &Product, v: &Version) -> Vec<(&'static str, String)> {
    let k = package(p);
    match p.kind {
        Kind::Crate => vec![],
        Kind::Spark => ["macos-arm64", "macos-x64", "windows-x64", "linux-arm64", "linux-x64"]
            .map(|s| (s, format!("spark-{s}{}", if s.starts_with("windows") { ".exe" } else { "" })))
            .into(),
        Kind::App => vec![
            ("macos", format!("{}-{v}-mac.zip", p.name.replace(' ', "-"))),
            ("windows", format!("KTS.{}.Setup.exe", p.name.replace(' ', "."))),
            ("deb-arm64", format!("{k}_{v}_arm64.deb")),
            ("deb-x64", format!("{k}_{v}_amd64.deb")),
            ("tar-arm64", format!("{k}-{v}-arm64.tar.gz")),
            ("tar-x64", format!("{k}-{v}.tar.gz")),
        ],
    }
}

/// The package for this system and this processor.
fn my_package(p: &Product, v: &Version) -> String {
    let arch = if ARM { "arm64" } else { "x64" };
    let system = match (p.kind, std::env::consts::OS) {
        (Kind::App, os @ ("macos" | "windows")) => os.to_string(),
        (Kind::App, _) => format!("{}-{arch}", if uses_deb() { "deb" } else { "tar" }),
        (_, os) => format!("{os}-{arch}"),
    };
    let found = packages(p, v).into_iter().find(|(s, _)| *s == system);
    found.map_or(system, |(_, file)| file)
}

fn is_root() -> bool {
    output("id", &["-u"]).is_some_and(|u| u.trim() == "0")
}

/// Whether installing this product asks for the administrator password.
pub fn takes_password(p: &Product) -> bool {
    let deb = cfg!(target_os = "linux") && p.kind == Kind::App && uses_deb();
    deb && !is_root() && output("sudo", &["-n", "true"]).is_none()
}

fn apt() -> Command {
    if is_root() {
        return Command::new("apt-get");
    }
    ui::step("Packages take your administrator password");
    let mut c = Command::new("sudo");
    c.arg("apt-get");
    c
}

fn close_it(p: &Product) -> Res<()> {
    if is_open(p) { Err(format!("{} is open: close it and try again", p.name)) } else { Ok(()) }
}

pub fn install(p: &Product, v: &Version) -> Res<()> {
    match p.kind {
        Kind::Crate => {
            let c = cargo();
            if output(&c, &["--version"]).is_none() {
                return Err(format!("{} is built with Rust, missing here: get it from https://rustup.rs", p.name));
            }
            ui::step("Building with cargo");
            run(Command::new(c).args(["install", "--locked", "--force", &p.source, "--version", &v.to_string()]))
        }
        Kind::Spark => {
            let temp = Temp::new()?;
            replace_self(&net::download(p, v, &my_package(p, v), &temp.0)?)
        }
        Kind::App => install_app(p, v),
    }
}

fn install_app(p: &Product, v: &Version) -> Res<()> {
    close_it(p)?;
    // Before the download, or it would start again at every login.
    if std::env::var_os(BACKGROUND).is_some() && takes_password(p) {
        return Err(format!("{} {v} takes your administrator password: spark update {}", p.name, p.id));
    }
    let temp = Temp::new()?;
    let file = net::download(p, v, &my_package(p, v), &temp.0)?;
    // A download takes time: it could have been opened in the meantime.
    close_it(p)?;
    if cfg!(target_os = "linux") && uses_deb() {
        return run(apt().args(["install", "-y", "--allow-downgrades"]).arg(&file));
    }
    ui::spin("Installing", || {
        if cfg!(target_os = "macos") {
            let app = mac_app(p);
            let staging = beside(&app, "new")?;
            run(Command::new("ditto").arg("-xk").arg(&file).arg(&staging))?;
            swap(&staging.join(app.file_name().unwrap()), &app)?;
            let _ = fs::remove_dir_all(staging);
            Ok(())
        } else if cfg!(windows) {
            run(Command::new(&file).arg("/S"))
        } else {
            install_tar(p, v, &file)
        }
    })
}

fn menu_entry(p: &Product) -> PathBuf {
    home().join(".local/share/applications").join(format!("{}.desktop", package(p)))
}

/// Removes a product. What the user made with it stays where it is.
pub fn uninstall(p: &Product) -> Res<()> {
    match p.kind {
        Kind::Spark => return uninstall_self(),
        Kind::Crate => return run(Command::new(cargo()).args(["uninstall", &p.source])),
        Kind::App => close_it(p)?,
    }
    if cfg!(target_os = "macos") {
        return ui::spin("Removing", || remove(&mac_app(p)));
    }
    if cfg!(windows) {
        let registry = output("powershell", &["-NoProfile", "-Command", REGISTRY]).unwrap_or_default();
        let command = from_registry(&registry, &p.name).map(|(_, command)| command).unwrap_or_default();
        let (program, args) = split_command(&command).ok_or("Windows does not know how to remove it")?;
        return ui::spin("Removing", || {
            run(Command::new(program).args(args))?;
            // The uninstaller goes on by itself after answering.
            for _ in 0..60 {
                if installed(p)?.is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
            Ok(())
        });
    }
    let dir = linux_dir(p);
    if !dir.exists() {
        return run(apt().args(["remove", "-y", &package(p)]));
    }
    remove(&dir)?;
    let entry = menu_entry(p);
    if entry.exists() { io("menu", fs::remove_file(entry)) } else { Ok(()) }
}

/// First out of the way, then deleted: it never stays there by half.
fn remove(dir: &Path) -> Res<()> {
    let old = beside(dir, "old")?;
    io("cannot remove it", fs::rename(dir, &old))?;
    io("cannot delete all of it", fs::remove_dir_all(old))
}

fn install_tar(p: &Product, v: &Version, file: &Path) -> Res<()> {
    let dir = linux_dir(p);
    let k = package(p);
    let staging = beside(&dir, "new")?;
    io("folder", fs::create_dir_all(&staging))?;
    run(Command::new("tar").arg("-xzf").arg(file).arg("-C").arg(&staging).arg("--strip-components=1"))?;
    io("version", fs::write(staging.join(VERSION_FILE), v.to_string()))?;
    swap(&staging, &dir)?;
    // Menu entry, with the scheme that leads back to the app after the login.
    let entry_file = menu_entry(p);
    let menu = entry_file.parent().unwrap();
    io("menu", fs::create_dir_all(menu))?;
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec=\"{}\" %U\nTerminal=false\nMimeType=x-scheme-handler/kts-{};\n",
        p.name,
        dir.join(&k).display(),
        p.id.replace('-', "")
    );
    io("menu", fs::write(&entry_file, entry))?;
    let _ = output("update-desktop-database", &[&menu.to_string_lossy()]);
    Ok(())
}

/// A hidden path beside `dir`, so that swapping them is a plain rename.
fn beside(dir: &Path, what: &str) -> Res<PathBuf> {
    let name = format!(".{}.{what}", dir.file_name().unwrap().to_string_lossy());
    let path = dir.with_file_name(name);
    if path.exists() {
        io("leftovers of an interrupted installation", fs::remove_dir_all(&path))?;
    }
    io("folder", fs::create_dir_all(path.parent().unwrap()))?;
    Ok(path)
}

/// Puts `new` in the place of `dir`. If it fails, the old one comes back.
fn swap(new: &Path, dir: &Path) -> Res<()> {
    if !new.exists() {
        return Err("the package does not contain the application".into());
    }
    if !dir.exists() {
        return io("installation", fs::rename(new, dir));
    }
    let old = beside(dir, "old")?;
    io("cannot move the installed version", fs::rename(dir, &old))?;
    if let Err(e) = fs::rename(new, dir) {
        io("cannot restore the installed version", fs::rename(&old, dir))?;
        return Err(format!("installation: {e}"));
    }
    let _ = fs::remove_dir_all(old);
    Ok(())
}

/// The old executable, that Windows does not delete while it runs.
fn old_self(me: &Path) -> PathBuf {
    me.with_extension("old")
}

fn replace_self(new: &Path) -> Res<()> {
    let me = io("executable", std::env::current_exe())?;
    let me = if cfg!(windows) { me } else { io("executable", fs::canonicalize(me))? };
    let ready = me.with_file_name(format!("spark-new{}", std::env::consts::EXE_SUFFIX));
    io("copy of SPARK", fs::copy(new, &ready))?;
    #[cfg(unix)]
    io("permissions", fs::set_permissions(&ready, std::os::unix::fs::PermissionsExt::from_mode(0o755)))?;
    // Before taking over, the new one has to run on this computer.
    if output(&ready, &["--version"]).is_none() {
        let _ = fs::remove_file(&ready);
        return Err("the new version does not run on this system, keeping the current one".into());
    }
    if cfg!(windows) {
        let old = old_self(&me);
        let _ = fs::remove_file(&old);
        io("SPARK", fs::rename(&me, &old))?;
        if let Err(e) = fs::rename(&ready, &me) {
            io("cannot restore SPARK", fs::rename(&old, &me))?;
            return Err(format!("SPARK: {e}"));
        }
        return Ok(());
    }
    io("SPARK", fs::rename(&ready, &me))
}

/// What install.sh adds to the profile of the shell.
const PATH_LINES: &str = "\n# SPARK\nexport PATH=\"$HOME/.local/bin:$PATH\"\n";

/// Undoes install.ps1. The program cannot delete itself while it runs, so this
/// waits for it to end.
const UNINSTALL: &str = r"$dir = Split-Path $env:SPARK_EXE
$key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
$path = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
$rest = @($path -split ';' | Where-Object { $_ -and $_ -ne $dir }) -join ';'
if ($rest -ne $path) { $key.SetValue('Path', $rest, 'ExpandString') }
$key.Close()
Wait-Process -Id $env:SPARK_PID -Timeout 30 -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $env:SPARK_EXE
if (-not (Get-ChildItem -Force $dir)) { Remove-Item -LiteralPath $dir }";

fn uninstall_self() -> Res<()> {
    let me = io("executable", std::env::current_exe())?;
    settings::forget()?;
    let _ = fs::remove_dir_all(cache::dir());
    if cfg!(windows) {
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-Command", UNINSTALL]).env("SPARK_EXE", &me);
        c.env("SPARK_PID", std::process::id().to_string());
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        return io("cannot run powershell", c.spawn()).map(drop);
    }
    io("cannot remove SPARK", fs::remove_file(&me))?;
    // Other programs in the same folder still need the line in the profile.
    let bin = home().join(".local/bin");
    if me.parent() != Some(&bin) || fs::read_dir(&bin).is_ok_and(|mut d| d.next().is_some()) {
        return Ok(());
    }
    let zsh = std::env::var_os("ZDOTDIR").filter(|d| !d.is_empty()).map_or_else(home, PathBuf::from);
    for profile in [zsh.join(".zshrc"), home().join(".bash_profile"), home().join(".bashrc"), home().join(".profile")] {
        if let Ok(text) = fs::read_to_string(&profile)
            && text.contains(PATH_LINES)
        {
            io("profile of the shell", fs::write(&profile, text.replace(PATH_LINES, "")))?;
        }
    }
    Ok(())
}

pub fn clean_up() {
    if cfg!(windows)
        && let Ok(me) = std::env::current_exe()
    {
        let _ = fs::remove_file(old_self(&me));
    }
}

/// Opens an installed desktop application without blocking the terminal.
pub fn launch(p: &Product) -> Res<()> {
    if p.kind != Kind::App {
        return Err(format!("{} is a command-line tool, not a desktop application", p.name));
    }
    if installed(p)?.is_none() {
        return Err(format!("{} is not installed: spark install {}", p.name, p.id));
    }
    if cfg!(target_os = "macos") {
        return run(Command::new("open").arg(mac_app(p)));
    }
    if cfg!(windows) {
        let registry = output("powershell", &["-NoProfile", "-Command", REGISTRY]).unwrap_or_default();
        let command = from_registry(&registry, &p.name).map(|(_, command)| command).unwrap_or_default();
        let (program, _) = split_command(&command).ok_or_else(|| format!("cannot find where {} is installed", p.name))?;
        let exe = Path::new(program)
            .parent()
            .map(|dir| dir.join(format!("{}.exe", p.name)))
            .ok_or_else(|| format!("cannot find executable for {}", p.name))?;
        let mut c = Command::new(exe);
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
        }
        return io(&format!("cannot open {}", p.name), c.spawn()).map(drop);
    }
    let candidates = [
        PathBuf::from(format!("/opt/{}/{}", p.name, package(p))),
        linux_dir(p).join(package(p)),
        PathBuf::from(package(p)),
    ];
    let exe = candidates.iter().find(|path| path.is_file()).unwrap_or(&candidates[2]);
    let mut c = Command::new(exe);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    io(&format!("cannot open {}", p.name), c.spawn()).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_installed_versions() {
        let c = "other v1.0.0:\n    other\nkts-arianna v0.1.0 (/x/arianna):\n    ari\n";
        assert_eq!(from_cargo(c, "kts-arianna").as_deref(), Some("0.1.0"));
        assert_eq!(from_cargo(c, "kts"), None);
        let r = "Blueprint Reader 9.0|9.0|x\r\nBlueprint 2026.3.0-beta.2|2026.3.0-beta.2|\"C:\\a b\\Uninstall Blueprint.exe\" /currentuser /S\r\n";
        let (version, command) = from_registry(r, "Blueprint").unwrap();
        assert_eq!(version, "2026.3.0-beta.2");
        assert_eq!(
            split_command(&command),
            Some((r"C:\a b\Uninstall Blueprint.exe", vec!["/currentuser", "/S"]))
        );
        assert!(from_registry(r, "Spiker Scoresheet").is_none());
        assert!(split_command("").is_none());
    }

    #[test]
    fn every_kind_has_a_package_here() {
        let v = Version::new(1, 2, 3);
        let mut p = Product { id: "a-b".into(), name: "A B".into(), kind: Kind::App, source: "x".into() };
        let names: Vec<_> = packages(&p, &v).into_iter().map(|(_, file)| file).collect();
        let first = ["A-B-1.2.3-mac.zip", "KTS.A.B.Setup.exe", "kts-a-b_1.2.3_arm64.deb"];
        assert_eq!(names[..3], first);
        assert!(names.contains(&my_package(&p, &v)));
        p.kind = Kind::Spark;
        assert!(my_package(&p, &v).starts_with("spark-"));
    }

    #[test]
    fn knows_what_the_installer_writes() {
        // The two texts live in different files: they have to stay the same.
        let line = PATH_LINES.lines().last().unwrap();
        assert!(include_str!("../install.sh").contains(&format!("line='{line}'")));
        assert!(include_str!("../install.sh").contains(r"printf '\n# SPARK\n%s\n'"));
    }

    #[test]
    fn swaps_and_keeps_the_old_one_on_failure() {
        let temp = Temp::new().unwrap();
        let (dir, new) = (temp.0.join("app"), temp.0.join("n"));
        for (d, text) in [(&dir, "1"), (&new, "2")] {
            fs::create_dir(d).unwrap();
            fs::write(d.join("v"), text).unwrap();
        }
        swap(&new, &dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join("v")).unwrap(), "2");
        assert!(!new.exists() && !temp.0.join(".app.old").exists());
        assert!(swap(&new, &dir).is_err());
        assert!(dir.exists());
    }

    #[test]
    fn launch_rejects_non_app_products() {
        let crate_p = Product { id: "arianna".into(), name: "Arianna".into(), kind: Kind::Crate, source: "kts-arianna".into() };
        let spark_p = Product { id: "spark".into(), name: "SPARK".into(), kind: Kind::Spark, source: "SPARK".into() };
        assert!(launch(&crate_p).unwrap_err().contains("not a desktop application"));
        assert!(launch(&spark_p).unwrap_err().contains("not a desktop application"));
    }
}
