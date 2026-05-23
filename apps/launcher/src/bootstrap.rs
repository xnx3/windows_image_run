use crate::portable_paths::PortablePaths;
use std::error::Error;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

/// 启动器启动时必须先保证这些目录可用。
///
/// 只在这里创建会被启动器写入的目录。`runtime/chromium`、`runtime/qemu`
/// 和 `images/base` 属于随包预置内容，缺失时应由后续诊断报告，而不是
/// 在启动时静默创建空目录掩盖发布包问题。
pub fn ensure_writable_dirs(paths: &PortablePaths) -> Result<(), BootstrapError> {
    for dir in writable_dirs(paths) {
        ensure_dir(&dir)?;
        verify_writable(&dir)?;
    }

    Ok(())
}

fn writable_dirs(paths: &PortablePaths) -> Vec<RequiredDir> {
    vec![
        RequiredDir::new("用户 overlay 目录", paths.overlay_dir()),
        RequiredDir::new("Docker Compose 项目目录", paths.docker_compose_dir()),
        RequiredDir::new("Docker 镜像包目录", paths.compose_images_dir()),
        RequiredDir::new("Docker volumes 目录", paths.compose_volumes_dir()),
        RequiredDir::new("启动器配置目录", paths.config_dir()),
        RequiredDir::new("启动器状态目录", paths.state_dir()),
        RequiredDir::new("日志目录", paths.logs_dir()),
        RequiredDir::new("导出数据目录", paths.exports_dir()),
    ]
}

fn ensure_dir(dir: &RequiredDir) -> Result<(), BootstrapError> {
    fs::create_dir_all(&dir.path).map_err(|source| BootstrapError::CreateDir {
        label: dir.label,
        path: dir.path.clone(),
        source,
    })?;

    if !dir.path.is_dir() {
        return Err(BootstrapError::NotDirectory {
            label: dir.label,
            path: dir.path.clone(),
        });
    }

    Ok(())
}

fn verify_writable(dir: &RequiredDir) -> Result<(), BootstrapError> {
    let probe_path = dir.path.join(format!(".write-test-{}", std::process::id()));
    let mut probe_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe_path)
        .map_err(|source| BootstrapError::CreateWriteProbe {
            label: dir.label,
            path: probe_path.clone(),
            source,
        })?;

    probe_file
        .write_all(b"ok")
        .map_err(|source| BootstrapError::WriteProbe {
            label: dir.label,
            path: probe_path.clone(),
            source,
        })?;

    drop(probe_file);

    fs::remove_file(&probe_path).map_err(|source| BootstrapError::RemoveWriteProbe {
        label: dir.label,
        path: probe_path,
        source,
    })?;

    Ok(())
}

#[derive(Debug)]
struct RequiredDir {
    label: &'static str,
    path: PathBuf,
}

impl RequiredDir {
    fn new(label: &'static str, path: PathBuf) -> Self {
        Self { label, path }
    }
}

/// 启动阶段目录准备失败原因。
#[derive(Debug)]
pub enum BootstrapError {
    /// 创建目录失败。
    CreateDir {
        label: &'static str,
        path: PathBuf,
        source: std::io::Error,
    },
    /// 目标路径存在，但不是目录。
    NotDirectory { label: &'static str, path: PathBuf },
    /// 无法创建写入探测文件。
    CreateWriteProbe {
        label: &'static str,
        path: PathBuf,
        source: std::io::Error,
    },
    /// 写入探测文件失败。
    WriteProbe {
        label: &'static str,
        path: PathBuf,
        source: std::io::Error,
    },
    /// 删除写入探测文件失败。
    RemoveWriteProbe {
        label: &'static str,
        path: PathBuf,
        source: std::io::Error,
    },
}

impl fmt::Display for BootstrapError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CreateDir {
                label,
                path,
                source,
            } => write!(
                formatter,
                "无法创建{label}：{}；原因：{source}",
                path.display()
            ),
            Self::NotDirectory { label, path } => {
                write!(formatter, "{label}不是目录：{}", path.display())
            }
            Self::CreateWriteProbe {
                label,
                path,
                source,
            } => write!(
                formatter,
                "无法在{label}创建写入探测文件：{}；原因：{source}",
                path.display()
            ),
            Self::WriteProbe {
                label,
                path,
                source,
            } => write!(
                formatter,
                "无法写入{label}探测文件：{}；原因：{source}",
                path.display()
            ),
            Self::RemoveWriteProbe {
                label,
                path,
                source,
            } => write!(
                formatter,
                "无法删除{label}探测文件：{}；原因：{source}",
                path.display()
            ),
        }
    }
}

impl Error for BootstrapError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::CreateDir { source, .. }
            | Self::CreateWriteProbe { source, .. }
            | Self::WriteProbe { source, .. }
            | Self::RemoveWriteProbe { source, .. } => Some(source),
            Self::NotDirectory { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ensure_writable_dirs, BootstrapError};
    use crate::portable_paths::PortablePaths;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn creates_all_writable_runtime_dirs() {
        let root = test_root("creates_dirs");
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();

        ensure_writable_dirs(&paths).unwrap();

        assert!(paths.overlay_dir().is_dir());
        assert!(paths.docker_compose_dir().is_dir());
        assert!(paths.compose_images_dir().is_dir());
        assert!(paths.compose_volumes_dir().is_dir());
        assert!(paths.config_dir().is_dir());
        assert!(paths.state_dir().is_dir());
        assert!(paths.logs_dir().is_dir());
        assert!(paths.shared_dir().is_dir());
        assert!(paths.exports_dir().is_dir());

        remove_test_root(&root);
    }

    #[test]
    fn rejects_file_where_writable_directory_is_expected() {
        let root = test_root("rejects_file");
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(root.join("data").join("config"), b"not a directory").unwrap();
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();

        let error = ensure_writable_dirs(&paths).unwrap_err();

        assert!(matches!(error, BootstrapError::CreateDir { .. }));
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

