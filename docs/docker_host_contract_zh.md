# Docker Host 镜像合同

## 1. 目标

Docker Host 是 QEMU 里运行的最小 Linux 虚拟机。它不承载业务文件组织规则本身，只负责加载离线 Docker 镜像、发布 volumes 初始数据，并执行固定的 `docker-compose.yml`。

用户打包时只需要准备一个业务 Compose 项目目录：

```text
docker-compose/
  docker-compose.yml
  images/
    *.tar
    *.tar.gz
    *.tgz
  volumes/
```

用户不需要进入 QEMU 镜像内部执行命令。

## 2. Docker Host 必须内置

Docker Host qcow2 内必须预装：

- Linux 系统。
- Docker Engine。
- Docker Compose v2 或等价 `docker compose` 能力。
- 自动启动脚本。
- 能从启动器包文件服务读取 `docker-compose/` 项目目录。

第一阶段固定文件名：

```text
images/base/docker-host.qcow2
```

仓库内的 `support/docker-host-seed/` 和 `scripts/create-docker-host-seed.ps1` 只用于构建 Docker Host 基础镜像，不属于最终用户运行时必须提供的文件。最终交付给用户的 `docker-host.qcow2` 应已经内置 Docker、自动启动脚本和 systemd 服务。

## 3. 固定业务项目合同

启动器只向 Docker Host 提供一个业务 Compose 项目：

```text
docker-compose/docker-compose.yml
docker-compose/images/*.tar
docker-compose/images/*.tar.gz
docker-compose/images/*.tgz
docker-compose/volumes/
```

Docker Host 内部启动脚本必须下载这些文件，然后执行：

```text
docker load -i docker-compose/images/*.tar
docker load -i docker-compose/images/*.tar.gz
docker load -i docker-compose/images/*.tgz
docker compose -f docker-compose/docker-compose.yml up
```

`docker-compose/volumes/` 按 Linux 绝对路径结构发布到 Docker Host 内，用于兼容已经写好的 compose。例如：

```text
docker-compose/volumes/mnt/service/config.properties -> /mnt/service/config.properties
docker-compose/volumes/mnt/redis/database/           -> /mnt/redis/database/
docker-compose/volumes/mnt/redis/config.conf         -> /mnt/redis/config.conf
docker-compose/volumes/opt/app/config.yml            -> /opt/app/config.yml
```

如果目标路径已经被非兼容的普通文件或目录占用，启动脚本不会覆盖它，只会跳过该兼容路径。`/mnt/windows-image-run` 和 `/opt/windows-image-run` 是启动器保留路径，不允许通过 `docker-compose/volumes/` 覆盖。

## 4. 用户业务约束

第一阶段默认业务是普通 Web 服务：

- `docker-compose.yml` 应让 Web 服务在 Docker Host 内通过 `8080` 端口可访问。
- 启动器固定把 Windows `127.0.0.1:18080` 转发到 Docker Host `8080`。
- 容器需要配置文件或初始数据时，放入 `docker-compose/volumes/` 并按目标 Linux 绝对路径组织。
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
    volumes:
      - /mnt/service/config.properties:/mnt/service/config.properties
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
docker-compose/docker-compose.yml
docker-compose/images/*.tar 或 *.tar.gz 或 *.tgz
docker-compose/volumes/
```

可以运行：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/check-runtime-layout.ps1
```

该脚本只检查布局和基础格式，不进入 Docker Host 内部。
