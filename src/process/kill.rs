//! Process signalling helpers (SIGTERM / SIGKILL / Windows equivalents).

use crate::common::Result;
use std::process::Command;

/// Returns true if a process with the given PID is currently alive.
pub fn pid_is_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        // `kill -0` returns 0 if the process exists and we have permission to
        // signal it; non-zero otherwise.
        Command::new("kill")
            .arg("-0")
            .arg(pid.to_string())
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(windows)]
    {
        // Use `tasklist` / `Get-Process` to check.
        let script = format!(
            "Get-Process -Id {} -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id",
            pid
        );
        Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .output()
            .map(|o| {
                o.status.success() && {
                    let s = String::from_utf8_lossy(&o.stdout);
                    s.trim() == pid.to_string()
                }
            })
            .unwrap_or(false)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        false
    }
}

/// Send a signal to a process.
pub fn signal_pid(pid: u32, signal: Signal) -> Result<()> {
    if pid == 0 {
        return Err(crate::common::Error::Process("cannot signal pid 0".into()));
    }
    #[cfg(unix)]
    {
        let sig = match signal {
            Signal::Term => "TERM",
            Signal::Kill => "KILL",
            Signal::Int => "INT",
            Signal::Hup => "HUP",
        };
        let status = Command::new("kill")
            .arg(format!("-{sig}"))
            .arg(pid.to_string())
            .status()?;
        if !status.success() {
            return Err(crate::common::Error::Process(format!(
                "kill -{sig} {pid} failed"
            )));
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        // On Windows, SIGTERM and SIGKILL both map to /F (force).
        match signal {
            Signal::Kill => {
                let status = Command::new("taskkill")
                    .args(["/F", "/PID", &pid.to_string()])
                    .status()?;
                if !status.success() {
                    return Err(crate::common::Error::Process(format!(
                        "taskkill /F /PID {pid} failed"
                    )));
                }
                Ok(())
            }
            Signal::Term | Signal::Int => {
                // Graceful shutdown: send WM_CLOSE.
                let status = Command::new("taskkill")
                    .args(["/PID", &pid.to_string()])
                    .status()?;
                if !status.success() {
                    return Err(crate::common::Error::Process(format!(
                        "taskkill /PID {pid} failed"
                    )));
                }
                Ok(())
            }
            Signal::Hup => Err(crate::common::Error::NotImplemented(
                "SIGHUP on Windows".into(),
            )),
        }
    }
}

/// Send SIGTERM (Unix) / WM_CLOSE (Windows) to a process.
pub fn kill_process(pid: u32) -> Result<()> {
    signal_pid(pid, Signal::Term)
}

/// Find PID(s) with a TCP listener on `port`.
///
/// Best-effort and platform-specific: uses `netstat -ano` on Windows and
/// `lsof`/`ss`/`netstat` on Unix. Returns an empty list when the lookup tool is
/// unavailable.
pub fn pids_listening_on(port: u16) -> Vec<u32> {
    #[cfg(windows)]
    {
        let Ok(out) = Command::new("netstat").args(["-ano", "-p", "tcp"]).output() else {
            return vec![];
        };
        let text = String::from_utf8_lossy(&out.stdout);
        let needle = format!(":{port} ");
        let mut pids = Vec::new();
        for line in text.lines() {
            if !line.contains("LISTENING") || !line.contains(&needle) {
                continue;
            }
            if let Some(pid) = line
                .split_whitespace()
                .last()
                .and_then(|s| s.parse::<u32>().ok())
                && !pids.contains(&pid)
            {
                pids.push(pid);
            }
        }
        pids
    }
    #[cfg(unix)]
    {
        if let Ok(out) = Command::new("lsof")
            .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-t"])
            .output()
            && out.status.success()
        {
            let pids: Vec<u32> = String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter_map(|s| s.trim().parse().ok())
                .collect();
            if !pids.is_empty() {
                return pids;
            }
        }
        // Fallback: parse `ss -ltnp` which prints `pid=1234` in the peer field.
        if let Ok(out) = Command::new("ss").args(["-ltnp"]).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            let needle = format!(":{port} ");
            let mut pids = Vec::new();
            for line in text.lines() {
                if !line.contains(&needle) {
                    continue;
                }
                if let Some(rest) = line.split("pid=").nth(1)
                    && let Some(pid) = rest
                        .split(|c: char| !c.is_ascii_digit())
                        .next()
                        .and_then(|s| s.parse::<u32>().ok())
                    && !pids.contains(&pid)
                {
                    pids.push(pid);
                }
            }
            return pids;
        }
        vec![]
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = port;
        vec![]
    }
}

/// Process signal kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// Polite termination request.
    Term,
    /// Forceful termination.
    Kill,
    /// Interrupt (Ctrl-C).
    Int,
    /// Hangup.
    Hup,
}

/// Process identifier newtype (just an alias for clarity).
pub type Pid = u32;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pid_zero_never_alive() {
        assert!(!pid_is_alive(0));
    }

    #[test]
    fn current_pid_alive() {
        let pid = std::process::id();
        assert!(pid_is_alive(pid));
    }
}
