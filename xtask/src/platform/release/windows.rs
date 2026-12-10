//! Windows: the `.exe` of `tauri build` started on a runner; the profile is the Known Folders `RoamingAppData` and
//! `LocalAppData`. Its installer comes from `cargo xtask bundle`, signed with Artifact Signing by `signtool` and the
//! signing client (`bundle --signed`; platform/authenticode.rs), and is opened and checked by `release check-installer`
//! with 7-Zip, `signtool verify` and `Get-AuthenticodeSignature`.

use std::fs;
use std::path::{Path, PathBuf};

use super::Os;
use crate::platform::authenticode;
use crate::util::{ensure, files, fresh_dir, name, product_name, required_env, target_dir, work, write, Channel, Cmd};
use crate::Result;

/// The app's identifier: the folder Tauri creates under each Known Folder.
const IDENTIFIER: &str = "ai.sidevoice.desktop";

pub struct Native;

impl Os for Native {
    fn app_binary() -> Option<PathBuf> {
        Some(target_dir().join("release/sidevoice-desktop.exe"))
    }

    /// Tauri resolves settings and webview data from the Known Folders, not from environment overrides, and a person's
    /// profile is never deleted.
    fn require_fresh_profile() -> Result<()> {
        // `dirs` resolves both through `SHGetKnownFolderPath`.
        for (name, root) in [("RoamingAppData", dirs::config_dir()), ("LocalAppData", dirs::data_local_dir())] {
            let root = root.ok_or_else(|| format!("Cannot resolve {name}"))?;
            let profile = root.join(IDENTIFIER);
            if profile.exists() {
                return Err(format!(
                    "windows first-open requires a fresh runner: {} already exists",
                    profile.display()
                ));
            }
        }
        Ok(())
    }

    /// The signing client's metadata.json, written to target/xtask/sign, and the bundler's `signCommand` naming it, the
    /// SDK's signtool and the client's dlib.
    fn installer_signing() -> Result<String> {
        let signtool = signtool()?;
        let dlib = PathBuf::from(required_env(authenticode::DLIB)?);
        ensure(dlib.is_file(), format!("{}: {} is not there", authenticode::DLIB, dlib.display()))?;
        let metadata = authenticode::metadata(
            &required_env(authenticode::ENDPOINT)?,
            &required_env(authenticode::ACCOUNT)?,
            &required_env(authenticode::PROFILE)?,
        );
        let path = work("sign")?.join("metadata.json");
        write(&path, metadata.to_string())?;
        let text = |path: &Path| path.to_string_lossy().into_owned();
        Ok(authenticode::sign_config(&text(&signtool), &text(&dlib), &text(&path), &product_name()?).to_string())
    }

    /// The one NSIS installer, unpacked with 7-Zip: the app's executable and the uninstaller must be inside, and for a
    /// release or nightly `channel` the installer's updater signature (`.sig`) beside it. Then the installer and every
    /// binary inside: with `signed`, each must pass `signtool verify /pa`, be signed by `ARTIFACT_SIGNING_PUBLISHER` and
    /// timestamped, and the `.sig`, when there is one, be no older than the installer (made after its Authenticode
    /// signature: its presence and age are checked here, not the updater signature itself); without, their signatures
    /// are only listed. The app is checked as the installer holds it: the bundler patches and signs a copy for each
    /// package and puts the unsigned build back in target/release afterwards.
    fn check_installer(signed: bool, channel: Channel) -> Result<()> {
        let bundle = target_dir().join("release/bundle/nsis");
        let installers: Vec<PathBuf> =
            files(&bundle)?.into_iter().filter(|path| name(path).to_ascii_lowercase().ends_with(".exe")).collect();
        let [installer] = installers.as_slice() else {
            return Err(format!("one installer expected in {}, found {installers:?}", bundle.display()));
        };
        let app = Self::app_binary().expect("Windows has an app binary");
        let contents = work("installer-contents")?;
        fresh_dir(&contents)?;
        let listing =
            Cmd::new("7z").args(["x", "-y"]).arg(format!("-o{}", contents.display())).arg(installer).output()?;
        eprintln!("{listing}");
        let mut inside = Vec::new();
        binaries(&contents, &mut inside)?;
        inside.sort();
        for wanted in [name(&app), authenticode::UNINSTALLER.to_owned()] {
            ensure(
                inside.iter().any(|path| name(path).eq_ignore_ascii_case(&wanted)),
                format!("{} holds no {wanted}: {inside:?}", installer.display()),
            )?;
        }
        // A release's and the nightly's installer is signed as an update by the updater's key (`bundle --channel`).
        let sig = installer.with_extension("exe.sig");
        ensure(
            channel == Channel::Dev || sig.is_file(),
            format!("a {} build has no updater signature: {} is not there", channel.name(), sig.display()),
        )?;
        let checked: Vec<&PathBuf> = std::iter::once(installer).chain(&inside).collect();
        if !signed {
            for file in checked {
                eprintln!("{}: {}", file.display(), signature(file)?.replace('\n', " | "));
            }
            return Ok(());
        }
        let publisher = required_env(authenticode::PUBLISHER)?;
        let signtool = signtool()?;
        let mut problems = Vec::new();
        for file in &checked {
            let (verified, text) = Cmd::new(&signtool).args(["verify", "/pa", "/v"]).arg(file).attempt()?;
            eprintln!("{text}");
            if !verified {
                problems.push(format!("{}: signtool verify /pa failed", file.display()));
            }
            if let Some(problem) = authenticode::signature_problem(&signature(file)?, &publisher) {
                problems.push(format!("{}: {problem}", file.display()));
            }
        }
        if sig.is_file() {
            let modified = |path: &Path| fs::metadata(path).and_then(|m| m.modified()).map_err(|e| e.to_string());
            ensure(
                modified(&sig)? >= modified(installer)?,
                format!(
                    "{} is older than the installer: it signs an installer before its Authenticode signature",
                    sig.display()
                ),
            )?;
        }
        ensure(problems.is_empty(), format!("not signed as a release ships:\n{}", problems.join("\n")))?;
        eprintln!("{} binaries signed by {publisher:?} and timestamped", checked.len());
        Ok(())
    }
}

/// The SDK's x64 signtool (the one the client's x64 dlib loads into): `TAURI_WINDOWS_SIGNTOOL_PATH` when set, as the
/// bundler reads it, else the newest Windows SDK's.
fn signtool() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("TAURI_WINDOWS_SIGNTOOL_PATH") {
        return Ok(PathBuf::from(path));
    }
    let programs = std::env::var_os("ProgramFiles(x86)").ok_or("ProgramFiles(x86) is not set")?;
    let kits = PathBuf::from(programs).join(r"Windows Kits\10\bin");
    let names: Vec<String> = fs::read_dir(&kits)
        .map_err(|e| format!("{}: {e}", kits.display()))?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect();
    let sdk = authenticode::newest_sdk(names.iter().map(String::as_str))
        .ok_or_else(|| format!("no Windows SDK in {}", kits.display()))?;
    let path = kits.join(sdk).join(r"x64\signtool.exe");
    ensure(path.is_file(), format!("{} is not there", path.display()))?;
    Ok(path)
}

/// `file`'s signature as `Get-AuthenticodeSignature` reports it ([`authenticode::SIGNATURE_SCRIPT`]), in PowerShell 7
/// (`pwsh`): Windows PowerShell started from a step's pwsh inherits its module path and cannot load the cmdlet's module.
fn signature(file: &Path) -> Result<String> {
    Cmd::new("pwsh")
        .args(["-NoProfile", "-NonInteractive", "-Command", authenticode::SIGNATURE_SCRIPT])
        .env("SIGNED_FILE", file)
        .stdout()
}

/// Every executable and library below `dir`.
fn binaries(dir: &Path, found: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            binaries(&path, found)?;
        } else if authenticode::is_binary(&name(&path)) {
            found.push(path);
        }
    }
    Ok(())
}
