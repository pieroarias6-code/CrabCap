#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// CrabCap - Grabador optimizado para Windows
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Instant,
};
use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};
use windows_capture::{
    capture::{CaptureControl, Context, GraphicsCaptureApiHandler},
    frame::Frame,
    graphics_capture_api::InternalCaptureControl,
    settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings as CaptureSettings,
    },
    window::Window as CaptureWindow,
};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Input::KeyboardAndMouse::GetAsyncKeyState,
        WindowsAndMessaging::{IsIconic, IsWindow, IsWindowVisible},
    },
};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
enum CaptureMode {
    #[serde(alias = "Region")]
    #[default]
    Screen,
    Window,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
enum Quality {
    #[serde(alias = "Low", alias = "Balanced", alias = "High")]
    #[default]
    Performance,
    Ultra,
}
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
struct Settings {
    folder: PathBuf,
    fps: u32,
    record_mic: bool,
    record_system: bool,
    mic_device: Option<String>,
    output_device: Option<String>,
    capture_mode: CaptureMode,
    window_title: String,
    window_hwnd: String,
    mic_volume: u16,
    pc_volume: u16,
    protected: bool,
    compatibility: bool,
    text_edges: bool,
    quality: Quality,
    hotkey: u16,
    light_theme: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            folder: desktop_dir(),
            fps: 60,
            record_mic: false,
            record_system: true,
            mic_device: None,
            output_device: None,
            capture_mode: CaptureMode::Screen,
            window_title: String::new(),
            window_hwnd: String::new(),
            mic_volume: 100,
            pc_volume: 100,
            protected: false,
            compatibility: false,
            text_edges: true,
            quality: Quality::Performance,
            hotkey: shortcut::DEFAULT,
            light_theme: false,
        }
    }
}
#[derive(Clone)]
struct AudioDevice {
    id: String,
    name: String,
}
fn desktop_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|d| d.desktop_dir().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("Desktop"))
}
fn compact_path(path: &Path) -> String {
    let full = path.to_string_lossy();
    let chars: Vec<char> = full.chars().collect();
    if chars.len() <= 55 {
        full.into_owned()
    } else {
        format!(
            "{}…{}",
            chars[..26].iter().collect::<String>(),
            chars[chars.len() - 27..].iter().collect::<String>()
        )
    }
}
fn validate_output_folder(folder: &Path) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|e| {
        format!(
            "No se pudo crear o acceder a la carpeta '{}': {e}",
            folder.display()
        )
    })?;
    let probe = folder.join(format!("__crabcap_probe_{}.tmp", timestamp()));
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .map_err(|e| {
            let detail = if e.kind() == std::io::ErrorKind::PermissionDenied {
                "Windows denegó la escritura. Revisa los permisos y la protección de carpetas."
            } else if e.kind() == std::io::ErrorKind::NotFound && folder.is_dir() {
                "La carpeta existe, pero Windows impidió crear el archivo de prueba. Puede estar protegida por el acceso controlado a carpetas."
            } else {
                "No se pudo crear el archivo de prueba en la carpeta elegida."
            };
            format!("{detail} Destino: '{}'. Detalle: {e}. Si Windows bloquea CrabCap, autoriza CrabCap desde Protección contra ransomware.", folder.display())
        })?;
    drop(file);
    let _ = fs::remove_file(&probe);
    Ok(())
}
fn config_file() -> PathBuf {
    directories::ProjectDirs::from("com", "CrabCap", "CrabCap")
        .map(|d| d.config_dir().join("settings.json"))
        .unwrap_or_else(|| PathBuf::from("settings.json"))
}
fn load_settings() -> Settings {
    let current = config_file();
    // Import MiniGrab preferences only if CrabCap has never created its own file.
    let previous = directories::ProjectDirs::from("com", "MiniGrabNativo", "MiniGrabNativo")
        .map(|d| d.config_dir().join("settings.json"));
    let source = if current.exists() {
        &current
    } else {
        previous.as_ref().unwrap_or(&current)
    };
    let mut settings: Settings = fs::read(source)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    if settings.folder.as_os_str().is_empty() {
        settings.folder = desktop_dir();
    }
    if !shortcut::supported(settings.hotkey) {
        settings.hotkey = shortcut::DEFAULT;
    }
    settings.fps = settings.fps.clamp(1, 240);
    settings.mic_volume = settings.mic_volume.min(200);
    settings.pc_volume = settings.pc_volume.min(200);
    if settings.capture_mode == CaptureMode::Window && !window_available(&settings.window_hwnd) {
        settings.window_hwnd.clear();
        settings.window_title.clear();
    }
    if source != &current && source.is_file() {
        let _ = persist_settings_to(&settings, &current);
    }
    settings
}
fn persist_settings_to(s: &Settings, p: &Path) -> Result<(), String> {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(|e| format!("No se pudo guardar la configuración: {e}"))?;
    }
    let bytes = serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?;
    fs::write(p, bytes).map_err(|e| {
        format!(
            "No se pudo guardar la configuración en '{}': {e}",
            p.display()
        )
    })
}
fn update_destination(
    settings: &mut Settings,
    folder: PathBuf,
    config: &Path,
) -> Result<(), String> {
    validate_output_folder(&folder)?;
    let previous = std::mem::replace(&mut settings.folder, folder);
    if let Err(error) = persist_settings_to(settings, config) {
        settings.folder = previous;
        return Err(error);
    }
    Ok(())
}
#[derive(Clone)]
struct WindowInfo {
    hwnd: String,
    title: String,
}
fn list_windows() -> Vec<WindowInfo> {
    #[cfg(windows)]
    {
        let my_pid = std::process::id();
        let mut list = Vec::new();
        if let Ok(windows) = CaptureWindow::enumerate() {
            for w in windows {
                let hwnd = w.as_raw_hwnd();
                let Ok(pid) = w.process_id() else {
                    continue;
                };
                if pid == my_pid {
                    continue; // No listar la propia ventana de CrabCap
                }
                let title = w.title().unwrap_or_default().trim().to_string();
                let proc = w.process_name().unwrap_or_default().trim().to_string();

                if title.is_empty() && proc.is_empty() {
                    continue;
                }
                let proc_lower = proc.to_lowercase();
                if proc_lower == "explorer.exe" && (title.is_empty() || title == "Program Manager")
                {
                    continue;
                }
                if proc_lower == "applicationframehost.exe" && title.is_empty() {
                    continue;
                }
                if proc_lower == "shellexperiencehost.exe"
                    || proc_lower == "searchhost.exe"
                    || proc_lower == "startmenuexperiencehost.exe"
                    || proc_lower == "textinputhost.exe"
                {
                    continue;
                }

                // Formato idéntico a OBS: [proceso.exe] Título de la ventana
                let display_title = if !proc.is_empty() && !title.is_empty() {
                    format!("[{}] {}", proc, title)
                } else if !title.is_empty() {
                    title
                } else {
                    format!("[{}]", proc)
                };

                list.push(WindowInfo {
                    hwnd: (hwnd as usize).to_string(),
                    title: display_title,
                });
            }
        }
        list.sort_by_cached_key(|a| a.title.to_lowercase());
        list.dedup_by(|a, b| a.hwnd == b.hwnd);
        list
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}
#[cfg(windows)]
fn window_available(handle: &str) -> bool {
    let Ok(raw) = handle.parse::<usize>() else {
        return false;
    };
    if raw == 0 {
        return false;
    }
    let hwnd = raw as HWND;
    unsafe { IsWindow(hwnd) != 0 && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
}
#[cfg(not(windows))]
fn window_available(_: &str) -> bool {
    false
}
fn enumerate_devices(direction: Direction) -> Result<Vec<AudioDevice>, String> {
    // Keep WASAPI's MTA initialization off the UI thread; winit requires OLE STA there.
    std::thread::Builder::new()
        .name("CrabCap device scan".into())
        .spawn(move || {
            let _com = native::ComSession::new().map_err(|e| e.to_string())?;
            let e = DeviceEnumerator::new().map_err(|x| x.to_string())?;
            let list = e
                .get_device_collection(direction)
                .map_err(|x| x.to_string())?;
            let count = list.get_nbr_devices().map_err(|x| x.to_string())?;
            let mut found = Vec::new();
            for i in 0..count {
                if let Ok(d) = list.get_device_at_index(i)
                    && let (Ok(id), Ok(name)) = (d.get_id(), d.get_friendlyname())
                {
                    found.push(AudioDevice { id, name });
                }
            }
            Ok(found)
        })
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "Falló el hilo que detecta dispositivos de audio".to_owned())?
}
fn selected_or_default(
    id: &Option<String>,
    direction: Direction,
) -> Result<wasapi::Device, String> {
    let e = DeviceEnumerator::new().map_err(|x| x.to_string())?;
    match id {
        Some(id) => e.get_device(id).map_err(|x| x.to_string()),
        None => e.get_default_device(direction).map_err(|x| x.to_string()),
    }
}
fn timestamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
mod controller;
mod frontend;
mod native;
mod notice;
mod shortcut;
struct App {
    logo: Option<egui::TextureHandle>,
    ui_panel: Option<&'static str>,
    shortcut: shortcut::Shortcut,
    settings: Settings,
    controller: controller::Controller,
    recording: bool,
    finishing: bool,
    close_pending: bool,
    status: String,
    started: Option<Instant>,
    mic_devices: Vec<AudioDevice>,
    output_devices: Vec<AudioDevice>,
    windows: Vec<WindowInfo>,
    last_window_refresh: Instant,
    minimize_at: Option<Instant>,
}
impl App {
    fn is_recording(&self) -> bool {
        self.recording || self.finishing
    }
    fn refresh_devices(&mut self) {
        match enumerate_devices(Direction::Capture) {
            Ok(d) => self.mic_devices = d,
            Err(e) => self.status = e,
        }
        match enumerate_devices(Direction::Render) {
            Ok(d) => self.output_devices = d,
            Err(e) => self.status = e,
        }
    }
    fn start(&mut self) {
        if !self.is_recording() {
            self.recording = true;
            self.controller.start(&self.settings);
        }
    }
    fn stop(&mut self) {
        if self.recording {
            self.minimize_at = None;
            self.controller.stop();
        }
    }
    fn events(&mut self, ctx: &egui::Context) {
        use controller::Event;
        while let Some(event) = self.controller.next() {
            match event {
                Event::Preparing => {
                    self.recording = true;
                    self.finishing = false;
                    self.started = None;
                    self.ui_panel = None;
                    self.shortcut.cancel();
                    self.status = "Preparando captura y audio…".into();
                }
                Event::Started(t) => {
                    self.started = Some(t);
                    self.minimize_at = Some(t + std::time::Duration::from_millis(500));
                }
                Event::Status(msg) => self.status = msg,
                Event::Saving => {
                    self.minimize_at = None;
                    self.started = None;
                    self.finishing = true;
                    self.recording = false;
                    self.status = "Finalizando MP4…".into();
                }
                Event::Finished(result) => {
                    self.recording = false;
                    self.finishing = false;
                    self.minimize_at = None;
                    self.started = None;
                    match result {
                        Ok(msg) => {
                            self.status = msg;
                            if self.close_pending {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                        Err(e) => {
                            self.status = e;
                            self.close_pending = false;
                        }
                    }
                }
            }
        }
    }
}
impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let selecting_window = self.ui_panel == Some("settings")
            && self.settings.capture_mode == CaptureMode::Window
            && !self.is_recording()
            && ctx.input(|i| i.viewport().minimized != Some(true));
        if selecting_window && self.last_window_refresh.elapsed().as_secs() >= 2 {
            self.windows = list_windows();
            self.last_window_refresh = Instant::now();
        }
        self.events(ctx);
        if self.minimize_at.is_some_and(|t| Instant::now() >= t) {
            self.minimize_at = None;
            if self.recording {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.is_recording() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.close_pending = true;
            self.stop();
        }
        if !self.is_recording() {
            self.close_pending = false;
        }
        self.draw_frontend(ctx);
        let editing = self.ui_panel.is_some() && ctx.input(|i| i.focused);
        self.controller.sync(
            ctx,
            &self.settings,
            !self.close_pending && (!editing || self.recording),
        );
        // Input and controller events wake egui. Only visible timers need a tick.
        use std::time::Duration;
        if self.shortcut.selecting() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        if let Some(deadline) = self.minimize_at {
            ctx.request_repaint_after(deadline.saturating_duration_since(Instant::now()));
        }
        if ctx.input(|i| i.viewport().minimized != Some(true)) {
            if self.started.is_some() {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
            if self.ui_panel == Some("settings") && !self.is_recording() {
                ctx.request_repaint_after(Duration::from_secs(2));
            }
        }
    }
}
fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|s| s == "--verify-recording") {
        let folder = PathBuf::from(args.get(2).expect("carpeta de verificación"));
        let _ = fs::create_dir_all(&folder);
        let mut settings = Settings {
            folder: folder.clone(),
            fps: if args.iter().any(|a| a == "--60fps") {
                60
            } else {
                30
            },
            record_system: !args.iter().any(|a| a == "--silent"),
            compatibility: args.iter().any(|a| a == "--compat"),
            text_edges: !args.iter().any(|a| a == "--no-text-edges"),
            quality: if args.iter().any(|a| a == "--ultra") {
                Quality::Ultra
            } else {
                Quality::Performance
            },
            protected: args.iter().any(|a| a == "--protected"),
            record_mic: args.iter().any(|s| s == "--mic"),
            ..Default::default()
        };
        if let Some(handle) = args.iter().find_map(|a| a.strip_prefix("--window=")) {
            settings.capture_mode = CaptureMode::Window;
            settings.window_hwnd = handle.into();
        }
        let result = native::Recording::verify(&settings).and_then(|r| {
            let start = Instant::now();
            while !r.ready() && !r.failed() && start.elapsed().as_secs() < 12 {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            if r.ready() {
                std::thread::sleep(std::time::Duration::from_secs(5));
            }
            r.finish()
        });
        let _ = fs::write(folder.join("resultado.txt"), format!("{result:?}"));
        return Ok(());
    }

    let app = App {
        logo: None,
        ui_panel: None,
        shortcut: shortcut::Shortcut::default(),
        settings: load_settings(),
        controller: controller::Controller::default(),
        recording: false,
        finishing: false,
        close_pending: false,
        status: "Listo para grabar".into(),
        started: None,
        mic_devices: Vec::new(),
        output_devices: Vec::new(),
        windows: Vec::new(),
        last_window_refresh: Instant::now(),
        minimize_at: None,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png"))
                    .expect("Icono de CrabCap"),
            )
            .with_inner_size([680., 460.])
            .with_min_inner_size([680., 460.])
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native("CrabCap", options, Box::new(move |_| Ok(Box::new(app))))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_settings_and_volume_roundtrip() {
        let mut s:Settings=serde_json::from_str(r#"{"capture_mode":"Region","quality":"Ultra","fps":30,"folder":"Mis vídeos","hotkey":118}"#).unwrap();
        assert!(s.capture_mode == CaptureMode::Screen && s.quality == Quality::Ultra);
        assert_eq!((s.mic_volume, s.pc_volume), (100, 100));
        assert!(!s.compatibility && !s.protected);
        assert!(s.text_edges);
        s.text_edges = false;
        s.protected = true;
        s.compatibility = true;
        s.mic_volume = 155;
        s.pc_volume = 40;
        let saved: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(saved.folder, PathBuf::from("Mis vídeos"));
        assert_eq!((saved.fps, saved.hotkey), (30, 118));
        assert_eq!((saved.mic_volume, saved.pc_volume), (155, 40));
        assert!(saved.protected && saved.compatibility);
        assert!(!saved.text_edges);
    }
}
