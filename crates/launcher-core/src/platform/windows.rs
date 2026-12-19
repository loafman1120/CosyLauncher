use super::{GraphicsCard, PageFileConfiguration, Paging, known_vendor, pci_vendor};
use std::{collections::HashSet, ffi::c_void, io};
use windows::{
    Win32::{
        Graphics::Dxgi::{
            CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_ERROR_NOT_FOUND, IDXGIFactory1,
        },
        System::{
            ProcessStatus::{ENUM_PAGE_FILE_INFORMATION, EnumPageFilesW},
            SystemInformation::{GetSystemInfo, SYSTEM_INFO},
        },
    },
    core::{BOOL, PCWSTR},
};
use windows_registry::LOCAL_MACHINE;

pub(super) fn versions() -> (Option<String>, Option<String>) {
    let Ok(key) = LOCAL_MACHINE.open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") else {
        return (sysinfo::System::os_version(), None);
    };
    let base = key
        .get_u32("CurrentMajorVersionNumber")
        .and_then(|major| {
            key.get_u32("CurrentMinorVersionNumber")
                .map(|minor| format!("{major}.{minor}"))
        })
        .or_else(|_| key.get_string("CurrentVersion"))
        .ok();
    let build = ["CurrentBuild", "CurrentBuildNumber"]
        .into_iter()
        .find_map(|field| key.get_string(field).ok()?.parse::<u32>().ok());
    let version = match (&base, build) {
        (Some(base), Some(build)) => Some(match key.get_u32("UBR") {
            Ok(revision) => format!("{base}.{build}.{revision}"),
            Err(_) => format!("{base}.{build}"),
        }),
        _ => sysinfo::System::os_version(),
    };
    (version, base)
}

/// Enumerate hardware adapters, excluding the software renderer.
pub fn graphics_cards() -> io::Result<Vec<GraphicsCard>> {
    // SAFETY: DXGI returns owned COM handles and initializes descriptors on success.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.map_err(io::Error::other)?;
    let mut cards = Vec::new();
    for i in 0.. {
        // SAFETY: the factory remains alive throughout enumeration.
        let adapter = match unsafe { factory.EnumAdapters1(i) } {
            Ok(adapter) => adapter,
            Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
            Err(e) => return Err(io::Error::other(e)),
        };
        // SAFETY: adapter is a valid IDXGIAdapter1 returned above.
        let desc = unsafe { adapter.GetDesc1() }.map_err(io::Error::other)?;
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let end = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        let model = String::from_utf16_lossy(&desc.Description[..end]);
        cards.push(GraphicsCard {
            vendor: pci_vendor(desc.VendorId)
                .or_else(|| known_vendor(&model))
                .map(str::to_owned),
            model,
            vram: Some(desc.DedicatedVideoMemory as u64),
        });
    }
    Ok(cards)
}

pub(super) fn paging() -> Option<Paging> {
    unsafe extern "system" fn add(
        context: *mut c_void,
        info: *mut ENUM_PAGE_FILE_INFORMATION,
        _: PCWSTR,
    ) -> BOOL {
        // SAFETY: EnumPageFilesW invokes this synchronously with our accumulator
        // and a descriptor valid for the duration of the callback.
        let (sum, info) = unsafe { (&mut *context.cast::<Option<Paging>>(), &*info) };
        *sum = sum.take().and_then(|p| {
            Some(Paging {
                total: p.total.checked_add(info.TotalSize as u64)?,
                used: p.used.checked_add(info.TotalInUse as u64)?,
            })
        });
        BOOL::from(sum.is_some())
    }
    let mut pages = Some(Paging { total: 0, used: 0 });
    let mut system = SYSTEM_INFO::default();
    // SAFETY: both output locations stay live until the synchronous calls return.
    unsafe {
        GetSystemInfo(&mut system);
        EnumPageFilesW(Some(add), std::ptr::from_mut(&mut pages).cast()).ok()?;
    }
    let size = u64::from(system.dwPageSize);
    let pages = pages?;
    if size == 0 || pages.used > pages.total {
        return None;
    }
    Some(Paging {
        total: pages.total.checked_mul(size)?,
        used: pages.used.checked_mul(size)?,
    })
}

pub(super) fn configuration() -> Option<PageFileConfiguration> {
    let key = LOCAL_MACHINE
        .open(r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management")
        .ok()?;
    let entries = key.get_multi_string("PagingFiles").ok()?;
    parse_configuration(entries.iter().map(String::as_str))
}

fn parse_configuration<'a>(
    entries: impl Iterator<Item = &'a str>,
) -> Option<PageFileConfiguration> {
    let mut paths = HashSet::new();
    let mut automatic = false;
    let mut maximum = 0u64;
    // REG_MULTI_SZ ends at the first empty string.
    for entry in entries.take_while(|s| !s.is_empty()) {
        let entry = entry.trim();
        let (path, initial, max) = if entry.eq_ignore_ascii_case(r"?:\pagefile.sys") {
            (entry, 0, 0)
        } else {
            let (rest, max) = entry.rsplit_once(char::is_whitespace)?;
            let (path, initial) = rest.trim_end().rsplit_once(char::is_whitespace)?;
            let path = path.trim_end();
            let path = if let Some(inner) = path.strip_prefix('"') {
                inner.strip_suffix('"')?
            } else {
                path
            };
            (path, initial.parse::<u64>().ok()?, max.parse::<u64>().ok()?)
        };
        let drive = *path.as_bytes().first()?;
        if !(drive.is_ascii_alphabetic() || drive == b'?')
            || path.get(1..3) != Some(":\\")
            || path.len() <= 3
            || path.contains(['"', '\n', '\r'])
            || !paths.insert(path.to_lowercase())
            || initial > max
        {
            return None;
        }
        if max == 0 {
            automatic = true;
        } else if drive == b'?' {
            return None;
        } else {
            maximum = maximum.checked_add(max.checked_mul(1024 * 1024)?)?;
        }
    }
    match (automatic, maximum) {
        (false, 0) => None,
        (true, 0) => Some(PageFileConfiguration::SystemManaged),
        (true, _) => Some(PageFileConfiguration::Mixed),
        (false, maximum) => Some(PageFileConfiguration::Manual { maximum }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_file_limits_require_unambiguous_manual_sizes() {
        assert_eq!(
            parse_configuration([r"?:\pagefile.sys", "", ""].into_iter()),
            Some(PageFileConfiguration::SystemManaged)
        );
        let manual = r"C:\pagefile.sys 64 256";
        assert_eq!(
            parse_configuration([manual, r"D:\pagefile.sys 0 128"].into_iter()),
            Some(PageFileConfiguration::Manual { maximum: 384 << 20 })
        );
        assert_eq!(
            parse_configuration([manual, r"?:\pagefile.sys"].into_iter()),
            Some(PageFileConfiguration::Mixed)
        );
        assert_eq!(parse_configuration([manual, manual].into_iter()), None);
        assert_eq!(
            parse_configuration([r"C:\pagefile.sys 8 4"].into_iter()),
            None
        );
    }
}
