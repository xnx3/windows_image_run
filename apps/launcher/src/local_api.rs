use crate::app_log::AppLog;
use crate::chromium_launcher::open_ui;
use crate::overlay_image::ensure_overlay_image;
use crate::package_file_server::{self, PackageFileServer};
use crate::portable_paths::PortablePaths;
use crate::qemu_command::{QemuCommand, GUEST_EXPORT_PORT, HOST_WEB_PORT};
use crate::qemu_runner::{QemuProcess, QemuProcessState};
use crate::resource_config::ResourceConfig;
use crate::startup_diagnostics::run_startup_diagnostics;
use serde_json::{json, Value};
use std::error::Error;
use std::fmt;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// 本地 API 只绑定回环地址，避免把控制面暴露到局域网。
const LOOPBACK_BIND_ADDR: &str = "127.0.0.1:0";

/// 浏览器预连接可能只建立 TCP 连接但暂时不发送 HTTP 请求。
/// 本地 API 当前是串行处理连接，所以必须给首包读取设置上限，避免一个空连接堵住后续请求。
const REQUEST_READ_TIMEOUT: Duration = Duration::from_secs(2);

/// 第一阶段业务 Web 服务固定访问地址。
///
/// 这个地址来自 QEMU user-mode network 的固定端口转发，不从 UI 接收，
/// 避免控制面扩展出任意端口、任意主机地址等额外入口。
const WEB_SERVICE_HOST: &str = "127.0.0.1";

/// 第一阶段运行状态。
///
/// 当前还没有接入 QEMU，所以状态只表达启动器控制面本身可用。
/// QEMU 生命周期接入后，应把状态来源收敛到单独的 runner 状态模块，
/// 不要让 API 层自己猜测进程状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RuntimeState {
    Stopped,
    Running,
    Failed,
}

/// 本地 API 运行时共享状态。
///
/// 第一阶段先保存进程内状态，后续接入配置文件时应继续复用
/// `ResourceConfig` 的校验入口，避免 UI 保存和 QEMU 参数生成出现两套规则。
#[derive(Debug)]
struct ApiState {
    runtime_state: RuntimeState,
    resource_config: ResourceConfig,
    qemu_process: Option<QemuProcess>,
    package_file_server: Option<PackageFileServer>,
}

/// 启动本地 API 服务并阻塞当前线程。
pub fn run(paths: PortablePaths, log: AppLog) -> Result<(), LocalApiError> {
    let listener = TcpListener::bind(LOOPBACK_BIND_ADDR).map_err(LocalApiError::Bind)?;
    let address = listener
        .local_addr()
        .map_err(LocalApiError::ReadLocalAddr)?;
    let context = Arc::new(ApiContext {
        paths,
        log,
        state: Mutex::new(ApiState {
            runtime_state: RuntimeState::Stopped,
            resource_config: ResourceConfig::default(),
            qemu_process: None,
            package_file_server: None,
        }),
    });

    println!("本地控制界面：http://{address}/");
    log_info(&context, format!("本地 API 已启动：http://{address}/"));
    if let Err(error) = open_ui(&context.paths, address) {
        log_error(&context, format!("随包 Chromium 打开失败：{error}"));
        eprintln!("{error}");
        eprintln!("可手动在浏览器打开：http://{address}/");
    }

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let context = Arc::clone(&context);
                if let Err(error) = handle_connection(stream, &context) {
                    log_error(&context, format!("处理本地 API 请求失败：{error}"));
                    eprintln!("处理本地 API 请求失败：{error}");
                }
            }
            Err(error) => {
                log_error(&context, format!("接受本地 API 连接失败：{error}"));
                eprintln!("接受本地 API 连接失败：{error}");
            }
        }
    }

    Ok(())
}

#[derive(Debug)]
struct ApiContext {
    paths: PortablePaths,
    log: AppLog,
    state: Mutex<ApiState>,
}

fn handle_connection(mut stream: TcpStream, context: &ApiContext) -> Result<(), LocalApiError> {
    let request = match HttpRequest::read_from(&mut stream) {
        Ok(request) => request,
        // Chromium 启动时可能建立预连接后不发送任何 HTTP 数据，这属于客户端探测行为。
        // 这里在连接入口直接吞掉，避免把正常浏览器行为记录成本地 API 故障。
        Err(LocalApiError::EmptyRequest) => return Ok(()),
        // 非空但格式不正确的请求仍给客户端明确 400 响应，但它不是启动器内部异常。
        Err(LocalApiError::MalformedRequest) => {
            let _ = json_response(
                400,
                json!({
                    "message": "本地 API 请求格式不正确。"
                }),
            )
            .write_to(&mut stream);
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    let response = route_request(request, context);
    response
        .write_to(&mut stream)
        .map_err(LocalApiError::WriteResponse)
}

fn route_request(request: HttpRequest, context: &ApiContext) -> HttpResponse {
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => serve_static_file(&context.paths.ui_index(), "text/html; charset=utf-8"),
        ("GET", "/styles/app.css") => {
            serve_static_file(&context.paths.ui_styles(), "text/css; charset=utf-8")
        }
        ("GET", "/scripts/app.js") => serve_static_file(
            &context.paths.ui_script(),
            "application/javascript; charset=utf-8",
        ),
        ("GET", "/api/status") => get_status(context),
        ("GET", "/api/resource-config") => get_resource_config(context),
        ("PUT", "/api/resource-config") => save_resource_config(&request.body, context),
        ("POST", "/api/start") => start_qemu(context),
        ("POST", "/api/stop") => stop_qemu(context),
        ("POST", "/api/export-volumes-data") => export_volumes_data(context),
        ("POST", "/api/open-logs-dir") => open_dir(&context.paths.logs_dir(), "日志目录"),
        ("POST", "/api/open-volumes-dir") => {
            open_dir(&context.paths.compose_volumes_dir(), "Docker volumes 目录")
        }
        _ => json_response(
            404,
            json!({
                "message": "接口不存在或不在第一阶段白名单中。"
            }),
        ),
    }
}

fn get_status(context: &ApiContext) -> HttpResponse {
    let state = match context.state.lock() {
        Ok(mut state) => refresh_runtime_state(context, &mut state),
        Err(_) => RuntimeState::Failed,
    };

    let (state_code, label, message) = match state {
        RuntimeState::Stopped => ("stopped", "已停止", "启动器已就绪，QEMU 尚未启动。"),
        RuntimeState::Running => ("running", "运行中", "QEMU 进程正在运行。"),
        RuntimeState::Failed => ("failed", "失败", "启动器状态锁已损坏，请查看日志。"),
    };

    json_response(
        200,
        json!({
            "state": state_code,
            "label": label,
            "message": message,
            "webServiceUrl": format!("http://{WEB_SERVICE_HOST}:{HOST_WEB_PORT}")
        }),
    )
}

fn get_resource_config(context: &ApiContext) -> HttpResponse {
    let state = match context.state.lock() {
        Ok(state) => state,
        Err(_) => {
            return json_response(
                500,
                json!({
                    "message": "资源配置状态不可用。"
                }),
            )
        }
    };

    resource_config_response(state.resource_config)
}

fn save_resource_config(body: &[u8], context: &ApiContext) -> HttpResponse {
    let value: Value = match serde_json::from_slice(body) {
        Ok(value) => value,
        Err(_) => {
            return json_response(
                400,
                json!({
                    "message": "资源配置 JSON 格式不正确。"
                }),
            )
        }
    };

    let Some(cpu_cores) = value.get("cpuCores").and_then(Value::as_u64) else {
        return json_response(400, json!({ "message": "缺少 CPU 核心数。" }));
    };
    let Some(memory_mib) = value.get("memoryMib").and_then(Value::as_u64) else {
        return json_response(400, json!({ "message": "缺少内存 MiB。" }));
    };

    let Ok(cpu_cores) = u16::try_from(cpu_cores) else {
        return json_response(400, json!({ "message": "CPU 核心数超出允许范围。" }));
    };
    let Ok(memory_mib) = u32::try_from(memory_mib) else {
        return json_response(400, json!({ "message": "内存 MiB 超出允许范围。" }));
    };

    let config = match ResourceConfig::new(cpu_cores, memory_mib) {
        Ok(config) => config,
        Err(error) => return json_response(400, json!({ "message": error.to_string() })),
    };

    let mut state = match context.state.lock() {
        Ok(state) => state,
        Err(_) => {
            return json_response(
                500,
                json!({
                    "message": "资源配置状态不可用。"
                }),
            )
        }
    };
    state.resource_config = config;

    resource_config_response(config)
}

fn resource_config_response(config: ResourceConfig) -> HttpResponse {
    json_response(
        200,
        json!({
            "cpuCores": config.cpu_cores(),
            "memoryMib": config.memory_mib()
        }),
    )
}

fn start_qemu(context: &ApiContext) -> HttpResponse {
    let resource_config = match context.state.lock() {
        Ok(mut state) => {
            if refresh_runtime_state(context, &mut state) == RuntimeState::Running {
                return json_response(
                    409,
                    json!({
                        "message": "QEMU 已在运行中，请勿重复启动。"
                    }),
                );
            }
            state.resource_config
        }
        Err(_) => {
            return json_response(
                500,
                json!({
                    "message": "启动器状态不可用，无法启动 QEMU。"
                }),
            )
        }
    };

    let report = run_startup_diagnostics(&context.paths, resource_config);
    if !report.is_ok() {
        log_error(
            context,
            format!("QEMU 启动前诊断失败：{}", report.summary()),
        );
        let issues = report
            .issues()
            .iter()
            .map(|issue| {
                json!({
                    "message": issue.to_string(),
                    "suggestion": issue.suggestion(),
                    "path": issue.path().map(|path| path.display().to_string())
                })
            })
            .collect::<Vec<_>>();

        return json_response(
            400,
            json!({
                "message": report.summary(),
                "issues": issues
            }),
        );
    }

    if let Err(error) = ensure_overlay_image(&context.paths) {
        log_error(context, format!("准备用户 overlay 失败：{error}"));
        return json_response(
            500,
            json!({
                "message": format!("无法准备用户 overlay：{error}")
            }),
        );
    }

    let command = QemuCommand::build(&context.paths, resource_config);
    if let Err(error) = ensure_package_file_server(context) {
        log_error(context, format!("包文件服务启动失败：{error}"));
        return json_response(
            500,
            json!({
                "message": error.to_string()
            }),
        );
    }

    let process = match QemuProcess::start(&command) {
        Ok(process) => process,
        Err(error) => {
            log_error(context, format!("QEMU 启动失败：{error}"));
            return json_response(
                500,
                json!({
                    "message": error.to_string()
                }),
            );
        }
    };

    match context.state.lock() {
        Ok(mut state) => {
            state.qemu_process = Some(process);
            state.runtime_state = RuntimeState::Running;
            log_info(context, "QEMU 已启动。");
        }
        Err(_) => {
            return json_response(
                500,
                json!({
                    "message": "QEMU 已启动，但启动器状态不可用。"
                }),
            )
        }
    }

    json_response(
        200,
        json!({
            "message": "QEMU 已启动。"
        }),
    )
}

fn ensure_package_file_server(
    context: &ApiContext,
) -> Result<(), package_file_server::PackageFileServerError> {
    let mut state = match context.state.lock() {
        Ok(state) => state,
        Err(_) => return Ok(()),
    };
    if state.package_file_server.is_some() {
        return Ok(());
    }

    let server = package_file_server::start(context.paths.clone(), context.log.clone())?;
    log_info(
        context,
        format!("包文件服务已启动：http://{}/", server.address()),
    );
    state.package_file_server = Some(server);
    Ok(())
}

fn stop_qemu(context: &ApiContext) -> HttpResponse {
    let mut state = match context.state.lock() {
        Ok(state) => state,
        Err(_) => {
            return json_response(
                500,
                json!({
                    "message": "启动器状态不可用，无法停止 QEMU。"
                }),
            )
        }
    };

    let Some(mut process) = state.qemu_process.take() else {
        state.runtime_state = RuntimeState::Stopped;
        return json_response(
            200,
            json!({
                "message": "QEMU 未运行。"
            }),
        );
    };

    if let Err(error) = process.stop_forcefully() {
        state.runtime_state = RuntimeState::Failed;
        log_error(context, format!("QEMU 停止失败：{error}"));
        return json_response(
            500,
            json!({
                "message": error.to_string()
            }),
        );
    }

    state.runtime_state = RuntimeState::Stopped;
    log_info(context, "QEMU 已停止。");
    json_response(
        200,
        json!({
            "message": "QEMU 已停止。"
        }),
    )
}

fn export_volumes_data(context: &ApiContext) -> HttpResponse {
    match context.state.lock() {
        Ok(mut state) => {
            if refresh_runtime_state(context, &mut state) != RuntimeState::Running {
                return json_response(
                    409,
                    json!({
                        "message": "QEMU 未运行，无法导出虚拟机内 volumes 数据。"
                    }),
                );
            }
        }
        Err(_) => {
            return json_response(
                500,
                json!({
                    "message": "启动器状态不可用，无法导出 volumes 数据。"
                }),
            )
        }
    }

    match download_volumes_export(&context.paths) {
        Ok(path) => json_response(
            200,
            json!({
                "message": format!("volumes 数据已导出：{}", path.display()),
                "path": path.display().to_string()
            }),
        ),
        Err(error) => json_response(
            500,
            json!({
                "message": format!("导出 volumes 数据失败：{error}")
            }),
        ),
    }
}

fn download_volumes_export(paths: &PortablePaths) -> Result<std::path::PathBuf, LocalApiError> {
    fs::create_dir_all(paths.exports_dir()).map_err(LocalApiError::WriteExport)?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let target = paths
        .exports_dir()
        .join(format!("volumes-export-{timestamp}.tar.gz"));

    let mut stream = TcpStream::connect(("127.0.0.1", GUEST_EXPORT_PORT))
        .map_err(LocalApiError::ConnectExportServer)?;
    stream
        .set_read_timeout(Some(Duration::from_secs(120)))
        .map_err(LocalApiError::ReadExport)?;
    write!(
        stream,
        "GET /export HTTP/1.1\r\nHost: 127.0.0.1:{GUEST_EXPORT_PORT}\r\nConnection: close\r\n\r\n"
    )
    .map_err(LocalApiError::WriteExport)?;

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader
        .read_line(&mut status_line)
        .map_err(LocalApiError::ReadExport)?;
    if !status_line.contains(" 200 ") {
        return Err(LocalApiError::ExportServerStatus(
            status_line.trim().to_string(),
        ));
    }

    loop {
        let mut header = String::new();
        reader
            .read_line(&mut header)
            .map_err(LocalApiError::ReadExport)?;
        if header == "\r\n" || header == "\n" || header.is_empty() {
            break;
        }
    }

    let mut file = File::create(&target).map_err(LocalApiError::WriteExport)?;
    std::io::copy(&mut reader, &mut file).map_err(LocalApiError::WriteExport)?;
    file.flush().map_err(LocalApiError::WriteExport)?;
    Ok(target)
}

fn refresh_runtime_state(context: &ApiContext, state: &mut ApiState) -> RuntimeState {
    let Some(process) = state.qemu_process.as_mut() else {
        state.runtime_state = RuntimeState::Stopped;
        return state.runtime_state;
    };

    match process.poll() {
        Ok(QemuProcessState::Running) => {
            state.runtime_state = RuntimeState::Running;
        }
        Ok(QemuProcessState::Exited(status)) => {
            state.qemu_process = None;
            state.runtime_state = if status.success() {
                log_info(context, format!("QEMU 已退出，退出码：{:?}", status.code()));
                RuntimeState::Stopped
            } else {
                log_error(
                    context,
                    format!("QEMU 异常退出，退出码：{:?}", status.code()),
                );
                RuntimeState::Failed
            };
        }
        Err(_) => {
            state.qemu_process = None;
            state.runtime_state = RuntimeState::Failed;
            log_error(context, "QEMU 状态查询失败。");
        }
    }

    state.runtime_state
}

fn log_info(context: &ApiContext, message: impl AsRef<str>) {
    if let Err(error) = context.log.info(message) {
        eprintln!("{error}");
    }
}

fn log_error(context: &ApiContext, message: impl AsRef<str>) {
    if let Err(error) = context.log.error(message) {
        eprintln!("{error}");
    }
}

fn open_dir(path: &Path, label: &str) -> HttpResponse {
    if !path.is_dir() {
        return json_response(
            404,
            json!({
                "message": format!("{label}不存在：{}", path.display())
            }),
        );
    }

    match Command::new("explorer").arg(path).spawn() {
        Ok(_) => json_response(
            200,
            json!({
                "message": format!("已打开{label}。")
            }),
        ),
        Err(error) => json_response(
            500,
            json!({
                "message": format!("无法打开{label}：{error}")
            }),
        ),
    }
}

fn serve_static_file(path: &Path, content_type: &'static str) -> HttpResponse {
    match fs::read(path) {
        Ok(body) => HttpResponse {
            status_code: 200,
            reason: "OK",
            content_type,
            body,
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => json_response(
            404,
            json!({
                "message": format!("内置 UI 文件不存在：{}", path.display())
            }),
        ),
        Err(error) => json_response(
            500,
            json!({
                "message": format!("读取内置 UI 文件失败：{error}")
            }),
        ),
    }
}

fn json_response(status_code: u16, body: Value) -> HttpResponse {
    let body = serde_json::to_vec(&body)
        .unwrap_or_else(|_| "{\"message\":\"JSON 序列化失败。\"}".as_bytes().to_vec());

    HttpResponse {
        status_code,
        reason: reason_phrase(status_code),
        content_type: "application/json; charset=utf-8",
        body,
    }
}

fn reason_phrase(status_code: u16) -> &'static str {
    match status_code {
        200 => "OK",
        400 => "Bad Request",
        409 => "Conflict",
        404 => "Not Found",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        _ => "OK",
    }
}

#[derive(Debug)]
struct HttpRequest {
    method: String,
    path: String,
    body: Vec<u8>,
}

impl HttpRequest {
    fn read_from(stream: &mut TcpStream) -> Result<Self, LocalApiError> {
        stream
            .set_read_timeout(Some(REQUEST_READ_TIMEOUT))
            .map_err(LocalApiError::ReadRequest)?;
        let mut reader = BufReader::new(stream.try_clone().map_err(LocalApiError::ReadRequest)?);
        let mut request_line = String::new();
        let bytes_read = match reader.read_line(&mut request_line) {
            Ok(bytes_read) => bytes_read,
            Err(error) if is_read_timeout(&error) => return Err(LocalApiError::EmptyRequest),
            Err(error) => return Err(LocalApiError::ReadRequest(error)),
        };

        let (method, path) = parse_request_line(bytes_read, &request_line)?;

        let mut content_length = 0usize;
        loop {
            let mut header = String::new();
            reader
                .read_line(&mut header)
                .map_err(LocalApiError::ReadRequest)?;
            let header = header.trim_end_matches(['\r', '\n']);
            if header.is_empty() {
                break;
            }

            if let Some(value) = header.strip_prefix("Content-Length:") {
                content_length = value.trim().parse().unwrap_or(0);
            }
        }

        let mut body = vec![0; content_length];
        if content_length > 0 {
            reader
                .read_exact(&mut body)
                .map_err(LocalApiError::ReadRequest)?;
        }

        Ok(Self { method, path, body })
    }
}

fn parse_request_line(
    bytes_read: usize,
    request_line: &str,
) -> Result<(String, String), LocalApiError> {
    if bytes_read == 0 || request_line.trim().is_empty() {
        return Err(LocalApiError::EmptyRequest);
    }

    let mut request_parts = request_line.split_whitespace();
    let method = request_parts
        .next()
        .ok_or(LocalApiError::MalformedRequest)?
        .to_string();
    let target = request_parts
        .next()
        .ok_or(LocalApiError::MalformedRequest)?
        .to_string();
    let path = target.split('?').next().unwrap_or("/").to_string();

    Ok((method, path))
}

fn is_read_timeout(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
    )
}

#[derive(Debug)]
struct HttpResponse {
    status_code: u16,
    reason: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
}

impl HttpResponse {
    fn write_to(self, stream: &mut TcpStream) -> std::io::Result<()> {
        write!(
            stream,
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\n\r\n",
            self.status_code,
            self.reason,
            self.content_type,
            self.body.len()
        )?;
        stream.write_all(&self.body)?;
        stream.flush()
    }
}

/// 本地 API 失败原因。
#[derive(Debug)]
pub enum LocalApiError {
    /// 本地端口绑定失败。
    Bind(std::io::Error),
    /// 无法读取系统分配的本地地址。
    ReadLocalAddr(std::io::Error),
    /// 请求读取失败。
    ReadRequest(std::io::Error),
    /// 客户端建立连接后没有发送请求内容，常见于浏览器预连接探测。
    EmptyRequest,
    /// 请求行或头部格式不符合最小 HTTP 解析要求。
    MalformedRequest,
    /// 响应写回失败。
    WriteResponse(std::io::Error),
    /// 无法连接 Docker Host 数据导出服务。
    ConnectExportServer(std::io::Error),
    /// 无法读取 Docker Host 数据导出响应。
    ReadExport(std::io::Error),
    /// 无法写入导出的数据包。
    WriteExport(std::io::Error),
    /// Docker Host 数据导出服务返回非成功状态。
    ExportServerStatus(String),
}

impl fmt::Display for LocalApiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bind(error) => write!(formatter, "无法绑定本地 API 地址：{error}"),
            Self::ReadLocalAddr(error) => write!(formatter, "无法读取本地 API 地址：{error}"),
            Self::ReadRequest(error) => write!(formatter, "无法读取本地 API 请求：{error}"),
            Self::EmptyRequest => write!(formatter, "本地 API 请求为空"),
            Self::MalformedRequest => write!(formatter, "本地 API 请求格式不正确"),
            Self::WriteResponse(error) => write!(formatter, "无法写回本地 API 响应：{error}"),
            Self::ConnectExportServer(error) => {
                write!(formatter, "无法连接 Docker Host 数据导出服务：{error}")
            }
            Self::ReadExport(error) => {
                write!(formatter, "无法读取 Docker Host 数据导出响应：{error}")
            }
            Self::WriteExport(error) => write!(formatter, "无法写入导出的数据包：{error}"),
            Self::ExportServerStatus(status) => {
                write!(formatter, "Docker Host 数据导出服务返回异常状态：{status}")
            }
        }
    }
}

impl Error for LocalApiError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Bind(error)
            | Self::ReadLocalAddr(error)
            | Self::ReadRequest(error)
            | Self::WriteResponse(error)
            | Self::ConnectExportServer(error)
            | Self::ReadExport(error)
            | Self::WriteExport(error) => Some(error),
            Self::EmptyRequest | Self::MalformedRequest | Self::ExportServerStatus(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{is_read_timeout, parse_request_line, LocalApiError};
    use std::io::{Error, ErrorKind};

    #[test]
    fn parse_request_line_keeps_path_and_drops_query() {
        let (_, path) = parse_request_line(29, "GET /api/status?ts=1 HTTP/1.1\r\n").unwrap();

        assert_eq!(path, "/api/status");
    }

    #[test]
    fn parse_request_line_treats_closed_connection_as_empty_request() {
        let error = parse_request_line(0, "").unwrap_err();

        assert!(matches!(error, LocalApiError::EmptyRequest));
    }

    #[test]
    fn parse_request_line_treats_blank_line_as_empty_request() {
        let error = parse_request_line(2, "\r\n").unwrap_err();

        assert!(matches!(error, LocalApiError::EmptyRequest));
    }

    #[test]
    fn parse_request_line_rejects_missing_target() {
        let error = parse_request_line(5, "GET\r\n").unwrap_err();

        assert!(matches!(error, LocalApiError::MalformedRequest));
    }

    #[test]
    fn read_timeout_errors_are_treated_as_empty_probe_connections() {
        assert!(is_read_timeout(&Error::new(ErrorKind::TimedOut, "timeout")));
        assert!(is_read_timeout(&Error::new(
            ErrorKind::WouldBlock,
            "blocked"
        )));
        assert!(!is_read_timeout(&Error::new(
            ErrorKind::ConnectionReset,
            "reset"
        )));
    }
}
