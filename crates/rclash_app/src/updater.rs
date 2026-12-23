//! Stage while the old proxy is live. A separate copy of this executable owns
//! the swap and watches the replacement until it acknowledges a healthy start.
use rclash_backend::app_update::Package;
use rclash_core::{
    config::{AppPaths, Preferences},
    CoreError,
};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub(crate) const RECOVERY_TIMEOUT: Duration = Duration::from_secs(45);
pub(crate) const HELPER_TIMEOUT: Duration = Duration::from_secs(55);
const MAX_LOG_BYTES: u64 = 256 * 1024;
const RENAME_RETRIES: u32 = 60;

const PREFIX: &str = ".rclash-update-";
const EXE: &str = if cfg!(windows) {
    "rclash_app.exe"
} else {
    "Contents/MacOS/rclash_app"
};
const HELPER: &str = if cfg!(windows) {
    "helper.exe"
} else {
    "helper"
};

pub(crate) fn can_install() -> bool {
    static SUPPORTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SUPPORTED.get_or_init(|| installation().is_some())
}

fn valid_root_name(name: &str) -> bool {
    let mut comps = Path::new(name).components();
    matches!(comps.next(), Some(Component::Normal(_)))
        && comps.next().is_none()
        && !name.contains(['/', '\\'])
}

fn installation() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    if cfg!(target_os = "macos") {
        let root = exe.ancestors().nth(EXE.split('/').count())?;
        if root.ends_with("Rclash.app") && exe == root.join(EXE) {
            return Some(root.to_owned());
        }
        return None;
    }
    if cfg!(all(windows, target_arch = "x86_64")) {
        let root = exe.parent()?;
        if exe == root.join(EXE)
            && root.join("Uninstall.exe").is_file()
            && root.parent().is_some()
            && root
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(valid_root_name)
        {
            return Some(root.to_owned());
        }
    }
    None
}

pub(crate) struct Stage {
    dir: tempfile::TempDir,
    pub bundle: PathBuf,
    pub live: PathBuf,
}

pub(crate) struct Handoff {
    child: Child,
    lock: File,
    dir: tempfile::TempDir,
}

fn ensure(ok: bool, message: &str) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other(message))
    }
}

fn update_log_path() -> PathBuf {
    AppPaths::resolve()
        .data_dir
        .join("updates")
        .join("update.log")
}

pub fn log_event(stage: &str, message: impl std::fmt::Display) {
    if cfg!(test) {
        return;
    }
    let path = update_log_path();
    let Some(parent) = path.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    if fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_LOG_BYTES) {
        let prev = path.with_file_name("update.log.prev");
        let _ = fs::remove_file(&prev);
        let _ = fs::rename(&path, &prev);
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let _ = writeln!(
        file,
        "[{}.{:03}] [v{}] [{}] {}",
        ts.as_secs(),
        ts.subsec_millis(),
        env!("CARGO_PKG_VERSION"),
        stage,
        message
    );
}

fn format_io_error(err: &io::Error) -> String {
    match err.raw_os_error() {
        Some(code) => format!("{err} (kind={:?}, os_error={code})", err.kind()),
        None => format!("{err} (kind={:?})", err.kind()),
    }
}

fn is_retryable_windows_os_error(code: Option<i32>) -> bool {
    // ERROR_ACCESS_DENIED (5), ERROR_SHARING_VIOLATION (32), ERROR_LOCK_VIOLATION (33)
    matches!(code, Some(5 | 32 | 33))
}

fn is_retryable_rename_error(err: &io::Error) -> bool {
    err.kind() == io::ErrorKind::PermissionDenied
        || (cfg!(windows) && is_retryable_windows_os_error(err.raw_os_error()))
}

fn rename_backoff(attempt: u32) -> Duration {
    Duration::from_millis((50 + attempt.saturating_mul(15)).min(200) as u64)
}

pub(crate) fn prepare(package: Package) -> Result<Stage, CoreError> {
    let live = installation().ok_or_else(|| CoreError::Unsupported("Manual install".into()))?;
    let root_name = live
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| valid_root_name(n))
        .ok_or_else(|| CoreError::Unsupported("Invalid install directory".into()))?;
    let parent = live.parent().unwrap();
    let dir = tempfile::Builder::new().prefix(PREFIX).tempdir_in(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))?;
    }
    let bundle = dir.path().join(root_name);
    let archive = package.verified_copy(dir.path())?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // NSIS requires /D= to be last, without quotes even when it contains spaces.
        let status = Command::new(&archive)
            .args(["/S", "/RCLASHSTAGE"])
            .raw_arg(format!("/D={}", bundle.display()))
            .status()?;
        ensure(
            status.success() && bundle.join("Uninstall.exe").is_file(),
            "NSIS staging failed",
        )?;
    }
    #[cfg(not(windows))]
    {
        let status = Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(&archive)
            .arg(dir.path())
            .status()?;
        ensure(status.success(), "Bundle extraction failed")?;
        let status = Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&bundle)
            .status()?;
        ensure(status.success(), "Bundle verification failed")?;
    }
    fs::remove_file(archive)?;
    ensure(bundle.join(EXE).is_file(), "Missing staged application")?;
    Ok(Stage { dir, bundle, live })
}

impl Stage {
    pub fn arm(self, version: &str, prefs: &Preferences) -> io::Result<Handoff> {
        let live_name = self
            .live
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| valid_root_name(n))
            .ok_or_else(|| io::Error::other("Invalid install directory"))?
            .to_owned();
        let dir = self.dir;
        let helper = dir.path().join(HELPER);
        fs::copy(std::env::current_exe()?, &helper)?;
        let lock = File::create(dir.path().join("parent"))?;
        lock.lock()?;
        let mut child = Command::new(helper)
            .arg("--update-helper")
            .current_dir(dir.path().parent().unwrap())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let data = serde_json::to_vec(&(version, prefs, live_name)).map_err(io::Error::other)?;
        child.stdin.as_mut().unwrap().write_all(&data)?;
        child.stdin.as_mut().unwrap().write_all(b"\n")?;
        let mut ready = [0];
        child.stdout.take().unwrap().read_exact(&mut ready)?;
        ensure(ready == [1], "Updater failed to start")?;
        Ok(Handoff { child, lock, dir })
    }
}

impl Handoff {
    // The helper first confirms the rollback settings. Only an explicit commit
    // and the OS releasing this lock at process exit can start the swap.
    pub fn commit(mut self) -> io::Result<()> {
        self.child.stdin.take().unwrap().write_all(&[1])?;
        let _ = self.dir.keep();
        std::mem::forget(self.lock);
        Ok(())
    }
}

pub fn run_helper() -> io::Result<()> {
    let helper = std::env::current_exe()?;
    let dir = helper.parent().unwrap();
    ensure(
        helper.ends_with(HELPER) && valid_stage(dir),
        "Invalid update location",
    )?;
    let mut data = String::new();
    io::stdin().read_line(&mut data)?;
    let (version, prefs, live_name): (String, Preferences, String) =
        serde_json::from_str(&data).map_err(io::Error::other)?;
    ensure(valid_root_name(&live_name), "Invalid install directory")?;
    log_event(
        "helper",
        format!(
            "started target=v{version} live_name={live_name} expected={}",
            expected_proxy(&prefs)
        ),
    );
    let live = dir.parent().unwrap().join(&live_name);
    let staged = dir.join(&live_name);
    let lock = File::options()
        .read(true)
        .write(true)
        .open(dir.join("parent"))?;
    ensure(
        live.join(EXE).is_file() && staged.join(EXE).is_file(),
        "Missing executable",
    )?;
    std::io::stdout().write_all(&[1])?;
    std::io::stdout().flush()?;
    let mut commit = [0];
    io::stdin().read_exact(&mut commit)?;
    ensure(commit == [1], "Update cancelled")?;
    let wait_start = Instant::now();
    lock.lock()?;
    drop(lock);
    log_event(
        "helper",
        format!("parent exited after {}ms", wait_start.elapsed().as_millis()),
    );
    let backup = dir.join("previous");
    let swap_start = Instant::now();
    let result = swap(&live, &staged, &backup, || {
        launch(&live, dir, &version, &prefs, false)
    });
    if let Err(err) = result {
        let detail = format_io_error(&err);
        eprintln!("Update failed: {detail}");
        log_event(
            "rollback",
            format!(
                "update failed after {}ms: {detail}",
                swap_start.elapsed().as_millis()
            ),
        );
        // Keep the backup if the OS refused to restore its original name.
        let fallback = if backup.join(EXE).is_file() {
            &backup
        } else {
            &live
        };
        let _ = prefs.save_atomic(&AppPaths::resolve().preferences_file());
        log_event(
            "rollback",
            format!("launching fallback={}", fallback.display()),
        );
        launch(fallback, dir, env!("CARGO_PKG_VERSION"), &prefs, true)?;
        log_event("rollback", "fallback acknowledged ready");
        if fallback == &backup {
            return Err(err);
        }
    } else {
        log_event(
            "helper",
            format!("update succeeded in {}ms", swap_start.elapsed().as_millis()),
        );
    }
    let _ = fs::remove_file(dir.join("parent"));
    let _ = fs::remove_file(dir.join("ready"));
    // Never delete the only copy of an installation on rollback failure.
    if backup.exists() {
        #[cfg(windows)]
        cleanup_windows_install(&backup, &version);
        #[cfg(not(windows))]
        let _ = fs::remove_dir_all(&backup);
    } else {
        let _ = fs::remove_dir_all(&staged);
    }
    #[cfg(not(windows))]
    {
        let _ = fs::remove_file(&helper);
        let _ = fs::remove_dir(dir);
    }
    Ok(())
}

#[cfg(windows)]
fn cleanup_windows_install(backup: &Path, version: &str) {
    use std::os::windows::process::CommandExt;
    // Match the NSIS uninstaller. Retain any extra user files in the backup.
    for file in [
        "rclash_app.exe",
        "rclash_script_runner.exe",
        "rclash_service.exe",
        "Uninstall.exe",
        "Anton-OFL.txt",
        "Concord-LICENSE",
        "Concord-THIRD_PARTY_NOTICES.md",
        "sidecar/concord.exe",
    ] {
        let _ = fs::remove_file(backup.join(file));
    }
    for sub in ["sidecar", "geodb", ""] {
        let _ = fs::remove_dir(backup.join(sub));
    }
    if let Some(system) = std::env::var_os("SystemRoot") {
        let _ = Command::new(PathBuf::from(system).join("System32/reg.exe"))
            .args([
                "add",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Rclash",
                "/v",
                "DisplayVersion",
                "/d",
                version,
                "/f",
                "/reg:32",
            ])
            .creation_flags(0x08000000)
            .stdout(Stdio::null())
            .status();
    }
}

fn valid_stage(dir: &Path) -> bool {
    dir.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with(PREFIX))
}

fn rename(from: &Path, to: &Path) -> io::Result<()> {
    // Windows may briefly hold image files after exit or while antivirus scans the new binary.
    for attempt in 0..RENAME_RETRIES {
        match fs::rename(from, to) {
            Ok(()) => {
                if attempt > 0 {
                    log_event(
                        "swap",
                        format!(
                            "rename succeeded after {} retries: {} -> {}",
                            attempt,
                            from.display(),
                            to.display()
                        ),
                    );
                }
                return Ok(());
            }
            Err(e) if is_retryable_rename_error(&e) => {
                if attempt == 0 {
                    log_event(
                        "swap",
                        format!(
                            "rename retrying {} -> {}: {}",
                            from.display(),
                            to.display(),
                            format_io_error(&e)
                        ),
                    );
                }
                thread::sleep(rename_backoff(attempt));
            }
            Err(e) => {
                log_event(
                    "swap",
                    format!(
                        "rename failed {} -> {}: {}",
                        from.display(),
                        to.display(),
                        format_io_error(&e)
                    ),
                );
                return Err(e);
            }
        }
    }
    let result = fs::rename(from, to);
    if let Err(e) = &result {
        log_event(
            "swap",
            format!(
                "rename exhausted {RENAME_RETRIES} retries {} -> {}: {}",
                from.display(),
                to.display(),
                format_io_error(e)
            ),
        );
    }
    result
}

fn swap(
    live: &Path,
    staged: &Path,
    backup: &Path,
    start: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    rename(live, backup)?;
    if let Err(err) = rename(staged, live) {
        log_event(
            "swap",
            format!(
                "restoring backup after staged rename error: {}",
                format_io_error(&err)
            ),
        );
        if let Err(restore_err) = rename(backup, live) {
            log_event(
                "swap",
                format!(
                    "failed to restore backup: {}",
                    format_io_error(&restore_err)
                ),
            );
        }
        return Err(err);
    }
    if let Err(err) = start() {
        log_event(
            "swap",
            format!(
                "reverting swap after launch error: {}",
                format_io_error(&err)
            ),
        );
        if let Err(revert_err) = rename(live, staged) {
            log_event(
                "swap",
                format!(
                    "failed to move failed build aside: {}",
                    format_io_error(&revert_err)
                ),
            );
        }
        if let Err(restore_err) = rename(backup, live) {
            log_event(
                "swap",
                format!(
                    "failed to restore backup: {}",
                    format_io_error(&restore_err)
                ),
            );
        }
        return Err(err);
    }
    Ok(())
}

fn launch(
    root: &Path,
    dir: &Path,
    version: &str,
    prefs: &Preferences,
    rollback: bool,
) -> io::Result<()> {
    let ready = dir.join("ready");
    let _ = fs::remove_file(&ready);
    let mut command = Command::new(root.join(EXE));
    command
        .arg("--update-resume")
        .arg(dir)
        .arg(expected_proxy(prefs));
    if rollback {
        command.arg("--update-rollback");
    }
    let mut child = command.stdout(Stdio::null()).spawn()?;
    let start = Instant::now();
    log_event(
        "launch",
        format!(
            "spawned pid={} target=v{version} rollback={rollback} exe={}",
            child.id(),
            root.join(EXE).display()
        ),
    );
    loop {
        if let Some(status) = child.try_wait()? {
            let msg = format!(
                "Application exited during startup ({status}) after {}ms",
                start.elapsed().as_millis()
            );
            log_event("launch", &msg);
            return Err(io::Error::other(msg));
        }
        if fs::read_to_string(&ready).is_ok_and(|v| v == version) {
            log_event(
                "launch",
                format!(
                    "target=v{version} rollback={rollback} ready in {}ms",
                    start.elapsed().as_millis()
                ),
            );
            return Ok(());
        }
        if start.elapsed() > HELPER_TIMEOUT {
            let msg = format!(
                "Application did not recover its proxy within {}s (rollback={rollback})",
                HELPER_TIMEOUT.as_secs()
            );
            log_event("launch", &msg);
            // The UI normally quits gracefully after its shorter watchdog.
            // Never terminate the last usable installation.
            if !rollback {
                child.kill()?;
                child.wait()?;
            }
            return Err(io::Error::other(msg));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn expected_proxy(prefs: &Preferences) -> String {
    if prefs.managed_mode_enabled {
        format!(
            "{}-{}-{}-{}",
            prefs.core_engine.binary_stem(),
            prefs.managed_mixed_port,
            prefs.tun_enabled,
            prefs.sysproxy_enabled
        )
    } else {
        "external".into()
    }
}

pub(crate) fn resume_directory(prefs: &Preferences) -> Option<(PathBuf, bool)> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != "--update-resume" {
        return None;
    }
    let dir = PathBuf::from(args.next()?);
    let matches = args.next()?.to_str() == Some(expected_proxy(prefs).as_str());
    (valid_stage(&dir) && dir.join("parent").is_file()).then_some((dir, matches))
}

pub(crate) fn acknowledge(dir: PathBuf) {
    let Ok(mut ready) = File::create_new(dir.join("ready")) else {
        return;
    };
    let _ = ready.write_all(env!("CARGO_PKG_VERSION").as_bytes());
    #[cfg(windows)]
    thread::spawn(move || {
        // The helper cannot unlink its own mapped executable on Windows.
        for _ in 0..60 {
            thread::sleep(Duration::from_millis(500));
            if !dir.join("parent").exists() && fs::remove_file(dir.join(HELPER)).is_ok() {
                let _ = fs::remove_dir(dir);
                break;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reset_configuration_cannot_confirm_a_managed_restart() {
        let mut prefs = Preferences::default();
        prefs.managed_mode_enabled = true;
        prefs.sysproxy_enabled = true;
        let expected = expected_proxy(&prefs);
        assert_ne!(expected, expected_proxy(&Preferences::default()));
        prefs.tun_enabled = true;
        assert_ne!(expected, expected_proxy(&prefs));
        prefs.tun_enabled = false;
        prefs.managed_mixed_port += 1;
        assert_ne!(expected, expected_proxy(&prefs));
    }

    #[test]
    fn recover_both_a_missing_stage_and_a_failed_restart() {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("live");
        let staged = dir.path().join("stage");
        let backup = dir.path().join("backup");
        fs::create_dir(&live).unwrap();
        fs::write(live.join("old"), []).unwrap();
        assert!(swap(&live, &staged, &backup, || Ok(())).is_err());
        assert!(live.join("old").exists());
        fs::create_dir(&staged).unwrap();
        fs::write(staged.join("new"), []).unwrap();
        assert!(swap(&live, &staged, &backup, || Err(io::Error::other("failed"))).is_err());
        assert!(live.join("old").exists() && staged.join("new").exists());
        swap(&live, &staged, &backup, || Ok(())).unwrap();
        assert!(live.join("new").exists() && backup.join("old").exists());
    }

    #[test]
    fn valid_root_name_rejects_traversal_and_accepts_custom_names() {
        assert!(valid_root_name("Rclash"));
        assert!(valid_root_name("My Rclash"));
        assert!(!valid_root_name(""));
        assert!(!valid_root_name(".."));
        assert!(!valid_root_name("."));
        assert!(!valid_root_name("a/b"));
        assert!(!valid_root_name(r"a\b"));
    }

    #[test]
    fn retryable_windows_errors_cover_access_sharing_and_lock_violations() {
        for code in [5, 32, 33] {
            assert!(is_retryable_windows_os_error(Some(code)));
        }
        for code in [2, 3, 87, 183] {
            assert!(!is_retryable_windows_os_error(Some(code)));
        }
        assert!(!is_retryable_windows_os_error(None));
        assert!(is_retryable_rename_error(&io::Error::from(
            io::ErrorKind::PermissionDenied
        )));
    }

    #[test]
    fn helper_timeout_exceeds_app_recovery_timeout() {
        assert!(HELPER_TIMEOUT > RECOVERY_TIMEOUT);
        assert!(HELPER_TIMEOUT - RECOVERY_TIMEOUT >= Duration::from_secs(5));
        assert!(rename_backoff(0) < rename_backoff(5));
        assert!(rename_backoff(100) <= Duration::from_millis(200));
    }
}
