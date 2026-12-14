use std::os::windows::process::CommandExt;
use std::process::Command;

const REPO: &str = "okamoto-takashi2601/ai-lite";

fn curl() -> Command {
    let mut c = Command::new("curl.exe");
    c.creation_flags(0x0800_0000);
    c
}

fn parse(v: &str) -> Vec<u32> {
    v.trim_start_matches('v').split('.').filter_map(|x| x.parse().ok()).collect()
}

pub fn check() -> Option<String> {
    let out = curl()
        .args(["-sI", "-m", "10", &format!("https://github.com/{REPO}/releases/latest")])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let tag = text
        .lines()
        .find(|l| l.to_ascii_lowercase().starts_with("location:"))?
        .rsplit('/')
        .next()?
        .trim()
        .to_string();
    (parse(&tag) > parse(env!("CARGO_PKG_VERSION"))).then_some(tag)
}

pub fn apply() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = exe.with_extension("new");
    let old = exe.with_extension("old");
    let url = format!("https://github.com/{REPO}/releases/latest/download/ai-lite.exe");
    let ok = curl()
        .args(["-sLf", "-m", "300", "-o"])
        .arg(&new)
        .arg(&url)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let valid = ok
        && std::fs::metadata(&new).map(|m| m.len() > 1_000_000).unwrap_or(false)
        && std::fs::read(&new).map(|b| b.starts_with(b"MZ")).unwrap_or(false);
    if !valid {
        let _ = std::fs::remove_file(&new);
        return Err("download failed".into());
    }
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(e.to_string());
    }
    Command::new(&exe).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn cleanup() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("old"));
        let _ = std::fs::remove_file(exe.with_extension("new"));
    }
}
