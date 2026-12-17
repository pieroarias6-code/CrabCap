use super::*;

pub(super) struct Options {
    folder: PathBuf,
    pub(super) fps: u32,
    quality: Quality,
    pub(super) part_seconds: Option<u64>,
    devices: Vec<(Option<String>, Direction, u16)>,
}
impl Options {
    pub fn new(s: &Settings, fps: u32) -> Self {
        let mut devices = Vec::new();
        if s.record_system {
            devices.push((s.output_device.clone(), Direction::Render, s.pc_volume));
        }
        if s.record_mic {
            devices.push((s.mic_device.clone(), Direction::Capture, s.mic_volume));
        }
        Self {
            folder: s.folder.clone(),
            fps,
            quality: s.quality,
            part_seconds: s.protected.then_some(300),
            devices,
        }
    }
    fn samples(&self, slot: u64) -> u64 {
        slot * 48000 / self.fps as u64
    }
    fn slot(&self, elapsed: Duration) -> u64 {
        (elapsed.as_nanos() * u128::from(self.fps) / 1_000_000_000) as u64
    }
}
fn video(writer: &Writer, pixels: &Pixels, slot: u64, fps: u32) -> WinResult<()> {
    let time = |n: u64| (n * 10_000_000 / u64::from(fps)) as i64;
    let s = pixels.video_sample(time(slot), time(slot + 1) - time(slot))?;
    unsafe { writer.writer.WriteSample(writer.video, &s) }
}
fn publish(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    // MoveFileW fails if another recording already owns the destination.
    if unsafe {
        windows_sys::Win32::Storage::FileSystem::MoveFileW(wide(from).as_ptr(), wide(to).as_ptr())
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

// SAFETY: Each Part is created and consumed only in the process MTA.
// The recording thread holds MfSession for the lifetime of all workers.
// Each worker initializes ComSession before receiving or creating a Part.
// Move exclusive ownership via join or a rendezvous, never share the sink.
// https://learn.microsoft.com/windows/win32/com/multithreaded-apartments
struct MtaPart(Part);
unsafe impl Send for MtaPart {}
struct Prewarm {
    handle: Option<JoinHandle<Option<MtaPart>>>,
    unused: Option<PathBuf>,
}
impl Prewarm {
    fn begin(
        opt: &Options,
        stem: &str,
        number: u64,
        previous: &Writer,
        direct: bool,
        size: (u32, u32),
    ) -> Option<Self> {
        let name = format!("{stem}-parte-{number:03}");
        let path = opt.folder.join(format!("{name}.mp4"));
        let partial = opt.folder.join(format!("{name}.partial.mp4"));
        let unused = partial.clone();
        let device = previous._device.clone();
        let (fps, quality, audio) = (opt.fps, opt.quality, previous.audio.is_some());
        fs::File::create_new(&partial).ok()?;
        let handle = std::thread::Builder::new()
            .name("Preparar siguiente MP4".into())
            .spawn(move || {
                let _com = ComSession::new().ok()?;
                let route = match device.as_ref() {
                    None => Route::Software,
                    Some(d) if direct => Route::Direct(d),
                    Some(_) => Route::Compatible,
                };
                let writer =
                    unsafe { Writer::open(&partial, size.0, size.1, fps, quality, audio, route) }
                        .ok()?;
                Some(MtaPart(Part {
                    writer,
                    partial,
                    path,
                }))
            })
            .ok();
        Some(Self {
            handle,
            unused: Some(unused),
        })
    }
    fn activate(mut self, frame: &Pixels, fps: u32) -> Option<Part> {
        let MtaPart(part) = self.handle.take()?.join().ok()??;
        video(&part.writer, frame, 0, fps).ok()?;
        self.unused.take();
        Some(part)
    }
}
impl Drop for Prewarm {
    fn drop(&mut self) {
        if let Some(t) = self.handle.take() {
            drop(t.join());
        }
        // This placeholder has never received any recording samples.
        if let Some(p) = &self.unused {
            let _ = fs::remove_file(p);
        }
    }
}
// Only one closing job may run while the next file is being encoded.
struct Closing(Option<JoinHandle<Result<PathBuf, String>>>);
impl Closing {
    fn wait(&mut self) -> Result<(), String> {
        if let Some(job) = self.0.take() {
            job.join()
                .map_err(|_| "Falló el cierre de la parte anterior".to_string())??;
        }
        Ok(())
    }
    fn complete(&mut self, part: Part, background: bool) -> Result<PathBuf, String> {
        let prior = self.wait();
        let mut current = part;
        if background && prior.is_ok() {
            let path = current.path.clone();
            let (tx, rx) = std::sync::mpsc::sync_channel::<MtaPart>(0);
            let task = std::thread::Builder::new()
                .name("Cerrar parte de CrabCap".into())
                .spawn(move || {
                    let _com = ComSession::new().map_err(|e| e.to_string())?;
                    let MtaPart(part) = rx.recv().map_err(|e| e.to_string())?;
                    part.finish()
                });
            if let Ok(job) = task {
                match tx.send(MtaPart(current)) {
                    Ok(()) => {
                        self.0 = Some(job);
                        return Ok(path);
                    }
                    Err(std::sync::mpsc::SendError(MtaPart(returned))) => {
                        current = returned;
                        let _ = job.join();
                    }
                }
            }
        }
        let result = current.finish();
        prior?;
        result
    }
}
impl Drop for Closing {
    fn drop(&mut self) {
        let _ = self.wait();
    }
}

struct Part {
    writer: Writer,
    partial: PathBuf,
    path: PathBuf,
}
impl Part {
    fn start(
        shared: &Shared,
        opt: &Options,
        frame: &mut Pixels,
        stem: &str,
        number: u64,
    ) -> Result<Self, String> {
        let name = if opt.part_seconds.is_some() {
            format!("{stem}-parte-{number:03}")
        } else {
            stem.to_string()
        };
        let path = opt.folder.join(format!("{name}.mp4"));
        let partial = opt.folder.join(format!("{name}.partial.mp4"));
        fs::File::create_new(&partial)
            .map_err(|e| format!("No se pudo crear {} ({e})", partial.display()))?;
        let device = frame.device();
        let direct = device
            .as_ref()
            .filter(|_| !shared.cpu.load(Ordering::Acquire))
            .map(Route::Direct);
        let mut errors = Vec::new();
        for route in direct
            .into_iter()
            .chain([Route::Compatible, Route::Software])
        {
            #[cfg(test)]
            if std::env::var_os("CRABCAP_TEST_SOFTWARE_ONLY").is_some()
                && !matches!(route, Route::Software)
            {
                continue;
            }
            if !matches!(route, Route::Direct(_)) {
                shared.cpu.store(true, Ordering::Release);
                frame
                    .download()
                    .map_err(|e| format!("Lectura de la textura ({e})"))?;
            }
            let attempt = (|| -> WinResult<Writer> {
                let writer = unsafe {
                    Writer::open(
                        &partial,
                        frame.width,
                        frame.height,
                        opt.fps,
                        opt.quality,
                        !opt.devices.is_empty(),
                        route,
                    )?
                };
                video(&writer, frame, 0, opt.fps)?;
                // Some drivers report an asynchronous video failure on the first AAC input.
                if let Some(stream) = writer.audio.filter(|_| number == 1) {
                    unsafe {
                        writer
                            .writer
                            .WriteSample(stream, &sample(&[0; 1920], 0, 100_000)?)?;
                    }
                }
                Ok(writer)
            })();
            let label = match route {
                Route::Direct(_) => "DXGI",
                Route::Compatible => "Compatible",
                Route::Software => "CPU",
            };
            match attempt {
                Ok(writer) => {
                    *shared.info.lock().unwrap() = format!("{} · {label}", writer.encoder());
                    if opt.part_seconds.is_some() {
                        shared.part.store(number, Ordering::Release);
                    }
                    return Ok(Self {
                        writer,
                        partial,
                        path,
                    });
                }
                Err(e) => errors.push(format!("{label} ({e})")),
            }
        }
        let _ = fs::remove_file(&partial);
        Err(format!(
            "No se pudo iniciar H.264 en {}. {}",
            path.display(),
            errors.join(" · ")
        ))
    }
    fn finish(self) -> Result<PathBuf, String> {
        let result = unsafe { self.writer.writer.Finalize() };
        drop(self.writer);
        result.map_err(|e| {
            format!(
                "Error al cerrar el MP4 ({e}). Se conservó {}",
                self.partial.display()
            )
        })?;
        if !fs::metadata(&self.partial).is_ok_and(|m| m.len() > 0) {
            return Err(format!(
                "MP4 vacío o inaccesible en {}",
                self.partial.display()
            ));
        }
        publish(&self.partial, &self.path).map_err(|e| {
            format!(
                "No se pudo renombrar el video ({e}). Se conservó {}",
                self.partial.display()
            )
        })?;
        Ok(self.path)
    }
}
fn first_frame(shared: &Shared) -> Result<Pixels, String> {
    let wait = Instant::now();
    loop {
        if shared.stop.load(Ordering::Acquire) {
            return Err("Captura cancelada antes de recibir imagen".into());
        }
        if let Some(frame) = shared.latest.lock().unwrap().take() {
            return Ok(frame);
        }
        if wait.elapsed() >= Duration::from_secs(8) {
            return Err("Windows no entregó imagen. Comprueba que la ventana está visible.".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
pub(super) fn run(shared: &Arc<Shared>, opt: Options) -> Result<String, String> {
    let _mf = MfSession::new().map_err(|e| format!("Media Foundation ({e})"))?;
    let mut frame = first_frame(shared)?;
    let (w, h) = (frame.width, frame.height);
    *shared.size.lock().unwrap() = Some((w, h));
    let mut scratch = Vec::new();
    let mut mixer = sound::Mixer::default();
    let audio_epoch = Instant::now();
    for (id, dir, volume) in &opt.devices {
        mixer.sources.push(Audio::start(
            id.clone(),
            *dir,
            *volume,
            shared.clone(),
            audio_epoch,
        )?);
    }
    let stem = format!("CrabCap-{}-{}", timestamp(), std::process::id());
    let mut number = 1;
    let mut part = Part::start(shared, &opt, &mut frame, &stem, number)?;
    let epoch = Instant::now();
    let origin = (epoch.duration_since(audio_epoch).as_nanos() * 48000 / 1_000_000_000) as u64;
    shared.ready.store(true, Ordering::Release);
    let mut check = epoch;
    let mut start = 0;
    let mut next = 1;
    let mut low = false;
    let mut closing = Closing(None);
    let mut last_warning = String::new();
    loop {
        let base = origin + opt.samples(start);
        let mut cursor = base + if number == 1 { 480 } else { 0 }; // first 10 ms submitted while opening the writer
        let boundary = opt.part_seconds.map(|s| start + s * u64::from(opt.fps));
        let mut prepared = None;
        let mut attempted = false;
        let capture = (|| -> Result<bool, String> {
            loop {
                let elapsed = epoch.elapsed();
                let slot = opt.slot(elapsed);
                let rotate = boundary.is_some_and(|b| slot >= b);
                let stop = shared.stop.load(Ordering::Acquire);
                if !attempted
                    && !stop
                    && !rotate
                    && boundary.is_some_and(|b| b - slot <= u64::from(opt.fps) * 3 / 2)
                {
                    attempted = true;
                    prepared = Prewarm::begin(
                        &opt,
                        &stem,
                        number + 1,
                        &part.writer,
                        !shared.cpu.load(Ordering::Acquire),
                        (w, h),
                    );
                }
                if closing.0.as_ref().is_some_and(|job| job.is_finished()) {
                    closing.wait()?;
                }
                if check.elapsed() >= Duration::from_secs(2) {
                    check = Instant::now();
                    if let Some(bytes) = free_bytes(&opt.folder) {
                        low = bytes < RESERVE;
                        if bytes < 4 * RESERVE {
                            last_warning = "Queda menos de 1 GiB libre".into();
                        } else {
                            last_warning.clear();
                        }
                        shared
                            .low_space
                            .store(bytes < 4 * RESERVE, Ordering::Relaxed);
                    }
                }
                if stop || low || rotate {
                    let end = if rotate { boundary.unwrap() } else { next };
                    mixer.write(&part.writer, base, cursor, origin + opt.samples(end))?;
                    return Ok(rotate && !stop && !low);
                }
                if slot < next {
                    let due = Duration::from_nanos(next * 1_000_000_000 / u64::from(opt.fps));
                    std::thread::sleep(due.saturating_sub(elapsed).min(Duration::from_millis(5)));
                    continue;
                }
                // Encode the current slot once. Preserve real time instead of replaying the backlog.
                shared.skipped.fetch_add(slot - next, Ordering::Relaxed);
                let latest = shared.latest.lock().unwrap().take();
                if let Some(mut new) = latest {
                    if shared.cpu.load(Ordering::Acquire) {
                        new.download().map_err(|e| e.to_string())?;
                    }
                    new.fit(w, h, &mut scratch)
                        .map_err(|e| format!("Adaptar ventana ({e})"))?;
                    std::mem::replace(&mut frame, new).recycle(shared);
                }
                let end = (origin + opt.samples(slot)).saturating_sub(1920);
                if end > cursor {
                    mixer.write(&part.writer, base, cursor, end)?;
                    cursor = end;
                }
                video(&part.writer, &frame, slot - start, opt.fps)
                    .map_err(|e| format!("Video H.264 ({e})"))?;
                next = slot + 1;
            }
        })();
        let rotate_now = matches!(capture, Ok(true)) && !shared.stop.load(Ordering::Acquire);
        let path = closing
            .complete(part, rotate_now)
            .map_err(|close| match &capture {
                Err(e) => format!("{e} · {close}"),
                _ => close,
            })?;
        let rotate = capture.map_err(|e| {
            format!(
                "Grabación interrumpida ({e}). Último archivo cerrado en {}",
                path.display()
            )
        })?;
        if !rotate || !rotate_now {
            closing.wait()?;
            let mut msg = if number == 1 {
                format!("Video guardado en {}", path.display())
            } else {
                format!("{number} partes guardadas en {}", opt.folder.display())
            };
            if low {
                msg = format!("Detenido por poco espacio. {msg}");
            } else if !last_warning.is_empty() {
                msg.push_str(&format!(" · {last_warning}"));
            }
            let missed = shared.skipped.load(Ordering::Relaxed);
            if missed > 0 {
                msg.push_str(&format!(" · {missed} omitidos"));
            }
            msg.push_str(&format!(" · {}", shared.info.lock().unwrap()));
            let warning = shared.warning.lock().unwrap();
            if !warning.is_empty() {
                msg.push_str(&format!(" · {warning}"));
            }
            return Ok(msg);
        }
        start = boundary.unwrap();
        next = start + 1;
        number += 1;
        if let Some(warm) = prepared.and_then(|p: Prewarm| p.activate(&frame, opt.fps)) {
            part = warm;
            shared.part.store(number, Ordering::Release);
        } else {
            closing.wait()?;
            part = Part::start(shared, &opt, &mut frame, &stem, number)
                .map_err(|e| format!("{e}. Última parte guardada en {}", path.display()))?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protected_clips_share_exact_clock() {
        let settings = Settings {
            protected: true,
            ..Default::default()
        };
        for fps in [30, 60] {
            let o = Options::new(&settings, fps);
            assert_eq!(o.part_seconds, Some(300));
            let elapsed = Duration::from_secs(300);
            assert_eq!(o.samples(o.slot(elapsed)), 14_400_000);
            assert_eq!(o.slot(Duration::from_secs(4)), 4 * u64::from(fps));
        }
    }
    #[test]
    fn never_replace_an_existing_video() {
        let dir = std::env::temp_dir().join(format!(
            "CrabCap-publish-{}-{}",
            timestamp(),
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        let a = dir.join("parte.partial.mp4");
        let b = dir.join("parte.mp4");
        fs::write(&a, b"new").unwrap();
        fs::write(&b, b"original").unwrap();
        assert!(publish(&a, &b).is_err());
        assert_eq!(fs::read(&b).unwrap(), b"original");
        assert_eq!(fs::read(&a).unwrap(), b"new");
        fs::remove_file(a).unwrap();
        fs::remove_file(b).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
