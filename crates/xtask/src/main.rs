use serde::Deserialize;
use std::{
    collections::BTreeSet,
    env,
    ffi::{OsStr, OsString},
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    thread,
};

const UI_TEST_TARGETS: &[&str] = &[
    "-p",
    "riina-ui",
    "-p",
    "riina",
    "--test",
    "headless_visual",
    "--test",
    "quick_settings_input",
];
const BROWSER_TEST: &str = "scripts/tests/browser-extension.test.mjs";
/// Exact eight-line clone share allowed in production Rust. Lower it when a
/// change removes clones; never raise it to admit new ones.
const DUPLICATION_LIMIT: &str = "0.20";
/// Targets that must stay Clippy-clean. The host target is covered by the
/// ordinary gate; the others are source checks only.
const LINT_TARGETS: &[&str] = &[
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
];
/// Host and target pairs whose build scripts cannot run without a target
/// system root. The Linux CI job lints these targets on a Linux host.
const SYSROOT_TARGETS: &[(&str, &str, &str)] = &[(
    "windows",
    "x86_64-unknown-linux-gnu",
    "glib-sys, gobject-sys, gio-sys and yeslogic-fontconfig-sys locate GTK and \
     fontconfig through pkg-config, which needs a Linux system root \
     (PKG_CONFIG_SYSROOT_DIR)",
)];

fn main() -> ExitCode {
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    if let Err(error) = run_task(&arguments) {
        let _ = writeln!(io::stderr().lock(), "{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn run_task(arguments: &[OsString]) -> Result<(), String> {
    if let [command, zig, target, arguments @ ..] = arguments
        && command == "zig-cc"
    {
        return zig_cc(zig, target, arguments);
    }
    // A shared Cargo target can reuse an xtask executable built in a different
    // worktree. Resolve the workspace from the invocation directory.
    let invocation = env::current_dir().map_err(|error| error.to_string())?;
    let workspace = find_workspace(&invocation)?;
    let root = &workspace.workspace_root;
    match arguments {
        [command] if command == "check" => check(root),
        [command, flag] if command == "check" && flag == "--targets" => check_targets(root),
        [command, flag] if command == "check" && flag == "--fast" => {
            fast_check(&workspace, OsStr::new("HEAD"))
        }
        [command, flag, option, base]
            if command == "check" && flag == "--fast" && option == "--base" =>
        {
            fast_check(&workspace, base)
        }
        [command] if command == "ui" => ui(root),
        [command] if command == "native" => native(root, None),
        [command, filter] if command == "native" => native(root, Some(filter)),
        [command] if command == "coverage" => coverage(root),
        _ => Err(
            "Usage: cargo xtask {check [--fast [--base <revision>]|--targets]|ui|native [filter]|coverage}"
                .into(),
        ),
    }
}

fn check(root: &Path) -> Result<(), String> {
    cargo(root, &["fmt", "--all", "--", "--check"])?;
    python(root, &["scripts/check-line-length.py"])?;
    with_repository_checks(|| check_rust(root), || check_repository(root))
}

fn with_repository_checks(
    rust: impl FnOnce() -> Result<(), String>,
    repository: impl FnOnce() -> Result<(), String> + Send,
) -> Result<(), String> {
    // The repository checks don't touch Cargo's build directory. Keep the two
    // Cargo commands in order so they can reuse the same target cache.
    thread::scope(|scope| {
        let repository = scope.spawn(repository);
        let rust = rust();
        let repository = repository
            .join()
            .map_err(|_| "Repository checks stopped unexpectedly".to_owned())?;
        match (rust, repository) {
            (Err(rust), Err(repository)) => Err(format!("{rust}\n{repository}")),
            (rust, repository) => rust.and(repository),
        }
    })
}

fn check_rust(root: &Path) -> Result<(), String> {
    cargo(
        root,
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    cargo(root, &["test", "--workspace", "--locked", "--no-fail-fast"])
}

fn check_repository(root: &Path) -> Result<(), String> {
    python(root, &["scripts/check-settings-navigation.py"])?;
    source_ratchets(root, None)?;
    browser_tests(root)?;
    script_tests(root)?;
    for script in [
        "scripts/check-parity.py",
        "scripts/check-fixtures.py",
        "scripts/check-assets.py",
    ] {
        python(root, &[script])?;
    }
    Ok(())
}

fn fast_check(workspace: &Workspace, base: &OsStr) -> Result<(), String> {
    let root = &workspace.workspace_root;
    let files = changed_files(root, base)?;
    cargo(root, &["fmt", "--all", "--", "--check"])?;
    python(
        root,
        &[
            OsStr::new("scripts/check-line-length.py"),
            OsStr::new("--baseline"),
            base,
        ],
    )?;
    with_repository_checks(
        || check_affected_rust(workspace, &files),
        || check_affected_repository(root, &files, base),
    )?;
    if files.iter().any(|path| platform_source(root, path)) {
        check_targets(root)?;
    }
    Ok(())
}

/// Enforce the duplication and platform-boundary ratchets. With a base
/// revision the boundary allow-list may not gain entries since that revision.
fn source_ratchets(root: &Path, base: Option<&OsStr>) -> Result<(), String> {
    python(
        root,
        &[
            "scripts/check-duplication.py",
            "--max-share",
            DUPLICATION_LIMIT,
        ],
    )?;
    let mut boundary = vec![OsStr::new("scripts/check-platform-boundary.py")];
    if let Some(base) = base {
        boundary.extend([OsStr::new("--baseline"), base]);
    }
    python(root, &boundary)
}

fn ratchet_input(path: &Path) -> bool {
    path.starts_with("crates")
        || path == Path::new("scripts/check-duplication.py")
        || path == Path::new("scripts/duplication-exclusions.txt")
        || path == Path::new("scripts/check-platform-boundary.py")
        || path == Path::new("scripts/platform-boundary-allowlist.txt")
}

/// Changes that can break another operating system's build: platform modules
/// and any file holding an operating-system conditional.
fn platform_source(root: &Path, path: &Path) -> bool {
    if path.extension() != Some(OsStr::new("rs")) {
        return false;
    }
    path.starts_with("crates/app/src/platform")
        || std::fs::read_to_string(root.join(path)).is_ok_and(|source| source.contains("target_os"))
}

/// Run strict Clippy for every lint target other than the host. Targets
/// whose standard library is not installed are skipped with the command
/// that installs them. This checks source only; nothing runs on the target.
fn check_targets(root: &Path) -> Result<(), String> {
    let host = host_triple(root)?;
    let sysroot = PathBuf::from(
        String::from_utf8(captured(
            Command::new(rustc_program())
                .current_dir(root)
                .args(["--print", "sysroot"]),
        )?)
        .map_err(|error| format!("Invalid rustc sysroot: {error}"))?
        .trim(),
    );
    let mut failures = Vec::new();
    for target in LINT_TARGETS
        .iter()
        .copied()
        .filter(|target| *target != host)
    {
        if !sysroot
            .join("lib/rustlib")
            .join(target)
            .join("lib")
            .is_dir()
        {
            writeln!(
                io::stderr().lock(),
                "Skipping {target}: its standard library is not installed. \
                 Run `rustup target add {target}` to lint it."
            )
            .map_err(|error| error.to_string())?;
            continue;
        }
        if let Some(reason) = sysroot_requirement(&host, target) {
            writeln!(
                io::stderr().lock(),
                "Skipping {target} from this host: {reason}."
            )
            .map_err(|error| error.to_string())?;
            continue;
        }
        let mut command = Command::new(cargo_program());
        command.current_dir(root).args([
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--target",
            target,
            "--",
            "-D",
            "warnings",
        ]);
        configure_foreign_c_compiler(root, &host, target, &mut command)?;
        if let Err(error) = run(&mut command) {
            failures.push(format!("{target}: {error}"));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Cross-target lint failed. A build script that could not run for the \
             target names its crate above. For a missing C compiler, set \
             CC_<target> and AR_<target>, or RIINA_ZIG to a Zig executable.\n{}",
            failures.join("\n")
        ))
    }
}

fn sysroot_requirement(host: &str, target: &str) -> Option<&'static str> {
    if env::var_os("PKG_CONFIG_SYSROOT_DIR").is_some() {
        return None;
    }
    SYSROOT_TARGETS
        .iter()
        .find(|(host_os, blocked, _)| *blocked == target && host.contains(host_os))
        .map(|(_, _, reason)| *reason)
}

fn host_triple(root: &Path) -> Result<String, String> {
    let version = String::from_utf8(captured(
        Command::new(rustc_program()).current_dir(root).arg("-vV"),
    )?)
    .map_err(|error| format!("Invalid rustc version output: {error}"))?;
    version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .map(str::to_owned)
        .ok_or_else(|| "rustc did not report its host target".to_owned())
}

/// C build scripts in the Apple and Linux dependency graphs need a compiler
/// for the target. When none is configured, use Zig's C compiler through small
/// wrapper scripts, as recorded for the Apple Silicon check from Windows.
fn configure_foreign_c_compiler(
    root: &Path,
    host: &str,
    target: &str,
    command: &mut Command,
) -> Result<(), String> {
    let variable = target.replace('-', "_");
    let zig_target = match target {
        "aarch64-apple-darwin" => "aarch64-macos",
        "x86_64-apple-darwin" => "x86_64-macos",
        "x86_64-unknown-linux-gnu" => "x86_64-linux-gnu",
        _ => return Ok(()),
    };
    if host.split('-').nth(2) == target.split('-').nth(2)
        || env::var_os(format!("CC_{variable}")).is_some()
    {
        return Ok(());
    }
    let Some(zig) = zig_program() else {
        return Ok(());
    };
    let directory = root.join("target/xtask/cross-cc");
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create {}: {error}", directory.display()))?;
    // Run a copy so rebuilding xtask cannot replace the executable mid-lint.
    let current = env::current_exe().map_err(|error| format!("Could not locate xtask: {error}"))?;
    let filter = directory.join(format!("xtask-cc{}", env::consts::EXE_SUFFIX));
    std::fs::copy(&current, &filter)
        .map_err(|error| format!("Could not copy xtask to {}: {error}", filter.display()))?;
    let zig = zig.to_string_lossy();
    let compiler = format!("\"{}\" zig-cc \"{zig}\" {zig_target}", filter.display());
    let archiver = format!("\"{zig}\" ar");
    for (tool, program) in [("cc", compiler), ("ar", archiver)] {
        let wrapper = write_wrapper(&directory, &format!("{target}-{tool}"), &program)?;
        command.env(format!("{}_{variable}", tool.to_uppercase()), wrapper);
    }
    Ok(())
}

/// Compile with Zig for a foreign target. The `cc` crate adds an LLVM
/// `--target=` that Zig reads as its own target syntax, so it is replaced
/// by Zig's equivalent.
fn zig_cc(zig: &OsStr, target: &OsStr, arguments: &[OsString]) -> Result<(), String> {
    let status = Command::new(zig)
        .args([OsStr::new("cc"), OsStr::new("-target"), target])
        .args(
            arguments
                .iter()
                .filter(|argument| !argument.to_string_lossy().starts_with("--target=")),
        )
        .status()
        .map_err(|error| format!("Could not run Zig: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Zig C compiler failed ({status})"))
    }
}

fn zig_program() -> Option<OsString> {
    let zig = env::var_os("RIINA_ZIG").unwrap_or_else(|| "zig".into());
    Command::new(&zig)
        .arg("version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|_| zig)
}

fn write_wrapper(directory: &Path, name: &str, program: &str) -> Result<PathBuf, String> {
    let (path, contents) = if cfg!(windows) {
        (
            directory.join(format!("{name}.cmd")),
            format!("@echo off\r\n{program} %*\r\n"),
        )
    } else {
        (
            directory.join(name),
            format!("#!/bin/sh\nexec {program} \"$@\"\n"),
        )
    };
    std::fs::write(&path, contents)
        .map_err(|error| format!("Could not write {}: {error}", path.display()))?;
    make_executable(&path)?;
    Ok(path)
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .map_err(|error| format!("Could not mark {} executable: {error}", path.display()))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<(), String> {
    Ok(())
}

fn rustc_program() -> OsString {
    env::var_os("RUSTC").unwrap_or_else(|| "rustc".into())
}

fn check_affected_repository(
    root: &Path,
    files: &BTreeSet<PathBuf>,
    base: &OsStr,
) -> Result<(), String> {
    if files.iter().any(|path| ratchet_input(path)) {
        source_ratchets(root, Some(base))?;
    }
    if files.iter().any(|path| {
        path.starts_with("crates/ui/ui")
            || path == Path::new("crates/app/src/settings_search.rs")
            || path == Path::new("scripts/check-settings-navigation.py")
    }) {
        python(root, &["scripts/check-settings-navigation.py"])?;
    }
    if files.iter().any(|path| browser_test_input(path)) {
        browser_tests(root)?;
    }
    if files.iter().any(|path| script_test_input(path)) {
        script_tests(root)?;
    }
    if files.iter().any(|path| parity_test_input(path)) {
        python(root, &["scripts/check-parity.py"])?;
    } else if files.iter().any(|path| visual_evidence_test_input(path)) {
        python(root, &["scripts/check-parity.py", "--visual-only"])?;
    }
    if files.iter().any(|path| path.starts_with("assets")) {
        python(root, &["scripts/check-assets.py"])?;
    }
    if files.iter().any(|path| path.starts_with("tests/fixtures")) {
        python(root, &["scripts/check-fixtures.py"])?;
    }
    Ok(())
}

fn check_affected_rust(workspace: &Workspace, files: &BTreeSet<PathBuf>) -> Result<(), String> {
    let root = &workspace.workspace_root;
    let workspace_wide = files.iter().any(|path| shared_build_input(path));
    let mut selected = Vec::new();
    let packages;
    if workspace_wide {
        selected.push("--workspace");
    } else {
        let mut changed = workspace.affected_packages(files);
        if include_ui_consumers(&mut changed, files) {
            return check_ui(root);
        }
        if changed.is_empty() {
            return if files.is_empty() {
                cargo(root, &["test", "-p", "riina-core", "--locked"])
            } else {
                Ok(())
            };
        }
        packages = changed;
        for package in &packages {
            selected.extend(["-p", package.as_str()]);
        }
    }
    let mut lint = vec!["clippy", "--all-targets", "--locked"];
    lint.extend(&selected);
    lint.extend(["--", "-D", "warnings"]);
    cargo(root, &lint)?;
    let mut tests = vec!["test", "--locked", "--no-fail-fast"];
    tests.extend(selected);
    cargo(root, &tests)
}

fn script_tests(root: &Path) -> Result<(), String> {
    python(
        root,
        &[
            "-m",
            "unittest",
            "discover",
            "-s",
            "scripts/tests",
            "-p",
            "test_*.py",
        ],
    )
}

fn browser_tests(root: &Path) -> Result<(), String> {
    run(Command::new("node")
        .current_dir(root)
        .args(["--test", BROWSER_TEST]))
}

fn browser_test_input(path: &Path) -> bool {
    path.starts_with("browser") || path == Path::new(BROWSER_TEST)
}

fn script_test_input(path: &Path) -> bool {
    (path.starts_with("scripts") && path != Path::new(BROWSER_TEST))
        || path.starts_with(".github/workflows")
}

fn parity_test_input(path: &Path) -> bool {
    path == Path::new("docs/parity.csv")
        || path == Path::new("docs/visual-reference-audit.csv")
        || path == Path::new("tests/visual/reference-identities.csv")
        || path == Path::new("scripts/check-parity.py")
        || path.starts_with("reference/iina-upstream")
}

fn visual_evidence_test_input(path: &Path) -> bool {
    path == Path::new("docs/verification.md")
        || (path.parent() == Some(Path::new("tests/visual"))
            && path.extension() == Some(OsStr::new("json")))
}

fn ui(root: &Path) -> Result<(), String> {
    python(root, &["scripts/check-settings-navigation.py"])?;
    test_ui(root)
}

fn check_ui(root: &Path) -> Result<(), String> {
    let mut lint = vec!["clippy", "--locked", "--lib"];
    lint.extend_from_slice(UI_TEST_TARGETS);
    lint.extend(["--", "-D", "warnings"]);
    cargo(root, &lint)?;
    test_ui(root)
}

fn test_ui(root: &Path) -> Result<(), String> {
    let mut tests = vec!["test", "--locked", "--no-fail-fast"];
    tests.extend_from_slice(UI_TEST_TARGETS);
    cargo(root, &tests)
}

fn include_ui_consumers(packages: &mut BTreeSet<String>, files: &BTreeSet<PathBuf>) -> bool {
    // On Windows the pixel tests enable additional Slint font features. Keep
    // app and widget checks on the same build graph so switching scopes reuses it.
    if packages.contains("riina")
        || files
            .iter()
            .any(|path| path.starts_with("tests/visual/headless"))
    {
        packages.insert("riina-ui".to_owned());
    }
    let ui_source_changed = files.iter().any(|path| {
        path.starts_with("crates/ui/ui")
            || path.starts_with("crates/ui/src")
            || path.starts_with("crates/ui/translations")
            || path == Path::new("crates/ui/build.rs")
            || path == Path::new("crates/ui/Cargo.toml")
    });
    let widget_tests_changed = files.iter().any(|path| is_app_widget_test(path));
    if !ui_source_changed && !widget_tests_changed {
        return false;
    }
    // The widget tests compile the application library. Run the app unit
    // harness as well when its source, build inputs or other tests change.
    if packages
        .iter()
        .all(|package| matches!(package.as_str(), "riina" | "riina-ui"))
        && !files
            .iter()
            .any(|path| path.starts_with("crates/app") && !is_app_widget_test(path))
    {
        return true;
    }
    if ui_source_changed {
        packages.insert("riina".to_owned());
    }
    if widget_tests_changed {
        packages.insert("riina-ui".to_owned());
    }
    false
}

fn is_app_widget_test(path: &Path) -> bool {
    path == Path::new("crates/app/tests/quick_settings_input.rs")
        || path.starts_with("crates/app/tests/quick_settings")
        || path.starts_with("crates/app/tests/widgets")
}

fn shared_build_input(path: &Path) -> bool {
    path.starts_with(".cargo")
        || (path.starts_with("assets") && path != Path::new("assets/provenance.json"))
        || path.starts_with("crates/test-support")
        || path.starts_with("tests/fixtures")
        || [
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
            "clippy.toml",
        ]
        .iter()
        .any(|name| path == Path::new(name))
}

fn changed_files(root: &Path, base: &OsStr) -> Result<BTreeSet<PathBuf>, String> {
    let mut files = captured(
        Command::new("git")
            .current_dir(root)
            .args([
                "diff",
                "--name-only",
                "--no-renames",
                "-z",
                "--end-of-options",
            ])
            .arg(base)
            .arg("--"),
    )?;
    files.extend(captured(Command::new("git").current_dir(root).args([
        "ls-files",
        "--others",
        "--exclude-standard",
        "-z",
    ]))?);
    let names = String::from_utf8(files)
        .map_err(|error| format!("Invalid UTF-8 path from Git: {error}"))?;
    Ok(names
        .split('\0')
        .filter(|name| !name.is_empty())
        .map(PathBuf::from)
        .collect())
}

#[derive(Deserialize)]
struct Workspace {
    workspace_root: PathBuf,
    workspace_members: BTreeSet<String>,
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    manifest_path: PathBuf,
    dependencies: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    path: Option<PathBuf>,
}

impl Workspace {
    fn affected_packages(&self, files: &BTreeSet<PathBuf>) -> BTreeSet<String> {
        let members: Vec<_> = self
            .packages
            .iter()
            .filter(|package| self.workspace_members.contains(&package.id))
            .filter_map(|package| {
                let directory = package.manifest_path.parent()?;
                let relative = directory.strip_prefix(&self.workspace_root).ok()?;
                Some((package, directory, relative))
            })
            .collect();
        let mut selected = BTreeSet::new();
        let mut changed_dependencies = BTreeSet::new();
        for (package, directory, relative) in &members {
            for file in files {
                if let Ok(member_path) = file.strip_prefix(relative) {
                    selected.insert(package.name.clone());
                    if member_path.starts_with("src")
                        || member_path == Path::new("Cargo.toml")
                        || member_path == Path::new("build.rs")
                    {
                        changed_dependencies.insert(*directory);
                    }
                }
            }
        }
        // Slint inputs live outside src and use the focused widget/visual route.
        // Other crate API changes also compile and exercise workspace consumers.
        loop {
            let previous_count = changed_dependencies.len();
            for (package, directory, _) in &members {
                if !changed_dependencies.contains(directory)
                    && package.dependencies.iter().any(|dependency| {
                        dependency
                            .path
                            .as_deref()
                            .is_some_and(|path| changed_dependencies.contains(path))
                    })
                {
                    selected.insert(package.name.clone());
                    changed_dependencies.insert(*directory);
                }
            }
            if changed_dependencies.len() == previous_count {
                break;
            }
        }
        selected
    }
}

fn find_workspace(invocation: &Path) -> Result<Workspace, String> {
    let output = captured(Command::new(cargo_program()).current_dir(invocation).args([
        "metadata",
        "--no-deps",
        "--format-version",
        "1",
        "--locked",
    ]))?;
    let workspace: Workspace = serde_json::from_slice(&output)
        .map_err(|error| format!("Could not read Cargo workspace metadata: {error}"))?;
    let task_manifest = workspace.workspace_root.join("crates/xtask/Cargo.toml");
    if !workspace
        .packages
        .iter()
        .any(|package| package.name == "xtask" && package.manifest_path == task_manifest)
    {
        return Err("Run this command from the Riina workspace".into());
    }
    Ok(workspace)
}

fn native(root: &Path, filter: Option<&OsStr>) -> Result<(), String> {
    let library = env::var_os("RIINA_TEST_MPV_LIBRARY")
        .map(PathBuf::from)
        .or_else(|| cfg!(windows).then(|| root.join("tools/mpv/libmpv-2.dll")))
        .ok_or("Set RIINA_TEST_MPV_LIBRARY to a provisioned libmpv library.")?;
    let library = library
        .canonicalize()
        .map_err(|error| format!("Could not find libmpv at {}: {error}", library.display()))?;
    // Each engine can start decoder and encoder threads of its own.
    let threads = test_threads(if cfg!(windows) { 4 } else { 1 });
    let mut command = Command::new(cargo_program());
    command
        .current_dir(root)
        .env("RIINA_TEST_MPV_LIBRARY", library)
        .env("RIINA_TEST_MPV_AUDIO_OUTPUT", "null")
        .env("RUST_TEST_THREADS", threads)
        .args([
            "test",
            "--workspace",
            "--test",
            "native",
            "--locked",
            "--",
            "--ignored",
        ]);
    command.args(filter);
    run(&mut command)
}

fn coverage(root: &Path) -> Result<(), String> {
    let tool = Command::new(cargo_program())
        .current_dir(root)
        .args(["llvm-cov", "--version"])
        .output()
        .map_err(|error| format!("Could not check for cargo-llvm-cov: {error}"))?;
    if !tool.status.success() {
        return Err(
            "Coverage requires cargo-llvm-cov and the pinned toolchain's llvm-tools component."
                .into(),
        );
    }
    let target =
        env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), |path| root.join(path));
    let directory = target.join("riina-coverage");
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create {}: {error}", directory.display()))?;
    let report = directory.join("workspace.json");
    run(Command::new(cargo_program())
        .current_dir(root)
        .args([
            "llvm-cov",
            "--workspace",
            "--locked",
            "--json",
            "--output-path",
        ])
        .arg(&report))?;
    let executable = if cfg!(windows) { "python" } else { "python3" };
    run(Command::new(executable)
        .current_dir(root)
        .arg("scripts/summarize-coverage.py")
        .arg(report))
}

fn cargo_program() -> OsString {
    env::var_os("CARGO").unwrap_or_else(|| "cargo".into())
}

fn cargo(root: &Path, arguments: &[&str]) -> Result<(), String> {
    let mut command = Command::new(cargo_program());
    command.current_dir(root).args(arguments);
    if cfg!(windows) && arguments.first() == Some(&"test") {
        command.env("RUST_TEST_THREADS", test_threads(4));
    }
    run(&mut command)
}

fn test_threads(limit: usize) -> OsString {
    env::var_os("RUST_TEST_THREADS").unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map_or(1, |available| available.get().min(limit))
            .to_string()
            .into()
    })
}

fn python(root: &Path, arguments: &[impl AsRef<OsStr>]) -> Result<(), String> {
    let executable = if cfg!(windows) { "python" } else { "python3" };
    run(Command::new(executable).current_dir(root).args(arguments))
}

fn run(command: &mut Command) -> Result<(), String> {
    let invocation = command
        .get_args()
        .map(OsStr::to_string_lossy)
        .collect::<Vec<_>>()
        .join(" ");
    writeln!(
        io::stderr().lock(),
        "> {} {invocation}",
        command.get_program().to_string_lossy()
    )
    .map_err(|error| error.to_string())?;
    let status = command
        .status()
        .map_err(|error| format!("Could not run {command:?}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Check failed ({status}): {invocation}"))
    }
}

fn captured(command: &mut Command) -> Result<Vec<u8>, String> {
    let output = command
        .output()
        .map_err(|error| format!("Could not run {command:?}: {error}"))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "{command:?} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod scope_tests {
    use super::*;

    #[test]
    fn ui_source_alone_runs_the_visual_and_interaction_targets() {
        for source in [
            "crates/ui/ui/player.slint",
            "crates/ui/src/lib.rs",
            "crates/ui/translations/ru/LC_MESSAGES/riina-ui.po",
            "crates/ui/build.rs",
            "crates/ui/Cargo.toml",
        ] {
            let mut packages = BTreeSet::from(["riina-ui".to_owned()]);
            assert!(include_ui_consumers(
                &mut packages,
                &BTreeSet::from([source.into()])
            ));
            assert_eq!(packages, BTreeSet::from(["riina-ui".to_owned()]));
        }
    }

    #[test]
    fn ui_and_other_source_changes_include_the_app_in_the_same_batch() {
        let mut packages = BTreeSet::from(["riina-core".to_owned(), "riina-ui".to_owned()]);
        let files = BTreeSet::from([
            PathBuf::from("crates/ui/ui/player.slint"),
            PathBuf::from("crates/core/src/playback.rs"),
        ]);
        assert!(!include_ui_consumers(&mut packages, &files));
        assert_eq!(
            packages,
            BTreeSet::from([
                "riina".to_owned(),
                "riina-core".to_owned(),
                "riina-ui".to_owned()
            ])
        );
    }

    #[test]
    fn app_source_edits_run_the_app_and_ui_on_the_widget_build_graph() {
        let mut packages = BTreeSet::from(["riina".to_owned()]);
        let files = BTreeSet::from([PathBuf::from("crates/app/src/player/player_ui.rs")]);
        assert!(!include_ui_consumers(&mut packages, &files));
        assert_eq!(
            packages,
            BTreeSet::from(["riina".to_owned(), "riina-ui".to_owned()])
        );
    }

    #[test]
    fn widget_test_edits_keep_the_group_focused_until_app_source_changes() {
        let mut packages = BTreeSet::from(["riina".to_owned()]);
        let mut files = BTreeSet::from([
            PathBuf::from("crates/app/tests/quick_settings/workflows.rs"),
            PathBuf::from("crates/app/tests/widgets/settings_navigation.rs"),
        ]);
        assert!(include_ui_consumers(&mut packages, &files));
        files.insert(PathBuf::from("crates/ui/ui/player.slint"));
        packages.insert("riina-ui".to_owned());
        assert!(include_ui_consumers(&mut packages, &files));
        files.insert(PathBuf::from("crates/app/src/player/player_ui.rs"));
        assert!(!include_ui_consumers(&mut packages, &files));
    }

    #[test]
    fn mixed_widget_edits_still_select_the_ui_pixel_tests() {
        let mut packages = BTreeSet::from(["riina".to_owned(), "xtask".to_owned()]);
        let files = BTreeSet::from([
            PathBuf::from("crates/app/tests/quick_settings/workflows.rs"),
            PathBuf::from("crates/xtask/src/main.rs"),
        ]);
        assert!(!include_ui_consumers(&mut packages, &files));
        assert_eq!(
            packages,
            BTreeSet::from([
                "riina".to_owned(),
                "riina-ui".to_owned(),
                "xtask".to_owned()
            ])
        );
    }

    #[test]
    fn visual_test_and_baseline_edits_stay_in_the_ui_crate() {
        let mut packages = BTreeSet::new();
        let files = BTreeSet::from([
            PathBuf::from("crates/ui/tests/headless_visual.rs"),
            PathBuf::from("tests/visual/headless/windows/player-playing.png"),
        ]);
        assert!(!include_ui_consumers(&mut packages, &files));
        assert_eq!(packages, BTreeSet::from(["riina-ui".to_owned()]));
    }

    #[test]
    fn shared_source_selects_consumers_while_test_edits_stay_local() {
        let task_crate = env::current_dir().unwrap();
        let workspace = find_workspace(&task_crate).unwrap();
        assert_eq!(workspace.workspace_root.join("crates/xtask"), task_crate);
        for (path, expected) in [
            (
                "crates/core/src/command.rs",
                &["riina", "riina-core", "riina-mpv"][..],
            ),
            ("crates/mpv/src/worker.rs", &["riina", "riina-mpv"][..]),
            ("crates/mpv/tests/native/main.rs", &["riina-mpv"][..]),
        ] {
            let packages = workspace.affected_packages(&BTreeSet::from([path.into()]));
            assert!(
                packages
                    .iter()
                    .map(String::as_str)
                    .eq(expected.iter().copied()),
                "{path}: {packages:?}"
            );
        }
    }

    #[test]
    fn platform_modules_and_os_conditionals_select_the_cross_target_lint() {
        let root = env::temp_dir().join(format!("riina-xtask-targets-{}", std::process::id()));
        let source = root.join("crates/core/src");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(
            source.join("a.rs"),
            "#[cfg(target_os = \"linux\")]\nfn a() {}\n",
        )
        .unwrap();
        std::fs::write(source.join("b.rs"), "fn b() {}\n").unwrap();
        std::fs::write(source.join("c.md"), "target_os\n").unwrap();
        assert!(platform_source(
            &root,
            Path::new("crates/app/src/platform/moved.rs")
        ));
        assert!(platform_source(&root, Path::new("crates/core/src/a.rs")));
        assert!(!platform_source(&root, Path::new("crates/core/src/b.rs")));
        assert!(!platform_source(&root, Path::new("crates/core/src/c.md")));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn linux_is_linted_from_windows_only_with_a_system_root() {
        if env::var_os("PKG_CONFIG_SYSROOT_DIR").is_none() {
            assert!(
                sysroot_requirement("x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu").is_some()
            );
        }
        for (host, target) in [
            ("x86_64-pc-windows-msvc", "aarch64-apple-darwin"),
            ("x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"),
            ("aarch64-apple-darwin", "x86_64-unknown-linux-gnu"),
        ] {
            assert_eq!(
                sysroot_requirement(host, target),
                None,
                "{host} -> {target}"
            );
        }
    }

    #[test]
    fn source_and_ratchet_inputs_run_the_ratchets() {
        for name in [
            "crates/ui/ui/player.slint",
            "crates/core/src/lib.rs",
            "scripts/check-duplication.py",
            "scripts/platform-boundary-allowlist.txt",
        ] {
            assert!(ratchet_input(Path::new(name)), "{name}");
        }
        assert!(!ratchet_input(Path::new("docs/status.md")));
        assert!(!ratchet_input(Path::new("scripts/check-parity.py")));
    }

    #[test]
    fn asset_manifest_edits_only_need_asset_validation() {
        assert!(!shared_build_input(Path::new("assets/provenance.json")));
        assert!(shared_build_input(Path::new("assets/icons/chapters.svg")));
    }

    #[test]
    fn parity_inputs_select_ledger_validation_without_a_workspace_build() {
        for name in [
            "docs/parity.csv",
            "docs/visual-reference-audit.csv",
            "tests/visual/reference-identities.csv",
            "reference/iina-upstream",
            "scripts/check-parity.py",
        ] {
            let path = Path::new(name);
            assert!(parity_test_input(path));
            assert!(!shared_build_input(path));
        }
        for name in [
            "docs/verification.md",
            "tests/visual/windows-workflows-2026-10-20.json",
        ] {
            let path = Path::new(name);
            assert!(visual_evidence_test_input(path));
            assert!(!parity_test_input(path));
            assert!(!shared_build_input(path));
        }
        assert!(!parity_test_input(Path::new("docs/status.md")));
    }

    #[test]
    fn browser_only_edits_select_the_browser_suite() {
        for name in ["browser/open-in-riina/handoff.js", BROWSER_TEST] {
            let path = Path::new(name);
            assert!(browser_test_input(path));
            assert!(!script_test_input(path));
        }
        let packaging = Path::new("scripts/package-macos-app.py");
        assert!(!browser_test_input(packaging));
        assert!(script_test_input(packaging));
        assert!(!browser_test_input(Path::new("crates/core/src/lib.rs")));
    }
}
