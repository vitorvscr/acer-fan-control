// Read CPU accounting and query NVIDIA only while the discrete GPU is awake.
use libloading::Library;
use std::{ffi::c_void, fs, path::PathBuf};

#[derive(Default)]
pub struct Cpu {
    previous: Option<(u64, u64)>,
}

impl Cpu {
    pub fn sample(&mut self) -> Option<u32> {
        let data = fs::read_to_string("/proc/stat").ok()?;
        let fields: Vec<u64> = data
            .lines()
            .next()?
            .split_whitespace()
            .skip(1)
            .take(8)
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        let idle = *fields.get(3)? + fields.get(4).copied().unwrap_or(0);
        let total = fields.iter().sum::<u64>();
        let (previous, previous_idle) = self.previous.replace((total, idle))?;
        let elapsed = total.checked_sub(previous)?;
        (elapsed > 0).then(|| {
            ((elapsed.saturating_sub(idle.saturating_sub(previous_idle))) * 100 / elapsed) as u32
        })
    }
}

pub fn cpu_frequency() -> Option<u32> {
    fs::read_dir("/sys/devices/system/cpu/cpufreq")
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            if !entry.file_name().to_string_lossy().starts_with("policy") {
                return None;
            }
            fs::read_to_string(entry.path().join("scaling_cur_freq"))
                .ok()?
                .trim()
                .parse::<u32>()
                .ok()
                .map(|frequency| frequency / 1000)
        })
        .max()
}

#[derive(Clone, Copy, Default)]
pub struct GpuSample {
    pub idle: bool,
    pub load: Option<u32>,
    pub temperature: Option<u32>,
    pub mhz: Option<u32>,
}

#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: u32,
    memory: u32,
}

pub struct Gpu {
    pci: Option<PathBuf>,
    library: Option<Library>,
    tried_library: bool,
}

impl Default for Gpu {
    fn default() -> Self {
        let pci = fs::read_dir("/sys/bus/pci/devices")
            .ok()
            .and_then(|devices| {
                devices
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .find(|candidate| {
                        fs::read_to_string(candidate.join("vendor"))
                            .is_ok_and(|vendor| vendor.trim() == "0x10de")
                            && fs::read_to_string(candidate.join("class"))
                                .is_ok_and(|class| class.starts_with("0x03"))
                    })
            });
        Self {
            pci,
            library: None,
            tried_library: false,
        }
    }
}

impl Gpu {
    pub fn sample(&mut self) -> GpuSample {
        let Some(pci) = &self.pci else {
            return GpuSample::default();
        };
        if !fs::read_to_string(pci.join("power/runtime_status"))
            .is_ok_and(|status| status.trim() == "active")
        {
            return GpuSample {
                idle: true,
                ..Default::default()
            };
        }
        if !self.tried_library {
            self.library = unsafe { Library::new("libnvidia-ml.so.1") }.ok();
            self.tried_library = true;
        }
        self.query().unwrap_or_default()
    }

    fn query(&self) -> Option<GpuSample> {
        let library = self.library.as_ref()?;
        type Device = *mut c_void;
        type Plain = unsafe extern "C" fn() -> i32;
        type Get = unsafe extern "C" fn(u32, *mut Device) -> i32;
        type Metric = unsafe extern "C" fn(Device, u32, *mut u32) -> i32;
        type Load = unsafe extern "C" fn(Device, *mut Utilization) -> i32;
        unsafe {
            let init = library.get::<Plain>(b"nvmlInit_v2").ok()?;
            let shutdown = library.get::<Plain>(b"nvmlShutdown").ok()?;
            let get = library.get::<Get>(b"nvmlDeviceGetHandleByIndex_v2").ok()?;
            if init() != 0 {
                return None;
            }
            let mut device = std::ptr::null_mut();
            let mut result = GpuSample::default();
            if get(0, &mut device) == 0 {
                let metric = |name, id| {
                    let function = library.get::<Metric>(name).ok()?;
                    let mut value = 0;
                    (function(device, id, &mut value) == 0).then_some(value)
                };
                if let Ok(load) = library.get::<Load>(b"nvmlDeviceGetUtilizationRates") {
                    let mut value = Utilization::default();
                    if load(device, &mut value) == 0 {
                        result.load = Some(value.gpu);
                    }
                }
                result.temperature = metric(b"nvmlDeviceGetTemperature", 0);
                result.mhz = metric(b"nvmlDeviceGetClockInfo", 0);
            }
            shutdown();
            Some(result)
        }
    }
}
