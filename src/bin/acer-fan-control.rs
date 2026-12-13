use acer_fan_control::{
    Status, request, secureboot,
    stats::{Cpu, Gpu, GpuSample, cpu_frequency},
};
use gtk::{glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    f64::consts::TAU,
    process::Command,
    rc::Rc,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

const APP_ID: &str = "io.github.vitorvscr.AcerFanControl";

fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::builder().label(text).xalign(0.0).build();
    if !class.is_empty() {
        label.add_css_class(class);
    }
    label
}

struct Card {
    widget: gtk::Box,
    fan: gtk::DrawingArea,
    chart: gtk::DrawingArea,
    labels: [gtk::Label; 4],
    range: gtk::Label,
    rpm: Rc<Cell<u32>>,
    phase: Rc<Cell<f64>>,
    history: Rc<RefCell<VecDeque<(Option<u32>, Option<u32>)>>>,
}

fn display(value: Option<u32>, unit: &str) -> String {
    value
        .map(|value| format!("{value} {unit}"))
        .unwrap_or_else(|| "—".into())
}

fn temperature(value: Option<u32>, fahrenheit: bool) -> String {
    if fahrenheit {
        display(value.map(|degrees| (degrees * 9 + 2) / 5 + 32), "°F")
    } else {
        display(value, "°C")
    }
}

impl Card {
    fn new(title: &str, color: (f64, f64, f64)) -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 9);
        widget.add_css_class("sensor");
        widget.set_hexpand(true);
        widget.append(&label(title, "title-3"));
        let fan = gtk::DrawingArea::builder().content_height(144).build();
        let rpm = Rc::new(Cell::new(0));
        let phase = Rc::new(Cell::new(0.0));
        fan.set_draw_func({
            let (rpm, phase) = (rpm.clone(), phase.clone());
            move |_, ctx, width, height| {
                ctx.translate(f64::from(width) / 2.0, f64::from(height) / 2.0);
                let scale = f64::from(width.min(height)) / 144.0;
                ctx.scale(scale, scale);
                let (r, g, b) = color;
                ctx.set_source_rgba(r, g, b, 0.24);
                ctx.set_line_width(1.5);
                for radius in [56.0, 62.0] {
                    ctx.arc(0.0, 0.0, radius, 0.0, TAU);
                    let _ = ctx.stroke();
                }
                ctx.rotate(phase.get());
                ctx.set_source_rgba(r, g, b, if rpm.get() > 0 { 0.8 } else { 0.38 });
                for _ in 0..7 {
                    ctx.move_to(0.0, -10.0);
                    ctx.curve_to(1.0, -31.0, 13.0, -47.0, 33.0, -45.0);
                    ctx.curve_to(32.0, -28.0, 19.0, -11.0, 8.0, -3.0);
                    ctx.close_path();
                    let _ = ctx.fill();
                    ctx.rotate(TAU / 7.0);
                }
                ctx.arc(0.0, 0.0, 8.0, 0.0, TAU);
                let _ = ctx.fill();
            }
        });
        widget.append(&fan);
        let labels = ["Temperatura", "Uso", "Frequência", "Ventoinha"].map(|name| {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let caption = label(name, "dim-label");
            caption.set_hexpand(true);
            let value = label("—", "value");
            row.append(&caption);
            row.append(&value);
            widget.append(&row);
            value
        });
        let history = Rc::new(RefCell::new(VecDeque::with_capacity(120)));
        let chart = gtk::DrawingArea::builder().content_height(66).build();
        chart.set_draw_func({
            let history = history.clone();
            move |_, context, width, height| {
                let history = history.borrow();
                let width = f64::from(width);
                let height = f64::from(height);
                context.set_line_width(1.0);
                context.set_source_rgba(0.5, 0.55, 0.6, 0.23);
                for step in 0..5 {
                    let y = 1.0 + f64::from(step) * (height - 2.0) / 4.0;
                    context.move_to(0.0, y);
                    context.line_to(width, y);
                }
                let _ = context.stroke();
                context.set_line_width(1.7);
                for (temperature, tint) in [(true, color), (false, (0.62, 0.46, 0.87))] {
                    context.set_source_rgb(tint.0, tint.1, tint.2);
                    let mut previous = false;
                    for (index, &(degrees, usage)) in history.iter().enumerate() {
                        let value: Option<u32> = if temperature { degrees } else { usage };
                        if let Some(value) = value {
                            let x = (120 - history.len() + index) as f64 * width / 119.0;
                            let y = height * (1.0 - f64::from(value.min(110)) / 110.0);
                            if previous {
                                context.line_to(x, y);
                            } else {
                                context.move_to(x, y);
                            }
                            previous = true;
                        } else {
                            previous = false;
                        }
                    }
                    let _ = context.stroke();
                }
            }
        });
        widget.append(&chart);
        let range = label("Sem histórico de temperatura", "dim-label");
        widget.append(&range);
        Self {
            widget,
            fan,
            chart,
            labels,
            range,
            rpm,
            phase,
            history,
        }
    }

    fn update(
        &self,
        degrees: Option<u32>,
        usage: Option<u32>,
        mhz: Option<u32>,
        rpm: Option<u32>,
        fahrenheit: bool,
    ) {
        for (widget, value) in self.labels.iter().zip([
            temperature(degrees, fahrenheit),
            display(usage, "%"),
            display(mhz, "MHz"),
            display(rpm, "RPM"),
        ]) {
            widget.set_label(&value);
        }
        let rpm = rpm.unwrap_or(0);
        if self.rpm.replace(rpm) != rpm {
            self.fan.queue_draw();
        }
        let mut history = self.history.borrow_mut();
        if history.len() == 120 {
            history.pop_front();
        }
        history.push_back((degrees, usage));
        let min = history.iter().filter_map(|entry| entry.0).min();
        let max = history.iter().filter_map(|entry| entry.0).max();
        if min.is_some() {
            self.range.set_label(&format!(
                "Mín. {} · Máx. {}",
                temperature(min, fahrenheit),
                temperature(max, fahrenheit)
            ));
        }
        self.chart.queue_draw();
    }

    fn animate(&self) {
        if self.rpm.get() == 0 {
            return;
        }
        self.phase
            .set((self.phase.get() + (f64::from(self.rpm.get()) / 475.0).min(14.0) / 6.0) % TAU);
        self.fan.queue_draw();
    }
}

#[derive(Default)]
struct Sample {
    status: Option<Status>,
    cpu_load: Option<u32>,
    cpu_mhz: Option<u32>,
    gpu: GpuSample,
    error: Option<String>,
}

enum Job {
    Sample,
    Control(String),
    Setup(bool),
    Profile(String),
}
enum Update {
    Sample(Sample),
    Control(Option<String>),
    Setup(String, bool),
    Profile(String, bool),
}

fn background(jobs: Receiver<Job>, updates: async_channel::Sender<Update>) {
    let mut cpu = Cpu::default();
    let mut gpu = Gpu::default();
    let mut gpu_sample = GpuSample::default();
    let mut next_gpu_sample = Instant::now();
    while let Ok(job) = jobs.recv() {
        let event = match job {
            Job::Sample => {
                if Instant::now() >= next_gpu_sample {
                    gpu_sample = gpu.sample();
                    next_gpu_sample = Instant::now() + Duration::from_secs(10);
                }
                let result = request("sample");
                let error = result.as_ref().err().map(ToString::to_string);
                Update::Sample(Sample {
                    status: result.ok().flatten(),
                    cpu_load: cpu.sample(),
                    cpu_mhz: cpu_frequency(),
                    gpu: gpu_sample,
                    error,
                })
            }
            Job::Control(action) => {
                let result = Command::new("/usr/bin/pkexec")
                    .args(["/usr/libexec/acer-fan-control/authorize", &action])
                    .output();
                let error = match result {
                    Ok(result) if result.status.success() => None,
                    Ok(result) => Some(String::from_utf8_lossy(&result.stderr).trim().to_string()),
                    Err(error) => Some(error.to_string()),
                };
                Update::Control(error)
            }
            Job::Setup(initial) => Update::Setup(secureboot::state().into(), initial),
            Job::Profile(profile) => {
                let success = Command::new("/usr/bin/powerprofilesctl")
                    .args(["set", &profile])
                    .output()
                    .is_ok_and(|result| result.status.success());
                Update::Profile(profile, success)
            }
        };
        if updates.send_blocking(event).is_err() {
            break;
        }
    }
}

fn setup_dialog(window: &gtk::ApplicationWindow, state: &str, initial: bool, ready: bool) {
    let needs_key = matches!(state, "missing" | "unenrolled" | "pending");
    if initial && !needs_key {
        return;
    }
    let detail = match state {
        "disabled" => "O Secure Boot está desativado.",
        "enrolled" => "A chave MOK do Ubuntu já está cadastrada.",
        "missing" => "O Secure Boot está ativo e falta a chave local do Ubuntu.",
        "unenrolled" => "A chave local precisa ser cadastrada no Secure Boot.",
        "pending" => "A chave está agendada. Reinicie e conclua o cadastro na tela Enroll MOK.",
        _ => "Não consegui verificar o estado do Secure Boot.",
    };
    let action = if needs_key {
        "Configurar Secure Boot"
    } else {
        "Diagnosticar módulo"
    };
    let buttons: &[&str] = if ready && !needs_key {
        &["Fechar"]
    } else {
        &["Fechar", action]
    };
    let dialog = gtk::AlertDialog::builder()
        .message("Secure Boot")
        .detail(detail)
        .buttons(
            buttons
                .iter()
                .map(|button| (*button).into())
                .collect::<Vec<String>>(),
        )
        .cancel_button(0)
        .default_button(0)
        .build();
    dialog.choose(Some(window), gtk::gio::Cancellable::NONE, |result| {
        if matches!(result, Ok(1)) {
            let _ = Command::new("/usr/bin/x-terminal-emulator")
                .args(["-e", "/usr/bin/acer-fan-setup", "--terminal"])
                .spawn();
        }
    });
}

fn profile_output(argument: &str) -> String {
    Command::new("/usr/bin/powerprofilesctl")
        .arg(argument)
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default()
}

fn activate(app: &gtk::Application) {
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Ventoinhas Acer Nitro")
        .default_width(790)
        .default_height(770)
        .build();
    let provider = gtk::CssProvider::new();
    provider.load_from_data(".dashboard { padding: 24px; } .sensor { padding: 17px; border: 1px solid alpha(currentColor, .16); border-radius: 14px; } .value { font-weight: bold; font-size: 1.2em; } .hero { font-size: 1.9em; font-weight: bold; }");
    gtk::style_context_add_provider_for_display(
        &gtk::prelude::WidgetExt::display(&window),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let scroll = gtk::ScrolledWindow::new();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    content.add_css_class("dashboard");
    scroll.set_child(Some(&content));
    window.set_child(Some(&scroll));
    content.append(&label("Monitor térmico", "hero"));
    content.append(&label("Acer Nitro AN515-44", "dim-label"));

    let cards = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    cards.set_homogeneous(true);
    let cpu = Rc::new(Card::new("CPU", (0.24, 0.53, 0.94)));
    let gpu = Rc::new(Card::new("GPU dedicada", (0.12, 0.66, 0.47)));
    cards.append(&cpu.widget);
    gpu.widget.set_tooltip_text(Some(
        "Uso e frequência da GPU são atualizados a cada 10 segundos.",
    ));
    cards.append(&gpu.widget);
    content.append(&cards);
    content.append(&label(
        "Últimas 120 leituras · Temperatura na cor do componente · Uso em roxo",
        "dim-label",
    ));

    let (job, jobs) = mpsc::channel();
    let (updates, update) = async_channel::unbounded();
    std::thread::spawn(move || background(jobs, updates));
    let busy = Rc::new(Cell::new(false));
    let action = {
        let (job, busy) = (job.clone(), busy.clone());
        move |name: String| {
            if !busy.replace(true) {
                let _ = job.send(Job::Control(name));
            }
        }
    };
    content.append(&label("Modo das ventoinhas", "title-3"));
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_homogeneous(true);
    let modes =
        [("Automático", "auto"), ("Mínimo", "min"), ("Máximo", "max")].map(|(title, name)| {
            let button = gtk::Button::with_label(title);
            button.set_sensitive(false);
            let action = action.clone();
            button.connect_clicked(move |_| action(name.into()));
            row.append(&button);
            (button, name)
        });
    content.append(&row);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    row.set_homogeneous(true);
    let custom = ["CPU automático", "GPU automático"].map(|text| {
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 3);
        let automatic = gtk::CheckButton::with_label(text);
        automatic.set_active(true);
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 35.0, 100.0, 5.0);
        scale.set_draw_value(true);
        scale.set_value(55.0);
        scale.set_sensitive(false);
        automatic.connect_toggled({
            let scale = scale.clone();
            move |button| scale.set_sensitive(!button.is_active())
        });
        box_.append(&automatic);
        box_.append(&scale);
        row.append(&box_);
        (automatic, scale)
    });
    content.append(&row);
    let apply = gtk::Button::with_label("Aplicar controle personalizado");
    apply.set_sensitive(false);
    apply.connect_clicked({
        let action = action.clone();
        move |_| {
            let value = |index: usize| {
                let (check, scale) = &custom[index];
                if check.is_active() {
                    "auto".into()
                } else {
                    format!("{:.0}", scale.value())
                }
            };
            action(format!("custom {} {}", value(0), value(1)));
        }
    });
    content.append(&apply);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let available = profile_output("list");
    let current = profile_output("get");
    let profiles = [
        ("Silencioso", "power-saver"),
        ("Equilibrado", "balanced"),
        ("Desempenho", "performance"),
    ]
    .map(|(title, profile)| {
        let button = gtk::Button::with_label(title);
        button.set_sensitive(available.lines().any(|line| {
            line.trim_start_matches([' ', '*'])
                .starts_with(&format!("{profile}:"))
        }));
        if current.trim() == profile {
            button.add_css_class("suggested-action");
        }
        let job = job.clone();
        button.connect_clicked(move |_| {
            let _ = job.send(Job::Profile(profile.into()));
        });
        row.append(&button);
        (button, profile)
    });
    if !available.is_empty() {
        content.append(&label("Perfil de energia", "title-4"));
        content.append(&row);
    }

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let boost = gtk::Button::with_label("CoolBoost indisponível");
    boost.set_sensitive(false);
    let boost_status = Rc::new(Cell::new(None));
    boost.connect_clicked({
        let boost_status = boost_status.clone();
        move |_| {
            if let Some(on) = boost_status.get() {
                action(if on { "coolboost-off" } else { "coolboost-on" }.into());
            }
        }
    });
    row.append(&boost);
    let setup = gtk::Button::with_label("Configurações");
    setup.connect_clicked({
        let job = job.clone();
        move |_| {
            let _ = job.send(Job::Setup(false));
        }
    });
    row.append(&setup);
    let units = gtk::CheckButton::with_label("Exibir °F");
    row.append(&units);
    let animation = gtk::CheckButton::with_label("Animar ventoinhas");
    animation.set_active(true);
    row.append(&animation);
    for (title, path, args) in [
        ("Áudio", "/usr/bin/gnome-control-center", &["sound"][..]),
        ("NVIDIA", "/usr/bin/nvidia-settings", &[][..]),
    ] {
        if std::path::Path::new(path).exists() {
            let button = gtk::Button::with_label(title);
            button.connect_clicked(move |_| {
                let _ = Command::new(path).args(args).spawn();
            });
            row.append(&button);
        }
    }
    content.append(&row);
    let status_label = label("Consultando ventoinhas…", "dim-label");
    status_label.set_wrap(true);
    content.append(&status_label);

    let timers = Rc::new(RefCell::new(Vec::<glib::SourceId>::new()));
    let awaiting_sample = Rc::new(Cell::new(false));
    let refresh = {
        let job = job.clone();
        let awaiting = awaiting_sample.clone();
        move || {
            if !awaiting.replace(true) && job.send(Job::Sample).is_err() {
                awaiting.set(false);
            }
        }
    };
    let stop = {
        let timers = timers.clone();
        move || {
            for timer in timers.borrow_mut().drain(..) {
                timer.remove();
            }
        }
    };
    let start = {
        let timers = timers.clone();
        let cards = (cpu.clone(), gpu.clone());
        let animation = animation.clone();
        let refresh = refresh.clone();
        move || {
            if !timers.borrow().is_empty() {
                return;
            }
            refresh();
            let poll = refresh.clone();
            let (cpu, gpu) = cards.clone();
            let animation = animation.clone();
            timers.borrow_mut().extend([
                glib::timeout_add_seconds_local(2, move || {
                    poll();
                    glib::ControlFlow::Continue
                }),
                glib::timeout_add_local(Duration::from_millis(167), move || {
                    if animation.is_active() {
                        cpu.animate();
                        gpu.animate();
                    }
                    glib::ControlFlow::Continue
                }),
            ]);
        }
    };
    window.connect_map({
        let (start, stop) = (start.clone(), stop.clone());
        move |widget| {
            start();
            if let Some(surface) = widget.surface().and_downcast::<gtk::gdk::Toplevel>() {
                let (start, stop) = (start.clone(), stop.clone());
                surface.connect_notify_local(Some("state"), move |surface, _| {
                    if surface.state().contains(gtk::gdk::ToplevelState::MINIMIZED) {
                        stop();
                    } else if surface.is_mapped() {
                        start();
                    }
                });
            }
        }
    });
    window.connect_unmap({
        let stop = stop.clone();
        move |_| stop()
    });
    let weak = window.downgrade();
    let updates_handle = glib::MainContext::default().spawn_local(async move {
        let mut ready = false;
        let mut notice = None;
        while let Ok(event) = update.recv().await {
            let Some(window) = weak.upgrade() else {
                break;
            };
            match event {
                Update::Sample(sample) => {
                    awaiting_sample.set(false);
                    ready = sample.status.is_some();
                    let status = sample.status.unwrap_or_default();
                    let fahrenheit = units.is_active();
                    cpu.update(
                        status.cpu_temp,
                        sample.cpu_load,
                        sample.cpu_mhz,
                        status.cpu_rpm,
                        fahrenheit,
                    );
                    gpu.update(
                        status
                            .gpu_temp
                            .filter(|value| *value > 0)
                            .or(sample.gpu.temperature),
                        sample.gpu.load,
                        sample.gpu.mhz,
                        status.gpu_rpm,
                        fahrenheit,
                    );
                    for (button, mode) in &modes {
                        button.set_sensitive(ready && !busy.get());
                        if status.mode == *mode {
                            button.add_css_class("suggested-action");
                        } else {
                            button.remove_css_class("suggested-action");
                        }
                    }
                    boost_status.set(status.coolboost);
                    boost.set_sensitive(ready && !busy.get() && status.coolboost.is_some());
                    boost.set_label(match status.coolboost {
                        Some(true) => "CoolBoost ligado",
                        Some(false) => "CoolBoost desligado",
                        None => "CoolBoost indisponível",
                    });
                    apply.set_sensitive(ready && !busy.get());
                    let message = if let Some(error) = &notice {
                        format!("{error}")
                    } else if !ready {
                        sample.error.unwrap_or_else(|| "Módulo indisponível".into())
                    } else if status.mode == "max" {
                        format!("Retorno ao automático em {} s.", status.remaining)
                    } else if status.mode == "min" {
                        "Ventoinhas a 35% com proteção térmica.".into()
                    } else if status.mode == "custom" {
                        "Velocidades personalizadas com proteção térmica.".into()
                    } else if !status.notice.is_empty() {
                        status.notice
                    } else if sample.gpu.idle {
                        "GPU em repouso.".into()
                    } else {
                        "O firmware ajusta a rotação automaticamente.".into()
                    };
                    status_label.set_label(&message);
                }
                Update::Control(error) => {
                    busy.set(false);
                    notice = error;
                    if window.is_mapped() {
                        refresh();
                    }
                }
                Update::Setup(state, initial) => setup_dialog(&window, &state, initial, ready),
                Update::Profile(name, success) => {
                    if success {
                        for (button, profile) in &profiles {
                            if name == *profile {
                                button.add_css_class("suggested-action");
                            } else {
                                button.remove_css_class("suggested-action");
                            }
                        }
                    } else {
                        notice = Some("O Ubuntu não conseguiu aplicar o perfil de energia.".into());
                    }
                }
            }
        }
    });
    window.connect_close_request(move |_| {
        stop();
        updates_handle.abort();
        glib::Propagation::Proceed
    });
    let _ = job.send(Job::Setup(true));
    window.present();
}

fn main() -> glib::ExitCode {
    // Select Cairo before GTK starts any threads. This dashboard needs no GPU shaders.
    if std::env::var_os("GSK_RENDERER").is_none() {
        unsafe { std::env::set_var("GSK_RENDERER", "cairo") };
    }
    let app = gtk::Application::builder().application_id(APP_ID).build();
    app.connect_activate(activate);
    app.run()
}
