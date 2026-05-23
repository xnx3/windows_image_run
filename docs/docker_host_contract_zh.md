# Docker Host 镜像合同

## 1. 目标

Docker Host 是 QEMU 里运行的最小 Linux 虚拟机。它不是业务环境本体，只是运行 Docker 镜像和 `docker-compose.yml` 的底座。

用户打包时只需要准备：

```text
compose/docker-compose.yml
container-images/*.tar
container-images/*.tar.gz
container-images/*.tgz
```

用户不需要进入 QEMU 镜像内部执行命令。

## 2. Docker Host 必须内置

Docker Host qcow2 内必须预装：

- Linux 系统。
- Docker Engine。
- Docker Compose v2 或等价 `docker compose` 能力。
- 自动启动脚本。
- 能读取 QEMU 暴露的固定目录。

第一阶段固定文件名：

```text
images/base/docker-host.qcow2
```

仓库内的 `support/docker-host-seed/` 和 `scripts/create-docker-host-seed.ps1` 只用于构建 Docker Host 基础镜像，不属于最终用户运行时必须提供的文件。最终交付给用户的 `docker-host.qcow2` 应已经内置 Docker、自动启动脚本和 systemd 服务。

## 3. 固定挂载合同

启动器会通过 QEMU 固定暴露以下目录：

```text
compose/           -> mount_tag=compose
container-images/  -> mount_tag=container_images
shared/            -> mount_tag=shared
```

Docker Host 内部启动脚本必须按这些 mount tag 挂载目录，然后执行：

```text
docker load -i container-images/*.tar
docker load -i container-images/*.tar.gz
docker load -i container-images/*.tgz
docker compose -f compose/docker-compose.yml up
```

具体挂载路径可以由 Docker Host 内部决定，但必须保持启动脚本和 mount tag 一致。

为了兼容已经写好的 compose，Docker Host 启动脚本还会把 `shared/` 按 Linux 绝对路径结构发布到 Docker Host 内。`shared/` 下面的第一层目录对应 Linux 根目录下的同名目录，例如：

```text
shared/mnt/service/config.properties -> /mnt/service/config.properties
shared/mnt/redis/database/           -> /mnt/redis/database/
shared/mnt/redis/config.conf         -> /mnt/redis/config.conf
shared/opt/app/config.yml            -> /opt/app/config.yml
```

如果目标路径已经被非兼容的普通文件或目录占用，启动脚本不会覆盖它，只会跳过该兼容路径。`/mnt/windows-image-run` 和 `/opt/windows-image-run` 是启动器保留路径，不允许通过 `shared/` 覆盖。

## 4. 用户业务约束

第一阶段默认业务是普通 Web 服务：

- `docker-compose.yml` 应让 Web 服务在 Docker Host 内通过 `8080` 端口可访问。
- 启动器固定把 Windows `127.0.0.1:18080` 转发到 Docker Host `8080`。
- 容器需要共享文件时使用固定 `shared/`。
- 不依赖用户机器上的 Docker Desktop。
- 不依赖宿主机任意路径。
- 不要求用户进入 Docker Host 内部操作。

示例：

```yaml
services:
  web:
    image: your-image:latest
    ports:
      - "8080:80"
```

## 5. 不做范围

第一阶段不做：

- Linux 桌面。
- VNC/noVNC。
- SSH 交互配置。
- 任意 compose 文件选择。
- 任意镜像目录选择。
- 任意宿主机路径挂载。

## 6. 交付检查

便携包至少包含：

```text
runtime/qemu/qemu-system-x86_64.exe
runtime/qemu/qemu-img.exe
images/base/docker-host.qcow2
compose/docker-compose.yml
container-images/*.tar 或 *.tar.gz 或 *.tgz
shared/
```

可以运行：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/check-runtime-layout.ps1
```

该脚本只检查布局和基础格式，不进入 Docker Host 内部。
