//! Development builds are ad-hoc signed, so every build looks like a new program to the Keychain
//! and "Always Allow" is forgotten. If a fixed signing certificate exists on this Mac, the app
//! signs itself with it once after a build and restarts. Release bundles are signed by Tauri.

use std::os::unix::process::CommandExt;
use std::process::Command;

const IDENTIFIER: &str = "com.vitra.music";

fn output(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
        .unwrap_or_default()
}

/// "Vitra Dev" (self-signed) first, else the first "Apple Development" certificate.
fn pick_identity(listing: &str) -> Option<String> {
    let names: Vec<&str> = listing.lines().filter_map(|l| l.split('"').nth(1)).collect();
    names
        .iter()
        .find(|n| **n == "Vitra Dev")
        .or_else(|| names.iter().find(|n| n.starts_with("Apple Development")))
        .map(|n| n.to_string())
}

/// Call before anything touches the Keychain. Does nothing when already signed or no certificate.
pub fn sign_and_restart_if_needed() {
    let Ok(exe) = std::env::current_exe() else { return };
    let path = exe.to_string_lossy().to_string();
    if !output("/usr/bin/codesign", &["-dv", &path]).contains("Signature=adhoc") {
        return;
    }
    // Without -v: a self-signed certificate is listed as untrusted but signs fine.
    let Some(identity) = pick_identity(&output("/usr/bin/security", &["find-identity", "-p", "codesigning"])) else {
        eprintln!("[signing] Tidak ada sertifikat \"Vitra Dev\"; Keychain akan bertanya lagi setelah build berikutnya.");
        return;
    };
    let signed = Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", &identity, "--identifier", IDENTIFIER, &path])
        .status()
        .is_ok_and(|s| s.success());
    if signed {
        let error = Command::new(&exe).args(std::env::args_os().skip(1)).exec();
        eprintln!("[signing] gagal memulai ulang: {error}");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn prefers_the_vitra_certificate() {
        let listing = "  1) AAAA \"Apple Development: a@b.c (XYZ)\"\n  2) BBBB \"Vitra Dev\" (CSSMERR_TP_NOT_TRUSTED)\n";
        assert_eq!(super::pick_identity(listing).as_deref(), Some("Vitra Dev"));
        assert_eq!(super::pick_identity("     0 valid identities found"), None);
    }
}
