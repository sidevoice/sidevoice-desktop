//! Windows code signing with Artifact Signing (RELEASING.md → "Windows signing"), as data: what the bundler is told to
//! run for each file it signs, what the signing client reads, and what a signature must be to pass. No OS call here, so
//! every host's tests read it; release/windows.rs runs it.
//!
//! The bundler signs every binary it ships (the app's executable, the NSIS plugins, the uninstaller, the installer) with
//! `bundle.windows.signCommand`: `signtool sign` with Microsoft's signing client (the "dlib") in place of a certificate.
//! The client asks Artifact Signing for a signature of the file's digest, and authenticates through the Azure CLI's
//! session (`azure/login` with the job's OIDC token: no secret), the other credential types excluded.

use serde_json::{json, Value};

/// The RFC 3161 timestamp server of Artifact Signing. A timestamp is required: its certificates last three days, and a
/// signature without one would stop validating with them.
pub const TIMESTAMP_URL: &str = "http://timestamp.acs.microsoft.com";

/// The variables `bundle --signed` reads: the signing client's `Azure.CodeSigning.Dlib.dll` (its x64 build, as the
/// x64 signtool loads it), then the account's endpoint, the account and the certificate profile (identifiers, not
/// secrets: build.yml sets them).
pub const DLIB: &str = "ARTIFACT_SIGNING_DLIB";
pub const ENDPOINT: &str = "ARTIFACT_SIGNING_ENDPOINT";
pub const ACCOUNT: &str = "ARTIFACT_SIGNING_ACCOUNT";
pub const PROFILE: &str = "ARTIFACT_SIGNING_PROFILE";
/// What `release check-installer --signed` requires in each signer's subject: the validated organisation's name.
pub const PUBLISHER: &str = "ARTIFACT_SIGNING_PUBLISHER";

/// The credential types of `DefaultAzureCredential` the client must not try: all but the Azure CLI's. A runner is an
/// Azure machine, and the managed identity's endpoint must never answer for us; the others are a person's.
const EXCLUDED_CREDENTIALS: [&str; 8] = [
    "ManagedIdentityCredential",
    "WorkloadIdentityCredential",
    "SharedTokenCacheCredential",
    "VisualStudioCredential",
    "VisualStudioCodeCredential",
    "AzurePowerShellCredential",
    "AzureDeveloperCliCredential",
    "InteractiveBrowserCredential",
];

/// The signing client's `metadata.json` (`/dmdf`): which account and profile sign.
pub fn metadata(endpoint: &str, account: &str, profile: &str) -> Value {
    json!({
        "Endpoint": endpoint,
        "CodeSigningAccountName": account,
        "CertificateProfileName": profile,
        "ExcludeCredentials": EXCLUDED_CREDENTIALS,
    })
}

/// The `--config` the bundler merges for a signed build: its `signCommand` (`%1`: the file it signs). `description` is
/// what Windows shows as the program's name when it asks to run it (`/d`).
pub fn sign_config(signtool: &str, dlib: &str, metadata: &str, description: &str) -> Value {
    json!({ "bundle": { "windows": { "signCommand": {
        "cmd": signtool,
        "args": [
            "sign", "/v", "/fd", "SHA256", "/tr", TIMESTAMP_URL, "/td", "SHA256", "/d", description,
            "/dlib", dlib, "/dmdf", metadata, "%1",
        ],
    } } } })
}

/// The newest Windows SDK among the names in `Windows Kits\10\bin` (`10.0.26100.0`…), where its signtool is.
pub fn newest_sdk<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let numbers = |name: &str| -> Option<Vec<u64>> { name.split('.').map(|part| part.parse().ok()).collect() };
    names
        .into_iter()
        .filter(|name| name.starts_with("10."))
        .filter_map(|n| Some((numbers(n)?, n)))
        .max()
        .map(|(_, n)| n)
}

/// A file's Authenticode signature as PowerShell's `Get-AuthenticodeSignature` reports it: its status, its signer's
/// subject and its timestamper's (empty when there is none), one per line. Any error stops it with a failure: a
/// cmdlet that cannot load must never read as an empty report.
pub const SIGNATURE_SCRIPT: &str =
    "$ErrorActionPreference = 'Stop'; $s = Get-AuthenticodeSignature -LiteralPath $env:SIGNED_FILE; \
     \"{0}`n{1}`n{2}\" -f $s.Status, $s.SignerCertificate.Subject, $s.TimeStamperCertificate.Subject";

/// What is wrong with a signature [`SIGNATURE_SCRIPT`] reported, if anything: it must be valid, by `publisher`, and
/// timestamped.
pub fn signature_problem(report: &str, publisher: &str) -> Option<String> {
    let mut lines = report.lines().map(str::trim);
    let (status, subject, timestamper) =
        (lines.next().unwrap_or_default(), lines.next().unwrap_or_default(), lines.next().unwrap_or_default());
    if status != "Valid" {
        return Some(format!("signature status {status:?}, not Valid"));
    }
    if publisher.is_empty() || !subject.contains(publisher) {
        return Some(format!("signed by {subject:?}, not {publisher:?}"));
    }
    if timestamper.is_empty() {
        return Some("signature has no timestamp".into());
    }
    None
}

/// Whether `name` is a file Windows runs code from, which the bundler signs.
pub fn is_binary(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".exe") || name.ends_with(".dll")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_command_signs_the_file_with_the_client_and_a_timestamp() {
        let config =
            sign_config(r"C:\sdk\signtool.exe", r"C:\asc\Azure.CodeSigning.Dlib.dll", r"C:\m.json", "Sidevoice");
        let command = &config["bundle"]["windows"]["signCommand"];
        assert_eq!(command["cmd"], r"C:\sdk\signtool.exe");
        let args: Vec<&str> = command["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
        assert_eq!(
            args.join(" "),
            r"sign /v /fd SHA256 /tr http://timestamp.acs.microsoft.com /td SHA256 /d Sidevoice /dlib C:\asc\Azure.CodeSigning.Dlib.dll /dmdf C:\m.json %1"
        );
    }

    #[test]
    fn the_client_signs_with_the_account_and_only_the_cli_session() {
        let meta = metadata("https://neu.codesigning.azure.net/", "Sidevoice", "sidevoice-public-trust");
        assert_eq!(meta["Endpoint"], "https://neu.codesigning.azure.net/");
        assert_eq!(meta["CodeSigningAccountName"], "Sidevoice");
        assert_eq!(meta["CertificateProfileName"], "sidevoice-public-trust");
        let excluded: Vec<&str> =
            meta["ExcludeCredentials"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
        assert!(excluded.contains(&"ManagedIdentityCredential"));
        assert!(!excluded.contains(&"AzureCliCredential"));
    }

    #[test]
    fn the_newest_sdk_is_compared_as_numbers() {
        assert_eq!(newest_sdk(["10.0.22621.0", "10.0.26100.0", "10.0.9200.0", "arm64", "x64"]), Some("10.0.26100.0"));
        assert_eq!(newest_sdk(["arm64", "x64"]), None);
    }

    #[test]
    fn a_signature_passes_only_valid_by_the_publisher_and_timestamped() {
        let ours = "Valid\nCN=Twentynine Tech, O=Twentynine Tech, L=Madrid, C=ES\nCN=Microsoft Public RSA Time Stamping Authority\n";
        assert_eq!(signature_problem(ours, "Twentynine Tech"), None);
        assert!(signature_problem(&ours.replace("Valid", "NotSigned"), "Twentynine Tech").is_some());
        assert!(signature_problem(ours, "Someone Else").is_some());
        assert!(signature_problem(ours, "").is_some());
        assert!(signature_problem("Valid\nCN=Twentynine Tech\n\n", "Twentynine Tech").is_some());
        assert!(signature_problem("", "Twentynine Tech").is_some());
    }

    #[test]
    fn binaries_are_executables_and_libraries() {
        assert!(is_binary("Sidevoice_0.7.0_x64-setup.exe"));
        assert!(is_binary("nsis_tauri_utils.DLL"));
        assert!(!is_binary("Sidevoice_0.7.0_x64-setup.exe.sig"));
    }
}
