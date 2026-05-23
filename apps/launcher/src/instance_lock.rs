use crate::portable_paths::PortablePaths;
use fs2::FileExt;
use std::error::Error;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// 同一便携包的单实例锁。
///
/// 第一阶段禁止同一便携包多开，根本原因是多个 QEMU 同时使用同一个
/// overlay 或 docker-compose/volumes 目录会带来数据损坏风险。这里使用系统文件锁，
/// 而不是手写 pid 文件判断：进程异常退出时，操作系统会释放文件锁，
/// 旧的 lock 文件即使留在 `data/state` 中，也不会长期阻塞用户。
#[derive(Debug)]
pub struct InstanceLock {
    path: PathBuf,
    file: File,
}

impl InstanceLock {
    /// 获取当前便携包的独占实例锁。
    pub fn acquire(paths: &PortablePaths) -> Result<Self, InstanceLockError> {
        let state_dir = paths.state_dir();
        fs::create_dir_all(&state_dir).map_err(|source| InstanceLockError::CreateStateDir {
            path: state_dir.clone(),
            source,
        })?;

        let lock_path = state_dir.join("instance.lock");
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .open(&lock_path)
            .map_err(|source| InstanceLockError::OpenLockFile {
                path: lock_path.clone(),
                source,
            })?;

        if let Err(source) = file.try_lock_exclusive() {
            if is_lock_conflict(&source) {
                return Err(InstanceLockError::AlreadyRunning { path: lock_path });
            }

            return Err(InstanceLockError::AcquireLock {
                path: lock_path,
                source,
            });
        }

        write_lock_metadata(&mut file, &lock_path, paths)?;

        Ok(Self {
            path: lock_path,
            file,
        })
    }

    /// 锁文件路径，用于日志和测试定位。
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        // 解锁失败时进程也即将退出，不能在 Drop 中 panic；最坏情况下
        // 文件句柄关闭后系统仍会释放锁。
        let _ = self.file.unlock();
    }
}

fn write_lock_metadata(
    file: &mut File,
    lock_path: &Path,
    paths: &PortablePaths,
) -> Result<(), InstanceLockError> {
    file.set_len(0)
        .map_err(|source| InstanceLockError::TruncateLockFile {
            path: lock_path.to_path_buf(),
            source,
        })?;
    file.seek(SeekFrom::Start(0))
        .map_err(|source| InstanceLockError::WriteLockFile {
            path: lock_path.to_path_buf(),
            source,
        })?;

    writeln!(file, "pid={}", std::process::id()).map_err(|source| {
        InstanceLockError::WriteLockFile {
            path: lock_path.to_path_buf(),
            source,
        }
    })?;
    writeln!(file, "root={}", paths.root().display()).map_err(|source| {
        InstanceLockError::WriteLockFile {
            path: lock_path.to_path_buf(),
            source,
        }
    })?;

    Ok(())
}

fn is_lock_conflict(error: &std::io::Error) -> bool {
    // Windows 的 LockFileEx 冲突常见为 ERROR_LOCK_VIOLATION(33)，
    // Rust 不一定会把它归类成 WouldBlock。显式识别这个错误码，
    // 可以把“已有实例运行”和真正的锁系统错误分开处理。
    error.kind() == ErrorKind::WouldBlock || error.raw_os_error() == Some(33)
}

/// 获取单实例锁失败原因。
#[derive(Debug)]
pub enum InstanceLockError {
    /// 无法创建存放锁文件的状态目录。
    CreateStateDir {
        path: PathBuf,
        source: std::io::Error,
    },
    /// 无法打开锁文件。
    OpenLockFile {
        path: PathBuf,
        source: std::io::Error,
    },
    /// 当前便携包已有实例持有锁。
    AlreadyRunning { path: PathBuf },
    /// 文件锁获取失败，但不是“已被其他实例持有”的正常冲突。
    AcquireLock {
        path: PathBuf,
        source: std::io::Error,
    },
    /// 清空锁文件元信息失败。
    TruncateLockFile {
        path: PathBuf,
        source: std::io::Error,
    },
    /// 写入锁文件元信息失败。
    WriteLockFile {
        path: PathBuf,
        source: std::io::Error,
    },
}

impl fmt::Display for InstanceLockError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CreateStateDir { path, source } => write!(
                formatter,
                "无法创建实例锁状态目录：{}；原因：{source}",
                path.display()
            ),
            Self::OpenLockFile { path, source } => {
                write!(
                    formatter,
                    "无法打开实例锁文件：{}；原因：{source}",
                    path.display()
                )
            }
            Self::AlreadyRunning { path } => write!(
                formatter,
                "当前便携包已经有一个实例在运行，锁文件：{}",
                path.display()
            ),
            Self::AcquireLock { path, source } => {
                write!(
                    formatter,
                    "无法获取实例锁：{}；原因：{source}",
                    path.display()
                )
            }
            Self::TruncateLockFile { path, source } => write!(
                formatter,
                "无法清空实例锁文件：{}；原因：{source}",
                path.display()
            ),
            Self::WriteLockFile { path, source } => write!(
                formatter,
                "无法写入实例锁文件：{}；原因：{source}",
                path.display()
            ),
        }
    }
}

impl Error for InstanceLockError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::CreateStateDir { source, .. }
            | Self::OpenLockFile { source, .. }
            | Self::AcquireLock { source, .. }
            | Self::TruncateLockFile { source, .. }
            | Self::WriteLockFile { source, .. } => Some(source),
            Self::AlreadyRunning { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{InstanceLock, InstanceLockError};
    use crate::portable_paths::PortablePaths;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn prevents_second_lock_for_same_portable_root() {
        let root = test_root("prevents_second_lock");
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();
        let first_lock = InstanceLock::acquire(&paths).unwrap();

        let error = InstanceLock::acquire(&paths).unwrap_err();

        assert!(matches!(error, InstanceLockError::AlreadyRunning { .. }));
        drop(first_lock);
        remove_test_root(&root);
    }

    #[test]
    fn lock_can_be_acquired_again_after_previous_handle_drops() {
        let root = test_root("reacquire_after_drop");
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();

        drop(InstanceLock::acquire(&paths).unwrap());
        let second_lock = InstanceLock::acquire(&paths).unwrap();

        assert!(second_lock.path().exists());
        drop(second_lock);
        remove_test_root(&root);
    }

    #[test]
    fn writes_lock_metadata_for_diagnostics() {
        let root = test_root("writes_metadata");
        let paths = PortablePaths::from_exe_path(root.join("launcher.exe")).unwrap();
        let lock = InstanceLock::acquire(&paths).unwrap();
        let lock_path = lock.path().to_path_buf();

        drop(lock);
        let metadata = fs::read_to_string(lock_path).unwrap();

        assert!(metadata.contains(&format!("pid={}", std::process::id())));
        assert!(metadata.contains(&format!("root={}", paths.root().display())));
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
