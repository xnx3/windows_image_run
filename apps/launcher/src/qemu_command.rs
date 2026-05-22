use crate::portable_paths::PortablePaths;
use crate::resource_config::ResourceConfig;
use std::path::{Path, PathBuf};

/// 第一阶段固定的 QEMU 可执行文件名。
pub const QEMU_EXECUTABLE_NAME: &str = "qemu-system-x86_64.exe";

/// Windows 侧访问业务 Web 服务的固定端口。
pub const HOST_WEB_PORT: u16 = 18_080;

/// Docker Host 内部承接业务 Web 服务的固定端口。
pub const GUEST_WEB_PORT: u16 = 8080;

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
        let docker_host_seed_image = paths.docker_host_seed_image();
        let compose_dir = paths.compose_dir();
        let container_images_dir = paths.container_images_dir();
        let shared_dir = paths.shared_dir();

        let args = vec![
            "-machine".to_string(),
            "accel=tcg".to_string(),
            "-smp".to_string(),
            resource_config.cpu_cores().to_string(),
            "-m".to_string(),
            resource_config.memory_mib().to_string(),
            "-netdev".to_string(),
            format!("user,id=net0,hostfwd=tcp:127.0.0.1:{HOST_WEB_PORT}-:{GUEST_WEB_PORT}"),
            "-device".to_string(),
            "virtio-net-pci,netdev=net0".to_string(),
            "-drive".to_string(),
            format!(
                "file={},if=virtio,format=qcow2,cache=writeback",
                overlay_image.display()
            ),
            "-drive".to_string(),
            format!(
                "file={},media=cdrom,readonly=on",
                docker_host_seed_image.display()
            ),
            "-virtfs".to_string(),
            format!(
                "local,path={},mount_tag=compose,security_model=none,id=compose0",
                compose_dir.display()
            ),
            "-virtfs".to_string(),
            format!(
                "local,path={},mount_tag=container_images,security_model=none,id=container_images0",
                container_images_dir.display()
            ),
            "-virtfs".to_string(),
            format!(
                "local,path={},mount_tag=shared,security_model=none,id=shared0",
                shared_dir.display()
            ),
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
    use super::{QemuCommand, GUEST_WEB_PORT, HOST_WEB_PORT, QEMU_EXECUTABLE_NAME};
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
        assert!(command.args().contains(&"-smp".to_string()));
        assert!(command.args().contains(&"4".to_string()));
        assert!(command.args().contains(&"-m".to_string()));
        assert!(command.args().contains(&"8192".to_string()));
        assert!(command.args().contains(&format!(
            "user,id=net0,hostfwd=tcp:127.0.0.1:{HOST_WEB_PORT}-:{GUEST_WEB_PORT}"
        )));
        assert!(command
            .args()
            .iter()
            .any(|arg| arg.contains(r"images\overlay\user.qcow2")));
        assert!(command
            .args()
            .iter()
            .any(|arg| arg.contains(r"images\base\docker-host-seed.iso")));
        assert!(!command
            .args()
            .iter()
            .any(|arg| arg.contains(r"images\base\docker-host.qcow2")));
        assert!(command
            .args()
            .iter()
            .any(|arg| arg.contains("mount_tag=compose")));
        assert!(command
            .args()
            .iter()
            .any(|arg| arg.contains("mount_tag=container_images")));
        assert!(command
            .args()
            .iter()
            .any(|arg| arg.contains("mount_tag=shared")));
        assert!(command.args().iter().all(|arg| !arg.contains("..")));
    }
}
