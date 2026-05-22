use crate::qemu_command::QemuCommand;
use std::error::Error;
use std::fmt;
use std::process::{Child, Command, ExitStatus};

/// 正在运行的 QEMU 进程句柄。
///
/// 这个结构是第一阶段 QEMU 生命周期的唯一持有者。API 层不直接保存
/// `Child`，避免状态查询、停止和后续崩溃处理分散到多个模块。
#[derive(Debug)]
pub struct QemuProcess {
    child: Child,
}

impl QemuProcess {
    /// 按受控命令启动 QEMU。
    pub fn start(command: &QemuCommand) -> Result<Self, QemuRunnerError> {
        let child = Command::new(command.executable())
            .args(command.args())
            .spawn()
            .map_err(|source| QemuRunnerError::SpawnFailed {
                executable: command.executable().to_path_buf(),
                source,
            })?;

        Ok(Self { child })
    }

    /// 查询进程状态，并在 QEMU 已退出时回收退出状态。
    pub fn poll(&mut self) -> Result<QemuProcessState, QemuRunnerError> {
        match self.child.try_wait() {
            Ok(Some(status)) => Ok(QemuProcessState::Exited(status)),
            Ok(None) => Ok(QemuProcessState::Running),
            Err(source) => Err(QemuRunnerError::PollFailed { source }),
        }
    }

    /// 停止 QEMU。
    ///
    /// 这里先实现可靠的强制终止作为第一阶段可控停止底线。优雅关机
    /// 需要 QEMU monitor、guest agent 或 ACPI 流程配合，后续应在这里
    /// 增加“先优雅、超时后 kill”，而不是让 API 层直接操作进程。
    pub fn stop_forcefully(&mut self) -> Result<(), QemuRunnerError> {
        match self.child.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) => {}
            Err(source) => return Err(QemuRunnerError::PollFailed { source }),
        }

        self.child
            .kill()
            .map_err(|source| QemuRunnerError::KillFailed { source })?;
        self.child
            .wait()
            .map_err(|source| QemuRunnerError::WaitFailed { source })?;
        Ok(())
    }
}

/// QEMU 当前进程状态。
#[derive(Debug)]
pub enum QemuProcessState {
    /// 进程仍在运行。
    Running,
    /// 进程已经退出。
    Exited(ExitStatus),
}

/// QEMU 进程管理失败原因。
#[derive(Debug)]
pub enum QemuRunnerError {
    /// 启动 QEMU 失败。
    SpawnFailed {
        executable: std::path::PathBuf,
        source: std::io::Error,
    },
    /// 查询进程状态失败。
    PollFailed { source: std::io::Error },
    /// 强制终止失败。
    KillFailed { source: std::io::Error },
    /// 等待进程退出失败。
    WaitFailed { source: std::io::Error },
}

impl fmt::Display for QemuRunnerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SpawnFailed { executable, source } => write!(
                formatter,
                "无法启动 QEMU：{}；原因：{source}",
                executable.display()
            ),
            Self::PollFailed { source } => write!(formatter, "无法查询 QEMU 状态：{source}"),
            Self::KillFailed { source } => write!(formatter, "无法强制终止 QEMU：{source}"),
            Self::WaitFailed { source } => write!(formatter, "无法等待 QEMU 退出：{source}"),
        }
    }
}

impl Error for QemuRunnerError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::SpawnFailed { source, .. }
            | Self::PollFailed { source }
            | Self::KillFailed { source }
            | Self::WaitFailed { source } => Some(source),
        }
    }
}
