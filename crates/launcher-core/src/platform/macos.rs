use super::{GraphicsCard, known_vendor};
use serde::Deserialize;
use std::{io, process::Command};

#[derive(Deserialize)]
struct Report {
    #[serde(rename = "SPDisplaysDataType")]
    displays: Vec<Display>,
}
#[derive(Deserialize)]
struct Display {
    sppci_device_type: Option<String>,
    sppci_model: Option<String>,
    spdisplays_vendor: Option<String>,
    spdisplays_vram: Option<String>,
}

fn vram(size: &str) -> Option<u64> {
    let mut parts = size.split_whitespace();
    let value = parts.next()?.parse::<u64>().ok()?;
    value.checked_mul(match parts.next()? {
        "GB" | "GiB" => 1 << 30,
        "MB" | "MiB" => 1 << 20,
        _ => return None,
    })
}

/// Read system_profiler JSON without counting shared system memory as VRAM.
pub fn graphics_cards() -> io::Result<Vec<GraphicsCard>> {
    let output = Command::new("/usr/sbin/system_profiler")
        .args(["SPDisplaysDataType", "-json"])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "system_profiler exited with {}",
            output.status
        )));
    }
    let report: Report = serde_json::from_slice(&output.stdout)?;
    Ok(report
        .displays
        .into_iter()
        .filter_map(|display| {
            if display
                .sppci_device_type
                .as_deref()
                .is_some_and(|kind| kind != "spdisplays_gpu")
            {
                return None;
            }
            let model = display.sppci_model?;
            let raw = display
                .spdisplays_vendor
                .as_deref()
                .map(|v| v.trim_start_matches("sppci_vendor_"));
            let vendor = raw
                .and_then(known_vendor)
                .or_else(|| known_vendor(&model))
                .or(raw);
            Some(GraphicsCard {
                vendor: vendor.map(str::to_owned),
                model,
                vram: display.spdisplays_vram.as_deref().and_then(vram),
            })
        })
        .collect())
}
