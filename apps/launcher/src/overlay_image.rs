use crate::portable_paths::PortablePaths;
use std::error::Error;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// 第一阶段固定的 qemu-img 可执行文件名。
pub const QEMU_IMG_EXECUTABLE_NAME: &str = "qemu-img.exe";

/// 确保用户 overlay 存在。
///
/// 如果 overlay 已存在，本函数不修改它；如果不存在，则调用随包
/// `qemu-img` 基于只读基础镜像创建 qcow2 overlay。这里不做备份、
/// 恢复或重置，保持第一阶段边界清晰。
pub fn ensure_overlay_image(paths: &PortablePaths) -> Result<(), OverlayImageError> {
    let overlay = paths.overlay_image();
    if overlay.is_file() {
        return Ok(());
    }

    let base = paths.base_image();
    if !base.is_file() {
        return Err(OverlayImageError::BaseImageMissing { path: base });
    }

    let qemu_img = paths.qemu_img_executable();
    if !qemu_img.is_file() {
        return Err(OverlayImageError::QemuImgMissing { path: qemu_img });
    }

    let overlay_dir = paths.overlay_dir();
    fs::create_dir_all(&overlay_dir).map_err(|source| OverlayImageError::CreateOverlayDir {
        path: overlay_dir,
        source,
    })?;

    let command = QemuImgCreateCommand::build(paths);
    let output = Command::new(command.executable())
        .args(command.args())
        .output()
        .map_err(|source| OverlayImageError::RunQemuImg {
            executable: command.executable().to_path_buf(),
            source,
        })?;

    if !output.status.success() {
        return Err(OverlayImageError::QemuImgFailed {
            executable: command.executable().to_path_buf(),
            status: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }

    Ok(())
}

/// 受控的 qemu-img overlay 创建命令。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QemuImgCreateCommand {
    executable: PathBuf,
    args: Vec<String>,
}

impl QemuImgCreateCommand {
    /// 生成 `qemu-img create` 参数。
    pub fn build(paths: &PortablePaths) -> Self {
        let args = vec![
            "create".to_string(),
            "-f".to_string(),
            "qcow2".to_string(),
            "-F".to_string(),
            "qcow2".to_string(),
            "-b".to_string(),
            paths.base_image().display().to_string(),
            paths.overlay_image().display().to_string(),
        ];

        Self {
            executable: paths.qemu_img_executable(),
            args,
        }
    }

    /// qemu-img 可执行文件路径。
    pub fn executable(&self) -> &Path {
        &self.executable
    }

    /// 受控参数列表。
    pub fn args(&self) -> &[String] {
        &self.args
    }
}

/// overlay 准备失败原因。
#[derive(Debug)]
pub enum OverlayImageError {
    /// 基础镜像不存在。
    BaseImageMissing { path: PathBuf },
    /// qemu-img 不存在。
    QemuImgMissing { path: PathBuf },
    /// 无法创建 overlay 目录。
    CreateOverlayDir {
        path: PathBuf,
        source: std::io::Error,
    },
    /// 启动 qemu-img 失败。
    RunQemuImg {
        executable: PathBuf,
        source: std::io::Error,
    },
    /// qemu-img 返回失败状态。
    QemuImgFailed {
        executable: PathBuf,
        status: Option<i32>,
        stderr: String,
    },
}

impl fmt::Display for OverlayImageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BaseImageMissing { path } => {
                write!(
                    formatter,
                    "基础镜像不存在，无法创建 overlay：{}",
                    path.display()
                )
            }
            Self::QemuImgMissing { path } => {
                write!(
                    formatter,
                    "qemu-img 不存在，无法创建 overlay：{}",
                    path.display()
                )
            }
            Self::CreateOverlayDir { path, source } => write!(
                formatter,
                "无法创建 overlay 目录：{}；原因：{source}",
                path.display()
            ),
            Self::RunQemuImg { executable, source } => write!(
                formatter,
                "无法启动 qemu-img：{}；原因：{source}",
                executable.display()
            ),
            Self::QemuImgFailed {
                executable,
                status,
                stderr,
            } => write!(
                formatter,
                "qemu-img 创建 overlay 失败：{}；退出码：{:?}；错误：{}",
                executable.display(),
                status,
                stderr
            ),
        }
    }
}

impl Error for OverlayImageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::CreateOverlayDir { source, .. } | Self::RunQemuImg { source, .. } => Some(source),
            Self::BaseImageMissing { .. }
            | Self::QemuImgMissing { .. }
            | Self::QemuImgFailed { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{QemuImgCreateCommand, QEMU_IMG_EXECUTABLE_NAME};
    use crate::portable_paths::PortablePaths;
    use std::path::PathBuf;

    #[test]
    fn builds_overlay_create_command_from_portable_paths() {
        let root = PathBuf::from(r"C:\portable bundle");
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();

        let command = QemuImgCreateCommand::build(&paths);

        assert_eq!(
            command.executable(),
            root.join("runtime")
                .join("qemu")
                .join(QEMU_IMG_EXECUTABLE_NAME)
        );
        assert_eq!(command.args()[0], "create");
        assert!(command.args().contains(&"-b".to_string()));
        assert!(command
            .args()
            .iter()
            .any(|arg| arg.contains(r"images\base\ubuntu-24-desktop.qcow2")));
        assert!(command
            .args()
            .iter()
            .any(|arg| arg.contains(r"images\overlay\user.qcow2")));
    }
}
