use std::{path::Path, process::Command};

pub const CERTIFICATE: &str = "/var/lib/shim-signed/mok/MOK.der";

pub fn classify(
    secure_boot: &str,
    certificate: bool,
    enrollment: &str,
    fingerprint: Option<&str>,
    pending: &str,
) -> &'static str {
    if secure_boot.contains("SecureBoot disabled")
        || secure_boot.contains("EFI variables are not supported")
    {
        return "disabled";
    }
    if !secure_boot.contains("SecureBoot enabled") {
        return "unknown";
    }
    if !certificate {
        return "missing";
    }
    if enrollment.contains("is already enrolled") {
        return "enrolled";
    }
    if fingerprint.is_some_and(|print| {
        !print.is_empty() && pending.to_lowercase().contains(&print.to_lowercase())
    }) {
        return "pending";
    }
    if enrollment.contains("is not enrolled") {
        return "unenrolled";
    }
    "unknown"
}

fn run(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map(|output| {
            format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
        })
        .unwrap_or_default()
}

pub fn state() -> &'static str {
    let boot = run("/usr/bin/mokutil", &["--sb-state"]);
    let exists = Path::new(CERTIFICATE).is_file();
    if !boot.contains("SecureBoot enabled") || !exists {
        return classify(&boot, exists, "", None, "");
    }
    let enrollment = run("/usr/bin/mokutil", &["--test-key", CERTIFICATE]);
    if enrollment.contains("is already enrolled") {
        return "enrolled";
    }
    let fingerprint = run(
        "/usr/bin/openssl",
        &[
            "x509",
            "-inform",
            "DER",
            "-in",
            CERTIFICATE,
            "-noout",
            "-fingerprint",
            "-sha1",
        ],
    );
    let pending = run("/usr/bin/mokutil", &["--list-new"]);
    classify(
        &boot,
        exists,
        &enrollment,
        fingerprint.trim().split_once('=').map(|(_, value)| value),
        &pending,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn secure_boot_paths() {
        let enabled = "SecureBoot enabled";
        assert_eq!(classify(enabled, false, "", None, ""), "missing");
        assert_eq!(
            classify(enabled, true, "is already enrolled", None, ""),
            "enrolled"
        );
        assert_eq!(
            classify(
                enabled,
                true,
                "is not enrolled",
                Some("AA:BB"),
                "SHA1 aa:bb"
            ),
            "pending"
        );
        assert_eq!(
            classify(
                enabled,
                true,
                "is not enrolled",
                Some("AA:BB"),
                "SHA1 cc:dd"
            ),
            "unenrolled"
        );
        assert_eq!(
            classify("SecureBoot disabled", false, "", None, ""),
            "disabled"
        );
    }
}
