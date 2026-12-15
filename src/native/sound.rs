use super::*;
use std::sync::mpsc;
const RATE: u64 = 48_000;
const LIMIT: u64 = RATE * 2;

#[derive(Default)]
struct Timeline {
    first: u64,
    bytes: VecDeque<u8>,
}
impl Timeline {
    fn push(&mut self, data: &mut VecDeque<u8>, now: u64) {
        let count = data.len() as u64 / 4;
        if count == 0 {
            return;
        }
        let end = self.first + self.bytes.len() as u64 / 4;
        let start = now.saturating_sub(count);
        if self.bytes.is_empty() {
            self.first = start;
        } else if start > end + RATE / 25 {
            // Loopback can stop producing packets during silence.
            if start - end >= LIMIT {
                self.bytes.clear();
                self.first = start;
            } else {
                self.bytes
                    .resize(self.bytes.len() + ((start - end) * 4) as usize, 0);
            }
        }
        self.bytes.append(data);
        let excess = (self.bytes.len() as u64 / 4).saturating_sub(LIMIT);
        if excess > 0 {
            self.bytes.drain(..(excess * 4) as usize);
            self.first += excess;
        }
    }
    fn add(&mut self, start: u64, gain: f32, mix: &mut [f32]) {
        let discard = start
            .saturating_sub(self.first)
            .min(self.bytes.len() as u64 / 4);
        self.bytes.drain(..(discard * 4) as usize);
        self.first += discard;
        let offset = self.first.saturating_sub(start) as usize;
        let frames = (self.bytes.len() / 4).min((mix.len() / 2).saturating_sub(offset));
        if frames == 0 {
            return;
        }
        let target = &mut mix[offset * 2..(offset + frames) * 2];
        for value in target {
            let lo = self.bytes.pop_front().unwrap();
            let hi = self.bytes.pop_front().unwrap();
            *value += f32::from(i16::from_le_bytes([lo, hi])) * gain;
        }
        self.first += frames as u64;
    }
}
pub(super) struct Audio {
    timeline: Arc<Mutex<Timeline>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    gain: f32,
}
impl Audio {
    pub fn start(
        id: Option<String>,
        direction: Direction,
        volume: u16,
        shared: Arc<Shared>,
        epoch: Instant,
    ) -> Result<Self, String> {
        let timeline = Arc::new(Mutex::new(Timeline::default()));
        let data = timeline.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let halt = stop.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        let name = if direction == Direction::Capture {
            "micrófono"
        } else {
            "audio del PC"
        };
        let worker = std::thread::Builder::new()
            .name(format!("CrabCap {name}"))
            .spawn(move || {
                let result = (|| -> Result<(), String> {
                    let _com = ComSession::new().map_err(|e| e.to_string())?;
                    let device = selected_or_default(&id, direction)?;
                    let mut client = device.get_iaudioclient().map_err(|e| e.to_string())?;
                    let format = WaveFormat::new(16, 16, SampleType::Int, 48000, 2, None);
                    client
                        .initialize_client(
                            &format,
                            Direction::Capture,
                            StreamMode::PollingShared {
                                autoconvert: true,
                                buffer_duration_hns: 2_000_000,
                            },
                            None,
                        )
                        .map_err(|e| e.to_string())?;
                    let capture = client.get_audiocaptureclient().map_err(|e| e.to_string())?;
                    client.start_stream().map_err(|e| e.to_string())?;
                    let _ = tx.send(Ok(()));
                    let mut packet = VecDeque::with_capacity(8192);
                    while !halt.load(Ordering::Acquire) {
                        for _ in 0..32 {
                            if capture
                                .get_next_packet_size()
                                .map_err(|e| e.to_string())?
                                .unwrap_or(0)
                                == 0
                            {
                                break;
                            }
                            capture
                                .read_from_device_to_deque(&mut packet)
                                .map_err(|e| e.to_string())?;
                        }
                        if !packet.is_empty() {
                            let now = (epoch.elapsed().as_nanos() * u128::from(RATE)
                                / 1_000_000_000) as u64;
                            data.lock().unwrap().push(&mut packet, now);
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    let _ = client.stop_stream();
                    Ok(())
                })();
                if let Err(e) = result {
                    let msg = format!("No se pudo capturar {name} ({e})");
                    *shared.warning.lock().unwrap() = msg.clone();
                    let _ = tx.try_send(Err(msg));
                }
            })
            .map_err(|e| e.to_string())?;
        let source = Self {
            timeline,
            stop,
            worker: Some(worker),
            gain: volume.min(200) as f32 / 100.0,
        };
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|_| format!("Sin respuesta del {name}"))??;
        Ok(source)
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn limit(value: f32) -> i16 {
    let excess = (value.abs() - 28000.).max(0.);
    let level = if excess == 0. {
        value
    } else {
        value.signum() * (28000. + 4767. * excess / (4767. + excess))
    };
    level.round() as i16
}
#[derive(Default)]
pub(super) struct Mixer {
    pub sources: Vec<Audio>,
    mix: Vec<f32>,
    bytes: Vec<u8>,
}
impl Mixer {
    pub fn write(
        &mut self,
        writer: &Writer,
        base: u64,
        mut from: u64,
        end: u64,
    ) -> Result<(), String> {
        let Some(stream) = writer.audio else {
            return Ok(());
        };
        // Send small blocks even after a slow video frame. Use a single 48 kHz clock.
        while from < end {
            let next = (from + 960).min(end);
            self.mix.resize(((next - from) * 2) as usize, 0.);
            self.mix.fill(0.);
            for source in &self.sources {
                source
                    .timeline
                    .lock()
                    .unwrap()
                    .add(from, source.gain, &mut self.mix);
            }
            self.bytes.clear();
            for v in &self.mix {
                self.bytes.extend_from_slice(&limit(*v).to_le_bytes());
            }
            let t = ((from - base) * 10_000_000 / RATE) as i64;
            let dt = ((next - base) * 10_000_000 / RATE) as i64 - t;
            unsafe {
                let s = sample(&self.bytes, t, dt).map_err(|e| e.to_string())?;
                writer
                    .writer
                    .WriteSample(stream, &s)
                    .map_err(|e| format!("Audio AAC ({e})"))?;
            }
            from = next;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gains_keep_stereo_and_limit_peaks() {
        let mut a = Timeline::default();
        let mut b = Timeline::default();
        let mut bytes = VecDeque::from([0xe8, 3, 0x30, 0xf8]);
        a.push(&mut bytes.clone(), 1);
        b.push(&mut bytes, 1);
        let mut out = [0., 0.];
        a.add(0, 0.5, &mut out);
        b.add(0, 1.5, &mut out);
        assert_eq!(out, [2000., -4000.]);
        assert!(limit(90000.) > 30000 && limit(-90000.) < -30000);
    }
    #[test]
    fn stalled_video_keeps_only_recent_audio() {
        let mut t = Timeline::default();
        t.push(&mut VecDeque::from(vec![1; 3 * 48000 * 4]), 144000);
        assert_eq!(t.first, 48000);
        let mut dst = [0.; 4];
        t.add(143999, 1., &mut dst);
        assert_eq!(dst, [257., 257., 0., 0.]);
    }
}
