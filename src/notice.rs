use std::{
    ptr::{null, null_mut},
    sync::mpsc::{self, RecvTimeoutError},
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
                SetThreadDpiAwarenessContext,
            },
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

#[derive(Clone, Copy, PartialEq)]
#[repr(isize)]
pub enum Notice {
    Recording = 1,
    Stopping,
    Saved,
    Interrupted,
    Failed,
    MissingWindow,
    Preparing,
}

#[derive(Default)]
pub struct Notifier {
    pipe: Option<(mpsc::Sender<Notice>, JoinHandle<()>)>,
}
impl Notifier {
    pub fn show(&mut self, notice: Notice) {
        if self.pipe.is_none() {
            let (tx, rx) = mpsc::channel();
            if let Ok(worker) = std::thread::Builder::new()
                .name("Avisos de CrabCap".into())
                .spawn(move || run(rx))
            {
                self.pipe = Some((tx, worker));
            }
        }
        if let Some((tx, _)) = &self.pipe {
            let _ = tx.send(notice);
        }
    }
}
impl Drop for Notifier {
    fn drop(&mut self) {
        if let Some((tx, worker)) = self.pipe.take() {
            drop(tx);
            let _ = worker.join();
        }
    }
}

fn run(rx: mpsc::Receiver<Notice>) {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let class = w!("CrabCap.RecordingNotice");
    let instance = unsafe { GetModuleHandleW(null()) };
    let wc = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        lpszClassName: class,
        ..Default::default()
    };
    if unsafe { RegisterClassW(&wc) } == 0 {
        return;
    }
    let mut next = rx.recv().ok();
    while let Some(mut kind) = next.take() {
        // Avoid flashing a saving message when the file closes immediately.
        if matches!(kind, Notice::Stopping | Notice::Preparing) {
            let wait = if kind == Notice::Preparing { 450 } else { 180 };
            match rx.recv_timeout(Duration::from_millis(wait)) {
                Ok(new) => kind = new,
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        if let Some(popup) = Popup::create(kind, class, instance) {
            let start = Instant::now();
            let duration = if matches!(
                kind,
                Notice::Failed | Notice::Interrupted | Notice::MissingWindow
            ) {
                3500
            } else {
                1850
            };
            loop {
                let ms = start.elapsed().as_millis() as u32;
                if ms >= duration {
                    break;
                }
                popup.animate(ms, duration);
                let mut msg = MSG::default();
                unsafe {
                    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        DispatchMessageW(&msg);
                    }
                }
                let delay = if ms < 210 || ms + 230 >= duration {
                    16
                } else {
                    100
                };
                match rx.recv_timeout(Duration::from_millis(delay)) {
                    Ok(new) => {
                        next = Some(new);
                        break;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
        }
        // No HWND, timers, drawing or polling while there is no message.
        if next.is_none() {
            next = rx.recv().ok();
        }
    }
    unsafe {
        UnregisterClassW(class, instance);
    }
}

struct Popup {
    window: HWND,
    x: i32,
    y: i32,
    slide: i32,
}
impl Popup {
    fn create(
        kind: Notice,
        class: *const u16,
        instance: windows_sys::Win32::Foundation::HINSTANCE,
    ) -> Option<Self> {
        unsafe {
            let foreground = GetForegroundWindow();
            let monitor = MonitorFromWindow(foreground, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return None;
            }
            let bounds = info.rcWork;
            let style = WS_EX_TOPMOST
                | WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE;
            let window = CreateWindowExW(
                style,
                class,
                w!("CrabCap"),
                WS_POPUP,
                bounds.left,
                bounds.top,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if window.is_null() {
                return None;
            }
            let dpi = GetDpiForWindow(window).max(96) as i32;
            let px = |v: i32| v * dpi / 96;
            let (width, height) = (px(246), px(68));
            let x = bounds.right - width - px(24);
            let y = bounds.top + px(24);
            SetWindowLongPtrW(window, GWLP_USERDATA, kind as isize);
            SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
            SetLayeredWindowAttributes(window, 0, 0, LWA_ALPHA);
            SetWindowPos(window, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE);
            let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, px(32), px(32));
            if !region.is_null() && SetWindowRgn(window, region, 0) == 0 {
                DeleteObject(region);
            }
            ShowWindow(window, SW_SHOWNOACTIVATE);
            UpdateWindow(window);
            Some(Self {
                window,
                x,
                y,
                slide: px(24),
            })
        }
    }
    fn animate(&self, ms: u32, duration: u32) {
        if ms > 220 && ms + 230 < duration {
            return;
        }
        let enter = (ms as f32 / 180.).min(1.);
        let exit = ((duration - ms) as f32 / 210.).min(1.);
        let opacity = (1. - (1. - enter).powi(3)) * exit;
        unsafe {
            SetWindowPos(
                self.window,
                HWND_TOPMOST,
                self.x + ((1. - opacity) * self.slide as f32) as i32,
                self.y,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE,
            );
            SetLayeredWindowAttributes(self.window, 0, (opacity * 247.) as u8, LWA_ALPHA);
        }
    }
}
impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.window);
        }
    }
}
unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                if !dc.is_null() {
                    draw(hwnd, dc);
                }
                EndPaint(hwnd, &ps);
                0
            }
            WM_NCHITTEST => HTTRANSPARENT as LRESULT,
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}
const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | ((g as u32) << 8) | ((b as u32) << 16)
}

// Paint at the window's physical pixel size. This bitmap is generated only
// when Windows requests a repaint; the transition moves the existing window.
fn artwork(width: usize, height: usize, kind: isize, accent: [f32; 3]) -> Vec<u32> {
    let scale = width as f32 / 246.;
    let mut pixels = vec![0u32; width * height];
    for y in 0..height {
        for x in 0..width {
            let xx = (x as f32 + 0.5) / scale;
            let yy = (y as f32 + 0.5) / scale;
            let distance = ((xx - 34.).powi(2) + (yy - 34.).powi(2)).sqrt();
            let glow = (-distance * distance / 650.).exp() * 0.13;
            let shine = (1. - yy / 68.).clamp(0., 1.);
            let mut color = [22. + shine * 7., 29. + shine * 8., 43. + shine * 10.];
            let blend = |c: &mut [f32; 3], target: [f32; 3], a: f32| {
                let a = a.clamp(0., 1.);
                for i in 0..3 {
                    c[i] = c[i] * (1. - a) + target[i] * a;
                }
            };
            blend(&mut color, accent, glow);
            // Smooth edges at any display scale.
            let aa = 1. / scale;
            let coverage = |d: f32, r: f32| ((r - d) / aa + 0.5).clamp(0., 1.);
            blend(&mut color, accent, coverage(distance, 19.) * 0.16);
            blend(&mut color, accent, coverage(distance, 14.));
            blend(&mut color, [28., 35., 49.], coverage(distance, 12.));
            if kind == 1 {
                blend(&mut color, accent, coverage(distance, 7.));
                let highlight = ((30. - yy) / 12.).clamp(0., 1.);
                blend(
                    &mut color,
                    [255., 220., 204.],
                    coverage(distance, 6.) * highlight * 0.25,
                );
            } else {
                let dx = (xx - 34.).abs() - 3.5;
                let dy = (yy - 34.).abs() - 3.5;
                let sdf = dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - 2.;
                blend(&mut color, accent, (-sdf / aa + 0.5).clamp(0., 1.));
            }
            // A fine highlight along the top edge.
            blend(
                &mut color,
                [144., 164., 193.],
                (1. - yy / 1.5).clamp(0., 1.) * 0.35,
            );
            let [r, g, b] = color.map(|c| c.clamp(0., 255.) as u32);
            pixels[y * width + x] = (r << 16) | (g << 8) | b;
        }
    }
    pixels
}

fn draw(window: HWND, dc: HDC) {
    unsafe {
        let kind = GetWindowLongPtrW(window, GWLP_USERDATA);
        let (title, detail, accent) = match kind {
            1 => ("Grabando", "CrabCap", [255., 98., 80.]),
            2 => ("Detenida", "Guardando video…", [255., 186., 95.]),
            3 => ("Detenida", "Video guardado", [91., 225., 182.]),
            4 => ("Captura finalizada", "Revisa CrabCap", [255., 186., 95.]),
            6 => (
                "Falta la ventana",
                "Selecciónala en CrabCap",
                [255., 186., 95.],
            ),
            7 => ("Preparando…", "Iniciando captura", [255., 186., 95.]),
            _ => ("Error de grabación", "Revisa CrabCap", [255., 136., 99.]),
        };
        let mut area = RECT::default();
        GetClientRect(window, &mut area);
        let (width, height) = (area.right as usize, area.bottom as usize);
        if width == 0 || height == 0 || width > 2048 || height > 1024 {
            return;
        }
        type ArtworkCache = Option<(usize, usize, isize, Vec<u32>)>;
        thread_local! {
            static CACHE:std::cell::RefCell<ArtworkCache>=const{std::cell::RefCell::new(None)};
        }
        CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            if cache
                .as_ref()
                .is_none_or(|(w, h, k, _)| (*w, *h, *k) != (width, height, kind))
            {
                *cache = Some((width, height, kind, artwork(width, height, kind, accent)));
            }

            let bitmap = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    biHeight: -(height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            SetDIBitsToDevice(
                dc,
                0,
                0,
                width as u32,
                height as u32,
                0,
                0,
                0,
                height as u32,
                cache.as_ref().unwrap().3.as_ptr().cast(),
                &bitmap,
                DIB_RGB_COLORS,
            );
        });
        let px = |v: i32| (v * area.right + 123) / 246;
        SetBkMode(dc, TRANSPARENT as i32);
        for (text, height, top, bottom, weight, color) in [
            (title, 18, 10, 37, FW_SEMIBOLD, rgb(249, 250, 255)),
            (detail, 13, 36, 56, FW_NORMAL, rgb(188, 201, 222)),
        ] {
            let font = CreateFontW(
                -px(height),
                0,
                0,
                0,
                weight as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                w!("Segoe UI"),
            );
            let previous = SelectObject(dc, font);
            SetTextColor(dc, color);
            let mut rect = RECT {
                left: px(64),
                top: px(top),
                right: px(242),
                bottom: px(bottom),
            };
            let label: Vec<u16> = text.encode_utf16().collect();
            DrawTextW(
                dc,
                label.as_ptr(),
                label.len() as i32,
                &mut rect,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            SelectObject(dc, previous);
            DeleteObject(font);
        }
    }
}
