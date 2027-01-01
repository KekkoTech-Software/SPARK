// SPDX-License-Identifier: GPL-2.0-only
// Copyright (c) 2026 KekkoTech Software
//
// main.rs: the commands of SPARK.

mod cache;
mod catalog;
mod net;
mod settings;
mod system;
mod ui;

use catalog::{Kind, Product, products};
use semver::Version;
use std::process::ExitCode;

pub type Res<T> = Result<T, String>;

fn help() {
    ui::banner();
    let section = |name: &str| println!("  {}", ui::bold(ui::ORANGE, name));
    let line = |left: &str, right: &str| println!("    {} {right}", ui::paint(ui::YELLOW, &format!("{left:<44}")));
    section("COMMANDS");
    line("spark", "what is installed, what can be updated (alias: status)");
    line("spark gui", "open SPARK GUI");
    line("spark open PRODUCT", "open an installed desktop application");
    line("spark install PRODUCT[@VERSION]", "install the latest version, or the given one");
    line("spark install --all", "install all available products");
    line("spark update --all", "update everything that is installed");
    line("spark update PRODUCT...", "update only these products");
    line("spark versions PRODUCT", "list the published versions");
    line("spark settings", "show the settings");
    line("spark settings --autorun-true", "run SPARK in the background every 30 min (--autorun-false: stop)");
    line("spark settings PRODUCT --autoupdate", "update it automatically, --beta for test versions too");
    line("spark settings PRODUCT --autoupdate-false", "do not update it automatically");
    line("spark settings --all --autoupdate", "enable automatic updates for all products (--autoupdate-false: off)");
    line("spark log", "show the background update log");
    line("spark uninstall PRODUCT...", "remove these products, your data stays");
    line("spark uninstall --all", "remove all installed products (keeps SPARK)");
    line("spark uninstall", "remove SPARK itself, the products stay");
    println!();
    section("OPTIONS");
    line("--beta", "consider test versions too (beta, rc)");
    line("--refresh", "ask again, without the versions of the last 5 minutes");
    line("--json", "print machine-readable JSON (list, versions, settings)");
    line("--version", "print the version of SPARK");
    line("--help", "print this page");
    println!();
    section("PRODUCTS");
    products().iter().for_each(|p| line(&p.id, &p.name));
    println!();
    println!("  SPARK {}, https://kekko.tech/spark\n", env!("CARGO_PKG_VERSION"));
}

fn find(id: &str) -> Res<&'static Product> {
    let id = id.to_lowercase();
    products().iter().find(|p| p.id == id).ok_or_else(|| {
        let all: Vec<_> = products().iter().map(|p| p.id.as_str()).collect();
        format!("unknown product: {id}. Available: {}", all.join(", "))
    })
}

pub fn parse(text: &str) -> Option<Version> {
    Version::parse(text.trim().trim_start_matches(['v', 'V'])).ok()
}

/// The newest version. Prereleases count when asked for, or when the installed
/// one already is a prerelease: the same rule the applications follow.
fn newest<'a>(versions: &'a [Version], installed: Option<&Version>, beta: bool) -> Option<&'a Version> {
    let beta = beta || installed.is_some_and(|v| !v.pre.is_empty());
    versions.iter().filter(|v| beta || v.pre.is_empty()).max()
}

type Status = (Res<Option<Version>>, Res<Vec<Version>>);

/// Installed and published versions of every product, asked all together.
fn status() -> Vec<Status> {
    let all = products();
    ui::spin("Checking for updates", || {
        std::thread::scope(|scope| {
            let jobs: Vec<_> =
                all.iter().map(|p| scope.spawn(|| (system::installed(p), net::versions(p)))).collect();
            jobs.into_iter().map(|j| j.join().expect("check")).collect()
        })
    })
}

fn kind_str(kind: Kind) -> &'static str {
    match kind {
        Kind::App => "app",
        Kind::Crate => "crate",
        Kind::Spark => "spark",
    }
}

fn product_list_json(beta: bool, entries: &[(&Product, Status)]) -> serde_json::Value {
    let items: Vec<serde_json::Value> = entries
        .iter()
        .map(|(p, (installed, versions))| {
            let mut err_parts = Vec::new();
            let inst = match installed {
                Ok(v) => v.as_ref(),
                Err(e) => {
                    err_parts.push(e.clone());
                    None
                }
            };
            let vers = match versions {
                Ok(v) => v.as_slice(),
                Err(e) => {
                    err_parts.push(e.clone());
                    &[]
                }
            };
            let latest = newest(vers, inst, beta);
            let error = (!err_parts.is_empty()).then(|| err_parts.join("; "));
            let state = match (latest, inst) {
                _ if error.is_some() => "error",
                (Some(l), Some(i)) if l > i => "update_available",
                (_, Some(_)) => "up_to_date",
                _ => "not_installed",
            };
            serde_json::json!({
                "id": p.id,
                "name": p.name,
                "type": kind_str(p.kind),
                "source": p.source,
                "installed": inst.map(ToString::to_string),
                "latest": latest.map(ToString::to_string),
                "status": state,
                "error": error,
            })
        })
        .collect();
    serde_json::json!({
        "spark_version": env!("CARGO_PKG_VERSION"),
        "beta": beta,
        "products": items,
    })
}

fn versions_json(p: &Product, installed: Option<&Version>, versions: &[Version]) -> serde_json::Value {
    let items: Vec<serde_json::Value> = versions
        .iter()
        .map(|v| serde_json::json!({ "version": v.to_string(), "prerelease": !v.pre.is_empty() }))
        .collect();
    serde_json::json!({
        "id": p.id,
        "name": p.name,
        "installed": installed.map(ToString::to_string),
        "versions": items,
    })
}

fn settings_json(autorun: bool, log_path: &std::path::Path, auto: &settings::Auto, all: &[Product]) -> serde_json::Value {
    let items: Vec<serde_json::Value> = all
        .iter()
        .map(|p| {
            let entry = auto.get(&p.id);
            serde_json::json!({
                "id": p.id,
                "name": p.name,
                "autoupdate": entry.is_some(),
                "beta": entry.copied().unwrap_or(false),
                "takes_password": system::takes_password(p),
            })
        })
        .collect();
    serde_json::json!({
        "autorun": autorun,
        "interval_minutes": settings::INTERVAL.as_secs() / 60,
        "log_path": log_path.to_string_lossy(),
        "log_exists": log_path.exists(),
        "products": items,
    })
}

fn list(beta: bool, json: bool) -> Res<()> {
    let entries: Vec<_> = products().iter().zip(status()).collect();
    if json {
        let mut problems = Vec::new();
        for (p, (installed, versions)) in &entries {
            if let Err(e) = installed {
                problems.push(format!("{}: {e}", p.name));
            }
            if let Err(e) = versions {
                problems.push(format!("{}: {e}", p.name));
            }
        }
        println!("{}", serde_json::to_string_pretty(&product_list_json(beta, &entries)).map_err(|e| e.to_string())?);
        return if problems.is_empty() { Ok(()) } else { Err(problems.join("\n  ")) };
    }
    ui::banner();
    let mut problems = Vec::new();
    let mut updates = 0;
    let mut rows = Vec::new();
    for (p, (installed, versions)) in entries {
        let failed = installed.is_err() || versions.is_err();
        let mut keep = |e: String| problems.push(format!("{}: {e}", p.name));
        let installed = installed.unwrap_or_else(|e| {
            keep(e);
            None
        });
        let versions = versions.unwrap_or_else(|e| {
            keep(e);
            Vec::new()
        });
        let latest = newest(&versions, installed.as_ref(), beta);
        let (state, color) = match (latest, &installed) {
            _ if failed => ("✗ not checked", ui::RED),
            (Some(l), Some(i)) if l > i => {
                updates += 1;
                ("▲ update available", ui::YELLOW)
            }
            (_, Some(_)) => ("● up to date", ui::GREEN),
            _ => ("○ not installed", ui::GRAY),
        };
        let cell = |v: Option<&Version>| v.map_or(("-".into(), ui::GRAY), |v| (v.to_string(), ui::TEXT));
        rows.push([(p.id.clone(), ui::TEXT), cell(installed.as_ref()), cell(latest), (state.into(), color)]);
    }
    ui::table(["PRODUCT", "INSTALLED", "LATEST", "STATUS"], &rows);
    println!();
    if updates > 0 {
        ui::step(&format!("Updates available: {updates}. Run {}", ui::bold(ui::YELLOW, if beta { "spark update --all --beta" } else { "spark update --all" })));
        println!();
    }
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n  ")) }
}

fn install(request: &str, beta: bool) -> Res<()> {
    let (id, wanted) = match request.split_once('@') {
        Some((id, v)) => (id, Some(parse(v).ok_or_else(|| format!("invalid version: {v}"))?)),
        None => (request, None),
    };
    let p = find(id)?;
    let (installed, mut versions) = check(p)?;
    if wanted.as_ref().is_some_and(|v| !versions.contains(v)) {
        // It could be so new that SPARK does not remember it.
        cache::refresh();
        versions = ui::spin("Looking for new versions", || net::versions(p))?;
    }
    let target = match wanted {
        Some(v) if versions.contains(&v) => v,
        Some(v) => return Err(format!("{} {v} does not exist. See: spark versions {}", p.name, p.id)),
        None => {
            let latest = newest(&versions, installed.as_ref(), beta)
                .ok_or_else(|| format!("{} has no stable version yet, try --beta", p.name))?;
            // Without an explicit version there is no going back.
            installed.as_ref().filter(|i| *i > latest).unwrap_or(latest).clone()
        }
    };
    if installed.as_ref() == Some(&target) {
        ui::ok(&format!("{} {target} is already installed", p.name));
        return Ok(());
    }
    apply(p, installed.as_ref(), &target)
}

fn check(p: &Product) -> Res<(Option<Version>, Vec<Version>)> {
    ui::spin(&format!("Checking {}", p.name), || Ok((system::installed(p)?, net::versions(p)?)))
}

fn apply(p: &Product, from: Option<&Version>, to: &Version) -> Res<()> {
    ui::title(&p.name, &from.map_or(to.to_string(), |from| format!("{from} → {to}")));
    system::install(p, to)?;
    // An installer can end without errors and do nothing: read it back.
    if p.kind != Kind::Spark {
        let now = system::installed(p)?;
        if now.as_ref() != Some(to) {
            let now = now.map_or("nothing".into(), |v| v.to_string());
            return Err(format!("{} was not installed: found {now} instead of {to}", p.name));
        }
    }
    ui::ok(&format!("{} {to} installed", p.name));
    Ok(())
}

fn open_app(id: &str) -> Res<()> {
    let p = find(id)?;
    system::launch(p)?;
    ui::ok(&format!("Opening {}", p.name));
    Ok(())
}

fn show_log() -> Res<()> {
    let path = settings::log();
    if !path.exists() {
        ui::step("No background log yet");
        return Ok(());
    }
    let text = system::io("log", std::fs::read_to_string(&path))?;
    if text.trim().is_empty() {
        ui::step("Background log is empty");
    } else {
        print!("{text}");
    }
    Ok(())
}

fn set_autoupdate_all(beta: Option<bool>) -> Res<()> {
    let mut needs_password = false;
    for p in products() {
        settings::set_auto(&p.id, beta)?;
        if beta.is_some() && system::takes_password(p) {
            needs_password = true;
        }
    }
    match beta {
        None => ui::ok("No product updates by itself"),
        Some(is_beta) => {
            ui::ok(&format!(
                "All products update automatically{}",
                if is_beta { ", test versions too" } else { "" }
            ));
            if !settings::autorun() {
                ui::step("SPARK does not run in the background yet: spark settings --autorun-true");
            }
            if needs_password {
                ui::step("Some products take your administrator password: in the background they can only be skipped");
            }
        }
    }
    Ok(())
}

fn install_all(beta: bool) -> Res<()> {
    let targets: Vec<_> = products()
        .iter()
        .filter(|p| p.kind != Kind::Spark)
        .collect();
    each(targets, |p| {
        let (installed, versions) = check(p)?;
        if let Some(i) = installed {
            ui::ok(&format!("{} {i} is already installed", p.name));
            return Ok(());
        }
        let latest = newest(&versions, None, beta)
            .ok_or_else(|| format!("{} has no stable version yet, try --beta", p.name))?;
        apply(p, None, latest)
    })
}

fn uninstall_all() -> Res<()> {
    let mut installed_ids = Vec::new();
    for p in products() {
        if p.kind == Kind::Spark {
            continue;
        }
        if system::installed(p)?.is_some() {
            installed_ids.push(p.id.as_str());
        }
    }
    if installed_ids.is_empty() {
        ui::ok("No products are installed");
        return Ok(());
    }
    each(installed_ids, |id| uninstall(id))
}

fn uninstall(id: &str) -> Res<()> {
    let p = find(id)?;
    let version = system::installed(p)?.ok_or_else(|| format!("{} is not installed", p.name))?;
    ui::title(&p.name, &version.to_string());
    system::uninstall(p)?;
    if p.kind == Kind::Spark {
        ui::ok("SPARK is gone. The products it installed are still there");
        return Ok(());
    }
    if system::installed(p)?.is_some() {
        return Err(format!("{} is still there", p.name));
    }
    settings::set_auto(&p.id, None)?;
    ui::ok(&format!("{} removed. Its data and settings are still there", p.name));
    Ok(())
}

fn update(p: &Product, beta: bool) -> Res<()> {
    let (installed, versions) = check(p)?;
    let i = installed.ok_or_else(|| format!("{} is not installed: spark install {}", p.name, p.id))?;
    update_from(p, &i, &versions, beta)
}

fn update_from(p: &Product, installed: &Version, versions: &[Version], beta: bool) -> Res<()> {
    match newest(versions, Some(installed), beta) {
        Some(latest) if latest > installed => apply(p, Some(installed), latest),
        _ => {
            ui::ok(&format!("{} {installed} is up to date", p.name));
            Ok(())
        }
    }
}

fn show_settings(json: bool) -> Res<()> {
    let auto = settings::auto()?;
    if json {
        let payload = settings_json(settings::autorun(), &settings::log(), &auto, products());
        println!("{}", serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?);
        return Ok(());
    }
    let (on, off) = (("on".to_string(), ui::GREEN), ("off".to_string(), ui::GRAY));
    let mut rows = vec![[("autorun (every 30 min)".into(), ui::TEXT), if settings::autorun() { on.clone() } else { off.clone() }]];
    rows.extend(products().iter().map(|p| {
        let state = match auto.get(&p.id) {
            Some(true) => ("on, beta".into(), ui::YELLOW),
            Some(false) => on.clone(),
            None => off.clone(),
        };
        [(format!("autoupdate {}", p.id), ui::TEXT), state]
    }));
    println!();
    ui::table(["SETTING", "VALUE"], &rows);
    println!();
    if settings::log().exists() {
        ui::step(&format!("Background log: {}", settings::log().display()));
        println!();
    }
    Ok(())
}

fn set_autorun(on: bool) -> Res<()> {
    settings::set_autorun(on)?;
    ui::ok(if on { "SPARK runs in the background every 30 minutes" } else { "SPARK does not run in the background" });
    if on && settings::auto()?.is_empty() {
        ui::step("No product updates by itself yet: spark settings PRODUCT --autoupdate");
    }
    Ok(())
}

fn set_autoupdate(id: &str, beta: Option<bool>) -> Res<()> {
    let p = find(id)?;
    settings::set_auto(&p.id, beta)?;
    let Some(beta) = beta else {
        ui::ok(&format!("{} does not update by itself", p.name));
        return Ok(());
    };
    ui::ok(&format!("{} updates automatically{}", p.name, if beta { ", test versions too" } else { "" }));
    if !settings::autorun() {
        ui::step("SPARK does not run in the background yet: spark settings --autorun-true");
    }
    if system::takes_password(p) {
        ui::step("Here it takes your administrator password: in the background it can only be skipped");
    }
    Ok(())
}

/// What the background runner does. One product at a time, SPARK for last.
fn autoupdate() -> Res<()> {
    let Some(_lock) = settings::try_lock() else {
        return Ok(());
    };
    let auto = settings::auto()?;
    if auto.is_empty() {
        return Ok(());
    }
    println!("\n--- {} ---", settings::timestamp());
    // At login or right after waking the network can take a while.
    let mut online = false;
    for _ in 0..30 {
        if catalog::online() {
            online = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(10));
    }
    if !online {
        ui::step("Offline, will try again in 30 minutes");
        return Ok(());
    }
    each(products().iter().filter_map(|p| Some((p, *auto.get(&p.id)?))), |(p, beta)| {
        let (installed, versions) = check(p).map_err(|e| format!("{}: {e}", p.name))?;
        installed.map_or(Ok(()), |i| update_from(p, &i, &versions, beta))
    })
}

/// Looks for the packages of every system in the latest version of a product.
fn verify(p: &Product) -> Res<()> {
    let (version, files) = ui::spin(&format!("Checking {}", p.name), || {
        let versions = net::versions(p)?;
        let v = newest(&versions, None, versions.iter().all(|v| !v.pre.is_empty())).cloned();
        let v = v.ok_or_else(|| format!("{}: no published version", p.name))?;
        let files = if p.kind == Kind::Crate { Vec::new() } else { net::files(p, &v)? };
        Ok::<_, String>((v, files))
    })
    .map_err(|e| format!("{} ({}): {e}", p.name, p.source))?;
    ui::title(&p.name, &version.to_string());
    let mut missing = 0;
    for (system, file) in system::packages(p, &version) {
        if files.contains(&file) {
            ui::ok(&format!("{system:<12} {file}"));
        } else {
            ui::error(&format!("{system:<12} {file} is not in the release"));
            missing += 1;
        }
    }
    if missing == 0 { Ok(()) } else { Err(format!("{}: missing packages: {missing}", p.name)) }
}

/// Goes through every item even when one fails, then reports the failure.
fn each<T>(items: impl IntoIterator<Item = T>, f: impl Fn(T) -> Res<()>) -> Res<()> {
    let mut failed = 0;
    for item in items {
        if let Err(e) = f(item) {
            ui::error(&e);
            failed += 1;
        }
    }
    if failed == 0 { Ok(()) } else { Err(format!("failed operations: {failed}")) }
}

fn run() -> Res<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut flag = |name: &str| {
        let before = args.len();
        args.retain(|a| a != name);
        args.len() != before
    };
    let beta = flag("--beta");
    let json = flag("--json");
    if json {
        ui::set_quiet(true);
    }
    if flag("--refresh") {
        cache::refresh();
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if !matches!(
        args.as_slice(),
        ["uninstall", ..]
            | ["settings", "--autorun-false" | "--autorun-true"]
            | ["banner"]
            | ["-V" | "--version"]
            | ["-h" | "--help" | "help"]
            | ["autorun", ..]
    ) {
        settings::sync_autorun();
    }
    let see_help = |what: &str| Err(format!("{what}. See: spark --help"));
    if json && !matches!(args.as_slice(), [] | ["list"] | ["status"] | ["settings"] | ["versions", _]) {
        return see_help("--json is supported for list, status, versions and settings");
    }
    match args.as_slice() {
        ["-h" | "--help" | "help"] => help(),
        // For the installers: the logo lives in one place only.
        ["banner"] => ui::banner(),
        ["-V" | "--version"] => println!("spark {}", env!("CARGO_PKG_VERSION")),
        // --all says what a bare update already does.
        ["update"] | ["update", "--all"] => each(products().iter().zip(status()), |(p, (installed, versions))| match installed? {
            Some(i) => update_from(p, &i, &versions.map_err(|e| format!("{}: {e}", p.name))?, beta),
            None => Ok(()),
        })?,
        ["update", rest @ ..] if rest.contains(&"--all") => return see_help("--all updates everything, name no product"),
        ["install", "--all"] => install_all(beta)?,
        ["install", rest @ ..] if rest.contains(&"--all") => return see_help("--all installs everything, name no product"),
        ["uninstall", "--all"] => uninstall_all()?,
        ["uninstall", rest @ ..] if rest.contains(&"--all") => return see_help("--all removes everything, name no product"),
        ["settings"] => show_settings(json)?,
        ["settings", "--autorun-true"] => set_autorun(true)?,
        ["settings", "--autorun-false"] => set_autorun(false)?,
        ["settings", "--all", "--autoupdate" | "--autoupdate-true"] => set_autoupdate_all(Some(beta))?,
        ["settings", "--all", "--autoupdate-false"] => set_autoupdate_all(None)?,
        ["settings", id, "--autoupdate" | "--autoupdate-true"] => set_autoupdate(id, Some(beta))?,
        ["settings", id, "--autoupdate-false"] => set_autoupdate(id, None)?,
        // For the background runner.
        ["autorun"] => settings::start_background()?,
        ["autorun", "now"] => autoupdate()?,
        ["autorun", "loop"] => settings::run_loop()?,
        [first, ..] if first.starts_with('-') => return see_help("unknown option"),
        [_, rest @ ..] if rest.iter().any(|a| a.starts_with('-')) => return see_help("unknown option"),
        [] | ["list"] | ["status"] => list(beta, json)?,
        ["gui"] => open_app("spark-gui")?,
        ["open", id] => open_app(id)?,
        ["log"] => show_log()?,
        ["uninstall"] => uninstall("spark")?,
        ["uninstall", names @ ..] => each(names, |n| uninstall(n))?,
        // For who adds a product, see the README.
        ["check"] => {
            cache::refresh();
            each(&catalog::built_in(), verify)?;
        }
        ["install", names @ ..] if !names.is_empty() => each(names, |n| install(n, beta))?,
        ["update", names @ ..] => each(names, |n| update(find(n)?, beta))?,
        ["versions", id] => {
            let p = find(id)?;
            if json {
                let (installed, mut versions) = check(p)?;
                versions.sort_by(|a, b| b.cmp(a));
                println!(
                    "{}",
                    serde_json::to_string_pretty(&versions_json(p, installed.as_ref(), &versions))
                        .map_err(|e| e.to_string())?
                );
            } else {
                let mut versions = ui::spin("Reading versions", || net::versions(p))?;
                versions.sort_by(|a, b| b.cmp(a));
                for v in versions {
                    println!("{}", ui::paint(if v.pre.is_empty() { ui::GREEN } else { ui::GRAY }, &v.to_string()));
                }
            }
        }
        _ => return see_help("invalid command"),
    }
    Ok(())
}

fn main() -> ExitCode {
    system::clean_up();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            ui::error(&e);
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        parse(text).unwrap()
    }

    #[test]
    fn picks_the_right_version() {
        let all = [v("v2026.4.0"), v("2027.1.0-rc.2"), v("2027.1.0-rc.10"), v("2026.10.0")];
        assert_eq!(newest(&all, None, false), Some(&v("2026.10.0")));
        assert_eq!(newest(&all, None, true), Some(&v("2027.1.0-rc.10")));
        // A prerelease follows prereleases, a stable version does not.
        assert_eq!(newest(&all, Some(&v("2027.1.0-rc.1")), false), Some(&v("2027.1.0-rc.10")));
        assert_eq!(newest(&all, Some(&v("2026.4.0")), false), Some(&v("2026.10.0")));
        assert_eq!(newest(&[v("1.0.0-beta.1")], None, false), None);
    }

    #[test]
    fn finds_products() {
        assert_eq!(find("Blueprint").unwrap().name, "Blueprint");
        assert!(find("other").is_err());
        assert!(parse("../../x").is_none());
    }

    #[test]
    fn formats_json_outputs() {
        let p_up = Product { id: "blueprint".into(), name: "Blueprint".into(), kind: Kind::App, source: "Blueprint-Releases".into() };
        let p_err = Product { id: "arianna".into(), name: "Arianna".into(), kind: Kind::Crate, source: "kts-arianna".into() };
        let entries = [
            (&p_up, (Ok(Some(v("2026.2.0"))), Ok(vec![v("2026.2.0"), v("2026.2.1"), v("2027.1.0-rc.1")]))),
            (&p_err, (Ok(None), Err("offline".into()))),
        ];
        let j = product_list_json(false, &entries);
        assert_eq!(j["beta"], false);
        assert_eq!(j["products"][0]["status"], "update_available");
        assert_eq!(j["products"][0]["installed"], "2026.2.0");
        assert_eq!(j["products"][0]["latest"], "2026.2.1");
        assert_eq!(j["products"][1]["status"], "error");
        assert_eq!(j["products"][1]["error"], "offline");

        let vj = versions_json(&p_up, Some(&v("2026.2.0")), &[v("2027.1.0-rc.1"), v("2026.2.0")]);
        assert_eq!(vj["id"], "blueprint");
        assert_eq!(vj["installed"], "2026.2.0");
        assert_eq!(vj["versions"][0]["prerelease"], true);
        assert_eq!(vj["versions"][1]["prerelease"], false);

        let mut auto = settings::Auto::new();
        auto.insert("blueprint".into(), true);
        let sj = settings_json(true, std::path::Path::new("/tmp/nonexistent-spark.log"), &auto, &[p_up]);
        assert_eq!(sj["autorun"], true);
        assert_eq!(sj["interval_minutes"], 30);
        assert_eq!(sj["products"][0]["autoupdate"], true);
        assert_eq!(sj["products"][0]["beta"], true);
    }
}
