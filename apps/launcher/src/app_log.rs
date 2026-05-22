use crate::portable_paths::PortablePaths;
use std::error::Error;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// 第一阶段启动器日志文件名。
pub const LAUNCHER_LOG_FILE: &str = "launcher.log";

/// 启动器文件日志。
///
/// 这里保持为追加写入的纯文本日志，避免为了第一阶段引入复杂日志框架。
/// 后续如果需要滚动、级别过滤或结构化日志，应在这个模块内演进，
/// 不要让业务模块直接拼日志文件路径。
#[derive(Debug, Clone)]
pub struct AppLog {
    path: PathBuf,
}

impl AppLog {
    /// 根据便携包路径创建日志写入器。
    pub fn new(paths: &PortablePaths) -> Self {
        Self {
            path: paths.logs_dir().join(LAUNCHER_LOG_FILE),
        }
    }

    /// 日志文件路径。
    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    /// 写入信息日志。
    pub fn info(&self, message: impl AsRef<str>) -> Result<(), AppLogError> {
        self.write("INFO", message.as_ref())
    }

    /// 写入错误日志。
    pub fn error(&self, message: impl AsRef<str>) -> Result<(), AppLogError> {
        self.write("ERROR", message.as_ref())
    }

    fn write(&self, level: &str, message: &str) -> Result<(), AppLogError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|source| AppLogError::CreateLogDir {
                path: parent.to_path_buf(),
                source,
            })?;
        }

        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|source| AppLogError::OpenLogFile {
                path: self.path.clone(),
                source,
            })?;

        writeln!(file, "{} {level} {message}", unix_timestamp()).map_err(|source| {
            AppLogError::WriteLogFile {
                path: self.path.clone(),
                source,
            }
        })
    }
}

fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// 写入日志失败原因。
#[derive(Debug)]
pub enum AppLogError {
    /// 无法创建日志目录。
    CreateLogDir {
        path: PathBuf,
        source: std::io::Error,
    },
    /// 无法打开日志文件。
    OpenLogFile {
        path: PathBuf,
        source: std::io::Error,
    },
    /// 无法写入日志文件。
    WriteLogFile {
        path: PathBuf,
        source: std::io::Error,
    },
}

impl fmt::Display for AppLogError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CreateLogDir { path, source } => {
                write!(
                    formatter,
                    "无法创建日志目录：{}；原因：{source}",
                    path.display()
                )
            }
            Self::OpenLogFile { path, source } => {
                write!(
                    formatter,
                    "无法打开日志文件：{}；原因：{source}",
                    path.display()
                )
            }
            Self::WriteLogFile { path, source } => {
                write!(
                    formatter,
                    "无法写入日志文件：{}；原因：{source}",
                    path.display()
                )
            }
        }
    }
}

impl Error for AppLogError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::CreateLogDir { source, .. }
            | Self::OpenLogFile { source, .. }
            | Self::WriteLogFile { source, .. } => Some(source),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AppLog, LAUNCHER_LOG_FILE};
    use crate::portable_paths::PortablePaths;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn appends_messages_to_launcher_log() {
        let root = test_root("writes_log");
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();
        let log = AppLog::new(&paths);

        log.info("启动器测试日志").unwrap();
        log.error("启动器测试错误").unwrap();

        let content = fs::read_to_string(paths.logs_dir().join(LAUNCHER_LOG_FILE)).unwrap();
        assert!(content.contains("INFO 启动器测试日志"));
        assert!(content.contains("ERROR 启动器测试错误"));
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
