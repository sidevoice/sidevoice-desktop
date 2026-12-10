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

/// The uninstaller the installer carries, by the name 7-Zip unpacks it as: `release check-installer` requires it there
/// (and, signed, signed like every other binary).
pub const UNINSTALLER: &str = "uninstall.exe";

/// The variables `bundle --signed` reads: the signing client's `Azure.CodeSigning.Dlib.dll` (its x64 build, as the
/// x64 signtool loads it), then the account's endpoint, the account and the certificate profile (identifiers, not
/// secrets: build.yml sets them).
pub const DLIB: &str = "ARTIFACT_SIGNING_DLIB";
pub const ENDPOINT: &str = "ARTIFACT_SIGNING_ENDPOINT";
pub const ACCOUNT: &str = "ARTIFACT_SIGNING_ACCOUNT";
pub const PROFILE: &str = "ARTIFACT_SIGNING_PROFILE";
/// What `release check-installer --signed` requires each signer's subject to name, exactly, as its common name (CN) or
/// organisation (O): the validated organisation's legal name.
pub const PUBLISHER: &str = "ARTIFACT_SIGNING_PUBLISHER";

/// The credential types of `DefaultAzureCredential` the client must not try: all but the Azure CLI's. A runner is an
/// Azure machine, and the managed identity's endpoint must never answer for us; nor may a service principal in the
/// environment's variables; the others are a person's.
const EXCLUDED_CREDENTIALS: [&str; 9] = [
    "EnvironmentCredential",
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

/// The attributes of a distinguished name as .NET writes it (`CN=A, O="B, C", C=ES`): `(type, value)` pairs, the type
/// upper-cased, the value unquoted. A comma inside quotes, or escaped with a backslash, is part of the value.
pub fn subject_attributes(subject: &str) -> Vec<(String, String)> {
    let mut parts = Vec::new();
    let (mut current, mut quoted, mut chars) = (String::new(), false, subject.chars().peekable());
    while let Some(c) = chars.next() {
        match c {
            '\\' => current.extend(chars.next()),
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                current.push('"');
            }
            '"' => quoted = !quoted,
            ',' | ';' | '+' if !quoted => parts.push(std::mem::take(&mut current)),
            c => current.push(c),
        }
    }
    parts.push(current);
    parts
        .into_iter()
        .filter_map(|part| {
            let (kind, value) = part.split_once('=')?;
            Some((kind.trim().to_ascii_uppercase(), value.trim().to_owned()))
        })
        .collect()
}

/// Whether `subject` names `publisher` exactly as its common name or its organisation.
pub fn names_publisher(subject: &str, publisher: &str) -> bool {
    !publisher.is_empty()
        && subject_attributes(subject).iter().any(|(kind, value)| (kind == "CN" || kind == "O") && value == publisher)
}

/// What is wrong with a signature [`SIGNATURE_SCRIPT`] reported, if anything: it must be valid, by `publisher` (its
/// subject's CN or O, exactly), and timestamped.
pub fn signature_problem(report: &str, publisher: &str) -> Option<String> {
    let mut lines = report.lines().map(str::trim);
    let (status, subject, timestamper) =
        (lines.next().unwrap_or_default(), lines.next().unwrap_or_default(), lines.next().unwrap_or_default());
    if status != "Valid" {
        return Some(format!("signature status {status:?}, not Valid"));
    }
    if !names_publisher(subject, publisher) {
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
        assert!(excluded.contains(&"EnvironmentCredential"));
        assert!(!excluded.contains(&"AzureCliCredential"));
    }

    #[test]
    fn the_newest_sdk_is_compared_as_numbers() {
        assert_eq!(newest_sdk(["10.0.22621.0", "10.0.26100.0", "10.0.9200.0", "arm64", "x64"]), Some("10.0.26100.0"));
        assert_eq!(newest_sdk(["arm64", "x64"]), None);
    }

    const OURS: &str = "Twentynine Tech Sociedad Limitada";

    #[test]
    fn a_signature_passes_only_valid_by_the_publisher_and_timestamped() {
        let ours = "Valid\nCN=Twentynine Tech Sociedad Limitada, O=Twentynine Tech Sociedad Limitada, L=Vigo, S=Pontevedra, C=ES\nCN=Microsoft Public RSA Time Stamping Authority\n";
        assert_eq!(signature_problem(ours, OURS), None);
        assert!(signature_problem(&ours.replace("Valid", "NotSigned"), OURS).is_some());
        assert!(signature_problem(ours, "Someone Else").is_some());
        assert!(signature_problem(ours, "Twentynine Tech").is_some());
        assert!(signature_problem(ours, "").is_some());
        assert!(signature_problem("Valid\nCN=Twentynine Tech Sociedad Limitada\n\n", OURS).is_some());
        assert!(signature_problem("", OURS).is_some());
    }

    #[test]
    fn the_publisher_is_the_whole_cn_or_o_never_a_part_of_it() {
        assert!(names_publisher("CN=Twentynine Tech Sociedad Limitada, C=ES", OURS));
        assert!(names_publisher("CN=Someone, O=Twentynine Tech Sociedad Limitada, C=ES", OURS));
        assert!(!names_publisher(
            "CN=Not Twentynine Tech Sociedad Limitada, O=Not Twentynine Tech Sociedad Limitada",
            OURS
        ));
        assert!(!names_publisher("CN=Twentynine Tech Sociedad Limitada Ltd, C=ES", OURS));
        assert!(!names_publisher("OU=Twentynine Tech Sociedad Limitada, CN=Other", OURS));
        assert!(!names_publisher("L=Twentynine Tech Sociedad Limitada", OURS));
        assert!(!names_publisher("", OURS));
    }

    #[test]
    fn a_quoted_value_keeps_its_commas() {
        let subject = r#"CN="Twentynine Tech, Sociedad Limitada", O="Say ""hi"", Ltd", L=Vigo, C=ES"#;
        assert_eq!(
            subject_attributes(subject),
            [
                ("CN".to_owned(), "Twentynine Tech, Sociedad Limitada".to_owned()),
                ("O".to_owned(), r#"Say "hi", Ltd"#.to_owned()),
                ("L".to_owned(), "Vigo".to_owned()),
                ("C".to_owned(), "ES".to_owned()),
            ]
        );
        assert!(names_publisher(subject, "Twentynine Tech, Sociedad Limitada"));
        assert!(!names_publisher(subject, "Twentynine Tech"));
        assert!(!names_publisher(r#"CN="Evil, CN=Twentynine Tech Sociedad Limitada""#, OURS));
        assert!(names_publisher(r"CN=Twentynine Tech\, SL, C=ES", "Twentynine Tech, SL"));
    }

    #[test]
    fn binaries_are_executables_and_libraries() {
        assert!(is_binary("Sidevoice_0.7.0_x64-setup.exe"));
        assert!(is_binary("nsis_tauri_utils.DLL"));
        assert!(!is_binary("Sidevoice_0.7.0_x64-setup.exe.sig"));
    }
}
