//! Direct Tart CLI mechanisms, independent of orchestration policy.
use std::{
    env, fmt, fs, io,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

#[derive(Debug)]
pub enum Error {
    NotFound,
    InvalidExecutable(PathBuf),
    Io(io::Error),
    CommandFailed { status: ExitStatus, stderr: String },
    InvalidVersionOutput,
    InvalidInventory(serde_json::Error),
    InvalidVmName,
    InvalidResources,
    TimedOut,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "Tart executable not found on PATH"),
            Self::InvalidExecutable(path) => {
                write!(f, "Not an executable file: {}", path.display())
            }
            Self::Io(error) => write!(f, "Tart I/O error: {error}"),
            Self::CommandFailed { status, .. } => write!(f, "Tart command failed: {status}"),
            Self::InvalidInventory(error) => write!(f, "Invalid Tart inventory: {error}"),
            Self::InvalidVmName => write!(f, "Invalid VM name"),
            Self::InvalidResources => write!(f, "Invalid VM resource configuration"),
            Self::TimedOut => write!(f, "Tart command timed out; VM state may have changed"),
            Self::InvalidVersionOutput => {
                write!(f, "Tart returned empty or invalid UTF-8 version output")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::InvalidInventory(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TartClient {
    executable: PathBuf,
    home: Option<PathBuf>,
}

impl TartClient {
    /// Resolve Tart using the current process PATH.
    pub fn discover() -> Result<Self, Error> {
        let path = env::var_os("PATH").ok_or(Error::NotFound)?;
        Self::discover_in(&path)
    }

    /// Resolve Tart using a caller-supplied PATH search list.
    pub fn discover_in(path: &std::ffi::OsStr) -> Result<Self, Error> {
        for directory in env::split_paths(path) {
            let candidate = directory.join("tart");
            if executable_file(&candidate) {
                return Self::from_executable(candidate);
            }
        }
        Err(Error::NotFound)
    }

    /// Resolve an explicit executable to an absolute path.
    pub fn from_executable(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref();
        if !executable_file(path) {
            return Err(Error::InvalidExecutable(path.to_owned()));
        }
        Ok(Self {
            executable: fs::canonicalize(path).map_err(Error::Io)?,
            home: None,
        })
    }

    /// Override TART_HOME for this client's subprocesses only.
    /// Without an override, the subprocess inherits the environment.
    pub fn with_home(mut self, home: impl Into<PathBuf>) -> Self {
        self.home = Some(home.into());
        self
    }

    pub fn executable(&self) -> &Path {
        &self.executable
    }

    /// Return trimmed version text without assuming a semantic version format.
    pub fn version(&self) -> Result<String, Error> {
        let output = self.output(&["--version"])?;
        let version = String::from_utf8(output).map_err(|_| Error::InvalidVersionOutput)?;
        let version = version.trim();
        if version.is_empty() {
            return Err(Error::InvalidVersionOutput);
        }
        Ok(version.to_owned())
    }

    /// List local VMs, excluding cached OCI images.
    pub fn list(&self) -> Result<Vec<VmSummary>, Error> {
        let output = self.output(&["list", "--source", "local", "--format", "json"])?;
        serde_json::from_slice(&output).map_err(Error::InvalidInventory)
    }

    /// Inspect a local VM without changing its configuration.
    pub fn inspect(&self, name: &str) -> Result<VmDetails, Error> {
        validate_name(name)?;
        let output = self.output(&["get", name, "--format", "json"])?;
        serde_json::from_slice(&output).map_err(Error::InvalidInventory)
    }

    /// Clone a local VM without requesting overwrite or automatic pruning.
    pub fn clone_local(
        &self,
        source: &str,
        destination: &str,
        timeout: Duration,
    ) -> Result<(), Error> {
        validate_name(source)?;
        validate_name(destination)?;
        if source == destination || source.contains(':') || destination.contains(':') {
            return Err(Error::InvalidVmName);
        }
        self.mutate(&["clone", source, destination], timeout)
    }

    /// Set CPU count and memory in MiB. Caller must authorize the target.
    pub fn configure_resources(
        &self,
        name: &str,
        resources: VmResources,
        timeout: Duration,
    ) -> Result<(), Error> {
        validate_name(name)?;
        if resources.cpu == 0
            || resources.memory_mib == 0
            || resources.memory_mib > u64::MAX / (1024 * 1024)
        {
            return Err(Error::InvalidResources);
        }
        let cpu = resources.cpu.to_string();
        let memory = resources.memory_mib.to_string();
        self.mutate(&["set", name, "--cpu", &cpu, "--memory", &memory], timeout)
    }

    // Mutation output is discarded to avoid pipe backpressure or inherited
    // descriptors preventing a bounded wait. Exit status remains available.
    fn mutate(&self, args: &[&str], timeout: Duration) -> Result<(), Error> {
        if timeout.is_zero() {
            return Err(Error::TimedOut);
        }
        let started = Instant::now();
        let mut command = Command::new(&self.executable);
        command
            .args(args)
            .env("TART_NO_AUTO_PRUNE", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(home) = &self.home {
            command.env("TART_HOME", home);
        }
        let mut child = command.spawn().map_err(Error::Io)?;
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(status)) => {
                    return Err(Error::CommandFailed {
                        status,
                        stderr: String::new(),
                    });
                }
                Ok(None) => {}
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Error::Io(error));
                }
            }
            let remaining = timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                let _ = child.kill();
                child.wait().map_err(Error::Io)?;
                return Err(Error::TimedOut);
            }
            std::thread::sleep(remaining.min(Duration::from_millis(10)));
        }
    }

    fn output(&self, args: &[&str]) -> Result<Vec<u8>, Error> {
        let mut command = Command::new(&self.executable);
        command.args(args);
        if let Some(home) = &self.home {
            command.env("TART_HOME", home);
        }
        let output = command.output().map_err(Error::Io)?;
        if !output.status.success() {
            return Err(Error::CommandFailed {
                status: output.status,
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }
        Ok(output.stdout)
    }
}

fn executable_file(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct VmSummary {
    pub name: String,
    pub source: String,
    pub running: bool,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct VmDetails {
    #[serde(rename = "OS")]
    pub os: String,
    #[serde(rename = "CPU")]
    pub cpu: u32,
    #[serde(rename = "Memory")]
    pub memory_mib: u64,
    pub display: String,
    #[serde(rename = "MACAddress")]
    pub mac_address: String,
    pub running: bool,
    pub state: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VmResources {
    pub cpu: u16,
    pub memory_mib: u64,
}

fn validate_name(name: &str) -> Result<(), Error> {
    if name.is_empty()
        || name.starts_with('-')
        || name.contains('/')
        || name.contains('\\')
        || name == "."
        || name == ".."
        || name.chars().any(char::is_control)
    {
        return Err(Error::InvalidVmName);
    }
    Ok(())
}
