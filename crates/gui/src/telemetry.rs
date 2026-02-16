#![allow(dead_code)]

#[cfg(feature = "nvml")]
use nvml_wrapper::Nvml;

#[derive(Debug, Clone)]
pub struct GpuRow {
    pub index: u32,
    pub name: String,
    pub util: Option<u32>,
    pub mem_used_mb: Option<u32>,
    pub mem_total_mb: Option<u32>,
    pub temp_c: Option<u32>,
    pub power_w: Option<u32>,
    pub power_limit_w: Option<u32>,
}

#[cfg(feature = "nvml")]
pub fn read_gpus() -> anyhow::Result<Vec<GpuRow>> {
    let nvml = Nvml::init()?;
    let count = nvml.device_count()?;
    let mut rows = Vec::new();

    for i in 0..count {
        let dev = nvml.device_by_index(i)?;
        let name = dev.name().unwrap_or_else(|_| "Unknown GPU".to_string());

        let util = dev.utilization_rates().ok().map(|u| u.gpu);
        let mem = dev.memory_info().ok();
        let mem_used_mb = mem.as_ref().map(|m| (m.used / (1024 * 1024)) as u32);
        let mem_total_mb = mem.as_ref().map(|m| (m.total / (1024 * 1024)) as u32);

        let temp_c =
            dev.temperature(nvml_wrapper::enum_wrappers::device::TemperatureSensor::Gpu).ok();

        let power_mw = dev.power_usage().ok();
        let power_limit_mw = dev.enforced_power_limit().ok();
        let power_w = power_mw.map(|p| (p / 1000) as u32);
        let power_limit_w = power_limit_mw.map(|p| (p / 1000) as u32);

        rows.push(GpuRow {
            index: i,
            name,
            util,
            mem_used_mb,
            mem_total_mb,
            temp_c,
            power_w,
            power_limit_w,
        });
    }

    Ok(rows)
}

#[cfg(not(feature = "nvml"))]
pub fn read_gpus() -> anyhow::Result<Vec<GpuRow>> {
    Ok(vec![])
}

pub fn draw(_ui: &mut egui::Ui) {}
