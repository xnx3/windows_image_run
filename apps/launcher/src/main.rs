#![forbid(unsafe_code)]

pub mod app_log;
pub mod bootstrap;
pub mod chromium_launcher;
pub mod instance_lock;
pub mod local_api;
pub mod overlay_image;
pub mod package_file_server;
pub mod portable_paths;
pub mod qemu_command;
pub mod qemu_runner;
pub mod resource_config;
pub mod startup_diagnostics;

use app_log::AppLog;
use bootstrap::ensure_writable_dirs;
use instance_lock::InstanceLock;
use local_api::run as run_local_api;
use portable_paths::PortablePaths;

/// 启动器第一阶段入口。
///
/// 这里保持为非常薄的一层：它只做最外层流程编排，把便携包根目录
/// 解析交给 `portable_paths`。后续单实例锁、内置 UI 和 QEMU 生命周期
/// 管理也应继续放到独立模块里，避免 `main` 变成难以排查的杂糅入口。
fn main() {
    let paths = match PortablePaths::from_current_exe() {
        Ok(paths) => paths,
        Err(error) => {
            eprintln!("启动器初始化失败：{error}");
            std::process::exit(1);
        }
    };

    let _instance_lock = match InstanceLock::acquire(&paths) {
        Ok(lock) => lock,
        Err(error) => {
            eprintln!("启动器实例锁获取失败：{error}");
            std::process::exit(1);
        }
    };

    if let Err(error) = ensure_writable_dirs(&paths) {
        eprintln!("启动器目录初始化失败：{error}");
        std::process::exit(1);
    }

    let log = AppLog::new(&paths);
    if let Err(error) = log.info(format!(
        "启动器开始运行，便携包根目录：{}",
        paths.root().display()
    )) {
        eprintln!("{error}");
    }

    println!("便携包根目录：{}", paths.root().display());

    if let Err(error) = run_local_api(paths, log.clone()) {
        let _ = log.error(format!("本地 API 启动失败：{error}"));
        eprintln!("本地 API 启动失败：{error}");
        std::process::exit(1);
    }
}
