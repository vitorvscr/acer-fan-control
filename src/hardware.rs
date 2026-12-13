// Acer WMI encodings adapted from NitroSense Linux by Tatsuya (napejoon), MIT.
use anyhow::{Context, Result, ensure};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

const ACPI: &str = "/proc/acpi/call";
const GAMING: &str = "7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56";
const APGE: &str = "61EF69EA-865C-4BC3-A502-A0DEBA0CB531";

pub fn supported_model() -> bool {
    fs::read_to_string("/sys/class/dmi/id/product_name")
        .is_ok_and(|model| model.trim() == crate::MODEL)
}

fn method_path(guid: &str) -> Result<String> {
    let class = Path::new("/sys/bus/wmi/devices");
    let canonical = class.join(guid);
    let path: PathBuf = if canonical.exists() {
        canonical
    } else {
        fs::read_dir(class)?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with(guid))
            })
            .context("Interface WMI ausente")?
    };
    let object = fs::read_to_string(path.join("object_id"))?;
    let object = object.trim();
    ensure!(
        object.len() == 2
            && object
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit()),
        "Identificador WMI inválido"
    );
    for parent in path.canonicalize()?.ancestors() {
        if let Ok(firmware) = fs::read_to_string(parent.join("firmware_node/path")) {
            let firmware = firmware.trim();
            ensure!(
                !firmware.is_empty()
                    && firmware.bytes().all(|byte| byte.is_ascii_uppercase()
                        || byte.is_ascii_digit()
                        || b"\\_.".contains(&byte)),
                "Caminho ACPI inválido"
            );
            return Ok(format!("{firmware}.WM{object}"));
        }
    }
    anyhow::bail!("Método ACPI ausente");
}

fn decode(raw: &str) -> Result<u64> {
    let raw = raw.trim_matches(|char: char| char.is_whitespace() || char == '\0');
    if let Some(hex) = raw.strip_prefix("0x") {
        return Ok(u64::from_str_radix(hex, 16)?);
    }
    if let Some(buffer) = raw
        .strip_prefix('{')
        .and_then(|value| value.strip_suffix('}'))
    {
        let mut bytes = [0; 8];
        for (index, byte) in buffer.split(',').take(8).enumerate() {
            bytes[index] = u8::from_str_radix(byte.trim().trim_start_matches("0x"), 16)?;
        }
        return Ok(u64::from_le_bytes(bytes));
    }
    anyhow::bail!("Resposta ACPI: {raw}")
}

pub trait Fans {
    fn auto(&self) -> Result<()>;
    fn maximum(&self) -> Result<()>;
    fn custom(&self, previous: [Option<u8>; 2], requested: [Option<u8>; 2]) -> Result<()>;
    fn sensors(&self) -> [Option<u32>; 4];
    fn coolboost(&self) -> Option<bool>;
    fn set_coolboost(&self, on: bool) -> Result<()>;
}

pub struct Firmware {
    gaming: String,
    apge: Option<String>,
}

impl Firmware {
    pub fn open() -> Result<Self> {
        ensure!(
            supported_model(),
            "Este aplicativo suporta o Acer Nitro AN515-44"
        );
        if !Path::new(ACPI).exists() {
            ensure!(
                Command::new("/usr/sbin/modprobe")
                    .arg("acpi_call")
                    .status()?
                    .success(),
                "Módulo indisponível. Confira o Secure Boot em Configurações."
            );
        }
        Ok(Self {
            gaming: method_path(GAMING)?,
            apge: method_path(APGE).ok(),
        })
    }

    fn call(path: &str, method: u8, length: usize, input: u64) -> Result<u64> {
        use std::fmt::Write;
        let mut command = format!("{path} 0x0 {method:#x} b");
        for byte in input.to_le_bytes().iter().take(length) {
            write!(command, "{byte:02x}")?;
        }
        fs::write(ACPI, command)?;
        // The procfs driver returns EOF if the first buffer cannot hold the full reply.
        let mut raw = [0; 4096];
        let length = fs::File::open(ACPI)?.read(&mut raw)?;
        let value = decode(std::str::from_utf8(&raw[..length])?)?;
        ensure!(
            value & 0xff == 0,
            "Firmware rejeitou o método {method} ({:#x})",
            value & 0xff
        );
        Ok(value)
    }

    fn behavior(&self, word: u64) -> Result<()> {
        Self::call(&self.gaming, 14, 8, word).map(drop)
    }

    fn sensor(&self, index: u8, limit: u32) -> Option<u32> {
        let value = Self::call(&self.gaming, 5, 4, 1 | (u64::from(index) << 8)).ok()?;
        let reading = ((value >> 8) & 0xffff) as u32;
        (reading < limit).then_some(reading)
    }
}

impl Fans for Firmware {
    fn auto(&self) -> Result<()> {
        self.behavior(0x410009)
    }
    fn maximum(&self) -> Result<()> {
        self.behavior(0x820009)
    }
    fn custom(&self, previous: [Option<u8>; 2], requested: [Option<u8>; 2]) -> Result<()> {
        let mode_changed =
            previous.map(|speed| speed.is_some()) != requested.map(|speed| speed.is_some());
        if mode_changed {
            let [cpu, gpu] = requested.map(|speed| if speed.is_some() { 3 } else { 1 });
            self.behavior(9 | cpu << 16 | gpu << 22)?;
        }
        for ((fan, before), after) in [1, 4].into_iter().zip(previous).zip(requested) {
            if let Some(speed) = after.filter(|_| mode_changed || before != after) {
                Self::call(&self.gaming, 16, 8, fan | (u64::from(speed) << 8))?;
            }
        }
        Ok(())
    }
    fn sensors(&self) -> [Option<u32>; 4] {
        [
            self.sensor(1, 125),
            self.sensor(10, 125),
            self.sensor(2, 12000),
            self.sensor(6, 12000),
        ]
    }
    fn coolboost(&self) -> Option<bool> {
        let word = Self::call(self.apge.as_deref()?, 2, 4, 0x207).ok()?;
        Some((word >> 8) & 0xff == 1)
    }
    fn set_coolboost(&self, on: bool) -> Result<()> {
        let path = self.apge.as_deref().context("CoolBoost indisponível")?;
        Self::call(path, 1, 8, 7 | (u64::from(on) << 16)).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn acpi_reads_little_endian_bytes() {
        assert_eq!(decode("{0x00, 0x36, 0x12}\n").unwrap(), 0x123600);
        assert_eq!(decode("0x123600\0").unwrap(), 0x123600);
        assert!(decode("Error: AE_NOT_FOUND").is_err());
    }
}
