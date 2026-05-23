# docker-compose 目录使用说明

这个目录是业务项目的唯一入口。启动器不会让用户进入 QEMU 里的 Linux Docker Host 手工操作，而是固定读取这里的 `docker-compose.yml`、业务镜像包和初始化挂载数据，然后在 Docker Host 内执行 compose。

## 目录结构

```text
docker-compose/
  docker-compose.yml          # 唯一 compose 文件入口
  images/                     # 业务 Docker 镜像离线包
    web_1.0.0.tar
    mysql_8.0.tar.gz
  volumes/                    # 按 Linux 绝对路径镜像的配置和初始数据
    mnt/
      service/
        config.properties
      redis/
        config.conf
        database/
    opt/
      app/
        config.yml
```

注意不要混淆两个 `images/` 目录：

- `docker-compose/images/` 放业务容器镜像包，例如 Web、MySQL、Redis 等镜像。
- 根目录 `images/base/` 和 `images/overlay/` 是启动器自己的 Docker Host 虚拟机磁盘目录，不放业务镜像包。

## docker-compose.yml 怎么放

`docker-compose/docker-compose.yml` 是唯一会被启动器执行的 compose 文件。多个容器、多个镜像、服务依赖、网络、环境变量、端口和 volumes 都应该写在这一个文件里。

启动器在 Docker Host 内执行：

```bash
docker compose -f docker-compose.yml up
```

所以 compose 文件里的路径都按 Linux Docker Host 内部路径写，不要写 Windows 路径。例如不要写 `H:\git\...\config.properties`，应该继续写 `/mnt/service/config.properties`、`/mnt/redis/config.conf` 这类 Linux 路径。

Windows 访问业务 Web 服务的固定入口是：

```text
http://127.0.0.1:18080
```

这个端口会转发到 Docker Host 内的 `8080`。因此 Web 服务需要在 compose 中映射到 Docker Host 的 `8080`，例如：

```yaml
services:
  web:
    image: your-web:1.0.0
    ports:
      - "8080:80"
```

如果容器内部本来就监听 `8080`，可以写：

```yaml
services:
  web:
    image: your-web:1.0.0
    ports:
      - "8080:8080"
```

## images 目录怎么放

`docker-compose/images/` 支持这些文件：

```text
*.tar
*.tar.gz
*.tgz
```

这些文件应该来自 `docker save`，例如：

```powershell
docker save -o docker-compose/images/web_1.0.0.tar your-web:1.0.0
docker save -o docker-compose/images/mysql_8.0.tar mysql:8.0
```

也可以压缩后放入：

```powershell
docker save your-web:1.0.0 | gzip > docker-compose/images/web_1.0.0.tar.gz
```

一个 tar 包可以只包含一个镜像，也可以包含多个镜像。启动器不会根据文件名判断镜像是什么，它只会把 `images/` 下所有支持格式的文件传入 Docker Host 并执行 `docker load`。真正被 compose 识别的是镜像包内部的镜像名和标签。

因此需要保证：

- `docker-compose.yml` 里的 `image:` 名称和标签，必须和 `docker load` 后得到的镜像名和标签一致。
- 文件名可以自定义，但建议使用清晰、稳定、无空格的名称，例如 `web_1.0.0.tar`、`mysql_8.0.tar.gz`。
- 多个镜像可以一起放入 `images/`，启动时会全部加载，然后由同一个 `docker-compose.yml` 一起启动。

示例：

```yaml
services:
  web:
    image: your-web:1.0.0
  mysql:
    image: mysql:8.0
```

对应至少要保证 `docker-compose/images/` 中的镜像包加载后包含：

```text
your-web:1.0.0
mysql:8.0
```

## volumes 目录怎么放

`docker-compose/volumes/` 用来放业务配置文件和初始数据。它的规则是：把 Linux 绝对路径去掉最前面的 `/`，然后原样放到 `volumes/` 下。

对应关系如下：

```text
docker-compose/volumes/mnt/service/config.properties -> /mnt/service/config.properties
docker-compose/volumes/mnt/redis/database/           -> /mnt/redis/database/
docker-compose/volumes/mnt/redis/config.conf         -> /mnt/redis/config.conf
docker-compose/volumes/opt/app/config.yml            -> /opt/app/config.yml
```

也就是说，如果已有 compose 里写的是：

```yaml
services:
  web:
    volumes:
      - /mnt/service/config.properties:/app/config.properties:ro

  redis:
    volumes:
      - /mnt/redis/database:/data
      - /mnt/redis/config.conf:/usr/local/etc/redis/redis.conf:ro
```

那么 Windows 便携包里应该这样放：

```text
docker-compose/
  volumes/
    mnt/
      service/
        config.properties
      redis/
        database/
        config.conf
```

不要把 `mnt` 丢掉，也不要把所有内容都强行放到一个固定的 `shared/` 目录里。`volumes/` 下的第一层目录就是 Linux 根目录下的目录名，后续如果业务需要 `/opt/...`、`/data/...`、`/etc/...`，也按同样规则摆放。

## 多个镜像和多个服务

可以同时启动多个镜像。启动器不是“一次只能启动一个镜像”，它执行的是整个 `docker-compose.yml`。只要 compose 文件里定义了多个服务，并且这些服务所需镜像都已经放到 `docker-compose/images/`，它们就会一起启动。

示例：

```yaml
services:
  web:
    image: your-web:1.0.0
    ports:
      - "8080:8080"
    volumes:
      - /mnt/service/config.properties:/app/config.properties:ro
    depends_on:
      - mysql
      - redis

  mysql:
    image: mysql:8.0
    environment:
      MYSQL_ROOT_PASSWORD: example
      MYSQL_DATABASE: app
    volumes:
      - /mnt/mysql/data:/var/lib/mysql

  redis:
    image: redis:7
    command: ["redis-server", "/usr/local/etc/redis/redis.conf"]
    volumes:
      - /mnt/redis/config.conf:/usr/local/etc/redis/redis.conf:ro
      - /mnt/redis/database:/data
```

对应镜像包可以这样放：

```text
docker-compose/images/web_1.0.0.tar
docker-compose/images/mysql_8.0.tar
docker-compose/images/redis_7.tar
```

对应配置和初始数据可以这样放：

```text
docker-compose/volumes/mnt/service/config.properties
docker-compose/volumes/mnt/mysql/data/
docker-compose/volumes/mnt/redis/config.conf
docker-compose/volumes/mnt/redis/database/
```

## 启动时发生什么

点击启动后流程如下：

1. 启动器启动 QEMU 里的 Linux Docker Host。
2. Docker Host 从 Windows 启动器下载 `docker-compose/docker-compose.yml`。
3. Docker Host 下载 `docker-compose/images/` 里的所有镜像包并执行 `docker load`。
4. Docker Host 下载 `docker-compose/volumes/` 里的文件和目录。
5. Docker Host 把 `volumes/` 下的内容按 Linux 绝对路径发布，例如 `volumes/mnt/service/config.properties` 发布为 `/mnt/service/config.properties`。
6. Docker Host 进入 `docker-compose/` 目录执行 `docker compose -f docker-compose.yml up`。

`docker-compose/volumes/` 不是实时双向同步目录。它是启动时传入 Docker Host 的初始文件和目录。运行过程中容器写入的数据会留在 Docker Host 的 overlay 里；需要备份或迁移运行后的 volumes 数据时，使用 UI 里的“导出 volumes 数据”功能，导出文件会保存到根目录的 `exports/`。

## 路径和保留目录注意事项

- `docker-compose/volumes/mnt/...` 会发布到 `/mnt/...`。
- `docker-compose/volumes/opt/...` 会发布到 `/opt/...`。
- `docker-compose/volumes/etc/...` 会发布到 `/etc/...`。
- `/mnt/windows-image-run` 和 `/opt/windows-image-run` 是启动器内部保留路径，不允许通过 `volumes/` 覆盖。
- 如果目标路径已经被 Docker Host 里的不兼容文件或目录占用，启动脚本会跳过该路径，避免强行覆盖系统内容。
- 不再使用旧的 `container-images/`、`shared/`、`compose/` 作为主结构。

## 更新镜像或配置

更新业务时通常只需要改这三个地方：

1. 替换或新增 `docker-compose/images/` 下的镜像包。
2. 如镜像名或标签变化，同步修改 `docker-compose/docker-compose.yml` 的 `image:`。
3. 如配置或初始数据变化，同步修改 `docker-compose/volumes/` 下对应 Linux 绝对路径的文件。

如果只是替换同名标签的镜像包，文件名可以变化，但 `docker-compose.yml` 里的 `image:` 必须仍能匹配 `docker load` 后的镜像名和标签。
