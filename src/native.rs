use super::*;
use std::{sync::Mutex, time::Duration};
use windows::{
    Win32::{
        Foundation::HMODULE,
        Graphics::{Direct3D::D3D_DRIVER_TYPE_HARDWARE, Direct3D11::*},
        Media::MediaFoundation::*,
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    },
    core::{HSTRING, Interface, Result as WinResult},
};

mod frames;
#[cfg(test)]
mod memory_test;
mod session;
mod sound;
mod text_edges;
use frames::Pixels;
use session::Options;
use sound::Audio;
use std::sync::atomic::AtomicU64;
const RESERVE: u64 = 256 * 1024 * 1024;
fn free_bytes(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<_> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut available = 0;
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(available)
}
#[derive(Default)]
pub struct Shared {
    text_edges: bool,
    ready: AtomicBool,
    latest: Mutex<Option<Pixels>>,
    spare: Mutex<Vec<u8>>,
    stop: AtomicBool,
    cpu: AtomicBool,
    size: Mutex<Option<(u32, u32)>>,
    info: Mutex<String>,
    warning: Mutex<String>,
    skipped: AtomicU64,
    part: AtomicU64,
    low_space: AtomicBool,
}
pub struct Handler {
    shared: Arc<Shared>,
    text_filter: text_edges::Filter,
    epoch: Instant,
    fps: u32,
    last_slot: Option<u64>,
}
impl GraphicsCaptureApiHandler for Handler {
    type Flags = (Arc<Shared>, u32);
    type Error = Box<dyn std::error::Error + Send + Sync>;
    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        if !ctx.flags.0.cpu.load(Ordering::Relaxed) {
            if let Ok(guard) = ctx.device_context.cast::<ID3D11Multithread>() {
                unsafe {
                    let _ = guard.SetMultithreadProtected(true);
                }
            } else {
                ctx.flags.0.cpu.store(true, Ordering::Relaxed);
            }
        }
        Ok(Self {
            shared: ctx.flags.0,
            text_filter: text_edges::Filter::default(),
            epoch: Instant::now(),
            fps: ctx.flags.1,
            last_slot: None,
        })
    }
    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        _: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        // Use the presentation grid instead of resetting a timer on every callback.
        // A slightly early frame must not cause the next full period to be lost.
        let slot = (self.epoch.elapsed().as_nanos() * u128::from(self.fps) / 1_000_000_000) as u64;
        if self.shared.stop.load(Ordering::Relaxed) || self.last_slot == Some(slot) {
            return Ok(());
        }
        self.last_slot = Some(slot);
        let (w, h) = (frame.width() & !1, frame.height() & !1);
        if w < 16 || h < 16 {
            return Ok(());
        }
        let target = *self.shared.size.lock().unwrap();
        let direct =
            !self.shared.cpu.load(Ordering::Relaxed) && target.is_none_or(|size| size == (w, h));
        let next = if direct {
            match frames::texture(frame, w, h) {
                Ok(p) => p,
                Err(_) => {
                    self.shared.cpu.store(true, Ordering::Relaxed);
                    frames::readback(frame, &self.shared, &mut self.text_filter)?
                }
            }
        } else {
            frames::readback(frame, &self.shared, &mut self.text_filter)?
        };
        let old = self.shared.latest.lock().unwrap().replace(next);
        if let Some(old) = old {
            old.recycle(&self.shared);
        }
        Ok(())
    }
    fn on_closed(&mut self) -> Result<(), Self::Error> {
        self.shared.stop.store(true, Ordering::Relaxed);
        Ok(())
    }
}
type Control = CaptureControl<Handler, Box<dyn std::error::Error + Send + Sync>>;
pub struct Recording {
    shared: Arc<Shared>,
    capture: Control,
    worker: JoinHandle<Result<String, String>>,
}
impl Recording {
    pub fn start(s: &Settings) -> Result<Self, String> {
        Self::begin(s, Options::new(s, s.fps.clamp(1, 240)))
    }
    pub(super) fn verify(s: &Settings) -> Result<Self, String> {
        let mut opt = Options::new(s, s.fps.clamp(1, 240));
        if s.protected {
            opt.part_seconds = Some(2);
        }
        Self::begin(s, opt)
    }
    fn begin(s: &Settings, options: Options) -> Result<Self, String> {
        let shared = Arc::new(Shared {
            text_edges: s.compatibility && s.text_edges,
            ..Default::default()
        });
        if free_bytes(&s.folder).is_some_and(|b| b < RESERVE) {
            return Err(
                "Quedan menos de 256 MiB libres. Elige otra carpeta o libera espacio.".into(),
            );
        }
        shared.cpu.store(s.compatibility, Ordering::Relaxed);
        let fps = options.fps;
        let flags = (shared.clone(), fps);
        let capture = if s.capture_mode == CaptureMode::Window {
            if !window_available(&s.window_hwnd) {
                return Err("Selecciona una ventana abierta y visible.".into());
            }
            let window = CaptureWindow::from_raw_hwnd(
                s.window_hwnd.parse::<usize>().unwrap_or(0) as *mut std::ffi::c_void
            );
            Handler::start_free_threaded(CaptureSettings::new(
                window,
                CursorCaptureSettings::Default,
                DrawBorderSettings::Default,
                SecondaryWindowSettings::Default,
                MinimumUpdateIntervalSettings::Default,
                DirtyRegionSettings::Default,
                ColorFormat::Bgra8,
                flags,
            ))
        } else {
            let monitor =
                windows_capture::monitor::Monitor::primary().map_err(|e| e.to_string())?;
            Handler::start_free_threaded(CaptureSettings::new(
                monitor,
                CursorCaptureSettings::Default,
                DrawBorderSettings::Default,
                SecondaryWindowSettings::Default,
                MinimumUpdateIntervalSettings::Default,
                DirtyRegionSettings::Default,
                ColorFormat::Bgra8,
                flags,
            ))
        }
        .map_err(|e| e.to_string())?;
        let state = shared.clone();
        let worker = std::thread::spawn(move || session::run(&state, options));
        Ok(Self {
            shared,
            capture,
            worker,
        })
    }
    pub fn status(&self) -> String {
        let mut status = self.shared.info.lock().unwrap().clone();
        let part = self.shared.part.load(Ordering::Relaxed);
        if part > 0 {
            status.push_str(&format!(" · parte {part}"));
        }
        let missed = self.shared.skipped.load(Ordering::Relaxed);
        if missed > 0 {
            status.push_str(&format!(" · {missed} omitidos"));
        }
        if self.shared.low_space.load(Ordering::Relaxed) {
            status.push_str(" · Queda menos de 1 GiB libre");
        }
        let warning = self.shared.warning.lock().unwrap();
        if !warning.is_empty() {
            status.push_str(" · ");
            status.push_str(&warning);
        }
        status
    }
    pub fn ready(&self) -> bool {
        self.shared.ready.load(Ordering::Relaxed)
    }
    pub fn failed(&self) -> bool {
        self.capture.is_finished() || self.worker.is_finished()
    }
    pub fn finish(self) -> Result<String, String> {
        self.shared.stop.store(true, Ordering::Relaxed);
        let capture_result = self.capture.stop().map_err(|e| e.to_string());
        let result = self
            .worker
            .join()
            .map_err(|_| "Falló el hilo de grabación".to_string())?;
        let summary = result?;
        capture_result
            .map_err(|e| format!("{summary} · Windows terminó la captura con un aviso ({e})"))?;
        Ok(summary)
    }
}
fn ratio(a: u32, b: u32) -> u64 {
    ((a as u64) << 32) | b as u64
}
unsafe fn media(
    major: &windows::core::GUID,
    subtype: &windows::core::GUID,
) -> WinResult<IMFMediaType> {
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, major)?;
        t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        Ok(t)
    }
}
unsafe fn sample(bytes: &[u8], time: i64, duration: i64) -> WinResult<IMFSample> {
    unsafe {
        let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
        let mut ptr = std::ptr::null_mut();
        buffer.Lock(&mut ptr, None, None)?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        buffer.Unlock()?;
        buffer.SetCurrentLength(bytes.len() as u32)?;
        let s = MFCreateSample()?;
        s.AddBuffer(&buffer)?;
        s.SetSampleTime(time)?;
        s.SetSampleDuration(duration)?;
        Ok(s)
    }
}
pub(super) struct ComSession;
impl ComSession {
    pub(super) fn new() -> WinResult<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for ComSession {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
struct MfSession {
    _com: ComSession,
}
impl MfSession {
    fn new() -> WinResult<Self> {
        let com = ComSession::new()?;
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        }
        Ok(Self { _com: com })
    }
}
impl Drop for MfSession {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}
// Targets for one pass, SDR H.264. Sublinear scaling leaves enough bits per
// frame at 30 Hz and avoids doubling file sizes with every FPS increase.
fn video_rates(w: u32, h: u32, fps: u32, quality: Quality) -> (u32, u32) {
    let base = match quality {
        Quality::Performance => 17_000_000.0,
        Quality::Ultra => 30_000_000.0,
    };
    let area = (f64::from(w) * f64::from(h) / (1920.0 * 1080.0)).powf(0.82);
    let motion = (f64::from(fps) / 60.0).powf(0.70);
    let mean = (base * area * motion)
        .round()
        .clamp(1_000_000., 80_000_000.) as u32;
    let peak = (mean * 8 / 5).min(100_000_000);
    (mean, peak)
}

pub(super) fn estimate(settings: &Settings) -> Option<String> {
    let (width, height) = if settings.capture_mode == CaptureMode::Window {
        if !window_available(&settings.window_hwnd) {
            return None;
        }
        let handle = settings.window_hwnd.parse::<usize>().ok()?;
        let window = CaptureWindow::from_raw_hwnd(handle as *mut std::ffi::c_void);
        let rect = window.rect().ok()?;
        (
            u32::try_from(rect.right - rect.left).ok()?,
            u32::try_from(rect.bottom - rect.top).ok()?,
        )
    } else {
        let monitor = windows_capture::monitor::Monitor::primary().ok()?;
        (monitor.width().ok()?, monitor.height().ok()?)
    };
    let (w, h) = (width & !1, height & !1);
    if w < 16 || h < 16 {
        return None;
    }
    let fps = settings.fps.clamp(1, 240);
    let (video, _) = video_rates(w, h, fps, settings.quality);
    let audio = if settings.record_system || settings.record_mic {
        192_000
    } else {
        0
    };
    let gb = f64::from(video + audio) * 1800.0 / 8_000_000_000.0;
    let available = free_bytes(&settings.folder)
        .map(|b| format!(" · {:.1} GB libres", b as f64 / 1e9))
        .unwrap_or_default();
    Some(format!("≈ {gb:.1} GB por 30 min · {w} × {h} · {fps} FPS{available}").replace('.', ","))
}

struct Writer {
    writer: IMFSinkWriter,
    video: u32,
    audio: Option<u32>,
    _device: Option<ID3D11Device>,
    _manager: Option<IMFDXGIDeviceManager>,
}
impl Writer {
    unsafe fn open(
        path: &Path,
        w: u32,
        h: u32,
        fps: u32,
        quality: Quality,
        audio: bool,
        route: Route<'_>,
    ) -> WinResult<Self> {
        unsafe {
            let device = match route {
                Route::Direct(device) => Some(device.clone()),
                Route::Compatible => {
                    let mut device = None;
                    D3D11CreateDevice(
                        None,
                        D3D_DRIVER_TYPE_HARDWARE,
                        HMODULE::default(),
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                        None,
                        D3D11_SDK_VERSION,
                        Some(&mut device),
                        None,
                        None,
                    )?;
                    Some(device.ok_or_else(null_result)?)
                }
                Route::Software => None,
            };
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 3)?;
            let attrs = attrs.ok_or_else(null_result)?;
            attrs.SetUINT32(
                &MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
                u32::from(device.is_some()),
            )?;
            let manager = if let Some(device) = &device {
                let mut token = 0;
                let mut manager = None;
                MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
                let manager = manager.ok_or_else(null_result)?;
                manager.ResetDevice(device, token)?;
                attrs.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &manager)?;
                Some(manager)
            } else {
                None
            };
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, &attrs)?;
            let output = media(&MFMediaType_Video, &MFVideoFormat_H264)?;
            let (bitrate, peak) = video_rates(w, h, fps, quality);
            output.SetUINT32(&MF_MT_AVG_BITRATE, bitrate)?;
            // A seek must not depend on decoding the entire recording.
            output.SetUINT32(&MF_MT_MAX_KEYFRAME_SPACING, fps)?;
            output.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            {
                let t = &output;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, 2)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, ratio(w, h))?;
                t.SetUINT64(&MF_MT_FRAME_RATE, ratio(fps, 1))?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, ratio(1, 1))?;
            }
            let video = writer.AddStream(&output)?;
            let input = media(&MFMediaType_Video, &MFVideoFormat_RGB32)?;
            input.SetUINT32(&MF_MT_INTERLACE_MODE, 2)?;
            input.SetUINT64(&MF_MT_FRAME_SIZE, ratio(w, h))?;
            input.SetUINT64(&MF_MT_FRAME_RATE, ratio(fps, 1))?;
            input.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, ratio(1, 1))?;
            input.SetUINT32(&MF_MT_DEFAULT_STRIDE, w * 4)?;
            let mut params = None;
            MFCreateAttributes(&mut params, 1)?;
            let params = params.ok_or_else(null_result)?;
            params.SetUINT32(&CODECAPI_AVEncMPVGOPSize, fps)?;
            // The GOP remains mandatory even when a driver rejects VBR.
            let mut variable = None;
            MFCreateAttributes(&mut variable, 4)?;
            let variable = variable.ok_or_else(null_result)?;
            params.CopyAllItems(&variable)?;
            variable.SetUINT32(
                &CODECAPI_AVEncCommonRateControlMode,
                eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32,
            )?;
            variable.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, bitrate)?;
            variable.SetUINT32(&CODECAPI_AVEncCommonMaxBitRate, peak)?;
            if writer.SetInputMediaType(video, &input, &variable).is_err() {
                writer.SetInputMediaType(video, &input, &params)?;
            }
            let audio = if audio {
                let out = media(&MFMediaType_Audio, &MFAudioFormat_AAC)?;
                out.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                out.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48000)?;
                out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24000)?;
                out.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                out.SetUINT32(&MF_MT_AAC_AUDIO_PROFILE_LEVEL_INDICATION, 0x29)?;
                let stream = writer.AddStream(&out)?;
                let input = media(&MFMediaType_Audio, &MFAudioFormat_PCM)?;
                input.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                input.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48000)?;
                input.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
                input.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 192000)?;
                writer.SetInputMediaType(stream, &input, None)?;
                Some(stream)
            } else {
                None
            };
            writer.BeginWriting()?;
            Ok(Self {
                writer,
                video,
                audio,
                _device: device,
                _manager: manager,
            })
        }
    }
}

fn null_result() -> windows::core::Error {
    windows::core::Error::from_hresult(windows::Win32::Foundation::E_POINTER)
}
#[derive(Clone, Copy)]
enum Route<'a> {
    Direct(&'a ID3D11Device),
    Compatible,
    Software,
}
impl Writer {
    fn encoder(&self) -> String {
        if self._device.is_none() {
            return "H.264 · software".into();
        }
        unsafe { self.encoder_name() }.unwrap_or_else(|| "H.264 automático".to_string())
    }
    unsafe fn encoder_name(&self) -> Option<String> {
        unsafe {
            let writer = self.writer.cast::<IMFSinkWriterEx>().ok()?;
            for i in 0..12 {
                let mut category = windows::core::GUID::zeroed();
                let mut transform = None;
                writer
                    .GetTransformForStream(self.video, i, Some(&mut category), &mut transform)
                    .ok()?;
                if category != MFT_CATEGORY_VIDEO_ENCODER {
                    continue;
                }
                let attrs = transform?.GetAttributes().ok()?;
                if let Ok(len) = attrs.GetStringLength(&MFT_FRIENDLY_NAME_Attribute) {
                    let mut buf = vec![0u16; len as usize + 1];
                    if attrs
                        .GetString(&MFT_FRIENDLY_NAME_Attribute, &mut buf, None)
                        .is_ok()
                        && len > 0
                    {
                        return Some(String::from_utf16_lossy(&buf[..len as usize]));
                    }
                }
                if let Ok(id) = attrs.GetGUID(&MFT_TRANSFORM_CLSID_Attribute) {
                    let mut name = windows::core::PWSTR::null();
                    if MFTGetInfo(id, Some(&mut name), None, None, None, None, None).is_ok()
                        && !name.is_null()
                    {
                        let text = name.to_string().ok();
                        windows::Win32::System::Com::CoTaskMemFree(Some(name.0.cast()));
                        return text;
                    }
                }
                if attrs
                    .GetStringLength(&MFT_ENUM_HARDWARE_URL_Attribute)
                    .is_ok()
                {
                    return Some("H.264 por hardware".into());
                }
            }
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    // Generate moving pixels locally, without capturing the desktop or microphone.
    #[test]
    #[ignore = "requires Windows Media Foundation and a D3D11 video device"]
    fn seekable_mp4() {
        let _session = MfSession::new().unwrap();
        let (w, h) = (1920u32, 1140u32);
        for (fps, quality) in [
            (60u32, Quality::Ultra),
            (30, Quality::Ultra),
            (60, Quality::Performance),
            (30, Quality::Performance),
        ] {
            let file =
                std::env::temp_dir().join(format!("CrabCap-seek-{}-{fps}.mp4", std::process::id()));
            assert!(!file.exists());
            let writer = unsafe {
                Writer::open(&file, w, h, fps, quality, true, Route::Compatible).unwrap()
            };
            let mut pixels = vec![48u8; (w * h * 4) as usize];
            let pcm = vec![0u8; (48000 / fps * 4) as usize];
            for frame in 0..(fps * 5) {
                let offset = (frame * 5 % (w - 120)) as usize * 4;
                for row in pixels.chunks_exact_mut(w as usize * 4) {
                    row.fill(48);
                    row[offset..offset + 480].fill(215);
                }
                let t = i64::from(frame) * 10_000_000 / i64::from(fps);
                let dt = i64::from(frame + 1) * 10_000_000 / i64::from(fps) - t;
                unsafe {
                    writer
                        .writer
                        .WriteSample(writer.video, &sample(&pixels, t, dt).unwrap())
                        .unwrap();
                    writer
                        .writer
                        .WriteSample(writer.audio.unwrap(), &sample(&pcm, t, dt).unwrap())
                        .unwrap();
                }
            }
            unsafe {
                writer.writer.Finalize().unwrap();
            }
            drop(writer);
            println!("MP4 {}", file.display());
            // Read only the metadata box. stss stores 1-based random access samples.
            let bytes = fs::read(&file).unwrap();
            let mut offset = 0;
            while &bytes[offset + 4..offset + 8] != b"moov" {
                let size = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap());
                assert!(size > 0);
                offset += if size == 1 {
                    u64::from_be_bytes(bytes[offset + 8..offset + 16].try_into().unwrap()) as usize
                } else {
                    size as usize
                };
            }
            let moov = &bytes[offset..];
            let idx = moov
                .windows(4)
                .position(|s| s == b"stss")
                .expect("missing sync sample index");
            let mut values = moov[idx + 8..]
                .as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(u32::from_be_bytes);
            let n = values.next().unwrap();
            let mut keys: Vec<_> = values.take(n as usize).collect();
            println!("Sync samples at {fps} fps: {keys:?}");
            assert_eq!(keys.first(), Some(&1));
            keys.push(fps * 5 + 1);
            assert!(keys.windows(2).all(|p| p[1] > p[0] && p[1] - p[0] <= fps));
            fs::remove_file(file).unwrap();
        }
    }
}
