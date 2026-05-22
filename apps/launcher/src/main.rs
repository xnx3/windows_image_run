#![forbid(unsafe_code)]

/// 启动器第一阶段入口。
///
/// 这里先保持为非常薄的一层：后续只负责串起便携包根目录解析、
/// 单实例锁、内置 UI 和 QEMU 生命周期管理，不把具体业务逻辑硬塞
/// 到 `main` 里。这样入口可以一直作为流程编排点，细节留给更小的
/// 模块承载，后续排查问题时也更容易定位边界。
fn main() {
    println!("windows_image_run launcher skeleton");
}
