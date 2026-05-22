# Ubuntu 24 基础镜像要求

## 1. 结论

第一阶段需要的基础镜像是 **QEMU 可启动的虚拟机磁盘镜像**，固定放在：

```text
images/base/ubuntu-24-desktop.qcow2
```

这个文件必须是 qcow2 虚拟磁盘，内部包含：

- 可启动引导记录或 EFI 引导配置。
- Ubuntu 24 系统。
- Linux 内核和 initramfs。
- 完整桌面环境。
- 能够进入图形桌面的用户环境。

Dockerfile、Docker image、docker-compose 能运行的镜像都不符合这个要求。

## 2. 为什么 Docker 镜像不行

Docker 镜像是容器文件系统，不是虚拟机启动盘。它通常不包含完整的虚拟机引导链，也不按 QEMU 虚拟硬件方式启动系统。

本项目第一阶段使用 QEMU 独立窗口运行完整 Linux 桌面，因此 QEMU 需要的是虚拟机磁盘镜像，而不是容器镜像。

两者差异：

- Docker 镜像：面向容器运行时，通常由 Dockerfile 构建，用 `docker run` 或 `docker compose up` 运行。
- QEMU qcow2 镜像：面向虚拟机，包含可启动系统盘，用 `qemu-system-x86_64` 启动。

如果只提供 Docker 镜像，启动器无法直接把它当作 `images/base/ubuntu-24-desktop.qcow2` 使用。

## 3. 基础镜像固定要求

- 文件名：`ubuntu-24-desktop.qcow2`
- 文件位置：`images/base/ubuntu-24-desktop.qcow2`
- 格式：qcow2
- 架构：x86_64
- 系统：Ubuntu 24
- 桌面：完整 Linux 桌面环境
- 基础镜像本身按只读使用
- 用户数据写入 `images/overlay/user.qcow2`

## 4. overlay 关系

启动器不会直接写入基础镜像。首次启动时，如果 `images/overlay/user.qcow2` 不存在，启动器会调用随包 `qemu-img.exe` 创建 overlay：

```text
runtime/qemu/qemu-img.exe create -f qcow2 -F qcow2 -b images/base/ubuntu-24-desktop.qcow2 images/overlay/user.qcow2
```

之后 QEMU 启动的是 overlay，基础镜像作为 backing file 保持只读。

## 5. 放入便携包前的最低检查

放入便携包前至少确认：

- `qemu-img info images/base/ubuntu-24-desktop.qcow2` 能识别为 qcow2。
- 镜像能被 `qemu-system-x86_64` 启动。
- 能进入 Ubuntu 24 桌面。
- 镜像内不依赖固定宿主机绝对路径。
- 镜像来源、构建方式、版本和再分发说明已记录。

## 6. 后续可选转换

如果你手里只有 Dockerfile 或 docker-compose 项目，需要先把它转成可启动虚拟机系统盘。这不是简单重命名文件，也不是把 Docker 镜像导出成 tar 就可以完成。

可行路线通常是：

- 使用 Ubuntu Server/Desktop 安装 ISO 在 QEMU 中安装系统。
- 在虚拟机内安装桌面环境和所需软件。
- 清理无关服务和缓存。
- 关机后保留 qcow2 作为基础镜像。

是否要从 Dockerfile 自动迁移软件清单到虚拟机内，是镜像制作流程的问题，不属于启动器第一阶段运行逻辑。
