//! Host information. Queries are synchronous and independent. All sizes are bytes.
use std::sync::LazyLock;
use sysinfo::{CpuRefreshKind, System};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::graphics_cards;
#[cfg(target_os = "macos")]
pub use macos::graphics_cards;
#[cfg(windows)]
pub use windows::graphics_cards;
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn graphics_cards() -> std::io::Result<Vec<GraphicsCard>> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[derive(Debug)]
pub struct OperatingSystem {
    pub name: String,
    /// Product version, including the build on Windows.
    pub version: Option<String>,
    /// Java os.version for manifest rules, e.g. 10.0 even on Windows 11.
    pub rule_version: Option<String>,
}

pub fn operating_system() -> &'static OperatingSystem {
    static OS: LazyLock<OperatingSystem> = LazyLock::new(|| {
        #[cfg(windows)]
        let (version, rule_version) = windows::versions();
        #[cfg(not(windows))]
        let version = System::os_version();
        #[cfg(not(windows))]
        let rule_version = if cfg!(target_os = "macos") {
            version.clone()
        } else {
            System::kernel_version()
        };
        OperatingSystem {
            name: System::long_os_version().unwrap_or_else(|| std::env::consts::OS.to_owned()),
            version,
            rule_version,
        }
    });
    &OS
}

#[derive(Debug)]
pub struct Cpu {
    pub model: Option<String>,
    pub vendor: Option<String>,
    pub architecture: Option<String>,
    pub physical_cores: Option<usize>,
    pub logical_cores: usize,
}

pub fn cpu() -> Option<Cpu> {
    let mut system = System::new();
    system.refresh_cpu_list(CpuRefreshKind::new());
    let first = system.cpus().first()?;
    let model = first.brand().trim();
    let id = first.vendor_id().trim();
    let vendor = known_vendor(id)
        .or_else(|| known_vendor(model))
        .or_else(|| (!id.is_empty()).then_some(id));
    Some(Cpu {
        model: (!model.is_empty()).then(|| model.to_owned()),
        vendor: vendor.map(str::to_owned),
        architecture: System::cpu_arch(),
        physical_cores: system.physical_core_count(),
        logical_cores: system.cpus().len(),
    })
}

#[derive(Debug)]
pub struct GraphicsCard {
    pub model: String,
    pub vendor: Option<String>,
    /// Dedicated video memory only. Unified or unreported memory may be unknown.
    pub vram: Option<u64>,
}

fn known_vendor(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    let first = lower.split(|c: char| !c.is_ascii_alphabetic()).next()?;
    Some(match first {
        "intel" | "genuineintel" => "Intel",
        "amd" | "authenticamd" | "radeon" => "AMD",
        "advanced" if lower.starts_with("advanced micro devices") => "AMD",
        "nvidia" | "geforce" => "NVIDIA",
        "apple" => "Apple",
        "arm" => "ARM",
        "qualcomm" | "qcom" => "Qualcomm",
        "broadcom" => "Broadcom",
        "mediatek" => "MediaTek",
        "loongson" => "Loongson",
        "vmware" => "VMware",
        "microsoft" => "Microsoft",
        _ => return None,
    })
}

#[cfg(any(windows, target_os = "linux"))]
fn pci_vendor(id: u32) -> Option<&'static str> {
    Some(match id {
        0x8086 | 0x8087 | 0x03e7 => "Intel",
        0x1002 | 0x1022 | 0x1dd8 | 0x1924 => "AMD",
        0x10de | 0x0955 | 0x12d2 => "NVIDIA",
        0x106b => "Apple",
        0x1ed5 => "Moore Threads",
        0x168c | 0x5143 => "Qualcomm",
        0x14c3 => "MediaTek",
        0x15ad => "VMware",
        0x1ab8 => "Parallels",
        0x1af4 => "Red Hat",
        0x1414 => "Microsoft",
        0x182f | 0x14e4 => "Broadcom",
        0x0014 => "Loongson",
        0x0731 => "Jingjia Micro",
        0x19e5 => "Huawei",
        0x1d17 => "Zhaoxin",
        _ => return None,
    })
}

#[derive(Debug, PartialEq, Eq)]
pub enum PageFileConfiguration {
    SystemManaged,
    Manual { maximum: u64 },
    Mixed,
}

#[derive(Debug)]
pub struct Paging {
    pub total: u64,
    pub used: u64,
}

#[derive(Debug)]
pub struct Memory {
    pub total: u64,
    pub available: u64,
    /// Active page files (Windows) or swap. A successful empty query reports zero.
    pub paging: Option<Paging>,
    /// Windows policy, which may only take effect after a reboot.
    pub configuration: Option<PageFileConfiguration>,
}

/// Read a fresh physical memory snapshot. Missing paging details do not invalidate RAM.
pub fn memory() -> Option<Memory> {
    let mut system = System::new();
    system.refresh_memory();
    let total = system.total_memory();
    let available = system.available_memory();
    if total == 0 || available > total {
        return None;
    }
    #[cfg(windows)]
    let (paging, configuration) = (windows::paging(), windows::configuration());
    #[cfg(not(windows))]
    let (paging, configuration) = (
        Some(Paging {
            total: system.total_swap(),
            used: system.used_swap(),
        }),
        None,
    );
    Some(Memory {
        total,
        available,
        paging,
        configuration,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vendor_aliases_respect_word_boundaries() {
        assert_eq!(known_vendor("AuthenticAMD"), Some("AMD"));
        assert_eq!(known_vendor("AMD Ryzen 7"), Some("AMD"));
        assert_eq!(known_vendor("Amdahl"), None);
    }
}
