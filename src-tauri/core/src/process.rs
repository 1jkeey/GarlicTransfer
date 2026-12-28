//! Programs started by the app: never a console window on Windows, and the
//! temporary folder of this launch.
use crate::error::Result;
use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    #[cfg(target_os = "linux")]
    if let Some(mount) = std::env::var_os("APPDIR").filter(|_| std::env::var_os("APPIMAGE").is_some()) {
        outside(&mut command, &mount.to_string_lossy());
    }
    command
}

/// Python and the other programs of the system, without the libraries and the
/// settings that the AppImage brings for its own window.
#[cfg(target_os = "linux")]
fn outside(command: &mut Command, mount: &str) {
    for (name, value) in std::env::vars().filter(|(name, value)| value.contains(mount) && !["APPDIR", "APPIMAGE", "PWD"].contains(&name.as_str())) {
        let kept: Vec<&str> = value.split(':').filter(|part| !part.is_empty() && !part.contains(mount)).collect();
        if kept.is_empty() { command.env_remove(name) } else { command.env(name, kept.join(":")) };
    }
}

/// Started on its own: it goes on when the app closes.
pub fn detached(program: &Path, args: &[&str]) -> Result<Child> {
    let mut command = command(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    Ok(command.spawn()?)
}

/// Runs a program to its end, or stops it after `timeout`.
pub fn run(command: &mut Command, timeout: Duration) -> std::io::Result<Output> {
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let read = |mut source: Box<dyn Read + Send>| std::thread::spawn(move || {
        let mut data = Vec::new();
        let _ = source.read_to_end(&mut data);
        data
    });
    let stdout = read(Box::new(child.stdout.take().unwrap()));
    let stderr = read(Box::new(child.stderr.take().unwrap()));
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    Ok(Output { status, stdout: stdout.join().unwrap_or_default(), stderr: stderr.join().unwrap_or_default() })
}

/// The Python that runs the PS5 protocol: bundled on Windows and macOS.
pub fn find_python(resources: &Path) -> PathBuf {
    if cfg!(windows) {
        let bundled = resources.join("python").join("python.exe");
        return if bundled.exists() { bundled } else { "python".into() };
    }
    if cfg!(target_os = "macos") {
        let folder = resources.join("python");
        let bundled = [folder.join(crate::updates::arch()).join("bin/python3"), folder.join("bin/python3")];
        let installed = ["/opt/homebrew/bin/python3", "/usr/local/bin/python3", "python3", "python3.14", "python3.13",
            "python3.12", "python3.11", "python3.10"].map(PathBuf::from);
        let check = "import sys; assert sys.version_info >= (3, 10); import cryptography, psutil; \
            from cryptography.hazmat.primitives import cmac; psutil.net_if_addrs()";
        let usable = |python: &PathBuf| run(command(python).args(["-c", check]), Duration::from_secs(5)).is_ok_and(|output| output.status.success());
        if let Some(python) = bundled.into_iter().filter(|python| python.exists()).chain(installed).find(usable) {
            return python;
        }
    }
    "python3".into()
}

/// What is missing on Linux, where the Python of the system is used.
pub fn missing_python(python: &Path) -> Option<(Vec<&'static str>, String)> {
    let script = "import importlib.util\nprint(','.join(m for m in ['cryptography', 'psutil'] if importlib.util.find_spec(m) is None))";
    let missing: Vec<&str> = match run(command(python).args(["-c", script]), Duration::from_secs(15)) {
        Ok(output) if output.status.success() => {
            let text = String::from_utf8_lossy(&output.stdout).into_owned();
            ["cryptography", "psutil"].into_iter().filter(|name| text.contains(name)).collect()
        }
        _ => vec!["python"],
    };
    if missing.is_empty() {
        return None;
    }
    let release = crate::files::read_text("/etc/os-release").unwrap_or_default();
    let needed = if missing[0] == "python" { vec!["python", "cryptography", "psutil"] } else { missing.clone() };
    Some((missing, install_command(&release, &needed)))
}

fn install_command(os_release: &str, needed: &[&str]) -> String {
    let ids: Vec<String> = os_release.lines().filter_map(|line| line.strip_prefix("ID=").or_else(|| line.strip_prefix("ID_LIKE=")))
        .flat_map(|ids| ids.replace('"', "").to_lowercase().split([' ', '-']).map(str::to_string).collect::<Vec<_>>()).collect();
    let is = |names: &[&str]| ids.iter().any(|id| names.contains(&id.as_str()));
    let (verb, prefix) = if is(&["debian", "ubuntu", "mint", "linuxmint", "pop", "elementary", "zorin", "raspbian", "kali"]) {
        ("sudo apt install", "python3")
    } else if is(&["fedora", "rhel", "centos", "rocky", "almalinux", "nobara"]) {
        ("sudo dnf install", "python3")
    } else if is(&["arch", "manjaro", "endeavouros", "cachyos", "steamos"]) {
        ("sudo pacman -S", "python")
    } else if is(&["opensuse", "suse", "sles"]) {
        ("sudo zypper install", "python3")
    } else {
        let packages: Vec<&str> = needed.iter().copied().filter(|name| *name != "python").collect();
        return format!("python3 -m pip install --user {}", if packages.is_empty() { "cryptography psutil".into() } else { packages.join(" ") });
    };
    let packages: Vec<String> = needed.iter().map(|name| if *name == "python" { prefix.into() } else { format!("{prefix}-{name}") }).collect();
    format!("{verb} {}", packages.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_how_to_install_python() {
        assert_eq!(install_command("ID=ubuntu\nID_LIKE=debian\n", &["psutil"]), "sudo apt install python3-psutil");
        assert_eq!(install_command("ID=\"opensuse-tumbleweed\"", &["python"]), "sudo zypper install python3");
        assert_eq!(install_command("ID=cachyos", &["python", "psutil"]), "sudo pacman -S python python-psutil");
        assert_eq!(install_command("", &["python"]), "python3 -m pip install --user cryptography psutil");
    }

    #[cfg(unix)]
    #[test]
    fn stops_a_program_that_never_ends() {
        let error = run(command("sleep").arg("5"), Duration::from_millis(80)).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    }
}
