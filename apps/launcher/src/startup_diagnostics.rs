use crate::portable_paths::PortablePaths;
use crate::qemu_command::HOST_WEB_PORT;
use crate::resource_config::ResourceConfig;
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::net::TcpListener;
use std::path::{Path, PathBuf};

/// 启动前诊断结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticReport {
    issues: Vec<DiagnosticIssue>,
}

impl DiagnosticReport {
    /// 没有发现阻塞启动的问题。
    pub fn is_ok(&self) -> bool {
        self.issues.is_empty()
    }

    /// 阻塞启动的问题列表。
    pub fn issues(&self) -> &[DiagnosticIssue] {
        &self.issues
    }

    /// 用于 UI 展示的中文摘要。
    pub fn summary(&self) -> String {
        if self.is_ok() {
            return "启动前诊断通过。".to_string();
        }

        self.issues
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("；")
    }
}

/// 执行第一阶段启动前诊断。
///
/// 诊断只验证启动 QEMU 的前置条件，不做修复动作。比如基础镜像缺失
/// 应该明确报错，而不是创建空文件；overlay 的创建属于镜像管理模块，
/// 不能混在诊断里，否则故障来源会变得模糊。
pub fn run_startup_diagnostics(
    paths: &PortablePaths,
    resource_config: ResourceConfig,
) -> DiagnosticReport {
    run_startup_diagnostics_with_port_check(paths, resource_config, true)
}

fn run_startup_diagnostics_with_port_check(
    paths: &PortablePaths,
    resource_config: ResourceConfig,
    should_check_host_web_port: bool,
) -> DiagnosticReport {
    let mut issues = Vec::new();

    check_target_platform(&mut issues);
    check_file("QEMU 可执行文件", paths.qemu_executable(), &mut issues);
    check_base_image(paths.base_image(), &mut issues);
    check_file(
        "Docker Host 初始化 seed ISO",
        paths.docker_host_seed_image(),
        &mut issues,
    );
    check_file("docker-compose.yml", paths.compose_file(), &mut issues);
    check_container_images(paths.container_images_dir(), &mut issues);
    check_directory("overlay 目录", paths.overlay_dir(), &mut issues);
    check_qemu_img_when_overlay_missing(paths, &mut issues);
    check_directory("固定共享目录", paths.shared_dir(), &mut issues);
    check_resource_config(resource_config, &mut issues);
    if should_check_host_web_port {
        check_host_web_port(&mut issues);
    }

    DiagnosticReport { issues }
}

fn check_target_platform(issues: &mut Vec<DiagnosticIssue>) {
    if !cfg!(windows) {
        issues.push(DiagnosticIssue::UnsupportedPlatform {
            message: "当前构建目标不是 Windows。".to_string(),
            suggestion: "请在 Windows 10 21H2+ x64 或 Windows 11 x64 上运行启动器。".to_string(),
        });
    }

    if !cfg!(target_arch = "x86_64") {
        issues.push(DiagnosticIssue::UnsupportedPlatform {
            message: "当前构建目标不是 x64。".to_string(),
            suggestion: "请使用 x64 版本启动器。".to_string(),
        });
    }
}

fn check_file(label: &'static str, path: PathBuf, issues: &mut Vec<DiagnosticIssue>) {
    if path.is_file() {
        return;
    }

    issues.push(DiagnosticIssue::MissingFile {
        label,
        path,
        suggestion: format!("请确认发布包内包含{label}，并且便携包没有被杀软或清理工具删改。"),
    });
}

fn check_base_image(path: PathBuf, issues: &mut Vec<DiagnosticIssue>) {
    if !path.is_file() {
        issues.push(DiagnosticIssue::MissingFile {
            label: "Docker Host 基础镜像",
            path,
            suggestion: "请确认发布包内包含 QEMU 可启动的 Linux Docker Host qcow2 虚拟机磁盘。"
                .to_string(),
        });
        return;
    }

    if !has_qcow2_magic(&path) {
        issues.push(DiagnosticIssue::InvalidBaseImageFormat {
            path,
            suggestion:
                "请提供 qcow2 虚拟机磁盘镜像；Docker 镜像、tar 包或 docker-compose 服务镜像不能直接用于 QEMU。"
                    .to_string(),
        });
    }
}

fn check_container_images(path: PathBuf, issues: &mut Vec<DiagnosticIssue>) {
    if !path.is_dir() {
        issues.push(DiagnosticIssue::MissingDirectory {
            label: "Docker 镜像目录",
            path,
            suggestion:
                "请创建 container-images 目录，并放入至少一个 docker save 导出的 .tar 文件。"
                    .to_string(),
        });
        return;
    }

    let has_tar = std::fs::read_dir(&path)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .any(|entry| {
            entry.path().is_file()
                && entry
                    .path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("tar"))
        });

    if !has_tar {
        issues.push(DiagnosticIssue::MissingContainerImage {
            path,
            suggestion: "请使用 docker save 导出业务镜像 tar，并放入 container-images/。"
                .to_string(),
        });
    }
}

fn has_qcow2_magic(path: &Path) -> bool {
    let mut magic = [0_u8; 4];
    let Ok(mut file) = File::open(path) else {
        return false;
    };

    file.read_exact(&mut magic).is_ok() && magic == [b'Q', b'F', b'I', 0xfb]
}

fn check_directory(label: &'static str, path: PathBuf, issues: &mut Vec<DiagnosticIssue>) {
    if !path.exists() {
        issues.push(DiagnosticIssue::MissingDirectory {
            label,
            path,
            suggestion: format!("请确认便携包目录可写，然后重新启动启动器创建{label}。"),
        });
        return;
    }

    if !path.is_dir() {
        issues.push(DiagnosticIssue::NotDirectory {
            label,
            path,
            suggestion: format!("请移除同名文件，并让启动器重新创建{label}。"),
        });
    }
}

fn check_qemu_img_when_overlay_missing(paths: &PortablePaths, issues: &mut Vec<DiagnosticIssue>) {
    if paths.overlay_image().is_file() {
        return;
    }

    check_file("qemu-img 可执行文件", paths.qemu_img_executable(), issues);
}

fn check_resource_config(resource_config: ResourceConfig, issues: &mut Vec<DiagnosticIssue>) {
    if resource_config.cpu_cores() == 0 || resource_config.memory_mib() == 0 {
        issues.push(DiagnosticIssue::InvalidResourceConfig {
            message: "CPU 或内存配置为空。".to_string(),
            suggestion: "请在资源配置中保存合法的 CPU 核心数和内存 MiB。".to_string(),
        });
    }
}

fn check_host_web_port(issues: &mut Vec<DiagnosticIssue>) {
    if TcpListener::bind(("127.0.0.1", HOST_WEB_PORT)).is_ok() {
        return;
    }

    issues.push(DiagnosticIssue::HostWebPortUnavailable {
        port: HOST_WEB_PORT,
        suggestion: format!(
            "请关闭占用 127.0.0.1:{HOST_WEB_PORT} 的程序后再启动，第一阶段固定使用该端口访问业务 Web 服务。"
        ),
    });
}

/// 单条诊断问题。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticIssue {
    /// 系统或架构不符合第一阶段范围。
    UnsupportedPlatform { message: String, suggestion: String },
    /// 必需文件缺失。
    MissingFile {
        label: &'static str,
        path: PathBuf,
        suggestion: String,
    },
    /// 必需目录缺失。
    MissingDirectory {
        label: &'static str,
        path: PathBuf,
        suggestion: String,
    },
    /// 目标路径存在但不是目录。
    NotDirectory {
        label: &'static str,
        path: PathBuf,
        suggestion: String,
    },
    /// 基础镜像存在，但不是 qcow2 虚拟机磁盘。
    InvalidBaseImageFormat { path: PathBuf, suggestion: String },
    /// Docker 镜像 tar 缺失。
    MissingContainerImage { path: PathBuf, suggestion: String },
    /// 资源配置状态异常。
    InvalidResourceConfig { message: String, suggestion: String },
    /// Windows 侧固定 Web 服务端口不可用。
    HostWebPortUnavailable { port: u16, suggestion: String },
}

impl DiagnosticIssue {
    /// 用户可执行的下一步处理建议。
    pub fn suggestion(&self) -> &str {
        match self {
            Self::UnsupportedPlatform { suggestion, .. }
            | Self::MissingFile { suggestion, .. }
            | Self::MissingDirectory { suggestion, .. }
            | Self::NotDirectory { suggestion, .. }
            | Self::InvalidBaseImageFormat { suggestion, .. }
            | Self::MissingContainerImage { suggestion, .. }
            | Self::InvalidResourceConfig { suggestion, .. }
            | Self::HostWebPortUnavailable { suggestion, .. } => suggestion,
        }
    }

    /// 涉及的文件或目录路径。
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::MissingFile { path, .. }
            | Self::MissingDirectory { path, .. }
            | Self::NotDirectory { path, .. }
            | Self::InvalidBaseImageFormat { path, .. }
            | Self::MissingContainerImage { path, .. } => Some(path),
            Self::UnsupportedPlatform { .. }
            | Self::InvalidResourceConfig { .. }
            | Self::HostWebPortUnavailable { .. } => None,
        }
    }
}

impl fmt::Display for DiagnosticIssue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedPlatform {
                message,
                suggestion,
            }
            | Self::InvalidResourceConfig {
                message,
                suggestion,
            } => {
                write!(formatter, "{message} 建议：{suggestion}")
            }
            Self::MissingFile {
                label,
                path,
                suggestion,
            } => write!(
                formatter,
                "{label}缺失：{}。建议：{suggestion}",
                path.display()
            ),
            Self::MissingDirectory {
                label,
                path,
                suggestion,
            } => write!(
                formatter,
                "{label}缺失：{}。建议：{suggestion}",
                path.display()
            ),
            Self::NotDirectory {
                label,
                path,
                suggestion,
            } => write!(
                formatter,
                "{label}不是目录：{}。建议：{suggestion}",
                path.display()
            ),
            Self::InvalidBaseImageFormat { path, suggestion } => write!(
                formatter,
                "基础镜像不是 qcow2 虚拟机磁盘：{}。建议：{suggestion}",
                path.display()
            ),
            Self::MissingContainerImage { path, suggestion } => write!(
                formatter,
                "Docker 镜像 tar 缺失：{}。建议：{suggestion}",
                path.display()
            ),
            Self::HostWebPortUnavailable { port, suggestion } => {
                write!(
                    formatter,
                    "Web 服务端口不可用：127.0.0.1:{port}。建议：{suggestion}"
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{run_startup_diagnostics_with_port_check, DiagnosticIssue};
    use crate::portable_paths::PortablePaths;
    use crate::qemu_command::HOST_WEB_PORT;
    use crate::resource_config::ResourceConfig;
    use std::fs;
    use std::net::TcpListener;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn reports_missing_qemu_and_base_image() {
        let root = test_root("missing_files");
        fs::create_dir_all(root.join(r"images\overlay")).unwrap();
        fs::create_dir_all(root.join("shared")).unwrap();
        fs::create_dir_all(root.join("container-images")).unwrap();
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();

        let report =
            run_startup_diagnostics_with_port_check(&paths, ResourceConfig::default(), false);

        assert!(!report.is_ok());
        assert!(report.issues().iter().any(|issue| matches!(
            issue,
            DiagnosticIssue::MissingFile {
                label: "QEMU 可执行文件",
                ..
            }
        )));
        assert!(report.issues().iter().any(|issue| matches!(
            issue,
            DiagnosticIssue::MissingFile {
                label: "Docker Host 基础镜像",
                ..
            }
        )));
        assert!(report.issues().iter().any(|issue| matches!(
            issue,
            DiagnosticIssue::MissingFile {
                label: "Docker Host 初始化 seed ISO",
                ..
            }
        )));
        assert!(report.issues().iter().any(|issue| matches!(
            issue,
            DiagnosticIssue::MissingFile {
                label: "qemu-img 可执行文件",
                ..
            }
        )));
        remove_test_root(&root);
    }

    #[test]
    fn passes_when_required_files_and_directories_exist() {
        let root = test_root("passes");
        fs::create_dir_all(root.join(r"runtime\qemu")).unwrap();
        fs::create_dir_all(root.join(r"images\base")).unwrap();
        fs::create_dir_all(root.join(r"images\overlay")).unwrap();
        fs::create_dir_all(root.join("compose")).unwrap();
        fs::create_dir_all(root.join("container-images")).unwrap();
        fs::create_dir_all(root.join("shared")).unwrap();
        fs::write(root.join(r"runtime\qemu\qemu-system-x86_64.exe"), b"stub").unwrap();
        fs::write(root.join(r"runtime\qemu\qemu-img.exe"), b"stub").unwrap();
        write_qcow2_stub(root.join(r"images\base\docker-host.qcow2"));
        fs::write(root.join(r"images\base\docker-host-seed.iso"), b"stub").unwrap();
        fs::write(root.join(r"compose\docker-compose.yml"), b"services: {}").unwrap();
        fs::write(root.join(r"container-images\app.tar"), b"stub").unwrap();
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();

        let report =
            run_startup_diagnostics_with_port_check(&paths, ResourceConfig::default(), false);

        assert!(report.is_ok(), "诊断应通过，实际问题：{}", report.summary());
        remove_test_root(&root);
    }

    #[test]
    fn does_not_require_qemu_img_when_overlay_already_exists() {
        let root = test_root("overlay_exists");
        fs::create_dir_all(root.join(r"runtime\qemu")).unwrap();
        fs::create_dir_all(root.join(r"images\base")).unwrap();
        fs::create_dir_all(root.join(r"images\overlay")).unwrap();
        fs::create_dir_all(root.join("compose")).unwrap();
        fs::create_dir_all(root.join("container-images")).unwrap();
        fs::create_dir_all(root.join("shared")).unwrap();
        fs::write(root.join(r"runtime\qemu\qemu-system-x86_64.exe"), b"stub").unwrap();
        write_qcow2_stub(root.join(r"images\base\docker-host.qcow2"));
        fs::write(root.join(r"images\base\docker-host-seed.iso"), b"stub").unwrap();
        fs::write(root.join(r"images\overlay\user.qcow2"), b"stub").unwrap();
        fs::write(root.join(r"compose\docker-compose.yml"), b"services: {}").unwrap();
        fs::write(root.join(r"container-images\app.tar"), b"stub").unwrap();
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();

        let report =
            run_startup_diagnostics_with_port_check(&paths, ResourceConfig::default(), false);

        assert!(
            report.is_ok(),
            "overlay 已存在时不应要求 qemu-img，实际问题：{}",
            report.summary()
        );
        remove_test_root(&root);
    }

    #[test]
    fn rejects_non_qcow2_base_image() {
        let root = test_root("rejects_non_qcow2");
        fs::create_dir_all(root.join(r"runtime\qemu")).unwrap();
        fs::create_dir_all(root.join(r"images\base")).unwrap();
        fs::create_dir_all(root.join(r"images\overlay")).unwrap();
        fs::create_dir_all(root.join("compose")).unwrap();
        fs::create_dir_all(root.join("container-images")).unwrap();
        fs::create_dir_all(root.join("shared")).unwrap();
        fs::write(root.join(r"runtime\qemu\qemu-system-x86_64.exe"), b"stub").unwrap();
        fs::write(root.join(r"runtime\qemu\qemu-img.exe"), b"stub").unwrap();
        fs::write(root.join(r"images\base\docker-host.qcow2"), b"docker tar").unwrap();
        fs::write(root.join(r"images\base\docker-host-seed.iso"), b"stub").unwrap();
        fs::write(root.join(r"compose\docker-compose.yml"), b"services: {}").unwrap();
        fs::write(root.join(r"container-images\app.tar"), b"stub").unwrap();
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();

        let report =
            run_startup_diagnostics_with_port_check(&paths, ResourceConfig::default(), false);

        assert!(report
            .issues()
            .iter()
            .any(|issue| matches!(issue, DiagnosticIssue::InvalidBaseImageFormat { .. })));
        remove_test_root(&root);
    }

    #[test]
    fn reports_occupied_host_web_port() {
        let Ok(_reserved_port) = TcpListener::bind(("127.0.0.1", HOST_WEB_PORT)) else {
            return;
        };
        let root = test_root("occupied_host_web_port");
        fs::create_dir_all(root.join(r"runtime\qemu")).unwrap();
        fs::create_dir_all(root.join(r"images\base")).unwrap();
        fs::create_dir_all(root.join(r"images\overlay")).unwrap();
        fs::create_dir_all(root.join("compose")).unwrap();
        fs::create_dir_all(root.join("container-images")).unwrap();
        fs::create_dir_all(root.join("shared")).unwrap();
        fs::write(root.join(r"runtime\qemu\qemu-system-x86_64.exe"), b"stub").unwrap();
        fs::write(root.join(r"runtime\qemu\qemu-img.exe"), b"stub").unwrap();
        write_qcow2_stub(root.join(r"images\base\docker-host.qcow2"));
        fs::write(root.join(r"images\base\docker-host-seed.iso"), b"stub").unwrap();
        fs::write(root.join(r"compose\docker-compose.yml"), b"services: {}").unwrap();
        fs::write(root.join(r"container-images\app.tar"), b"stub").unwrap();
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();

        let report =
            run_startup_diagnostics_with_port_check(&paths, ResourceConfig::default(), true);

        assert!(report.issues().iter().any(|issue| matches!(
            issue,
            DiagnosticIssue::HostWebPortUnavailable { port, .. } if *port == HOST_WEB_PORT
        )));
        remove_test_root(&root);
    }

    fn test_root(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();

        std::env::temp_dir().join(format!(
            "windows_image_run_{name}_{}_{}",
            std::process::id(),
            nanos
        ))
    }

    fn remove_test_root(root: &Path) {
        if root.exists() {
            fs::remove_dir_all(root).unwrap();
        }
    }

    fn write_qcow2_stub(path: PathBuf) {
        fs::write(path, [b'Q', b'F', b'I', 0xfb, 0, 0, 0, 3]).unwrap();
    }
}
