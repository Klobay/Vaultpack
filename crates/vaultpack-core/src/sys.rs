use crate::error::{Result, VaultError};
use std::process::Command;

pub trait System: Send + Sync {
    fn run(&self, program: &str, args: &[&str]) -> Result<String>;
    /// Runs a program and returns its exit code with its output (stdout, then stderr) instead of
    /// turning a non-zero code into an error, for tools such as winget whose codes carry the
    /// reason. A program that cannot be started at all is an `Io` error, so a missing tool shows
    /// up as `NotFound`.
    fn run_code(&self, program: &str, args: &[&str]) -> Result<(i32, String)> {
        match self.run(program, args) {
            Ok(out) => Ok((0, out)),
            // Could not start: keep the I/O error so a missing tool stays `NotFound`.
            Err(VaultError::Io(e)) => Err(VaultError::Io(e)),
            Err(e) => Ok((1, e.to_string())),
        }
    }
    fn is_elevated(&self) -> bool;
    fn process_running(&self, image: &str) -> bool;
    fn kill_process(&self, image: &str) -> bool;
}

pub struct RealSystem;

/// A command that opens no console window on Windows (CREATE_NO_WINDOW).
#[allow(unused_mut)]
fn command(program: &str) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

pub fn decode_output(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').to_string()
}

/// Asks Windows directly whether the Administrators group is enabled in this process's token,
/// the same thing `net session` probes. It used to start `net session`, which blocked the caller
/// for 80-150 ms on every check, including once before the window could open. A group check (not
/// TokenElevation) is used because a restricted "basic user" token still reports itself as
/// elevated while its Administrators group is deny-only.
#[cfg(windows)]
fn token_elevated() -> bool {
    use windows_sys::Win32::Security::{CheckTokenMembership, CreateWellKnownSid, WinBuiltinAdministratorsSid};
    unsafe {
        let mut sid = [0u8; 68];
        let mut len = sid.len() as u32;
        if CreateWellKnownSid(WinBuiltinAdministratorsSid, std::ptr::null_mut(), sid.as_mut_ptr() as *mut _, &mut len) == 0 {
            return false;
        }
        let mut member = 0;
        CheckTokenMembership(std::ptr::null_mut(), sid.as_mut_ptr() as *mut _, &mut member) != 0 && member != 0
    }
}

#[cfg(not(windows))]
fn token_elevated() -> bool {
    false
}

impl System for RealSystem {
    fn run(&self, program: &str, args: &[&str]) -> Result<String> {
        let out = command(program).args(args).output().map_err(|e| VaultError::System(format!("{}: {}", program, e)))?;
        let text = decode_output(&out.stdout);
        if out.status.success() {
            Ok(text)
        } else {
            let err = decode_output(&out.stderr);
            Err(VaultError::System(format!("{} exited with {}: {}{}", program, out.status, text.trim(), err.trim())))
        }
    }

    fn run_code(&self, program: &str, args: &[&str]) -> Result<(i32, String)> {
        let out = command(program).args(args).output()?;
        let mut text = decode_output(&out.stdout);
        let err = decode_output(&out.stderr);
        if !err.trim().is_empty() {
            text.push('\n');
            text.push_str(&err);
        }
        Ok((out.status.code().unwrap_or(-1), text))
    }

    fn is_elevated(&self) -> bool {
        token_elevated()
    }

    fn process_running(&self, image: &str) -> bool {
        let filter = format!("IMAGENAME eq {}", image);
        command("tasklist")
            .args(["/FI", &filter, "/NH"])
            .output()
            .map(|o| decode_output(&o.stdout).to_lowercase().contains(&image.to_lowercase()))
            .unwrap_or(false)
    }

    fn kill_process(&self, image: &str) -> bool {
        command("taskkill").args(["/IM", image, "/F"]).output().map(|o| o.status.success()).unwrap_or(false)
    }
}

pub fn relaunch_elevated(args: &[String]) -> Result<()> {
    let exe = std::env::current_exe()?;
    let quoted: Vec<String> = args.iter().map(|a| format!("'\"{}\"'", a.replace('\'', "''"))).collect();
    let arglist = if quoted.is_empty() { String::new() } else { format!(" -ArgumentList {}", quoted.join(",")) };
    let script = format!("Start-Process -FilePath '{}' -Verb RunAs{}", exe.display().to_string().replace('\'', "''"), arglist);
    command("powershell").args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script]).spawn().map_err(|e| VaultError::System(e.to_string()))?;
    Ok(())
}
