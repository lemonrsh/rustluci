use eframe::egui::{self, Color32, RichText, Stroke};
use serde::Deserialize;
use std::{collections::VecDeque, sync::mpsc, thread, time::Duration};

const TOP: i8 = if cfg!(target_os = "android") { 42 } else { 16 };
const BG: Color32 = Color32::from_rgb(245, 247, 250);
const CARD: Color32 = Color32::from_rgb(255, 255, 255);
const INK: Color32 = Color32::from_rgb(28, 39, 54);
const MUTED: Color32 = Color32::from_rgb(105, 119, 137);
const RED: Color32 = Color32::from_rgb(220, 53, 69);
const DOWN: Color32 = Color32::from_rgb(35, 130, 220);
const UP: Color32 = Color32::from_rgb(25, 165, 125);
const OK: Color32 = Color32::from_rgb(28, 158, 104);
const BAD: Color32 = Color32::from_rgb(210, 65, 73);

#[derive(Deserialize, Clone, Default)]
struct Device {
    #[serde(default)] name: String,
    #[serde(default)] ip: String,
    #[serde(default)] mac: String,
    #[serde(default)] wifi: bool,
}
#[derive(Deserialize, Clone, Default)]
struct Radio {
    #[serde(default)] name: String,
    #[serde(default)] ssid: String,
    #[serde(default)] channel: String,
    #[serde(default)] encryption: String,
}
#[derive(Deserialize, Clone, Default)]
struct Status {
    #[serde(default)] up: f64,
    #[serde(default)] rx: u64,
    #[serde(default)] tx: u64,
    #[serde(default)] online: bool,
    #[serde(default)] devices: Vec<Device>,
    #[serde(default)] hostname: String,
    #[serde(default)] model: String,
    #[serde(default)] openwrt: String,
    #[serde(default)] kernel: String,
    #[serde(default)] load: String,
    #[serde(default)] mem_total: u64,
    #[serde(default)] mem_free: u64,
    #[serde(default)] temp: String,
    #[serde(default)] wan_ip: String,
    #[serde(default)] wan_device: String,
    #[serde(default)] lan_ip: String,
    #[serde(default)] radios: Vec<Radio>,
}
type Reply = Result<Status, String>;

fn poll(url: String, out: mpsc::Sender<Reply>, ctx: egui::Context) {
    thread::spawn(move || {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(8)).build();
        loop {
            let reply = agent.get(&url).call()
                .map_err(|e| match e {
                    ureq::Error::Status(403, _) => "Token không đúng".to_string(),
                    ureq::Error::Status(c, _) => format!("Router trả về mã {c}. Hãy kiểm tra install.sh."),
                    _ => "Không thể kết nối router. Kiểm tra địa chỉ và Wi-Fi.".to_string(),
                })
                .and_then(|r| r.into_string().map_err(|e| e.to_string()))
                .and_then(|s| serde_json::from_str(&s).map_err(|_| "Dữ liệu JSON từ router không hợp lệ".into()));
            if out.send(reply).is_err() { break; }
            ctx.request_repaint();
            thread::sleep(Duration::from_secs(3));
        }
    });
}
#[derive(Default)]
struct App {
    host: String, file: std::path::PathBuf, typing_token: bool, token: String,
    rx: Option<mpsc::Receiver<Reply>>, status: Option<Status>, error: String,
    speed: (f64, f64), history: VecDeque<(f64, f64)>, page: usize,
}
impl App {
    fn connect(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let url = format!("http://{}/cgi-bin/routerview?token={}", self.host.trim(), self.token.trim());
        poll(url, tx, ctx.clone()); self.rx = Some(rx); self.error.clear();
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
                    self.status = Some(new); self.error.clear();
                }
                Err(e) => self.error = e,
            }
        }
    }
    fn setup(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        for (is_token, label) in [(false, "Địa chỉ router"), (true, "Mã token từ install.sh")] {
            ui.label(RichText::new(label).color(MUTED));
            let value = if is_token { &self.token } else { &self.host };
            if ui.add_sized([w, 42.0], egui::Button::new(value.as_str()).selected(self.typing_token == is_token)).clicked() { self.typing_token = is_token; }
        }
        let field = if self.typing_token { &mut self.token } else { &mut self.host };
        let size = [(w - 18.0) / 4.0, 46.0];
        for row in [["1","2","3","a"],["4","5","6","b"],["7","8","9","c"],[".","0",":","d"],["e","f","Xóa","Xóa hết"]] {
            ui.horizontal(|ui| for key in row {
                if ui.add_sized(size, egui::Button::new(key)).clicked() {
                    match key { "Xóa" => { field.pop(); }, "Xóa hết" => field.clear(), _ => field.push_str(key) }
                }
            });
        }
    }
    fn graph(&self, ui: &mut egui::Ui) {
        let (area, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 94.0), egui::Sense::hover());
        let max = self.history.iter().fold(1.0_f64, |m,s| m.max(s.0).max(s.1));
        for (pick,color) in [(0,DOWN),(1,UP)] {
            let pts: Vec<egui::Pos2> = self.history.iter().enumerate().map(|(i,s)| {
                let v=if pick==0{s.0}else{s.1};
                egui::pos2(area.left()+area.width()*i as f32/59.0, area.bottom()-area.height()*(v/max) as f32)
            }).collect();
            if pts.len()>1 { ui.painter().add(egui::Shape::line(pts,Stroke::new(2.5,color))); }
        }
    }
    fn nav(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (i,label) in ["Tổng quan","Thiết bị","Wi-Fi","Hệ thống"].iter().enumerate() {
                if ui.selectable_label(self.page==i, *label).clicked(){self.page=i;}
            }
        });
    }
}
fn card(ui:&mut egui::Ui, add:impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0,Color32::from_rgb(230,234,239))).corner_radius(16.0).inner_margin(14.0).show(ui,|ui|{ui.set_width(ui.available_width());add(ui);});
    ui.add_space(9.0);
}
fn metric(ui:&mut egui::Ui,label:&str,value:String,accent:Color32){
    ui.label(RichText::new(label).color(MUTED).size(12.0));
    ui.label(RichText::new(value).size(22.0).strong().color(accent));
}
impl eframe::App for App {
 fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
    self.receive();
    let frame=egui::Frame::new().fill(BG).inner_margin(egui::Margin{left:16,right:16,top:TOP,bottom:16});
    egui::CentralPanel::default().frame(frame).show(ctx,|ui|{
      ui.horizontal(|ui|{
        let (r,_)=ui.allocate_exact_size(egui::vec2(34.0,34.0),egui::Sense::hover());
        ui.painter().circle_filled(r.center(),16.0,RED);
        ui.painter().text(r.center(),egui::Align2::CENTER_CENTER,"O",egui::FontId::proportional(21.0),Color32::WHITE);
        ui.vertical(|ui|{ui.label(RichText::new("OpenWrt").size(21.0).strong().color(INK));ui.label(RichText::new("Router Control").size(11.0).color(MUTED));});
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
            if self.rx.is_some() && ui.button("Ngắt kết nối").clicked(){self.rx=None;self.status=None;self.history.clear();}
        });
      });
      ui.add_space(12.0);
      if self.rx.is_none(){
        card(ui,|ui|{ui.heading("Kết nối router");ui.add_space(8.0);self.setup(ui);ui.add_space(10.0);
          if ui.add_sized([ui.available_width(),48.0],egui::Button::new("Kết nối")).clicked(){self.connect(ctx);}
        });
        ui.label(RichText::new("Cài agent trên OpenWrt bằng router/install.sh").color(MUTED));
        return;
      }
      self.nav(ui);
      let Some(s)=self.status.clone() else {
        if !self.error.is_empty(){ui.colored_label(BAD,&self.error);}else{ui.spinner();ui.label("Đang lấy dữ liệu router…");}
        return;
      };
      ui.add_space(8.0);
      match self.page {
       0=>{
        card(ui,|ui|{
          let (label,color)=if !self.error.is_empty(){("Mất kết nối",BAD)}else if s.online{("Internet đang hoạt động",OK)}else{("Không có Internet",BAD)};
          ui.horizontal(|ui|{ui.colored_label(color,"●");ui.label(RichText::new(label).strong().size(16.0).color(INK));});
          ui.label(RichText::new(format!("{} · {}",if s.hostname.is_empty(){"OpenWrt"}else{&s.hostname},if s.model.is_empty(){"Router"}else{&s.model})).color(MUTED));
          ui.add_space(8.0);
          ui.columns(2,|c|{
            metric(&mut c[0],"TẢI XUỐNG",format!("{:.2} Mbps",self.speed.0),DOWN);
            metric(&mut c[1],"TẢI LÊN",format!("{:.2} Mbps",self.speed.1),UP);
          });
          self.graph(ui);
        });
        card(ui,|ui|{
          ui.label(RichText::new("Tình trạng router").strong().color(INK));
          ui.columns(2,|c|{
            metric(&mut c[0],"THỜI GIAN HOẠT ĐỘNG",format_uptime(s.up),INK);
            metric(&mut c[1],"NHIỆT ĐỘ",if s.temp.is_empty(){"N/A".into()}else{s.temp.clone()},INK);
          });
          ui.separator();
          ui.label(format!("CPU load: {}",if s.load.is_empty(){"N/A"}else{&s.load}));
          let pct=if s.mem_total>0{100.0*s.mem_free as f32/s.mem_total as f32}else{0.0};
          ui.label(format!("RAM còn trống: {:.0}% ({:.0}/{:.0} MB)",pct,s.mem_free as f64/1024.0,s.mem_total as f64/1024.0));
        });
        card(ui,|ui|{
          ui.label(RichText::new("Mạng").strong().color(INK));
          ui.label(format!("WAN: {} ({})",empty_dash(&s.wan_ip),empty_dash(&s.wan_device)));
          ui.label(format!("LAN: {}",empty_dash(&s.lan_ip)));
          ui.label(format!("Thiết bị đang kết nối: {}",s.devices.len()));
        });
       },
       1=>{ui.label(RichText::new(format!("Thiết bị kết nối ({})",s.devices.len())).strong().color(INK));
          egui::ScrollArea::vertical().show(ui,|ui|for d in &s.devices{card(ui,|ui|{
            ui.horizontal(|ui|{ui.label(RichText::new(if d.name.is_empty(){"Thiết bị không tên"}else{&d.name}).strong().color(INK));ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{ui.label(if d.wifi{"Wi-Fi"}else{"LAN / khác"});});});
            ui.label(format!("{}   ·   {}",d.ip,d.mac));
          });});
       },
       2=>{ui.label(RichText::new("Mạng Wi-Fi").strong().color(INK));
          if s.radios.is_empty(){ui.label("Không tìm thấy radio Wi-Fi.");}
          for r in &s.radios{card(ui,|ui|{
            ui.label(RichText::new(if r.name.is_empty(){"Wi-Fi"}else{&r.name}).strong().color(INK));
            ui.label(RichText::new(if r.ssid.is_empty(){"SSID không xác định"}else{&r.ssid}).size(18.0));
            ui.label(format!("Kênh: {}  ·  Bảo mật: {}",empty_dash(&r.channel),empty_dash(&r.encryption)));
          });}
       },
       _=>{card(ui,|ui|{
          ui.label(RichText::new("Thông tin hệ thống").strong().color(INK));
          for (k,v) in [("Thiết bị",&s.model),("OpenWrt",&s.openwrt),("Kernel",&s.kernel),("Hostname",&s.hostname)]{ui.label(format!("{k}: {}",empty_dash(v)));}
          ui.label(format!("Uptime: {}",format_uptime(s.up)));
        });}
      }
      if !self.error.is_empty(){ui.colored_label(BAD,&self.error);}
    });
 }
}
fn empty_dash(s:&str)->&str{if s.is_empty(){"—"}else{s}}
fn format_uptime(v:f64)->String{let n=v.max(0.0) as u64;format!("{} ngày {:02}:{:02}:{:02}",n/86400,(n/3600)%24,(n/60)%60,n%60)}
pub fn run(options:eframe::NativeOptions,file:std::path::PathBuf)->eframe::Result{
 eframe::run_native("OpenWrt",options,Box::new(|cc|{
  let mut visuals=egui::Visuals::light();visuals.panel_fill=BG;visuals.window_fill=BG;cc.egui_ctx.set_visuals(visuals);
  let saved=std::fs::read_to_string(&file).unwrap_or_default();let(host,token)=saved.split_once('\n').unwrap_or(("192.168.1.1",""));
  let mut app=App{host:host.into(),token:token.into(),file,..Default::default()};
  if !app.token.is_empty(){app.connect(&cc.egui_ctx);}Ok(Box::new(app))
 }))
}
#[cfg(target_os="android")]
#[no_mangle]
fn android_main(app:winit::platform::android::activity::AndroidApp){
 let file=app.internal_data_path().unwrap_or_default().join("router.txt");
 let options=eframe::NativeOptions{android_app:Some(app),..Default::default()};
 if let Err(e)=run(options,file){eprintln!("OpenWrt app failed: {e}");}
}
