use anyhow::{Context, Result};
use chrono::Utc;
use clap::{CommandFactory, Parser, Subcommand};
use lu_core::{
    AdapterAvailability, ApplicationRecord, DiscoveryContext, InstallationMethod, UninstallMode,
    XdgPaths,
};
use lu_database::Database;
use lu_discovery::DiscoveryEngine;
use lu_uninstall::UninstallEngine;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Parser)]
#[command(
    name = "linux-uninstaller",
    version,
    about = "Universal Linux Uninstaller — offline discovery, safe removal & residual cleaning"
)]
struct Cli {
    /// Emit structured JSON output instead of human-readable text.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Launch the native GTK4 / Libadwaita desktop application.
    Gui,
    /// Show detected package managers and adapter availability.
    Adapters,
    /// Scan installed applications across all available adapters and update the SQLite cache.
    Scan {
        /// Optional extra directories to scan for AppImages.
        #[arg(long)]
        dir: Vec<std::path::PathBuf>,
    },
    /// List cached applications (runs a fresh scan if cache is empty).
    List {
        /// Filter by installation method slug (e.g. apt, flatpak-sys, snap, manual, appimage, cargo, npm, pip, orphan-desktop).
        #[arg(long)]
        source: Option<String>,
        /// Case-insensitive substring search across name, package ID, and app ID.
        #[arg(long)]
        search: Option<String>,
        /// Maximum number of rows to display (0 = unlimited).
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Inspect detailed metadata and evidence for a single application ID.
    Info { app_id: String },
    /// Plan, dry-run, or execute uninstalling an application.
    Uninstall {
        app_id: String,
        #[arg(long, conflicts_with_all = ["complete", "force"])]
        normal: bool,
        #[arg(long, conflicts_with_all = ["normal", "force"])]
        complete: bool,
        #[arg(long, conflicts_with_all = ["normal", "complete"])]
        force: bool,
        /// Show exact planned operations without modifying the filesystem.
        #[arg(long, conflicts_with = "yes")]
        dry_run: bool,
        /// Explicitly authorize executing the planned removal (privileged actions use Polkit pkexec).
        #[arg(long)]
        yes: bool,
        /// Optional extra user-approved residual paths strictly under $HOME to delete safely.
        #[arg(long = "remove-path")]
        remove_paths: Vec<std::path::PathBuf>,
    },
    /// Scan for leftover configs, orphaned desktop entries, broken autostart entries, and broken symlinks.
    Leftovers,
    /// Show recorded uninstallation / dry-run history.
    History {
        #[arg(long, default_value_t = 25)]
        limit: usize,
    },
    /// List stored backup snapshot records.
    Backups {
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Create a metadata snapshot backup record for an application.
    Backup { app_id: String },
    /// Inspect a backup record (full archive restoration is staged in Phase 4).
    Restore { backup_id: String },
}

fn launch_gui() -> Result<()> {
    let candidates = [
        "/usr/bin/linux-uninstaller-gui".to_string(),
        std::env::current_exe()
            .ok()
            .and_then(|p| {
                p.parent()
                    .map(|d| d.join("linux-uninstaller-gui").display().to_string())
            })
            .unwrap_or_default(),
        "linux-uninstaller-gui".to_string(),
    ];

    for bin in candidates {
        if bin.is_empty() {
            continue;
        }
        if bin.starts_with('/') && !Path::new(&bin).exists() {
            continue;
        }
        if let Ok(status) = Command::new(&bin).status() {
            if status.success() {
                return Ok(());
            }
            anyhow::bail!("desktop app exited with status {status}");
        }
    }

    anyhow::bail!(
        "desktop GUI launcher 'linux-uninstaller-gui' was not found; ensure python3-gi, gir1.2-gtk-4.0, and gir1.2-adw-1 are installed"
    )
}

fn run_privileged_helper(payload: &serde_json::Value) -> Result<(bool, String)> {
    let helper = [
        "/usr/libexec/linux-uninstaller-helper",
        "/usr/local/libexec/linux-uninstaller-helper",
    ]
    .into_iter()
    .find(|p| Path::new(p).exists())
    .unwrap_or("/usr/libexec/linux-uninstaller-helper");

    let mut child = Command::new("pkexec")
        .arg(helper)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("failed to launch pkexec for privileged operation")?;

    if let Some(mut stdin) = child.stdin.take() {
        let json = serde_json::to_vec(payload)?;
        stdin.write_all(&json)?;
    }
    let out = child.wait_with_output()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(stdout.trim()) {
        let ok = v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false);
        let msg = v
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("")
            .to_string();
        return Ok((ok, msg));
    }
    let code = out.status.code().unwrap_or(-1);
    let fallback = if code == 126 || code == 127 {
        "Polkit authentication was cancelled or denied.".to_string()
    } else if !stderr.trim().is_empty() {
        stderr.trim().to_string()
    } else {
        format!("privileged helper exited with status {}", out.status)
    };
    Ok((out.status.success(), fallback))
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .with_target(false)
        .init();

    let cli = Cli::parse();
    let Some(command) = cli.command else {
        let has_display =
            std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some();
        if has_display && launch_gui().is_ok() {
            return Ok(());
        }
        Cli::command().print_help()?;
        println!();
        return Ok(());
    };

    if matches!(command, Commands::Gui) {
        return launch_gui();
    }

    let xdg = XdgPaths::detect();
    let mut db = Database::open(&xdg.db_path)
        .with_context(|| format!("failed to open database at {}", xdg.db_path.display()))?;
    let discovery = DiscoveryEngine::new();

    match command {
        Commands::Gui => unreachable!(),
        Commands::Adapters => {
            let statuses = discovery.adapter_statuses();
            if cli.json {
                let payload: Vec<_> = statuses
                    .iter()
                    .map(|s| {
                        let (state, detail) = match &s.availability {
                            AdapterAvailability::Available { detail } => {
                                ("available", detail.as_str())
                            }
                            AdapterAvailability::Unavailable { reason } => {
                                ("unavailable", reason.as_str())
                            }
                            AdapterAvailability::NotImplemented { reason } => {
                                ("not_implemented", reason.as_str())
                            }
                        };
                        serde_json::json!({
                            "name": s.name,
                            "slug": s.method.slug(),
                            "state": state,
                            "detail": detail,
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                println!("{:<24} {:<16} {:<16} DETAIL", "ADAPTER", "SLUG", "STATUS");
                println!("{}", "-".repeat(80));
                for s in statuses {
                    let (state, detail) = match s.availability {
                        AdapterAvailability::Available { detail } => ("available", detail),
                        AdapterAvailability::Unavailable { reason } => ("unavailable", reason),
                        AdapterAvailability::NotImplemented { reason } => ("planned", reason),
                    };
                    println!(
                        "{:<24} {:<16} {:<16} {}",
                        s.name,
                        s.method.slug(),
                        state,
                        detail
                    );
                }
            }
        }
        Commands::Scan { dir } => {
            let started = Utc::now();
            let ctx = DiscoveryContext {
                custom_dirs: dir,
                ..DiscoveryContext::default()
            };
            let apps = discovery.scan_all(&ctx)?;
            db.replace_applications(&apps, started, ctx.is_cancelled())?;

            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for a in &apps {
                *counts.entry(a.method.display_name()).or_default() += 1;
            }
            if cli.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "total": apps.len(),
                        "by_method": counts,
                        "database": xdg.db_path,
                    }))?
                );
            } else {
                println!("Discovered {} application record(s).", apps.len());
                for (method, count) in counts {
                    println!("  {:<26} {}", method, count);
                }
                println!("Cache updated: {}", xdg.db_path.display());
            }
        }
        Commands::List {
            source,
            search,
            limit,
        } => {
            let mut apps = db.list_applications()?;
            if apps.is_empty() {
                let started = Utc::now();
                apps = discovery.scan_all(&DiscoveryContext::default())?;
                db.replace_applications(&apps, started, false)?;
            }
            if let Some(src) = source.as_deref() {
                let src_lower = src.to_ascii_lowercase();
                apps.retain(|a| a.method.slug() == src_lower);
            }
            if let Some(q) = search.as_deref() {
                let q_lower = q.to_ascii_lowercase();
                apps.retain(|a| {
                    a.name.to_ascii_lowercase().contains(&q_lower)
                        || a.id.as_str().to_ascii_lowercase().contains(&q_lower)
                        || a.package_id
                            .as_deref()
                            .map(|p| p.to_ascii_lowercase().contains(&q_lower))
                            .unwrap_or(false)
                });
            }
            let total = apps.len();
            if limit > 0 {
                apps.truncate(limit);
            }
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&apps)?);
            } else {
                println!(
                    "{:<38} {:<24} {:<16} {:<10} METHOD",
                    "APP ID", "NAME", "VERSION", "SIZE"
                );
                println!("{}", "-".repeat(104));
                for a in &apps {
                    let size = a
                        .storage
                        .installed_bytes_logical
                        .map(format_bytes)
                        .unwrap_or_else(|| "n/a".into());
                    let ver = a.version.as_deref().unwrap_or("n/a");
                    println!(
                        "{:<38} {:<24} {:<16} {:<10} {}",
                        truncate(a.id.as_str(), 37),
                        truncate(&a.name, 23),
                        truncate(ver, 15),
                        size,
                        a.method.display_name()
                    );
                }
                if total > apps.len() {
                    println!(
                        "... showing {} of {} (use --limit 0 for all)",
                        apps.len(),
                        total
                    );
                }
            }
        }
        Commands::Info { app_id } => {
            let app = load_or_scan_app(&mut db, &discovery, &app_id)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&app)?);
            } else {
                println!("Name:            {}", app.name);
                println!("App ID:          {}", app.id);
                println!("Method:          {}", app.method.display_name());
                println!("Scope:           {}", app.scope.display_name());
                println!(
                    "Version:         {}",
                    app.version.as_deref().unwrap_or("unavailable")
                );
                println!(
                    "Publisher:       {}",
                    app.publisher.as_deref().unwrap_or("unavailable")
                );
                println!(
                    "Description:     {}",
                    app.description.as_deref().unwrap_or("unavailable")
                );
                println!(
                    "Package ID:      {}",
                    app.package_id.as_deref().unwrap_or("unavailable")
                );
                println!(
                    "Executable:      {}",
                    app.executable_path
                        .as_deref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "unavailable".into())
                );
                println!(
                    "Install Dir:     {}",
                    app.install_dir
                        .as_deref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "unavailable".into())
                );
                println!(
                    "Installed Size:  {}",
                    app.storage
                        .installed_bytes_logical
                        .map(format_bytes)
                        .unwrap_or_else(|| "unavailable".into())
                );
                println!(
                    "Source:          {}",
                    app.installation_source.as_deref().unwrap_or("unavailable")
                );
                println!("Confidence:      {}", app.confidence.display_name());
                println!(
                    "Protected:       {}",
                    if app.is_protected {
                        app.protection_reason.as_deref().unwrap_or("yes")
                    } else {
                        "no"
                    }
                );
                if !app.desktop_entries.is_empty() {
                    println!("Desktop Entries:");
                    for d in &app.desktop_entries {
                        println!("  - {}", d.display());
                    }
                }
                if !app.evidence.is_empty() {
                    println!("Evidence:");
                    for ev in &app.evidence {
                        println!("  - [{}] {}", ev.source, ev.detail);
                    }
                }
            }
        }
        Commands::Uninstall {
            app_id,
            normal: _,
            complete,
            force,
            dry_run,
            yes,
            remove_paths,
        } => {
            let mode = if force {
                UninstallMode::Force
            } else if complete {
                UninstallMode::Complete
            } else {
                UninstallMode::Normal
            };
            let app = load_or_scan_app(&mut db, &discovery, &app_id)?;
            let engine = UninstallEngine::new();
            let plan = engine.plan(&app, mode)?;

            if !yes && cli.json {
                println!("{}", serde_json::to_string_pretty(&plan)?);
            } else if !yes {
                println!(
                    "Removal Plan for {} ({}) [mode: {}]",
                    plan.app_name, plan.app_id, plan.mode
                );
                println!(
                    "Requires privilege: {}",
                    if plan.requires_privilege {
                        "yes (Polkit)"
                    } else {
                        "no"
                    }
                );
                println!(
                    "Estimated recoverable: {}",
                    format_bytes(plan.estimated_recoverable_bytes)
                );
                if !plan.safety_blocked_reasons.is_empty() {
                    println!("BLOCKED BY SAFETY POLICY:");
                    for b in &plan.safety_blocked_reasons {
                        println!("  ! {b}");
                    }
                }
                if !plan.warnings.is_empty() {
                    println!("Warnings:");
                    for w in &plan.warnings {
                        println!("  * {w}");
                    }
                }
                if !plan.package_operations.is_empty() {
                    println!("Package Operations:");
                    for op in &plan.package_operations {
                        println!("  - {} {}", op.program, op.args.join(" "));
                    }
                }
                if !plan.files_to_remove.is_empty() {
                    println!("Verified Files to Remove ({}):", plan.files_to_remove.len());
                    for f in &plan.files_to_remove {
                        println!("  - {} [{}]", f.path.display(), f.confidence);
                    }
                }
                if !plan.files_requiring_review.is_empty() {
                    println!(
                        "Probable Files Requiring Review ({}):",
                        plan.files_requiring_review.len()
                    );
                    for f in &plan.files_requiring_review {
                        println!(
                            "  ? {} ({})",
                            f.path.display(),
                            f.evidence.first().map(|e| e.detail.as_str()).unwrap_or("")
                        );
                    }
                }
                if !plan.uncertain_files.is_empty() {
                    println!(
                        "Uncertain Files — NOT auto-selected ({}):",
                        plan.uncertain_files.len()
                    );
                    for f in &plan.uncertain_files {
                        println!("  ~ {}", f.path.display());
                    }
                }
                if !plan.preserved_data.is_empty() {
                    println!("Preserved Data:");
                    for p in &plan.preserved_data {
                        println!("  + {}", p.display());
                    }
                }
                if !plan.dependencies_affected.is_empty() {
                    println!(
                        "Reverse Dependencies ({}): {}",
                        plan.dependencies_affected.len(),
                        plan.dependencies_affected.join(", ")
                    );
                }
            }

            if dry_run {
                let res = engine.execute(&plan, true)?;
                db.record_history(
                    app.id.as_str(),
                    &app.name,
                    app.method.slug(),
                    &mode.to_string(),
                    "dry-run",
                    0,
                    &res.messages.join(" | "),
                )?;
                if !cli.json {
                    for msg in res.messages {
                        println!("{msg}");
                    }
                }
            } else if yes {
                if plan.is_blocked() {
                    let msg = format!(
                        "Blocked by safety policy: {}",
                        plan.safety_blocked_reasons.join("; ")
                    );
                    if cli.json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&serde_json::json!({
                                "ok": false,
                                "status": "blocked",
                                "executed_ops": 0,
                                "freed_bytes": 0,
                                "messages": [msg],
                            }))?
                        );
                    }
                    anyhow::bail!("{msg}");
                }
                let mut messages = Vec::new();
                let mut ok_all = true;
                let mut freed_bytes = 0u64;
                let mut executed_ops = 0usize;
                let purge = matches!(mode, UninstallMode::Complete);

                match app.method {
                    InstallationMethod::AptDeb => {
                        let pkg = app
                            .package_id
                            .clone()
                            .context("missing APT package identifier")?;
                        let (ok, msg) = run_privileged_helper(&serde_json::json!({
                            "action": "remove_apt_package",
                            "package": pkg,
                            "purge": purge,
                        }))?;
                        executed_ops += 1;
                        ok_all &= ok;
                        if ok {
                            freed_bytes = freed_bytes
                                .saturating_add(app.storage.installed_bytes_logical.unwrap_or(0));
                        }
                        messages.push(msg);
                    }
                    InstallationMethod::Snap => {
                        let pkg = app
                            .package_id
                            .clone()
                            .context("missing Snap package identifier")?;
                        let (ok, msg) = run_privileged_helper(&serde_json::json!({
                            "action": "remove_snap_package",
                            "package": pkg,
                            "purge": purge,
                        }))?;
                        executed_ops += 1;
                        ok_all &= ok;
                        if ok {
                            freed_bytes = freed_bytes
                                .saturating_add(app.storage.installed_bytes_logical.unwrap_or(0));
                        }
                        messages.push(msg);
                    }
                    InstallationMethod::FlatpakSystem | InstallationMethod::FlatpakUser => {
                        let pkg = app
                            .package_id
                            .clone()
                            .context("missing Flatpak application ID")?;
                        lu_safety::validate_package_identifier(&pkg)?;
                        let scope_flag = if app.method == InstallationMethod::FlatpakSystem {
                            "--system"
                        } else {
                            "--user"
                        };
                        let mut args = vec!["uninstall", "-y", scope_flag];
                        if purge {
                            args.push("--delete-data");
                        }
                        args.push(&pkg);
                        let out = Command::new("flatpak").args(&args).output()?;
                        executed_ops += 1;
                        if out.status.success() {
                            freed_bytes = freed_bytes
                                .saturating_add(app.storage.installed_bytes_logical.unwrap_or(0));
                            messages.push(format!("Verified removed Flatpak '{pkg}'"));
                        } else {
                            ok_all = false;
                            messages.push(String::from_utf8_lossy(&out.stderr).trim().to_string());
                        }
                    }
                    InstallationMethod::Pip => {
                        let pkg = app
                            .package_id
                            .clone()
                            .context("missing pip package identifier")?;
                        lu_safety::validate_package_identifier(&pkg)?;
                        let out = Command::new("python3")
                            .args([
                                "-m",
                                "pip",
                                "uninstall",
                                "-y",
                                "--break-system-packages",
                                "--",
                                &pkg,
                            ])
                            .output()?;
                        executed_ops += 1;
                        if out.status.success() {
                            messages.push(format!("Removed pip package '{pkg}'"));
                        } else {
                            ok_all = false;
                            messages.push(String::from_utf8_lossy(&out.stderr).trim().to_string());
                        }
                    }
                    InstallationMethod::NpmGlobal => {
                        let pkg = app
                            .package_id
                            .clone()
                            .context("missing NPM package identifier")?;
                        lu_safety::validate_package_identifier(&pkg)?;
                        let out = Command::new("npm")
                            .args(["uninstall", "-g", "--", &pkg])
                            .output()?;
                        executed_ops += 1;
                        if out.status.success() {
                            messages.push(format!("Removed global NPM package '{pkg}'"));
                        } else {
                            ok_all = false;
                            messages.push(String::from_utf8_lossy(&out.stderr).trim().to_string());
                        }
                    }
                    InstallationMethod::Cargo => {
                        let pkg = app
                            .package_id
                            .clone()
                            .context("missing Cargo crate identifier")?;
                        lu_safety::validate_package_identifier(&pkg)?;
                        let out = Command::new("cargo")
                            .args(["uninstall", "--", &pkg])
                            .output()?;
                        executed_ops += 1;
                        if out.status.success() {
                            messages.push(format!("Removed Cargo binary '{pkg}'"));
                        } else {
                            ok_all = false;
                            messages.push(String::from_utf8_lossy(&out.stderr).trim().to_string());
                        }
                    }
                    InstallationMethod::AppImage
                    | InstallationMethod::BrokenDesktopEntry
                    | InstallationMethod::ManualArchive
                    | InstallationMethod::TarZip
                    | InstallationMethod::ShellScript
                    | InstallationMethod::SourceCompiled
                    | InstallationMethod::Portable => {
                        // Route DEB-backed /opt installs (like AudioRelay -> dpkg:audiorelay)
                        // cleanly through the Polkit helper instead of a no-op file loop.
                        if let Some(pkg) = &app.package_id
                            && !pkg.is_empty()
                        {
                            let (ok, msg) = run_privileged_helper(&serde_json::json!({
                                "action": "remove_apt_package",
                                "package": pkg,
                                "purge": purge,
                            }))?;
                            executed_ops += 1;
                            ok_all &= ok;
                            if ok {
                                freed_bytes = freed_bytes.saturating_add(
                                    app.storage.installed_bytes_logical.unwrap_or(0),
                                );
                            }
                            messages.push(msg);
                        } else {
                            let home = dirs::home_dir();
                            for f in &plan.files_to_remove {
                                let validated =
                                    lu_safety::validate_deletion_path(&f.path, home.as_deref())?;
                                if !validated.exists()
                                    && std::fs::symlink_metadata(&validated).is_err()
                                {
                                    continue;
                                }
                                let is_user_path = home
                                    .as_ref()
                                    .map(|h| validated.starts_with(h))
                                    .unwrap_or(false);
                                if is_user_path {
                                    let meta = std::fs::symlink_metadata(&validated)?;
                                    if meta.file_type().is_symlink() || meta.is_file() {
                                        std::fs::remove_file(&validated)?;
                                    } else if meta.is_dir() {
                                        std::fs::remove_dir_all(&validated)?;
                                    }
                                    if validated.exists()
                                        || std::fs::symlink_metadata(&validated).is_ok()
                                    {
                                        ok_all = false;
                                        messages.push(format!(
                                            "Verification failed: {} still exists",
                                            validated.display()
                                        ));
                                    } else {
                                        executed_ops += 1;
                                        freed_bytes =
                                            freed_bytes.saturating_add(f.size_logical.unwrap_or(0));
                                        messages.push(format!(
                                            "Verified removed {}",
                                            validated.display()
                                        ));
                                    }
                                } else {
                                    let (ok, msg) = run_privileged_helper(&serde_json::json!({
                                        "action": "remove_verified_path",
                                        "path": validated,
                                    }))?;
                                    executed_ops += 1;
                                    ok_all &= ok;
                                    if ok {
                                        freed_bytes =
                                            freed_bytes.saturating_add(f.size_logical.unwrap_or(0));
                                    }
                                    messages.push(msg);
                                }
                            }
                        }
                    }
                    _ => {
                        anyhow::bail!(
                            "Automated execution for {} is not yet enabled; inspect the plan and use its native tool or --dry-run.",
                            app.method.display_name()
                        );
                    }
                }

                // Clean verified user-owned XDG residuals on Complete/Force mode when primary removal succeeded
                if ok_all && matches!(mode, UninstallMode::Complete | UninstallMode::Force) {
                    let home = dirs::home_dir();
                    for f in &plan.files_to_remove {
                        let Some(h) = home.as_ref() else { continue };
                        if !f.path.starts_with(h) {
                            continue;
                        }
                        if let Ok(validated) = lu_safety::validate_deletion_path(&f.path, Some(h))
                            && (validated.exists() || std::fs::symlink_metadata(&validated).is_ok())
                        {
                            let meta = std::fs::symlink_metadata(&validated)?;
                            if meta.file_type().is_symlink() || meta.is_file() {
                                let _ = std::fs::remove_file(&validated);
                            } else if meta.is_dir() {
                                let _ = std::fs::remove_dir_all(&validated);
                            }
                            if !validated.exists() && std::fs::symlink_metadata(&validated).is_err()
                            {
                                executed_ops += 1;
                                freed_bytes =
                                    freed_bytes.saturating_add(f.size_logical.unwrap_or(0));
                                messages.push(format!(
                                    "Removed verified residual {}",
                                    validated.display()
                                ));
                            }
                        }
                    }
                }

                // Clean explicitly user-selected Probable residual paths strictly under $HOME
                if ok_all
                    && !remove_paths.is_empty()
                    && let Some(home) = dirs::home_dir()
                {
                    for raw_p in &remove_paths {
                        let validated = lu_safety::validate_deletion_path(raw_p, Some(&home))?;
                        if !validated.starts_with(&home) {
                            ok_all = false;
                            messages.push(format!(
                                "Refused extra residual path outside home directory: {}",
                                validated.display()
                            ));
                            continue;
                        }
                        if validated.exists() || std::fs::symlink_metadata(&validated).is_ok() {
                            let meta = std::fs::symlink_metadata(&validated)?;
                            if meta.file_type().is_symlink() || meta.is_file() {
                                std::fs::remove_file(&validated)?;
                            } else if meta.is_dir() {
                                std::fs::remove_dir_all(&validated)?;
                            }
                            executed_ops += 1;
                            messages
                                .push(format!("Removed selected residual {}", validated.display()));
                        }
                    }
                }

                // ANTI-FAKE-SUCCESS GUARD: Never report success if zero real actions ran.
                if executed_ops == 0 {
                    ok_all = false;
                    messages.push(
                        "No executable removal action or verified file matched this record; nothing was removed."
                            .into(),
                    );
                }

                if ok_all {
                    let _ = db.delete_application(app.id.as_str());
                }

                let status_label = if ok_all { "succeeded" } else { "failed" };
                db.record_history(
                    app.id.as_str(),
                    &app.name,
                    app.method.slug(),
                    &mode.to_string(),
                    status_label,
                    freed_bytes,
                    &messages.join(" | "),
                )?;
                if cli.json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "ok": ok_all,
                            "status": status_label,
                            "executed_ops": executed_ops,
                            "freed_bytes": freed_bytes,
                            "messages": messages,
                        }))?
                    );
                } else {
                    for msg in &messages {
                        println!("{msg}");
                    }
                }
                if !ok_all {
                    anyhow::bail!("uninstallation failed: {}", messages.join("; "));
                }
            } else if !cli.json {
                println!(
                    "\nNo changes made. Pass --dry-run to preview safely or --yes to execute with Polkit authorization."
                );
            }
        }
        Commands::Leftovers => {
            let items = discovery.find_residuals();
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else if items.is_empty() {
                println!("No residual items detected.");
            } else {
                println!("Detected {} residual item(s):", items.len());
                for item in items {
                    let sz = item
                        .size_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| "n/a".into());
                    println!(
                        "  [{:<22}] {:<32} {:<10} {}",
                        item.kind.to_string(),
                        truncate(&item.identifier, 31),
                        sz,
                        item.description
                    );
                }
            }
        }
        Commands::History { limit } => {
            let entries = db.list_history(limit)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&entries)?);
            } else if entries.is_empty() {
                println!("No uninstallation history recorded yet.");
            } else {
                for e in entries {
                    println!(
                        "{} | {:<10} | {:<8} | {} ({}) — {}",
                        e.executed_at.format("%Y-%m-%d %H:%M"),
                        e.status,
                        e.mode,
                        e.app_name,
                        e.app_id,
                        e.summary
                    );
                }
            }
        }
        Commands::Backups { limit } => {
            let backups = db.list_backups(limit)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&backups)?);
            } else if backups.is_empty() {
                println!("No backups recorded yet.");
            } else {
                for b in backups {
                    println!(
                        "{} | {} | {} | {}",
                        b.created_at.format("%Y-%m-%d %H:%M"),
                        b.id,
                        b.app_id,
                        b.manifest_path.display()
                    );
                }
            }
        }
        Commands::Backup { app_id } => {
            let app = load_or_scan_app(&mut db, &discovery, &app_id)?;
            let mut paths = app.desktop_entries.clone();
            if let Some(dir) = &app.install_dir
                && app.method != InstallationMethod::Snap
            {
                paths.push(dir.clone());
            }
            let rec = lu_backup::write_metadata_snapshot(&xdg.backup_dir, app.id.as_str(), paths)?;
            db.save_backup(&rec)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&rec)?);
            } else {
                println!("Created metadata snapshot backup: {}", rec.id);
                println!("Manifest: {}", rec.manifest_path.display());
            }
        }
        Commands::Restore { backup_id } => {
            let Some(rec) = db.get_backup(&backup_id)? else {
                anyhow::bail!("Backup not found: {backup_id}");
            };
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&rec)?);
            } else {
                println!("Backup ID: {}", rec.id);
                println!("App ID:    {}", rec.app_id);
                println!("Manifest:  {}", rec.manifest_path.display());
                println!("Data Only: {}", rec.contains_data_only);
                println!("Note: Full archive restoration is scheduled for Phase 4.");
            }
        }
    }

    Ok(())
}

fn load_or_scan_app(
    db: &mut Database,
    discovery: &DiscoveryEngine,
    app_id: &str,
) -> Result<ApplicationRecord> {
    if let Some(app) = db.get_application(app_id)? {
        return Ok(app);
    }
    let started = Utc::now();
    let apps = discovery.scan_all(&DiscoveryContext::default())?;
    db.replace_applications(&apps, started, false)?;
    db.get_application(app_id)?
        .with_context(|| format!("application not found: {app_id}"))
}

fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.0} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
