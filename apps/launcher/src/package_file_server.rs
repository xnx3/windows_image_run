use crate::app_log::AppLog;
use crate::portable_paths::PortablePaths;
use std::error::Error;
use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

/// Docker Host 从 QEMU user network 内访问宿主机包文件服务时使用的固定端口。
pub const PACKAGE_FILE_SERVER_PORT: u16 = 18_081;

/// QEMU user network 暴露给 guest 的宿主机地址。
pub const GUEST_PACKAGE_BASE_URL: &str = "http://10.0.2.2:18081";

#[derive(Debug, Clone)]
pub struct PackageFileServer {
    address: SocketAddr,
}

impl PackageFileServer {
    pub fn address(&self) -> SocketAddr {
        self.address
    }
}

pub fn start(
    paths: PortablePaths,
    log: AppLog,
) -> Result<PackageFileServer, PackageFileServerError> {
    let listener = TcpListener::bind(("127.0.0.1", PACKAGE_FILE_SERVER_PORT))
        .map_err(PackageFileServerError::Bind)?;
    let address = listener
        .local_addr()
        .map_err(PackageFileServerError::ReadLocalAddr)?;
    let context = Arc::new(ServerContext { paths, log });

    thread::Builder::new()
        .name("package-file-server".to_string())
        .spawn(move || run(listener, context))
        .map_err(PackageFileServerError::SpawnThread)?;

    Ok(PackageFileServer { address })
}

fn run(listener: TcpListener, context: Arc<ServerContext>) {
    for stream in listener.incoming() {
        let context = Arc::clone(&context);
        match stream {
            Ok(stream) => {
                thread::spawn(move || {
                    if let Err(error) = handle_connection(stream, &context) {
                        let _ = context
                            .log
                            .error(format!("包文件服务处理请求失败：{error}"));
                    }
                });
            }
            Err(error) => {
                let _ = context
                    .log
                    .error(format!("包文件服务接受连接失败：{error}"));
            }
        }
    }
}

#[derive(Debug)]
struct ServerContext {
    paths: PortablePaths,
    log: AppLog,
}

fn handle_connection(
    mut stream: TcpStream,
    context: &ServerContext,
) -> Result<(), PackageFileServerError> {
    let mut buffer = [0_u8; 8192];
    let bytes_read = stream
        .read(&mut buffer)
        .map_err(PackageFileServerError::ReadRequest)?;
    if bytes_read == 0 {
        return Ok(());
    }

    let request = String::from_utf8_lossy(&buffer[..bytes_read]);
    let Some(request_line) = request.lines().next() else {
        return Ok(());
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();

    if method != "GET" {
        return write_text_response(&mut stream, 405, "Method Not Allowed", "method not allowed");
    }

    route_get(&mut stream, target, context)
}

fn route_get(
    stream: &mut TcpStream,
    target: &str,
    context: &ServerContext,
) -> Result<(), PackageFileServerError> {
    let path = target.split('?').next().unwrap_or("/");
    match path {
        "/__manifest/images.txt" => {
            let manifest = list_top_level_files(
                &context.paths.compose_images_dir(),
                is_supported_image_archive,
            )?;
            write_text_response(stream, 200, "OK", &manifest)
        }
        "/__manifest/volumes-files.txt" => {
            let manifest = list_recursive_files(&context.paths.compose_volumes_dir())?;
            write_text_response(stream, 200, "OK", &manifest)
        }
        "/__manifest/volumes-dirs.txt" => {
            let manifest = list_recursive_dirs(&context.paths.compose_volumes_dir())?;
            write_text_response(stream, 200, "OK", &manifest)
        }
        "/docker-compose/docker-compose.yml" => serve_file(stream, context.paths.compose_file()),
        _ if path.starts_with("/docker-compose/images/") => {
            let relative =
                sanitize_relative_path(path.trim_start_matches("/docker-compose/images/"))?;
            serve_file(stream, context.paths.compose_images_dir().join(relative))
        }
        _ if path.starts_with("/docker-compose/volumes/") => {
            let relative =
                sanitize_relative_path(path.trim_start_matches("/docker-compose/volumes/"))?;
            serve_file(stream, context.paths.compose_volumes_dir().join(relative))
        }
        _ => write_text_response(stream, 404, "Not Found", "not found"),
    }
}

fn list_top_level_files(
    directory: &Path,
    predicate: fn(&Path) -> bool,
) -> Result<String, PackageFileServerError> {
    let mut names = Vec::new();
    for entry in fs::read_dir(directory).map_err(PackageFileServerError::ReadDirectory)? {
        let entry = entry.map_err(PackageFileServerError::ReadDirectory)?;
        let path = entry.path();
        if path.is_file() && predicate(&path) {
            if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                names.push(name.replace('\\', "/"));
            }
        }
    }
    names.sort();
    Ok(names.join("\n") + "\n")
}

fn list_recursive_files(directory: &Path) -> Result<String, PackageFileServerError> {
    let mut names = Vec::new();
    collect_recursive_files(directory, directory, &mut names)?;
    names.sort();
    Ok(names.join("\n") + "\n")
}

fn list_recursive_dirs(directory: &Path) -> Result<String, PackageFileServerError> {
    let mut names = Vec::new();
    collect_recursive_dirs(directory, directory, &mut names)?;
    names.sort();
    Ok(names.join("\n") + "\n")
}

fn collect_recursive_files(
    root: &Path,
    directory: &Path,
    names: &mut Vec<String>,
) -> Result<(), PackageFileServerError> {
    for entry in fs::read_dir(directory).map_err(PackageFileServerError::ReadDirectory)? {
        let entry = entry.map_err(PackageFileServerError::ReadDirectory)?;
        let path = entry.path();
        if path.is_dir() {
            collect_recursive_files(root, &path, names)?;
        } else if path.is_file() {
            let relative = path
                .strip_prefix(root)
                .map_err(|_| PackageFileServerError::InvalidPath)?;
            if let Some(name) = relative.to_str() {
                names.push(name.replace('\\', "/"));
            }
        }
    }
    Ok(())
}

fn collect_recursive_dirs(
    root: &Path,
    directory: &Path,
    names: &mut Vec<String>,
) -> Result<(), PackageFileServerError> {
    for entry in fs::read_dir(directory).map_err(PackageFileServerError::ReadDirectory)? {
        let entry = entry.map_err(PackageFileServerError::ReadDirectory)?;
        let path = entry.path();
        if path.is_dir() {
            let relative = path
                .strip_prefix(root)
                .map_err(|_| PackageFileServerError::InvalidPath)?;
            if let Some(name) = relative.to_str() {
                names.push(name.replace('\\', "/"));
            }
            collect_recursive_dirs(root, &path, names)?;
        }
    }
    Ok(())
}

fn serve_file(stream: &mut TcpStream, path: PathBuf) -> Result<(), PackageFileServerError> {
    let mut file = match File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return write_text_response(stream, 404, "Not Found", "not found");
        }
        Err(error) => return Err(PackageFileServerError::OpenFile(error)),
    };
    let length = file
        .metadata()
        .map_err(PackageFileServerError::ReadMetadata)?
        .len();

    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {length}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\n\r\n"
    )
    .map_err(PackageFileServerError::WriteResponse)?;
    std::io::copy(&mut file, stream).map_err(PackageFileServerError::WriteResponse)?;
    stream
        .flush()
        .map_err(PackageFileServerError::WriteResponse)
}

fn write_text_response(
    stream: &mut TcpStream,
    status_code: u16,
    reason: &'static str,
    body: &str,
) -> Result<(), PackageFileServerError> {
    write!(
        stream,
        "HTTP/1.1 {status_code} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\n\r\n{body}",
        body.len()
    )
    .map_err(PackageFileServerError::WriteResponse)?;
    stream
        .flush()
        .map_err(PackageFileServerError::WriteResponse)
}

fn sanitize_relative_path(value: &str) -> Result<PathBuf, PackageFileServerError> {
    if value.is_empty()
        || value.contains('\\')
        || value
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(PackageFileServerError::InvalidPath);
    }
    Ok(value.split('/').collect())
}

fn is_supported_image_archive(path: &Path) -> bool {
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };

    let file_name = file_name.to_ascii_lowercase();
    file_name.ends_with(".tar") || file_name.ends_with(".tar.gz") || file_name.ends_with(".tgz")
}

#[derive(Debug)]
pub enum PackageFileServerError {
    Bind(std::io::Error),
    ReadLocalAddr(std::io::Error),
    SpawnThread(std::io::Error),
    ReadRequest(std::io::Error),
    ReadDirectory(std::io::Error),
    OpenFile(std::io::Error),
    ReadMetadata(std::io::Error),
    WriteResponse(std::io::Error),
    InvalidPath,
}

impl fmt::Display for PackageFileServerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bind(error) => write!(formatter, "无法绑定包文件服务端口：{error}"),
            Self::ReadLocalAddr(error) => write!(formatter, "无法读取包文件服务地址：{error}"),
            Self::SpawnThread(error) => write!(formatter, "无法启动包文件服务线程：{error}"),
            Self::ReadRequest(error) => write!(formatter, "无法读取包文件服务请求：{error}"),
            Self::ReadDirectory(error) => write!(formatter, "无法读取包文件目录：{error}"),
            Self::OpenFile(error) => write!(formatter, "无法打开包文件：{error}"),
            Self::ReadMetadata(error) => write!(formatter, "无法读取包文件大小：{error}"),
            Self::WriteResponse(error) => write!(formatter, "无法写回包文件响应：{error}"),
            Self::InvalidPath => write!(formatter, "包文件请求路径不合法"),
        }
    }
}

impl Error for PackageFileServerError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Bind(error)
            | Self::ReadLocalAddr(error)
            | Self::SpawnThread(error)
            | Self::ReadRequest(error)
            | Self::ReadDirectory(error)
            | Self::OpenFile(error)
            | Self::ReadMetadata(error)
            | Self::WriteResponse(error) => Some(error),
            Self::InvalidPath => None,
        }
    }
}
