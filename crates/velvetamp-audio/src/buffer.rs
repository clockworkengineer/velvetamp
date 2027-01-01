use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle, Thread};
use std::time::{Duration, Instant};

use rodio::Source;
use rodio::source::SeekError;

/// Lock-free SPSC ring buffer storing `f32` PCM samples via `AtomicU32` bit-patterns (100% safe Rust).
struct PcmRingBuffer {
    slots: Box<[AtomicU32]>,
    mask: usize,
    head: AtomicUsize, // consumer read cursor
    tail: AtomicUsize, // producer write cursor
}

impl PcmRingBuffer {
    fn new(min_samples: usize) -> Self {
        let cap = min_samples.max(4096).next_power_of_two();
        let slots: Vec<AtomicU32> = (0..cap).map(|_| AtomicU32::new(0)).collect();
        Self {
            slots: slots.into_boxed_slice(),
            mask: cap - 1,
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    #[inline]
    fn capacity(&self) -> usize {
        self.mask + 1
    }

    #[inline]
    fn available_read(&self) -> usize {
        let tail = self.tail.load(Ordering::Acquire);
        let head = self.head.load(Ordering::Relaxed);
        tail.wrapping_sub(head)
    }

    #[inline]
    fn available_write(&self) -> usize {
        let head = self.head.load(Ordering::Acquire);
        let tail = self.tail.load(Ordering::Relaxed);
        self.capacity().saturating_sub(tail.wrapping_sub(head))
    }

    #[inline]
    fn push(&self, sample: f32) -> bool {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail.wrapping_sub(head) >= self.capacity() {
            return false;
        }
        self.slots[tail & self.mask].store(sample.to_bits(), Ordering::Relaxed);
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        true
    }

    #[inline]
    fn pop(&self) -> Option<f32> {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head == tail {
            return None;
        }
        let bits = self.slots[head & self.mask].load(Ordering::Relaxed);
        self.head.store(head.wrapping_add(1), Ordering::Release);
        Some(f32::from_bits(bits))
    }

    fn clear(&self) {
        let tail = self.tail.load(Ordering::Relaxed);
        self.head.store(tail, Ordering::Release);
    }
}

type SeekRequest = (Duration, mpsc::Sender<Result<(), SeekError>>);

struct SharedControl {
    ring: PcmRingBuffer,
    eof: AtomicBool,
    stop: AtomicBool,
    seek_pending: AtomicBool,
    seek_req: Mutex<Option<SeekRequest>>,
}

/// Decouples disk I/O and audio decoding onto a dedicated background producer thread feeding
/// a ~2-3 second lock-free PCM ring buffer so the real-time OS audio callback never stalls
/// under heavy CPU or disk load.
pub struct BufferedSource {
    control: Arc<SharedControl>,
    producer_thread: Thread,
    _handle: Option<JoinHandle<()>>,
    channels: u16,
    sample_rate: u32,
    total_duration: Option<Duration>,
    wake_countdown: u16,
}

impl BufferedSource {
    /// Spawns a background decoder thread with at least `buffer_secs` seconds of PCM lookahead.
    pub fn new<S>(source: S, buffer_secs: f32) -> Self
    where
        S: Source<Item = f32> + Send + 'static,
    {
        let channels = source.channels().max(1);
        let sample_rate = source.sample_rate().max(8_000);
        let total_duration = source.total_duration();

        let target_samples = ((sample_rate as f32) * (channels as f32) * buffer_secs.max(0.5)) as usize;
        let control = Arc::new(SharedControl {
            ring: PcmRingBuffer::new(target_samples),
            eof: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            seek_pending: AtomicBool::new(false),
            seek_req: Mutex::new(None),
        });

        let producer_ctrl = Arc::clone(&control);
        let handle = thread::Builder::new()
            .name("velvetamp-decoder".to_string())
            .spawn(move || run_producer(source, producer_ctrl))
            .expect("failed to spawn velvetamp decoder thread");

        let producer_thread = handle.thread().clone();

        // Pre-fill ~120ms of audio before playback begins so the first frames never underrun.
        let prefill_target = ((sample_rate as usize) * (channels as usize) / 8).min(control.ring.capacity() / 2);
        let deadline = Instant::now() + Duration::from_millis(200);
        while control.ring.available_read() < prefill_target
            && !control.eof.load(Ordering::Acquire)
            && Instant::now() < deadline
        {
            thread::sleep(Duration::from_millis(2));
        }

        Self {
            control,
            producer_thread,
            _handle: Some(handle),
            channels,
            sample_rate,
            total_duration,
            wake_countdown: 0,
        }
    }
}

impl Drop for BufferedSource {
    fn drop(&mut self) {
        self.control.stop.store(true, Ordering::Release);
        self.producer_thread.unpark();
    }
}

fn run_producer<S>(mut source: S, ctrl: Arc<SharedControl>)
where
    S: Source<Item = f32> + Send + 'static,
{
    let batch_size = 1024;
    let mut pending_sample: Option<f32> = None;

    while !ctrl.stop.load(Ordering::Acquire) {
        // Handle seek requests promptly.
        if ctrl.seek_pending.load(Ordering::Acquire) {
            let req = ctrl.seek_req.lock().ok().and_then(|mut g| g.take());
            if let Some((pos, ack)) = req {
                ctrl.ring.clear();
                pending_sample = None;
                let res = source.try_seek(pos);
                ctrl.eof.store(false, Ordering::Release);
                ctrl.seek_pending.store(false, Ordering::Release);
                let _ = ack.send(res);
                continue;
            }
            ctrl.seek_pending.store(false, Ordering::Release);
        }

        if ctrl.eof.load(Ordering::Acquire) {
            thread::park_timeout(Duration::from_millis(15));
            continue;
        }

        if ctrl.ring.available_write() < batch_size {
            thread::park_timeout(Duration::from_millis(4));
            continue;
        }

        let mut pushed = 0usize;
        while pushed < batch_size {
            if ctrl.stop.load(Ordering::Relaxed) || ctrl.seek_pending.load(Ordering::Relaxed) {
                break;
            }
            let sample = match pending_sample.take() {
                Some(s) => s,
                None => match source.next() {
                    Some(s) => s,
                    None => {
                        ctrl.eof.store(true, Ordering::Release);
                        break;
                    }
                },
            };
            if !ctrl.ring.push(sample) {
                pending_sample = Some(sample);
                break;
            }
            pushed += 1;
        }
    }
}

impl Iterator for BufferedSource {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if let Some(sample) = self.control.ring.pop() {
            // Wake producer periodically (not on every sample) when buffer dips below 75% full.
            if self.wake_countdown == 0 {
                self.wake_countdown = 2048;
                if self.control.ring.available_read() < (self.control.ring.capacity() * 3) / 4
                    && !self.control.eof.load(Ordering::Relaxed)
                {
                    self.producer_thread.unpark();
                }
            } else {
                self.wake_countdown -= 1;
            }
            return Some(sample);
        }

        if self.control.eof.load(Ordering::Acquire) {
            // Double-check ring after observing EOF so we never drop the last samples.
            self.control.ring.pop()
        } else {
            // Extreme underrun guard: wake producer and emit silence rather than terminating playback.
            self.producer_thread.unpark();
            Some(0.0)
        }
    }
}

impl Source for BufferedSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total_duration
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let (ack_tx, ack_rx) = mpsc::channel();
        if let Ok(mut guard) = self.control.seek_req.lock() {
            *guard = Some((pos, ack_tx));
        }
        self.control.seek_pending.store(true, Ordering::Release);
        self.producer_thread.unpark();

        match ack_rx.recv_timeout(Duration::from_secs(2)) {
            Ok(res) => {
                // Brief pre-fill after seek for crisp, glitch-free resume.
                let prefill = ((self.sample_rate as usize) * (self.channels as usize) / 16)
                    .min(self.control.ring.capacity() / 2);
                let deadline = Instant::now() + Duration::from_millis(80);
                while self.control.ring.available_read() < prefill
                    && !self.control.eof.load(Ordering::Acquire)
                    && Instant::now() < deadline
                {
                    thread::sleep(Duration::from_millis(1));
                }
                res
            }
            Err(_) => Err(SeekError::NotSupported {
                underlying_source: "BufferedSource seek timed out",
            }),
        }
    }
}
