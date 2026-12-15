use super::*;
use crate::notice::Notice;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

enum Command {
    Configure(Settings, bool),
    Pause,
    Start(Settings),
    Stop,
    Exit,
}
pub enum Event {
    Preparing,
    Started(Instant),
    Status(String),
    Saving,
    Finished(Result<String, String>),
}
#[derive(Default)]
pub struct Controller {
    pipe: Option<(Sender<Command>, Receiver<Event>, JoinHandle<()>)>,
    last: Option<(Settings, bool)>,
}
impl Controller {
    pub fn sync(&mut self, ctx: &egui::Context, s: &Settings, enabled: bool) {
        if self.pipe.is_none() {
            let (tx, rx) = mpsc::channel();
            let (updates, events) = mpsc::channel();
            let wake = ctx.clone();
            let worker = std::thread::spawn(move || run(rx, updates, wake));
            self.pipe = Some((tx, events, worker));
        }
        if self
            .last
            .as_ref()
            .is_none_or(|(prev, on)| prev != s || *on != enabled)
        {
            self.last = Some((s.clone(), enabled));
            self.send(Command::Configure(s.clone(), enabled));
        }
    }
    fn send(&self, c: Command) {
        if let Some((tx, _, _)) = &self.pipe {
            let _ = tx.send(c);
        }
    }
    pub fn pause(&mut self) {
        self.last = None;
        self.send(Command::Pause);
    }
    pub fn start(&self, s: &Settings) {
        self.send(Command::Start(s.clone()));
    }
    pub fn stop(&self) {
        self.send(Command::Stop);
    }
    pub fn next(&self) -> Option<Event> {
        self.pipe.as_ref()?.1.try_recv().ok()
    }
}
impl Drop for Controller {
    fn drop(&mut self) {
        if let Some((tx, _, worker)) = self.pipe.take() {
            let _ = tx.send(Command::Exit);
            let _ = worker.join();
        }
    }
}
fn run(commands: Receiver<Command>, updates: Sender<Event>, ctx: egui::Context) {
    let notify = |event| {
        let _ = updates.send(event);
        ctx.request_repaint();
    };
    let mut hints = notice::Notifier::default();
    let mut key = shortcut::GlobalKey::default();
    let mut config = None;
    let mut recording: Option<native::Recording> = None;
    let mut started = false;
    let mut last_status = String::new();
    let mut tick = Instant::now();
    loop {
        let mut start = false;
        let mut stop = false;
        let interval = if key.polling() { 8 } else { 24 };
        match commands.recv_timeout(Duration::from_millis(interval)) {
            Ok(Command::Configure(s, active)) => {
                key.set(if active { s.hotkey } else { 0 });
                config = Some(s);
                continue;
            }
            Ok(Command::Pause) => {
                key.set(0);
                continue;
            }
            Ok(Command::Start(s)) => {
                config = Some(s);
                start = true;
            }
            Ok(Command::Stop) => stop = true,
            Ok(Command::Exit) | Err(RecvTimeoutError::Disconnected) => {
                key.set(0);
                if let Some(r) = recording.take() {
                    let _ = r.finish();
                }
                break;
            }
            Err(RecvTimeoutError::Timeout) => {
                if key.pressed() {
                    if recording.is_some() {
                        stop = true;
                    } else {
                        start = true;
                    }
                }
            }
        }
        if start
            && recording.is_none()
            && let Some(s) = &config
        {
            notify(Event::Preparing);
            hints.show(Notice::Preparing);
            match validate_output_folder(&s.folder).and_then(|_| native::Recording::start(s)) {
                Ok(r) => {
                    recording = Some(r);
                    started = false;
                    last_status.clear();
                }
                Err(e) => {
                    hints.show(
                        if s.capture_mode == CaptureMode::Window
                            && !window_available(&s.window_hwnd)
                        {
                            Notice::MissingWindow
                        } else {
                            Notice::Failed
                        },
                    );
                    notify(Event::Finished(Err(e)));
                    continue;
                }
            }
        }
        let Some(r) = recording.as_ref() else {
            continue;
        };
        let ended = r.failed();
        if stop || ended {
            notify(Event::Saving);
            if started {
                hints.show(Notice::Stopping);
            }
            let result = recording.take().unwrap().finish();
            hints.show(if result.is_err() {
                Notice::Failed
            } else if ended {
                Notice::Interrupted
            } else {
                Notice::Saved
            });
            notify(Event::Finished(result));
            // Ignore key presses made while the MP4 was still being finalized.
            let _ = key.pressed();
            continue;
        }
        if !started && r.ready() {
            started = true;
            notify(Event::Started(Instant::now()));
            hints.show(Notice::Recording);
        }
        if started && tick.elapsed() >= Duration::from_millis(300) {
            tick = Instant::now();
            let status = r.status();
            if status != last_status {
                last_status = status;
                notify(Event::Status(last_status.clone()));
            }
        }
    }
}
