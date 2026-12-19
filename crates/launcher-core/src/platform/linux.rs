use super::{GraphicsCard, known_vendor, pci_vendor};
use nvml_wrapper::Nvml;
use pciid_parser::Database;
use std::{cell::LazyCell, fs, io, path::Path};

fn read(path: &Path, file: &str) -> Option<String> {
    let value = fs::read_to_string(path.join(file)).ok()?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn id(path: &Path, field: &str) -> Option<u16> {
    u16::from_str_radix(read(path, field)?.trim_start_matches("0x"), 16).ok()
}

/// Query DRM cards, ignoring render nodes and per-connector entries.
pub fn graphics_cards() -> io::Result<Vec<GraphicsCard>> {
    let database = LazyCell::new(|| Database::read().ok());
    let nvml = LazyCell::new(|| Nvml::init().ok());
    let mut cards = Vec::new();
    for entry in fs::read_dir("/sys/class/drm")? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(index) = name.to_str().and_then(|s| s.strip_prefix("card")) else {
            continue;
        };
        if index.parse::<u32>().is_err() {
            continue;
        }
        let path = entry.path().join("device");
        let mut model = read(&path, "product_name");
        let mut vram = read(&path, "mem_info_vram_total").and_then(|n| n.parse().ok());
        let mut vendor = None;
        if let (Some(v), Some(d)) = (id(&path, "vendor"), id(&path, "device")) {
            vendor = pci_vendor(v.into());
            // DRM and NVML device indices need not agree on hybrid systems.
            if v == 0x10de
                && let Some(api) = nvml.as_ref()
                && let Ok(target) = fs::read_link(&path)
                && let Some(bus) = target.file_name().and_then(|n| n.to_str())
                && let Ok(gpu) = api.device_by_pci_bus_id(bus)
            {
                model = gpu.name().ok().or(model);
                vram = gpu.memory_info().ok().map(|m| m.total).or(vram);
            }
            if (model.is_none() || vendor.is_none())
                && let Some(db) = database.as_ref()
            {
                let info = db.get_device_info(v, d, 0, 0);
                vendor = vendor.or(info.vendor_name);
                model = model.or_else(|| info.device_name.map(str::to_owned));
            }
            model.get_or_insert_with(|| format!("PCI {v:04x}:{d:04x}"));
        }
        let Some(model) = model.or_else(|| {
            let driver = fs::read_link(path.join("driver")).ok()?;
            Some(driver.file_name()?.to_string_lossy().into_owned())
        }) else {
            continue;
        };
        cards.push(GraphicsCard {
            vendor: vendor.or_else(|| known_vendor(&model)).map(str::to_owned),
            model,
            vram,
        });
    }
    Ok(cards)
}
