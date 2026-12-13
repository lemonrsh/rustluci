use eframe::egui::{self, Color32, RichText};
use serde::Deserialize;
use std::{collections::VecDeque, sync::mpsc, thread, time::Duration};

const TOP: i8 = if cfg!(target_os = "android") { 44 } else { 16 };
const BG: Color32 = Color32::from_rgb(16, 24, 39);
const CARD: Color32 = Color32::from_rgb(28, 39, 60);
const DOWN: Color32 = Color32::from_rgb(92, 200, 255);
const UP: Color32 = Color32::from_rgb(255, 184, 108);
const OK: Color32 = Color32::from_rgb(110, 220, 150);
const BAD: Color32 = Color32::from_rgb(255, 110, 120);
const DIM: Color32 = Color32::from_rgb(145, 160, 185);

#[derive(Deserialize)]
struct Device { name: String, ip: String, mac: String, wifi: bool }

#[derive(Deserialize)]
struct Status { up: f64, rx: u64, tx: u64, online: bool, devices: Vec<Device> }

type Reply = Result<Status, String>;

fn poll(url: String, out: mpsc::Sender<Reply>, ctx: egui::Context) {
    thread::spawn(move || {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(8)).build();
        loop {
            let reply = agent.get(&url).call()
                .map_err(|e| match e {
                    ureq::Error::Status(403, _) => "Wrong token".to_string(),
                    ureq::Error::Status(c, _) => format!("Router answered {c}. Is the script installed?"),
                    _ => "Can't reach the router. Check the address.".to_string(),
                })
                .and_then(|r| r.into_string().map_err(|e| e.to_string()))
                .and_then(|s| serde_json::from_str(&s).map_err(|_| "Unreadable reply from router".into()));
            if out.send(reply).is_err() { break; }
            ctx.request_repaint();
            thread::sleep(Duration::from_secs(2));
        }
    });
}

#[derive(Default)]
struct App {
    host: String,
    file: std::path::PathBuf,
    typing_token: bool,
    token: String,
    rx: Option<mpsc::Receiver<Reply>>,
    status: Option<Status>,
    error: String,
    speed: (f64, f64),
    history: VecDeque<(f64, f64)>,
}

impl App {
    fn connect(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let url = format!("http://{}/cgi-bin/routerview?token={}", self.host.trim(), self.token.trim());
        poll(url, tx, ctx.clone());
        self.rx = Some(rx);
        self.error.clear();
        let _ = std::fs::write(&self.file, format!("{}\n{}", self.host, self.token));
    }

    fn receive(&mut self) {
        let replies: Vec<Reply> = self.rx.iter().flat_map(|r| r.try_iter()).collect();
        for reply in replies {
            match reply {
                Ok(new) => {
                    if let Some(old) = &self.status {
                        let dt = new.up - old.up;
                        if dt > 0.0 {
                            let rate = |a: u64, b: u64| a.saturating_sub(b) as f64 * 8.0 / dt / 1e6;
                            self.speed = (rate(new.rx, old.rx), rate(new.tx, old.tx));
                            self.history.push_back(self.speed);
                            if self.history.len() > 60 { self.history.pop_front(); }
                        }
                    }
                    self.status = Some(new);
                    self.error.clear();
                }
                Err(e) => self.error = e,
            }
        }
    }

    // Built-in keypad: an IP and a hex token need no system keyboard.
    fn setup(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        for (is_token, label) in [(false, "Router address"), (true, "Token from install.sh")] {
            ui.label(RichText::new(label).color(DIM));
            let value = if is_token { &self.token } else { &self.host };
            let button = egui::Button::new(value.as_str()).selected(self.typing_token == is_token);
            if ui.add_sized([w, 40.0], button).clicked() { self.typing_token = is_token; }
        }
        ui.add_space(10.0);
        let field = if self.typing_token { &mut self.token } else { &mut self.host };
        let size = [(w - 3.0 * ui.spacing().item_spacing.x) / 4.0, 48.0];
        for row in [["1", "2", "3", "a"], ["4", "5", "6", "b"], ["7", "8", "9", "c"], [".", "0", ":", "d"], ["e", "f", "Delete", "Clear"]] {
            ui.horizontal(|ui| for key in row {
                if ui.add_sized(size, egui::Button::new(key)).clicked() {
                    match key {
                        "Delete" => { field.pop(); }
                        "Clear" => field.clear(),
                        _ => field.push_str(key),
                    }
                }
            });
        }
        ui.add_space(10.0);
    }

    fn graph(&self, ui: &mut egui::Ui) {
        let (area, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 90.0), egui::Sense::hover());
        let max = self.history.iter().fold(1.0_f64, |m, s| m.max(s.0).max(s.1));
        for (pick, color) in [(0, DOWN), (1, UP)] {
            let points: Vec<egui::Pos2> = self.history.iter().enumerate().map(|(i, s)| {
                let v = if pick == 0 { s.0 } else { s.1 };
                egui::pos2(area.left() + area.width() * i as f32 / 59.0,
                           area.bottom() - area.height() * (v / max) as f32)
            }).collect();
            ui.painter().add(egui::Shape::line(points, egui::Stroke::new(2.0, color)));
        }
    }
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().fill(CARD).corner_radius(14.0).inner_margin(14.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
    ui.add_space(8.0);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.receive();
        let frame = egui::Frame::new().fill(BG).inner_margin(egui::Margin { left: 16, right: 16, top: TOP, bottom: 16 });
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            if self.rx.is_none() {
                ui.heading("Connect to your router");
                ui.add_space(12.0);
                self.setup(ui);
                if ui.add_sized([ui.available_width(), 48.0], egui::Button::new("Connect")).clicked() {
                    self.connect(ctx);
                }
                return;
            }
            let mut leave = false;
            ui.horizontal(|ui| {
                let (text, color) = match &self.status {
                    _ if !self.error.is_empty() => (self.error.as_str(), BAD),
                    Some(s) if s.online => ("Internet is up", OK),
                    Some(_) => ("Internet is down", BAD),
                    None => ("Connecting…", DIM),
                };
                ui.label(RichText::new("●").color(color).size(18.0));
                ui.label(RichText::new(text).size(18.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    leave = ui.small_button("Settings").clicked();
                });
            });
            if leave { self.rx = None; self.status = None; self.history.clear(); self.speed = (0.0, 0.0); return; }
            ui.add_space(10.0);
            card(ui, |ui| {
                ui.columns(2, |c| {
                    for (i, (label, v, color)) in [("Download", self.speed.0, DOWN), ("Upload", self.speed.1, UP)].into_iter().enumerate() {
                        c[i].label(RichText::new(label).color(DIM));
                        c[i].label(RichText::new(format!("{v:.1} Mbps")).size(28.0).color(color));
                    }
                });
                self.graph(ui);
            });
            let Some(s) = &self.status else { return };
            ui.label(RichText::new(format!("Connected devices: {}", s.devices.len())).color(DIM));
            egui::ScrollArea::vertical().show(ui, |ui| {
                for d in &s.devices {
                    card(ui, |ui| {
                        let name = if d.name.is_empty() { &d.mac } else { &d.name };
                        ui.label(RichText::new(name).size(16.0).strong());
                        let link = if d.wifi { "Wi-Fi" } else { "Wired / other" };
                        ui.label(RichText::new(format!("{}   {link}", d.ip)).color(DIM));
                    });
                }
            });
        });
    }
}

pub fn run(options: eframe::NativeOptions, file: std::path::PathBuf) -> eframe::Result {
    eframe::run_native("routerview", options, Box::new(|cc| {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let saved = std::fs::read_to_string(&file).unwrap_or_default();
        let (host, token) = saved.split_once('\n').unwrap_or(("192.168.1.1", ""));
        let mut app = App { host: host.into(), token: token.into(), file, ..Default::default() };
        if !app.token.is_empty() { app.connect(&cc.egui_ctx); }
        Ok(Box::new(app))
    }))
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    let file = app.internal_data_path().unwrap_or_default().join("router.txt");
    let options = eframe::NativeOptions {
        event_loop_builder: Some(Box::new(move |b| { b.with_android_app(app); })),
        ..Default::default()
    };
    let _ = run(options, file);
}
