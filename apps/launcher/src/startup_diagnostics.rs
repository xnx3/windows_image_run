use crate::portable_paths::PortablePaths;
use crate::resource_config::ResourceConfig;
use std::fmt;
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
    let mut issues = Vec::new();

    check_target_platform(&mut issues);
    check_file("QEMU 可执行文件", paths.qemu_executable(), &mut issues);
    check_file("Ubuntu 24 基础镜像", paths.base_image(), &mut issues);
    check_directory("overlay 目录", paths.overlay_dir(), &mut issues);
    check_qemu_img_when_overlay_missing(paths, &mut issues);
    check_directory("固定共享目录", paths.shared_dir(), &mut issues);
    check_resource_config(resource_config, &mut issues);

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
    /// 资源配置状态异常。
    InvalidResourceConfig { message: String, suggestion: String },
}

impl DiagnosticIssue {
    /// 用户可执行的下一步处理建议。
    pub fn suggestion(&self) -> &str {
        match self {
            Self::UnsupportedPlatform { suggestion, .. }
            | Self::MissingFile { suggestion, .. }
            | Self::MissingDirectory { suggestion, .. }
            | Self::NotDirectory { suggestion, .. }
            | Self::InvalidResourceConfig { suggestion, .. } => suggestion,
        }
    }

    /// 涉及的文件或目录路径。
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::MissingFile { path, .. }
            | Self::MissingDirectory { path, .. }
            | Self::NotDirectory { path, .. } => Some(path),
            Self::UnsupportedPlatform { .. } | Self::InvalidResourceConfig { .. } => None,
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{run_startup_diagnostics, DiagnosticIssue};
    use crate::portable_paths::PortablePaths;
    use crate::resource_config::ResourceConfig;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn reports_missing_qemu_and_base_image() {
        let root = test_root("missing_files");
        fs::create_dir_all(root.join(r"images\overlay")).unwrap();
        fs::create_dir_all(root.join("shared")).unwrap();
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();

        let report = run_startup_diagnostics(&paths, ResourceConfig::default());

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
                label: "Ubuntu 24 基础镜像",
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
        fs::create_dir_all(root.join("shared")).unwrap();
        fs::write(root.join(r"runtime\qemu\qemu-system-x86_64.exe"), b"stub").unwrap();
        fs::write(root.join(r"runtime\qemu\qemu-img.exe"), b"stub").unwrap();
        fs::write(root.join(r"images\base\ubuntu-24-desktop.qcow2"), b"stub").unwrap();
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();

        let report = run_startup_diagnostics(&paths, ResourceConfig::default());

        assert!(report.is_ok(), "诊断应通过，实际问题：{}", report.summary());
        remove_test_root(&root);
    }

    #[test]
    fn does_not_require_qemu_img_when_overlay_already_exists() {
        let root = test_root("overlay_exists");
        fs::create_dir_all(root.join(r"runtime\qemu")).unwrap();
        fs::create_dir_all(root.join(r"images\base")).unwrap();
        fs::create_dir_all(root.join(r"images\overlay")).unwrap();
        fs::create_dir_all(root.join("shared")).unwrap();
        fs::write(root.join(r"runtime\qemu\qemu-system-x86_64.exe"), b"stub").unwrap();
        fs::write(root.join(r"images\base\ubuntu-24-desktop.qcow2"), b"stub").unwrap();
        fs::write(root.join(r"images\overlay\user.qcow2"), b"stub").unwrap();
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();

        let report = run_startup_diagnostics(&paths, ResourceConfig::default());

        assert!(
            report.is_ok(),
            "overlay 已存在时不应要求 qemu-img，实际问题：{}",
            report.summary()
        );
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
}
