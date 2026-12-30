//! The phone app's release (docs/MOBILE.md → "Release"; D-MOBILE-CHANNELS): the build of a tag `mobile-vX.Y.Z`, of the
//! `release` channel. On a runner the ref decides the channel ([`channel_of`]), and no other build of the mobile app is a
//! release: whatever asks for one passes [`check`] first.
//!
//! What the build says it is, is read back from its executable ([`check_executable`]), in every mobile build.

use std::path::Path;

use crate::util::{contains, ensure, read_bytes, repo, Channel, Cmd};
use crate::Result;

/// The ref nightlies are built and uploaded from.
const MAIN: &str = "refs/heads/main";

/// What a release tag's ref starts with; the version follows.
const TAG: &str = "refs/tags/mobile-v";

/// What the app's executable says its channel is (mobile/tauri/src/lib.rs, `BUILD_CHANNEL`), before the channel's name.
const CHANNEL_MARK: &str = "sidevoice-build-channel=";

/// The developer options' file (mobile/tauri/src/developer_options.rs, `FILE`): its name is in the executable of every
/// build that has the options, and only there.
const DEVELOPER_OPTIONS: &str = "developer-options.json";

/// The channel of a runner's build of `git_ref`: a release from a release tag, else a nightly (every other mobile build CI
/// makes: the TestFlight upload, the signed APK, the pull request's checks).
pub fn channel_of(git_ref: &str) -> Channel {
    if git_ref.starts_with(TAG) {
        Channel::Release
    } else {
        Channel::Nightly
    }
}

/// Refuses an upload to a store from any ref but `main`, of a nightly, or a release tag, of a release.
pub fn check_upload(git_ref: &str, channel: Channel) -> Result<()> {
    ensure(
        git_ref == MAIN || git_ref.starts_with(TAG),
        format!("a signed build runs from main or from a tag mobile-vX.Y.Z only, not from {git_ref:?}"),
    )?;
    ensure(
        channel == channel_of(git_ref),
        format!("{git_ref} uploads a {} build, not a {} one", channel_of(git_ref).name(), channel.name()),
    )
}

/// What a release build must be made from, refused otherwise: the tag of the version the app has, on a commit of `main`,
/// with a stable release of the web interface.
pub fn check() -> Result<()> {
    let git_ref = std::env::var("GITHUB_REF").unwrap_or_default();
    check_tag(&git_ref, &json("mobile/tauri/tauri.conf.json", "version")?)?;
    check_web(&json("web.pin.json", "tag")?)?;
    let (on_main, _) = Cmd::new("git").args(["merge-base", "--is-ancestor", "HEAD", "origin/main"]).attempt()?;
    ensure(on_main, "a release is built from a commit of main (or the checkout lacks main's history: fetch-depth 0)")
}

/// The tag is `mobile-v` and exactly `version`, which is what Apple takes as one: three whole numbers.
fn check_tag(git_ref: &str, version: &str) -> Result<()> {
    let tagged = git_ref
        .strip_prefix(TAG)
        .ok_or_else(|| format!("a release build is made from a tag mobile-vX.Y.Z only, not from {git_ref:?}"))?;
    ensure(is_version(tagged), format!("mobile-v{tagged}: a release's version is X.Y.Z, three numbers"))?;
    ensure(
        tagged == version,
        format!("the tag says {tagged} and mobile/tauri/tauri.conf.json {version}: they must be the same"),
    )
}

/// The pinned web interface is a stable release: not `nightly`, not a pre-release.
fn check_web(tag: &str) -> Result<()> {
    ensure(
        tag.strip_prefix('v').is_some_and(is_version),
        format!("web.pin.json pins {tag}: a release of the app bundles a stable vX.Y.Z of the web interface"),
    )
}

fn is_version(text: &str) -> bool {
    let numbers: Vec<&str> = text.split('.').collect();
    let number = |n: &&str| n.parse::<u32>().is_ok_and(|value| value.to_string() == **n);
    numbers.len() == 3 && numbers.iter().all(number)
}

/// The text at `key` of the repository's JSON file `path`.
fn json(path: &str, key: &str) -> Result<String> {
    let value: serde_json::Value =
        serde_json::from_slice(&read_bytes(&repo().join(path))?).map_err(|e| format!("{path}: {e}"))?;
    value[key].as_str().map(str::to_owned).ok_or_else(|| format!("{path}: no {key}"))
}

/// The app's executable is a build of `channel` and of no other, and has the developer options unless it is a release.
/// Every mobile build is read, so a nightly's having them is what shows that a release's lacking them means something.
pub fn check_executable(executable: &[u8], what: &str, channel: Channel) -> Result<()> {
    for other in [Channel::Release, Channel::Nightly, Channel::Dev] {
        let says = contains(executable, &format!("{CHANNEL_MARK}{};", other.name()));
        ensure(
            says == (other == channel),
            format!(
                "{what}: a {} build {} it is a {} one",
                channel.name(),
                if says { "says" } else { "does not say" },
                other.name()
            ),
        )?;
    }
    let has = contains(executable, DEVELOPER_OPTIONS);
    ensure(
        has == (channel != Channel::Release),
        format!("{what}: a {} build {} the developer options", channel.name(), if has { "has" } else { "lacks" }),
    )?;
    println!("{what}: channel {}, {} developer options", channel.name(), if has { "with" } else { "without" });
    Ok(())
}

/// [`check_executable`] on the app's library of every ABI in an Android package (`.apk` or `.aab`).
pub fn check_android(package: &Path, abis: usize, channel: Channel) -> Result<()> {
    use std::io::Read;
    let at = |e: &dyn std::fmt::Display| format!("{}: {e}", package.display());
    let file = std::fs::File::open(package).map_err(|e| at(&e))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| at(&e))?;
    let mut found = 0;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| at(&e))?;
        let name = entry.name().map_err(|e| at(&e))?.into_owned();
        if !name.ends_with("/libsidevoice_mobile_lib.so") {
            continue;
        }
        let mut library = Vec::new();
        entry.read_to_end(&mut library).map_err(|e| at(&e))?;
        check_executable(&library, &name, channel)?;
        found += 1;
    }
    ensure(found == abis, format!("{}: the app's library for {found} ABIs, not {abis}", package.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_release_tag_makes_a_release() {
        assert_eq!(channel_of("refs/tags/mobile-v1.0.0"), Channel::Release);
        for other in ["refs/heads/main", "refs/pull/1/merge", "refs/tags/v1.0.0", "refs/heads/mobile-v1.0.0", ""] {
            assert_eq!(channel_of(other), Channel::Nightly, "{other}");
        }
    }

    #[test]
    fn a_store_takes_nightlies_from_main_and_releases_from_tags() {
        assert!(check_upload("refs/heads/main", Channel::Nightly).is_ok());
        assert!(check_upload("refs/tags/mobile-v1.0.0", Channel::Release).is_ok());
        for (git_ref, channel) in [
            ("refs/heads/main", Channel::Release),
            ("refs/heads/main", Channel::Dev),
            ("refs/tags/mobile-v1.0.0", Channel::Nightly),
            ("refs/heads/mobile-v1.0.0", Channel::Release),
            ("refs/tags/v1.0.0", Channel::Nightly),
            ("", Channel::Release),
        ] {
            assert!(check_upload(git_ref, channel).is_err(), "{git_ref} {channel:?}");
        }
    }

    #[test]
    fn the_tag_is_the_apps_version() {
        assert!(check_tag("refs/tags/mobile-v1.2.3", "1.2.3").is_ok());
        for (git_ref, version) in [
            ("refs/tags/mobile-v1.2.4", "1.2.3"),
            ("refs/tags/mobile-v1.2.3-rc.1", "1.2.3-rc.1"),
            ("refs/tags/mobile-v1.2", "1.2"),
            ("refs/tags/mobile-v01.2.3", "01.2.3"),
            ("refs/tags/v1.2.3", "1.2.3"),
            ("refs/heads/main", "1.2.3"),
            ("", "1.2.3"),
        ] {
            assert!(check_tag(git_ref, version).is_err(), "{git_ref} {version}");
        }
    }

    #[test]
    fn a_release_bundles_a_stable_web_interface() {
        assert!(check_web("v0.41.1").is_ok());
        for bad in ["nightly", "v0.41.1-rc.1", "0.41.1", "v0.41", ""] {
            assert!(check_web(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_executable_says_what_it_is() {
        let release = b"\0sidevoice-build-channel=release;\0".as_slice();
        let nightly = b"\0sidevoice-build-channel=nightly;\0developer-options.json\0".as_slice();
        assert!(check_executable(release, "app", Channel::Release).is_ok());
        assert!(check_executable(nightly, "app", Channel::Nightly).is_ok());
        assert!(check_executable(nightly, "app", Channel::Release).is_err());
        assert!(check_executable(release, "app", Channel::Nightly).is_err());
        assert!(check_executable(b"", "app", Channel::Release).is_err(), "says nothing");
        let with_options = [release, b"developer-options.json"].concat();
        assert!(check_executable(&with_options, "app", Channel::Release).is_err());
        assert!(check_executable(&[release, nightly].concat(), "app", Channel::Nightly).is_err(), "says both");
        let without = b"sidevoice-build-channel=nightly;".as_slice();
        assert!(check_executable(without, "app", Channel::Nightly).is_err(), "the check itself would be blind");
    }

    /// The version a crash report carries is the crate's, the one the stores show tauri.conf.json's.
    #[test]
    fn the_apps_version_is_one() {
        let text = std::fs::read_to_string(repo().join("mobile/tauri/Cargo.toml")).unwrap();
        let manifest: toml::Table = text.parse().unwrap();
        let version = json("mobile/tauri/tauri.conf.json", "version").unwrap();
        assert_eq!(manifest["package"]["version"].as_str(), Some(version.as_str()));
        assert!(is_version(&version), "{version}");
    }
}
