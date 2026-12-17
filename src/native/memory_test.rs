//! Manual regression test. The only capture target is a temporary Win32 label.
use super::*;
use std::ptr::null_mut;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

#[test]
#[ignore = "requires an interactive Windows desktop and recording hardware"]
fn repeated_window_recordings_release_state() {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    let (done, shutdown) = std::sync::mpsc::channel::<()>();
    let target = std::thread::spawn(move || unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!("CrabCap - RAM test"),
            WS_POPUP | WS_VISIBLE,
            12,
            12,
            640,
            360,
            null_mut(),
            null_mut(),
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        assert!(!hwnd.is_null());
        sender.send(hwnd as usize).unwrap();
        let mut msg = MSG::default();
        let mut phase = false;
        while matches!(
            shutdown.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        ) {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            SetWindowTextW(
                hwnd,
                if phase {
                    w!("CrabCap - RAM test")
                } else {
                    w!("CrabCap - RAM test ...")
                },
            );
            phase = !phase;
            std::thread::sleep(Duration::from_millis(32));
        }
        DestroyWindow(hwnd);
    });
    let folder = std::env::temp_dir().join(format!(
        "CrabCap-ram-{}-{}",
        std::process::id(),
        timestamp()
    ));
    fs::create_dir(&folder).unwrap();
    let settings = Settings {
        capture_mode: CaptureMode::Window,
        window_hwnd: receiver
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .to_string(),
        record_mic: false,
        record_system: false,
        folder: folder.clone(),
        fps: 30,
        ..Default::default()
    };
    let diagnostic = std::env::var_os("CRABCAP_MEMORY_DIAGNOSTIC").is_some();
    if diagnostic {
        // Isolate capture and its GPU resources from the encoder and MP4 sink.
        for cycle in 1..=8 {
            let shared = Arc::new(Shared::default());
            let window = CaptureWindow::from_raw_hwnd(
                settings.window_hwnd.parse::<usize>().unwrap() as *mut std::ffi::c_void,
            );
            let capture = Handler::start_free_threaded(CaptureSettings::new(
                window,
                CursorCaptureSettings::Default,
                DrawBorderSettings::Default,
                SecondaryWindowSettings::Default,
                MinimumUpdateIntervalSettings::Default,
                DirtyRegionSettings::Default,
                ColorFormat::Bgra8,
                (shared.clone(), settings.fps),
            ))
            .unwrap();
            std::thread::sleep(Duration::from_millis(650));
            capture.stop().unwrap();
            assert!(shared.latest.lock().unwrap().is_some());
            drop(shared);
            std::thread::sleep(Duration::from_millis(650));
            println!("Cycle capture {cycle}");
        }
    }
    let keep_mf = std::env::var_os("CRABCAP_MEMORY_MF")
        .is_some()
        .then(|| MfSession::new().unwrap());
    for cycle in 1..=12 {
        let recording = Recording::start(&settings).unwrap();
        let weak = Arc::downgrade(&recording.shared);
        let start = Instant::now();
        while !recording.ready() && !recording.failed() && start.elapsed() < Duration::from_secs(12)
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(1000));
        let result = recording.finish().unwrap();
        std::thread::sleep(Duration::from_millis(750));
        println!(
            "Cycle {cycle}, references {}, {result}",
            weak.strong_count()
        );
        assert_eq!(weak.strong_count(), 0);
        let entries = fs::read_dir(&folder)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(entries.len(), 1);
        let file = &entries[0];
        assert!(file.file_name().to_string_lossy().ends_with(".mp4"));
        assert!(file.metadata().unwrap().len() > 0);
        fs::remove_file(file.path()).unwrap();
    }
    drop(keep_mf);
    if diagnostic {
        std::thread::sleep(Duration::from_secs(20));
    }
    fs::remove_dir(folder).unwrap();
    drop(done);
    target.join().unwrap();
}
