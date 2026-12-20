//! Availability only. Remote content never supplies executable or Markdown patches.
use std::process::Command;

pub const URL: &str = "https://www.cosmererpg.com/errata";
pub const VERSION: &str = "v1.03";

pub fn check() -> Result<(), &'static str> {
    let response = Command::new("curl")
        .args([
            "-q",
            "--silent",
            "--fail",
            "--location",
            "--proto",
            "=https",
            "--connect-timeout",
            "3",
            "--max-time",
            "7",
            "--max-filesize",
            "4194304",
            URL,
        ])
        .output()
        .map_err(|_| "could not run curl")?;
    if !response.status.success() {
        return Err("could not reach official errata");
    }
    verify(&String::from_utf8_lossy(&response.stdout))
}

fn verify(body: &str) -> Result<(), &'static str> {
    if !body.contains("SL001") {
        return Err("unrecognized errata page");
    }
    if ["SL001", "SL002", "SL003", "SL005", "SL008"]
        .iter()
        .any(|book| !body.contains(&format!("{book} {VERSION}")))
    {
        return Err("publisher revisions changed or could not be verified");
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn redirects_and_future_revisions_need_review() {
    assert!(verify("Login").is_err());
    assert!(verify("SL001 v1.04").is_err());
    assert!(verify("SL001 v1.03 SL002 v1.03 SL003 v1.03 SL005 v1.03 SL008 v1.03").is_ok());
}
