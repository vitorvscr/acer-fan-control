use crate::{CPU_MIN_PERCENT, GPU_MIN_PERCENT, Status, hardware::Fans};
use anyhow::{Result, ensure};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Auto,
    Max(Instant),
    Min,
    Custom,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Max(_) => "max",
            Self::Min => "min",
            Self::Custom => "custom",
        }
    }
}

pub struct Control<T> {
    fans: T,
    pub mode: Mode,
    notice: &'static str,
    manual: [Option<u8>; 2],
}

fn safe_temperature([cpu, gpu, _, _]: [Option<u32>; 4]) -> bool {
    matches!(cpu, Some(1..=69)) && matches!(gpu, Some(1..=64))
}

fn speed(value: &str, minimum: u8, fan: &str) -> Result<Option<u8>> {
    if value == "auto" {
        return Ok(None);
    }
    let value: u8 = value.parse()?;
    ensure!(
        (minimum..=100).contains(&value),
        "O ajuste manual da {fan} aceita de {minimum}% a 100%."
    );
    Ok(Some(value))
}

impl<T: Fans> Control<T> {
    pub fn new(fans: T) -> Self {
        Self {
            fans,
            mode: Mode::Auto,
            notice: "",
            manual: [None; 2],
        }
    }

    pub fn automatic(&mut self) -> Result<()> {
        self.fans.auto()?;
        self.mode = Mode::Auto;
        self.manual = [None; 2];
        Ok(())
    }

    pub fn protect(&mut self, now: Instant) -> Result<()> {
        if matches!(self.mode, Mode::Max(deadline) if now >= deadline) {
            self.automatic()?;
            self.notice = "O tempo do modo Máximo terminou.";
        } else if matches!(self.mode, Mode::Min | Mode::Custom)
            && !safe_temperature(self.fans.sensors())
        {
            self.automatic()?;
            self.notice = "Automático restaurado pelo monitor de temperatura.";
        }
        Ok(())
    }

    pub fn command(&mut self, action: &str, now: Instant) -> Result<()> {
        match action {
            "auto" => self.automatic()?,
            "max" => {
                self.fans.maximum()?;
                self.mode = Mode::Max(now + Duration::from_secs(60));
                self.manual = [None; 2];
            }
            "min" => self.custom(Some(CPU_MIN_PERCENT), Some(GPU_MIN_PERCENT), Mode::Min)?,
            "coolboost-on" | "coolboost-off" => {
                let enabled = action == "coolboost-on";
                self.fans.set_coolboost(enabled)?;
                ensure!(
                    self.fans.coolboost() == Some(enabled),
                    "O firmware não confirmou o CoolBoost."
                );
            }
            _ => {
                let fields: Vec<_> = action.split_whitespace().collect();
                match fields.as_slice() {
                    ["custom", cpu, gpu] => self.custom(
                        speed(cpu, CPU_MIN_PERCENT, "CPU")?,
                        speed(gpu, GPU_MIN_PERCENT, "GPU")?,
                        Mode::Custom,
                    )?,
                    _ => anyhow::bail!("Comando desconhecido"),
                }
            }
        }
        self.notice = "";
        Ok(())
    }

    fn custom(&mut self, cpu: Option<u8>, gpu: Option<u8>, mode: Mode) -> Result<()> {
        if cpu.is_none() && gpu.is_none() {
            return self.automatic();
        }
        ensure!(
            safe_temperature(self.fans.sensors()),
            "Ajuste manual pausado. Aguarde CPU abaixo de 70 °C e GPU abaixo de 65 °C, com os sensores disponíveis."
        );
        self.mode = mode;
        if let Err(error) = self.fans.custom(self.manual, [cpu, gpu]) {
            self.automatic()?;
            return Err(error);
        }
        self.manual = [cpu, gpu];
        Ok(())
    }

    pub fn status(&self, now: Instant) -> Status {
        let [cpu_temp, gpu_temp, cpu_rpm, gpu_rpm] = self.fans.sensors();
        let remaining = match self.mode {
            Mode::Max(deadline) => deadline
                .saturating_duration_since(now)
                .as_millis()
                .div_ceil(1000) as u64,
            _ => 0,
        };
        Status {
            cpu_temp,
            gpu_temp,
            cpu_rpm,
            gpu_rpm,
            remaining,
            coolboost: self.fans.coolboost(),
            mode: self.mode.name().into(),
            manual: self.manual,
            notice: self.notice.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct MockFans {
        temperature: Cell<Option<u32>>,
        boost: Cell<bool>,
        writes: RefCell<Vec<&'static str>>,
        speeds: RefCell<Vec<[Option<u8>; 2]>>,
    }

    impl Fans for &MockFans {
        fn auto(&self) -> Result<()> {
            self.writes.borrow_mut().push("auto");
            Ok(())
        }
        fn maximum(&self) -> Result<()> {
            self.writes.borrow_mut().push("max");
            Ok(())
        }
        fn custom(&self, _previous: [Option<u8>; 2], requested: [Option<u8>; 2]) -> Result<()> {
            assert!(requested.iter().any(Option::is_some));
            self.speeds.borrow_mut().push(requested);
            self.writes.borrow_mut().push("custom");
            Ok(())
        }
        fn sensors(&self) -> [Option<u32>; 4] {
            [self.temperature.get(), Some(49), Some(2700), Some(3150)]
        }
        fn coolboost(&self) -> Option<bool> {
            Some(self.boost.get())
        }
        fn set_coolboost(&self, on: bool) -> Result<()> {
            self.boost.set(on);
            Ok(())
        }
    }

    #[test]
    fn maximum_expires_and_restores_automatic() {
        let fans = MockFans::default();
        let mut control = Control::new(&fans);
        let now = Instant::now();
        control.command("max", now).unwrap();
        control.protect(now + Duration::from_secs(59)).unwrap();
        assert_eq!(control.status(now + Duration::from_secs(59)).remaining, 1);
        control.protect(now + Duration::from_secs(60)).unwrap();
        assert_eq!(control.mode, Mode::Auto);
        assert_eq!(*fans.writes.borrow(), ["max", "auto"]);
    }

    #[test]
    fn manual_refuses_hot_or_missing_sensors_and_rolls_back() {
        let fans = MockFans::default();
        let mut control = Control::new(&fans);
        let now = Instant::now();
        assert!(control.command("min", now).is_err());
        fans.temperature.set(Some(54));
        assert!(control.command("custom auto 20", now).is_err());
        control.command("custom auto 71", now).unwrap();
        assert_eq!(control.status(now).manual, [None, Some(71)]);
        fans.temperature.set(Some(70));
        control.protect(now).unwrap();
        assert_eq!(control.mode, Mode::Auto);
        assert_eq!(*fans.writes.borrow(), ["custom", "auto"]);
        assert_eq!(control.status(now).manual, [None; 2]);
    }

    #[test]
    fn custom_speed_can_be_lowered_without_switching_the_other_fan() {
        let fans = MockFans::default();
        fans.temperature.set(Some(54));
        let mut control = Control::new(&fans);
        let now = Instant::now();
        control.command("custom auto 90", now).unwrap();
        control.command("custom auto 40", now).unwrap();
        control.command("custom auto 75", now).unwrap();
        assert_eq!(
            *fans.speeds.borrow(),
            [[None, Some(90)], [None, Some(40)], [None, Some(75)]]
        );
        assert_eq!(control.status(now).manual, [None, Some(75)]);
    }

    #[test]
    fn cpu_floor_is_enforced_for_minimum_and_custom_modes() {
        let fans = MockFans::default();
        fans.temperature.set(Some(54));
        let mut control = Control::new(&fans);
        let now = Instant::now();
        assert!(control.command("custom 64 35", now).is_err());
        assert!(control.command("custom 65 34", now).is_err());
        control.command("min", now).unwrap();
        assert_eq!(control.status(now).manual, [Some(65), Some(35)]);
        control.command("custom 65 35", now).unwrap();
    }

    #[test]
    fn coolboost_is_confirmed_independently_of_fan_mode() {
        let fans = MockFans::default();
        let mut control = Control::new(&fans);
        let now = Instant::now();
        control.command("coolboost-on", now).unwrap();
        assert_eq!(control.status(now).coolboost, Some(true));
        assert_eq!(control.mode, Mode::Auto);
    }
}
