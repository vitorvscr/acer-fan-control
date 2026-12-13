use anyhow::{Result, ensure};
use std::env;

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let action = args.next().unwrap_or_default();
    ensure!(
        unsafe { libc::geteuid() } == 0
            && args.next().is_none()
            && (matches!(
                action.as_str(),
                "auto" | "min" | "max" | "coolboost-on" | "coolboost-off"
            ) || action.starts_with("custom ") && action.len() <= 24),
        "Operação inválida"
    );
    acer_fan_control::request(&action)?;
    Ok(())
}
