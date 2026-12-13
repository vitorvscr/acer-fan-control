use acer_fan_control::{
    MANUAL_MARKER, Reply,
    control::{Control, Mode},
    hardware::{Fans, Firmware},
};
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Read, Write},
    mem,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::net::{UnixListener, UnixStream},
    },
    path::Path,
    time::{Duration, Instant},
};

fn is_root(stream: &UnixStream) -> bool {
    let mut creds = libc::ucred {
        pid: 0,
        uid: u32::MAX,
        gid: u32::MAX,
    };
    let mut size = mem::size_of_val(&creds) as libc::socklen_t;
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut creds as *mut libc::ucred).cast(),
            &mut size,
        )
    };
    result == 0 && creds.uid == 0
}

fn remove_marker() -> Result<()> {
    match fs::remove_file(MANUAL_MARKER) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => Ok(result?),
    }
}

fn wait(listener: &UnixListener, timeout: Duration) -> io::Result<bool> {
    let mut descriptor = libc::pollfd {
        fd: listener.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let result = unsafe {
        libc::poll(
            &mut descriptor,
            1,
            timeout
                .as_micros()
                .div_ceil(1000)
                .try_into()
                .unwrap_or(i32::MAX),
        )
    };
    if result == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result > 0)
    }
}

fn handle(stream: &UnixStream, control: &mut Control<Firmware>) -> Result<Reply> {
    let mut line = String::new();
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    BufReader::new(stream).take(64).read_line(&mut line)?;
    ensure!(line.ends_with('\n'), "Comando incompleto");
    let action = line.trim();
    let now = Instant::now();
    let status = if action == "sample" {
        Some(control.status(now))
    } else {
        ensure!(is_root(stream), "Operação exige autorização");
        if matches!(action, "max" | "min") || action.starts_with("custom ") {
            // Preserve recovery information even if the process dies inside a firmware call.
            fs::write(MANUAL_MARKER, b"manual\n")?;
        }
        let result = control.command(action, now);
        if control.mode == Mode::Auto && Path::new(MANUAL_MARKER).exists() {
            if result.is_err() {
                control.automatic()?;
            }
            remove_marker()?;
        }
        result?;
        None
    };
    Ok(Reply {
        status,
        error: None,
    })
}

fn service() -> Result<()> {
    ensure!(
        env::var("LISTEN_PID").ok().as_deref() == Some(&std::process::id().to_string())
            && env::var("LISTEN_FDS").ok().as_deref() == Some("1"),
        "Inicie este serviço pelo socket systemd"
    );
    let listener = unsafe { UnixListener::from_raw_fd(3) };
    let mut control = Control::new(Firmware::open()?);
    if Path::new(MANUAL_MARKER).exists() {
        control.automatic()?;
        remove_marker()?;
    }

    let mut idle = Instant::now() + Duration::from_secs(3);
    let mut guard = Instant::now();
    loop {
        let now = Instant::now();
        let wake_at = match control.mode {
            Mode::Auto => idle,
            Mode::Max(deadline) => deadline,
            Mode::Min | Mode::Custom => guard,
        };
        if now >= wake_at {
            if control.mode == Mode::Auto {
                return Ok(());
            }
            control.protect(now)?;
            guard = now + Duration::from_secs(1);
            if control.mode == Mode::Auto {
                remove_marker()?;
                idle = now + Duration::from_secs(3);
            }
            continue;
        }
        match wait(&listener, wake_at.saturating_duration_since(now)) {
            Ok(false) => continue,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
            Ok(true) => {}
        }
        if let Ok((mut stream, _)) = listener.accept() {
            let reply = handle(&stream, &mut control).unwrap_or_else(|error| Reply {
                status: None,
                error: Some(error.to_string()),
            });
            let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
            let _ = serde_json::to_writer(&mut stream, &reply);
            let _ = stream.write_all(b"\n");
            idle = Instant::now() + Duration::from_secs(3);
        }
    }
}

fn main() -> Result<()> {
    match env::args().nth(1).as_deref() {
        Some("recover") => {
            if Path::new(MANUAL_MARKER).exists() {
                Firmware::open()?.auto().context("Restaurar automático")?;
                remove_marker()?;
            }
            Ok(())
        }
        Some("secure-boot-state") => {
            println!("{}", acer_fan_control::secureboot::state());
            Ok(())
        }
        Some(_) => anyhow::bail!("Operação inválida"),
        None => service(),
    }
}
