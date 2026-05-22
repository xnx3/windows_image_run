use std::error::Error;
use std::fmt;

/// 第一阶段 CPU 核心数下限。
pub const MIN_CPU_CORES: u16 = 1;

/// 第一阶段 CPU 核心数上限。
///
/// 这里先使用保守的固定上限，避免用户输入极端值导致 QEMU TCG
/// 启动失败或宿主机明显卡顿。后续诊断模块可以再结合宿主机实际
/// CPU 数量给出更细的建议，但白名单范围应先在这里统一。
pub const MAX_CPU_CORES: u16 = 32;

/// 第一阶段内存下限，单位 MiB。
pub const MIN_MEMORY_MIB: u32 = 1024;

/// 第一阶段内存上限，单位 MiB。
///
/// 这个上限只表示配置白名单允许的最大值，不代表当前机器一定可用。
/// 可用内存检查属于启动前诊断，不能和配置格式校验混在一起。
pub const MAX_MEMORY_MIB: u32 = 65_536;

/// 第一阶段默认 CPU 核心数。
pub const DEFAULT_CPU_CORES: u16 = 2;

/// 第一阶段默认内存大小，单位 MiB。
pub const DEFAULT_MEMORY_MIB: u32 = 4096;

/// 用户可配置的 QEMU 资源参数。
///
/// 这个结构只表达第一阶段允许暴露给 UI 的资源项。不要把分辨率、
/// 磁盘、网络模式、共享路径或任意 QEMU 参数塞进来，否则会绕开
/// README 和需求文档定义的最小边界。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceConfig {
    cpu_cores: u16,
    memory_mib: u32,
}

impl ResourceConfig {
    /// 创建并校验资源配置。
    pub fn new(cpu_cores: u16, memory_mib: u32) -> Result<Self, ResourceConfigError> {
        validate_cpu_cores(cpu_cores)?;
        validate_memory_mib(memory_mib)?;

        Ok(Self {
            cpu_cores,
            memory_mib,
        })
    }

    /// QEMU 使用的 CPU 核心数。
    pub fn cpu_cores(&self) -> u16 {
        self.cpu_cores
    }

    /// QEMU 使用的内存大小，单位 MiB。
    pub fn memory_mib(&self) -> u32 {
        self.memory_mib
    }
}

impl Default for ResourceConfig {
    fn default() -> Self {
        Self {
            cpu_cores: DEFAULT_CPU_CORES,
            memory_mib: DEFAULT_MEMORY_MIB,
        }
    }
}

fn validate_cpu_cores(cpu_cores: u16) -> Result<(), ResourceConfigError> {
    if !(MIN_CPU_CORES..=MAX_CPU_CORES).contains(&cpu_cores) {
        return Err(ResourceConfigError::CpuCoresOutOfRange {
            value: cpu_cores,
            min: MIN_CPU_CORES,
            max: MAX_CPU_CORES,
        });
    }

    Ok(())
}

fn validate_memory_mib(memory_mib: u32) -> Result<(), ResourceConfigError> {
    if !(MIN_MEMORY_MIB..=MAX_MEMORY_MIB).contains(&memory_mib) {
        return Err(ResourceConfigError::MemoryOutOfRange {
            value: memory_mib,
            min: MIN_MEMORY_MIB,
            max: MAX_MEMORY_MIB,
        });
    }

    Ok(())
}

/// 资源配置校验失败原因。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceConfigError {
    /// CPU 核心数不在第一阶段允许范围内。
    CpuCoresOutOfRange { value: u16, min: u16, max: u16 },
    /// 内存大小不在第一阶段允许范围内。
    MemoryOutOfRange { value: u32, min: u32, max: u32 },
}

impl fmt::Display for ResourceConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CpuCoresOutOfRange { value, min, max } => write!(
                formatter,
                "CPU 核心数 {value} 不合法，允许范围是 {min} 到 {max}"
            ),
            Self::MemoryOutOfRange { value, min, max } => write!(
                formatter,
                "内存大小 {value} MiB 不合法，允许范围是 {min} 到 {max} MiB"
            ),
        }
    }
}

impl Error for ResourceConfigError {}

#[cfg(test)]
mod tests {
    use super::{
        ResourceConfig, ResourceConfigError, DEFAULT_CPU_CORES, DEFAULT_MEMORY_MIB, MAX_CPU_CORES,
        MAX_MEMORY_MIB, MIN_CPU_CORES, MIN_MEMORY_MIB,
    };

    #[test]
    fn default_config_stays_inside_allowed_range() {
        let config = ResourceConfig::default();

        assert_eq!(config.cpu_cores(), DEFAULT_CPU_CORES);
        assert_eq!(config.memory_mib(), DEFAULT_MEMORY_MIB);
        assert!(config.cpu_cores() >= MIN_CPU_CORES);
        assert!(config.cpu_cores() <= MAX_CPU_CORES);
        assert!(config.memory_mib() >= MIN_MEMORY_MIB);
        assert!(config.memory_mib() <= MAX_MEMORY_MIB);
    }

    #[test]
    fn accepts_boundary_values() {
        let min = ResourceConfig::new(MIN_CPU_CORES, MIN_MEMORY_MIB).unwrap();
        let max = ResourceConfig::new(MAX_CPU_CORES, MAX_MEMORY_MIB).unwrap();

        assert_eq!(min.cpu_cores(), MIN_CPU_CORES);
        assert_eq!(min.memory_mib(), MIN_MEMORY_MIB);
        assert_eq!(max.cpu_cores(), MAX_CPU_CORES);
        assert_eq!(max.memory_mib(), MAX_MEMORY_MIB);
    }

    #[test]
    fn rejects_cpu_cores_outside_allowed_range() {
        let error = ResourceConfig::new(0, DEFAULT_MEMORY_MIB).unwrap_err();

        assert_eq!(
            error,
            ResourceConfigError::CpuCoresOutOfRange {
                value: 0,
                min: MIN_CPU_CORES,
                max: MAX_CPU_CORES,
            }
        );
    }

    #[test]
    fn rejects_memory_outside_allowed_range() {
        let error = ResourceConfig::new(DEFAULT_CPU_CORES, MIN_MEMORY_MIB - 1).unwrap_err();

        assert_eq!(
            error,
            ResourceConfigError::MemoryOutOfRange {
                value: MIN_MEMORY_MIB - 1,
                min: MIN_MEMORY_MIB,
                max: MAX_MEMORY_MIB,
            }
        );
    }
}
