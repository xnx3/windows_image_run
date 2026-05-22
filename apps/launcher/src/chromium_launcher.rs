use crate::portable_paths::PortablePaths;
use std::error::Error;
use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::Command;

/// 尝试启动随包 Chromium 并打开内置 UI。
///
/// 第一阶段最终必须使用随包 Chromium，避免依赖用户系统 WebView2。
/// 但开发初期仓库不会提交浏览器二进制，所以这里在缺失时返回明确错误，
/// 由调用方打印 URL 继续保留本地 API，方便开发调试而不伪装能力已完成。
pub fn open_ui(paths: &PortablePaths, address: SocketAddr) -> Result<(), ChromiumLaunchError> {
    let executable =
        find_chromium_executable(paths).ok_or_else(|| ChromiumLaunchError::ExecutableMissing {
            searched_dir: paths.chromium_dir(),
        })?;

    let profile_dir = paths.state_dir().join("chromium-profile");
    let url = format!("http://{address}/");

    Command::new(&executable)
        .arg(format!("--app={url}"))
        .arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg("--no-first-run")
        .arg("--disable-default-apps")
        .spawn()
        .map_err(|source| ChromiumLaunchError::SpawnFailed { executable, source })?;

    Ok(())
}

fn find_chromium_executable(paths: &PortablePaths) -> Option<PathBuf> {
    chromium_executable_candidates(paths)
        .into_iter()
        .find(|candidate| candidate.is_file())
}

fn chromium_executable_candidates(paths: &PortablePaths) -> Vec<PathBuf> {
    let chromium_dir = paths.chromium_dir();
    vec![
        chromium_dir.join("chrome.exe"),
        chromium_dir.join("chromium.exe"),
        chromium_dir.join("Chrome-bin").join("chrome.exe"),
        chromium_dir.join("Application").join("chrome.exe"),
    ]
}

/// 启动随包 Chromium 失败原因。
#[derive(Debug)]
pub enum ChromiumLaunchError {
    /// 运行时目录中没有找到可执行文件。
    ExecutableMissing { searched_dir: PathBuf },
    /// 找到了可执行文件，但系统启动进程失败。
    SpawnFailed {
        executable: PathBuf,
        source: std::io::Error,
    },
}

impl fmt::Display for ChromiumLaunchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExecutableMissing { searched_dir } => write!(
                formatter,
                "未找到随包 Chromium 可执行文件，已搜索目录：{}",
                searched_dir.display()
            ),
            Self::SpawnFailed { executable, source } => write!(
                formatter,
                "无法启动随包 Chromium：{}；原因：{source}",
                executable.display()
            ),
        }
    }
}

impl Error for ChromiumLaunchError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::ExecutableMissing { .. } => None,
            Self::SpawnFailed { source, .. } => Some(source),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::chromium_executable_candidates;
    use crate::portable_paths::PortablePaths;
    use std::path::PathBuf;

    #[test]
    fn searches_only_inside_bundled_chromium_directory() {
        let root = PathBuf::from(r"C:\portable bundle");
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();
        let candidates = chromium_executable_candidates(&paths);

        assert!(!candidates.is_empty());
        assert!(candidates
            .iter()
            .all(|candidate| candidate.starts_with(paths.chromium_dir())));
    }
}
