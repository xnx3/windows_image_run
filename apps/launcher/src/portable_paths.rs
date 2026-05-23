use std::env;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::overlay_image::QEMU_IMG_EXECUTABLE_NAME;
use crate::qemu_command::QEMU_EXECUTABLE_NAME;

/// 便携包内所有运行时路径的唯一解析入口。
///
/// 第一阶段要求便携包可以被移动或重命名，因此代码里不能散落
/// `H:\...`、`C:\...` 这类绝对路径，也不能让 UI 传入任意主机路径。
/// 后续模块需要运行时目录时都应从这里取路径，确保根目录推导规则
/// 只有一处，出问题时也只需要追踪这一处。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortablePaths {
    root: PathBuf,
}

impl PortablePaths {
    /// 根据当前启动器可执行文件位置推导便携包根目录。
    ///
    /// Windows 发布形态中启动器位于便携包根目录，例如：
    /// `windows_image_run/launcher.exe`。因此可执行文件父目录就是根目录。
    pub fn from_current_exe() -> Result<Self, PortablePathError> {
        let exe_path = env::current_exe().map_err(PortablePathError::CurrentExe)?;
        Self::from_exe_path(exe_path)
    }

    /// 从指定可执行文件路径推导便携包根目录。
    ///
    /// 这个函数主要用于测试和后续启动器自检。它不做 canonicalize，
    /// 因为第一阶段的核心约束是相对便携包根目录组织路径，而不是
    /// 在解析阶段访问文件系统。实际文件是否存在由启动前诊断负责。
    pub fn from_exe_path(exe_path: impl AsRef<Path>) -> Result<Self, PortablePathError> {
        let exe_path = exe_path.as_ref();
        let root = exe_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .ok_or_else(|| PortablePathError::ExeHasNoParent {
                exe_path: exe_path.to_path_buf(),
            })?;

        Ok(Self {
            root: root.to_path_buf(),
        })
    }

    /// 便携包根目录。
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 内置 Chromium 目录。
    pub fn chromium_dir(&self) -> PathBuf {
        self.join(["runtime", "chromium"])
    }

    /// 内置 QEMU 目录。
    pub fn qemu_dir(&self) -> PathBuf {
        self.join(["runtime", "qemu"])
    }

    /// 第一阶段固定 QEMU 可执行文件路径。
    pub fn qemu_executable(&self) -> PathBuf {
        self.qemu_dir().join(QEMU_EXECUTABLE_NAME)
    }

    /// 第一阶段固定 qemu-img 可执行文件路径。
    pub fn qemu_img_executable(&self) -> PathBuf {
        self.qemu_dir().join(QEMU_IMG_EXECUTABLE_NAME)
    }

    /// QEMU 固件目录。
    pub fn firmware_dir(&self) -> PathBuf {
        self.join(["runtime", "firmware"])
    }

    /// 第一阶段固定 Docker Host 基础镜像路径。
    pub fn base_image(&self) -> PathBuf {
        self.join(["images", "base", "docker-host.qcow2"])
    }

    /// 第一阶段固定用户 overlay 路径。
    pub fn overlay_image(&self) -> PathBuf {
        self.join(["images", "overlay", "user.qcow2"])
    }

    /// 用户 overlay 所在目录。
    pub fn overlay_dir(&self) -> PathBuf {
        self.join(["images", "overlay"])
    }

    /// 业务 Docker Compose 项目根目录。
    ///
    /// compose 文件、离线镜像包和卷初始数据都从这个目录继续派生，避免多个顶层
    /// 目录各自维护路径合同。
    pub fn docker_compose_dir(&self) -> PathBuf {
        self.join(["docker-compose"])
    }

    /// 业务 Compose 文件路径。
    pub fn compose_file(&self) -> PathBuf {
        self.join(["docker-compose", "docker-compose.yml"])
    }

    /// docker-compose/images 下的离线 Docker 镜像包目录。
    pub fn compose_images_dir(&self) -> PathBuf {
        self.join(["docker-compose", "images"])
    }

    /// docker-compose/volumes 下的卷初始数据目录。
    pub fn compose_volumes_dir(&self) -> PathBuf {
        self.join(["docker-compose", "volumes"])
    }

    /// 唯一允许暴露给 Linux 环境的主机共享目录。
    pub fn shared_dir(&self) -> PathBuf {
        self.compose_volumes_dir()
    }

    /// 从 Docker Host 导出的 shared 数据包目录。
    pub fn exports_dir(&self) -> PathBuf {
        self.join(["exports"])
    }

    /// 固定 compose 目录。
    pub fn compose_dir(&self) -> PathBuf {
        self.docker_compose_dir()
    }

    /// 固定 docker-compose.yml 路径。
    pub fn legacy_compose_file(&self) -> PathBuf {
        self.compose_file()
    }

    /// 固定 Docker 镜像 tar 目录。
    pub fn container_images_dir(&self) -> PathBuf {
        self.compose_images_dir()
    }

    /// 启动器配置目录。
    pub fn config_dir(&self) -> PathBuf {
        self.join(["data", "config"])
    }

    /// 启动器运行状态目录。
    pub fn state_dir(&self) -> PathBuf {
        self.join(["data", "state"])
    }

    /// 启动器日志目录。
    pub fn logs_dir(&self) -> PathBuf {
        self.join(["logs"])
    }

    /// QEMU 串口日志路径。
    pub fn qemu_serial_log(&self) -> PathBuf {
        self.join(["logs", "qemu-serial.log"])
    }

    /// 内置 UI 首页。
    pub fn ui_index(&self) -> PathBuf {
        self.join(["apps", "ui", "index.html"])
    }

    /// 内置 UI 样式文件。
    pub fn ui_styles(&self) -> PathBuf {
        self.join(["apps", "ui", "styles", "app.css"])
    }

    /// 内置 UI 脚本文件。
    pub fn ui_script(&self) -> PathBuf {
        self.join(["apps", "ui", "scripts", "app.js"])
    }

    fn join<const N: usize>(&self, segments: [&str; N]) -> PathBuf {
        let mut path = self.root.clone();
        for segment in segments {
            path.push(segment);
        }
        path
    }
}

/// 便携路径解析失败原因。
#[derive(Debug)]
pub enum PortablePathError {
    /// 无法读取当前进程可执行文件路径。
    CurrentExe(std::io::Error),
    /// 可执行文件路径没有父目录，无法推导便携包根目录。
    ExeHasNoParent { exe_path: PathBuf },
}

impl fmt::Display for PortablePathError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CurrentExe(error) => {
                write!(formatter, "无法读取当前启动器路径：{error}")
            }
            Self::ExeHasNoParent { exe_path } => write!(
                formatter,
                "启动器路径没有父目录，无法推导便携包根目录：{}",
                exe_path.display()
            ),
        }
    }
}

impl Error for PortablePathError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::CurrentExe(error) => Some(error),
            Self::ExeHasNoParent { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PortablePathError, PortablePaths};
    use std::path::PathBuf;

    #[test]
    fn derives_root_from_launcher_path() {
        let root = PathBuf::from(r"C:\portable bundle");
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();

        assert_eq!(paths.root(), root.as_path());
    }

    #[test]
    fn resolves_all_runtime_paths_from_portable_root() {
        let root = PathBuf::from(r"C:\portable bundle");
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();

        assert_eq!(paths.chromium_dir(), root.join(r"runtime\chromium"));
        assert_eq!(paths.qemu_dir(), root.join(r"runtime\qemu"));
        assert_eq!(
            paths.qemu_executable(),
            root.join(r"runtime\qemu\qemu-system-x86_64.exe")
        );
        assert_eq!(
            paths.qemu_img_executable(),
            root.join(r"runtime\qemu\qemu-img.exe")
        );
        assert_eq!(paths.firmware_dir(), root.join(r"runtime\firmware"));
        assert_eq!(
            paths.base_image(),
            root.join(r"images\base\docker-host.qcow2")
        );
        assert_eq!(
            paths.overlay_image(),
            root.join(r"images\overlay\user.qcow2")
        );
        assert_eq!(paths.exports_dir(), root.join("exports"));
        assert_eq!(paths.docker_compose_dir(), root.join("docker-compose"));
        assert_eq!(
            paths.compose_file(),
            root.join(r"docker-compose\docker-compose.yml")
        );
        assert_eq!(
            paths.compose_images_dir(),
            root.join(r"docker-compose\images")
        );
        assert_eq!(
            paths.compose_volumes_dir(),
            root.join(r"docker-compose\volumes")
        );
        assert_eq!(paths.config_dir(), root.join(r"data\config"));
        assert_eq!(paths.state_dir(), root.join(r"data\state"));
        assert_eq!(paths.logs_dir(), root.join("logs"));
        assert_eq!(paths.qemu_serial_log(), root.join(r"logs\qemu-serial.log"));
        assert_eq!(paths.ui_index(), root.join(r"apps\ui\index.html"));
        assert_eq!(paths.ui_styles(), root.join(r"apps\ui\styles\app.css"));
        assert_eq!(paths.ui_script(), root.join(r"apps\ui\scripts\app.js"));
    }

    #[test]
    fn rejects_launcher_path_without_parent() {
        let error = PortablePaths::from_exe_path("launcher.exe").unwrap_err();

        assert!(matches!(error, PortablePathError::ExeHasNoParent { .. }));
    }
}
