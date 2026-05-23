# 第一阶段需求冻结

## 1. 第一阶段目标

第一阶段交付一个本地可运行的 Docker 化 Web 服务一键启动闭环：

- 用户解压便携包。
- 用户把 Docker 镜像 tar、tar.gz 或 tgz 放到 `docker-compose/images/`。
- 用户把 `docker-compose.yml` 放到 `docker-compose/`。
- 用户双击启动器。
- 启动器打开随包内置 Chromium。
- Chromium 加载内置 HTML UI。
- 用户在 UI 点击启动。
- 后端启动 QEMU。
- QEMU 运行随包预置的最小 Linux Docker Host。
- Docker Host 自动加载 `docker-compose/images/*.tar`、`*.tar.gz` 和 `*.tgz`。
- Docker Host 自动执行 `docker-compose/docker-compose.yml`。
- 用户可以查看状态、停止 QEMU、查看日志。

第一阶段不要求用户安装 Docker Desktop，不要求用户进入 QEMU 镜像内部操作，也不做 Linux 桌面远程控制。

## 2. 核心原则

- 可运行闭环优先，所有设计都服务于启动、停止、状态、日志这条主路径。
- Dockerfile/Docker 镜像仍然是业务交付形式。
- QEMU 只提供最小 Linux Docker Host 底座。
- 普通用户权限运行，不默认要求管理员权限。
- 便携包目录可以移动或重命名，运行时路径必须从便携包根目录相对解析。
- UI 只做控制面，不拥有系统权限。
- UI 只能调用后端白名单 API。
- 后端不接受 UI 传入任意 QEMU 参数、任意系统命令或任意主机路径。
- Docker Host 只能访问便携包内固定 `docker-compose/` 项目目录。
- Docker Host 基础镜像只读，运行状态写入 overlay。
- 同一便携包禁止多实例运行。
- 不自动添加 Defender 或其他杀软排除项。
- 不做加壳、反调试、内存加载 DLL、自解密等高误报行为。

## 3. 支持范围

- Windows 10 21H2+ x64。
- Windows 11 x64。
- QEMU 独立运行最小 Linux Docker Host。
- Docker Host 内置 Docker Engine 和 compose 能力。
- Docker Host 自动加载 `docker-compose/images/*.tar`、`*.tar.gz` 和 `*.tgz`。
- Docker Host 自动执行 `docker-compose/docker-compose.yml`。
- Windows `127.0.0.1:18080` 固定转发到 Docker Host `8080`。
- 业务服务先按普通 Web 服务处理。
- QEMU 默认使用 TCG。
- user-mode network。
- 固定 `docker-compose/volumes` 目录提供配置文件和初始数据。
- CPU 核心数手动配置。
- 内存大小手动配置。

## 4. 第一阶段 UI 能力

UI 只提供以下入口：

- 启动。
- 停止。
- 状态查询。
- CPU 核心数配置。
- 内存大小配置。
- 打开日志目录。
- 打开共享目录。

UI 不提供以下入口：

- 打开内部 `data` 目录。
- 选择任意 compose 文件。
- 选择任意镜像目录。
- 选择任意共享路径。
- 输入任意 QEMU 参数。
- 执行任意系统命令。
- 自定义 UI。
- 备份。
- 恢复。
- 重置。
- Docker Host 基础镜像升级。

## 5. 第一阶段后端 API 白名单

第一阶段只允许以下 API：

- `start`
- `stop`
- `getStatus`
- `openLogsDir`
- `openVolumesDir`
- `getResourceConfig`
- `saveResourceConfig`

任何不在白名单中的能力都不进入第一阶段实现。

## 6. 数据和目录边界

- `runtime/chromium/`：随包内置 Chromium。
- `runtime/qemu/`：随包内置 QEMU。
- `runtime/firmware/`：QEMU 所需固件。
- `images/base/docker-host.qcow2`：只读 Docker Host 基础镜像。
- `images/overlay/user.qcow2`：Docker Host overlay。
- `docker-compose/docker-compose.yml`：唯一 compose 入口。
- `docker-compose/images/*.tar`、`*.tar.gz`、`*.tgz`：用户提供的 Docker 镜像包。
- `docker-compose/volumes/`：按 Linux 绝对路径结构提供配置文件和初始数据。
- `data/config/`：启动器配置。
- `data/state/`：启动器运行状态。
- `logs/`：启动器和 QEMU 相关日志。

配置和状态文件不得保存会破坏便携性的绝对路径。需要持久化路径时，应保存相对便携包根目录的路径或可重新推导的信息。

## 7. 启动前诊断

启动 QEMU 前至少检查：

- Windows 版本。
- CPU 架构。
- 可用内存。
- 磁盘空间。
- 便携包目录可写性。
- 相对路径解析结果。
- 单实例锁。
- Chromium 文件是否存在。
- QEMU 文件是否存在。
- Docker Host 基础镜像是否存在且为 qcow2。
- `docker-compose/docker-compose.yml` 是否存在。
- `docker-compose/images/` 是否至少包含一个 `.tar`、`.tar.gz` 或 `.tgz`。
- overlay 是否可用。
- `docker-compose/volumes` 目录是否可读写。
- CPU/内存配置是否合法。
- 如后端使用本地 HTTP API，检查绑定地址和端口是否可用。

诊断失败时必须返回中文原因、下一步处理建议，并写入日志。

## 8. Docker Host 合同

Docker Host 镜像启动后必须按固定合同工作：

- 读取 `docker-compose/` 项目目录。
- 启动 Docker Engine。
- 加载 `docker-compose/images/*.tar`、`*.tar.gz` 和 `*.tgz`。
- 执行 `docker compose -f docker-compose/docker-compose.yml up`。
- 将 compose 日志输出到约定位置，供后续启动器读取。
- 不要求用户 SSH、登录或进入 QEMU 内部操作。

## 9. 故障策略

- 重复启动同一便携包时，不启动第二个 QEMU 实例，并显示中文提示。
- 停止时当前以 QEMU runner 强制终止作为可靠底线。
- QEMU 异常退出后状态置为失败。
- QEMU 失败后不自动重启。
- 再次启动必须由用户主动触发。
- 异常退出后单实例锁必须可恢复。

## 10. 第一阶段验收标准

- 双击启动器后能打开内置 HTML UI。
- UI 能显示启动中、运行中、失败、已停止等状态。
- 点击启动后能打开并运行 Docker Host。
- Docker Host 能自动加载 `docker-compose/images/*.tar`、`*.tar.gz` 和 `*.tgz`。
- Docker Host 能自动执行 `docker-compose/docker-compose.yml`。
- 用户不需要进入 QEMU 内部操作。
- Web 服务能通过 Windows `127.0.0.1:18080` 访问。
- CPU/内存配置非法时，后端拒绝并返回中文错误。
- 点击停止后能终止 QEMU。
- QEMU 崩溃后 UI 显示失败状态并保留日志。
- 便携包目录移动或重命名后仍能运行。
- 中文路径和空格路径下仍能运行。
- 程序不写系统目录、不修改系统注册表、不默认要求管理员权限。

## 11. 后续版本范围

以下能力明确不进入第一阶段：

- Linux 桌面远程控制。
- VNC/noVNC。
- overlay 备份。
- overlay 恢复。
- 重置环境。
- 替换 Docker Host 基础镜像升级。
- 多版本备份。
- WHPX 硬件加速检测和开关。
- 安装包模式。
- 系统 WebView2 模式。
- 正式自定义 UI 扩展体系。
- 任意 compose 文件选择。
- 任意镜像目录选择。
- 任意共享路径选择。
