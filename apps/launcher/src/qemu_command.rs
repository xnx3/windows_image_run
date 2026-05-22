use crate::portable_paths::PortablePaths;
use crate::resource_config::ResourceConfig;
use std::path::{Path, PathBuf};

/// 第一阶段固定的 QEMU 可执行文件名。
pub const QEMU_EXECUTABLE_NAME: &str = "qemu-system-x86_64.exe";

/// Windows 侧访问业务 Web 服务的固定端口。
pub const HOST_WEB_PORT: u16 = 18_080;

/// Docker Host 内部承接业务 Web 服务的固定端口。
pub const GUEST_WEB_PORT: u16 = 8080;

/// Docker Host 内部数据导出和诊断服务端口。
pub const GUEST_EXPORT_PORT: u16 = 18_082;

/// 第一阶段 QEMU 启动命令。
///
/// 这个结构只保存可执行文件路径和受控参数列表。它不启动进程，
/// 不检查文件存在性，也不做 overlay 创建；这些职责分别属于 runner、
/// 诊断和镜像管理。把参数生成独立出来，是为了让白名单边界只有一处。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QemuCommand {
    executable: PathBuf,
    args: Vec<String>,
}

impl QemuCommand {
    /// 根据便携路径和资源配置生成第一阶段 QEMU 命令。
    pub fn build(paths: &PortablePaths, resource_config: ResourceConfig) -> Self {
        let overlay_image = paths.overlay_image();
        let serial_log = paths.qemu_serial_log();

        let args = vec![
            "-machine".to_string(),
            "accel=tcg".to_string(),
            "-cpu".to_string(),
            "max".to_string(),
            "-smp".to_string(),
            resource_config.cpu_cores().to_string(),
            "-m".to_string(),
            resource_config.memory_mib().to_string(),
            "-netdev".to_string(),
            format!(
                "user,id=net0,hostfwd=tcp:127.0.0.1:{HOST_WEB_PORT}-:{GUEST_WEB_PORT},hostfwd=tcp:127.0.0.1:{GUEST_EXPORT_PORT}-:{GUEST_EXPORT_PORT}"
            ),
            "-device".to_string(),
            "virtio-net-pci,netdev=net0".to_string(),
            "-device".to_string(),
            "virtio-rng-pci".to_string(),
            "-drive".to_string(),
            format!(
                "file={},if=virtio,format=qcow2,cache=writeback",
                overlay_image.display()
            ),
            "-serial".to_string(),
            format!("file:{}", serial_log.display()),
            "-display".to_string(),
            "none".to_string(),
        ];

        Self {
            executable: paths.qemu_executable(),
            args,
        }
    }

    /// QEMU 可执行文件路径。
    pub fn executable(&self) -> &Path {
        &self.executable
    }

    /// 受控 QEMU 参数列表。
    pub fn args(&self) -> &[String] {
        &self.args
    }
}

#[cfg(test)]
mod tests {
    use super::{
        QemuCommand, GUEST_EXPORT_PORT, GUEST_WEB_PORT, HOST_WEB_PORT, QEMU_EXECUTABLE_NAME,
    };
    use crate::portable_paths::PortablePaths;
    use crate::resource_config::ResourceConfig;
    use std::path::PathBuf;

    #[test]
    fn builds_qemu_command_from_portable_paths() {
        let root = PathBuf::from(r"C:\portable bundle");
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();
        let config = ResourceConfig::new(4, 8192).unwrap();

        let command = QemuCommand::build(&paths, config);

        assert_eq!(
            command.executable(),
            root.join("runtime").join("qemu").join(QEMU_EXECUTABLE_NAME)
        );
        assert!(command.args().contains(&"-machine".to_string()));
        assert!(command.args().contains(&"accel=tcg".to_string()));
        assert!(command.args().contains(&"-cpu".to_string()));
        assert!(command.args().contains(&"max".to_string()));
        assert!(command.args().contains(&"-smp".to_string()));
        assert!(command.args().contains(&"4".to_string()));
        assert!(command.args().contains(&"-m".to_string()));
        assert!(command.args().contains(&"8192".to_string()));
        assert!(command.args().contains(&format!(
            "user,id=net0,hostfwd=tcp:127.0.0.1:{HOST_WEB_PORT}-:{GUEST_WEB_PORT},hostfwd=tcp:127.0.0.1:{GUEST_EXPORT_PORT}-:{GUEST_EXPORT_PORT}"
        )));
        assert!(command
            .args()
            .iter()
            .any(|arg| arg.contains(r"images\overlay\user.qcow2")));
        assert!(!command
            .args()
            .iter()
            .any(|arg| arg.contains(r"images\base\docker-host.qcow2")));
        assert!(command
            .args()
            .iter()
            .any(|arg| arg.contains(r"logs\qemu-serial.log")));
        assert!(command.args().contains(&"virtio-rng-pci".to_string()));
        assert!(command.args().contains(&"-display".to_string()));
        assert!(command.args().contains(&"none".to_string()));
        assert!(!command.args().contains(&"-virtfs".to_string()));
        assert!(command.args().iter().all(|arg| !arg.contains("..")));
    }
}
