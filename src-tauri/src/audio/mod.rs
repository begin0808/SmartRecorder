pub mod apps;
pub mod encoder;
pub mod wasapi;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use chrono::Local;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::audio::encoder::{OutputFormat, StreamingEncoder};
use crate::audio::wasapi::{run_capture_loop, run_mic_mix_loop, CaptureTarget};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EnginePhase {
    Idle,
    WaitingForAudio,
    Recording,
    Paused,
}

fn default_mic_gain() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingConfig {
    pub source_mode: String, // "system" | "app" | "mic"
    pub target_pid: Option<u32>,
    pub target_app_name: Option<String>,
    #[serde(default)]
    pub include_mic: bool,
    #[serde(default)]
    pub mic_device_id: Option<String>,
    #[serde(default = "default_mic_gain")]
    pub mic_gain: f32,
    #[serde(default)]
    pub mic_muted: bool,
    #[serde(default)]
    pub auto_stop_mins: u32,
    #[serde(default)]
    pub auto_split_mins: u32,
    pub format: OutputFormat,
    pub output_dir: String,
    pub file_prefix: String,
    pub auto_start_on_audio: bool,
    pub auto_split_on_silence: bool,
    pub silence_threshold_db: f32,
    pub silence_duration_secs: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioTelemetry {
    pub phase: EnginePhase,
    pub rms_db: f32,
    pub peak: f32,
    pub bars: Vec<f32>,
    pub elapsed_secs: f64,
    pub silence_countdown_secs: f32,
    pub timer_remaining_secs: Option<f64>,
    pub next_split_remaining_secs: Option<f64>,
    pub segment_index: u32,
    pub saved_count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSegmentEvent {
    pub path: String,
    pub file_name: String,
    pub duration_secs: f64,
    pub size_bytes: u64,
    pub segment_index: u32,
    pub reason: String, // "auto_split" | "time_split" | "manual_split" | "timer_stop" | "stop"
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatusSnapshot {
    pub phase: EnginePhase,
    pub segment_index: u32,
    pub saved_count: u32,
    pub elapsed_secs: f64,
    pub active_source_label: String,
}

struct SessionRuntime {
    phase: EnginePhase,
    config: RecordingConfig,
    sample_rate: u32,
    segment_index: u32,
    saved_count: u32,
    session_stamp: String,
    active_source_label: String,

    // Pre-roll ring buffer (~350ms) so the first syllable is never clipped in auto-start mode
    pre_roll: VecDeque<f32>,
    // Tracked segment duration for UI status queries
    segment_elapsed_secs: f64,
    // Silence & activation tracking
    consecutive_active_chunks: u32,
    consecutive_silence_samples: usize,
    // Auto-stop countdown timer
    timer_limit_secs: Option<f64>,
    timer_elapsed_secs: f64,
    // Auto-split-by-duration limit (keeps recording seamlessly!)
    split_limit_secs: Option<f64>,
    // Control flags
    manual_split_requested: bool,
}

impl SessionRuntime {
    fn new(config: RecordingConfig) -> Self {
        let initial_phase = if config.auto_start_on_audio {
            EnginePhase::WaitingForAudio
        } else {
            EnginePhase::Recording
        };
        let active_source_label = match config.source_mode.as_str() {
            "mic" => "麥克風".to_string(),
            "app" => {
                let app_name = config
                    .target_app_name
                    .clone()
                    .unwrap_or_else(|| "指定應用程式".to_string());
                if config.include_mic {
                    format!("{app_name} + 麥克風")
                } else {
                    app_name
                }
            }
            _ => {
                if config.include_mic {
                    "全系統聲音 + 麥克風".to_string()
                } else {
                    "全系統聲音".to_string()
                }
            }
        };

        let timer_limit_secs = if config.auto_stop_mins > 0 {
            Some(config.auto_stop_mins as f64 * 60.0)
        } else {
            None
        };
        let split_limit_secs = if config.auto_split_mins > 0 {
            Some(config.auto_split_mins as f64 * 60.0)
        } else {
            None
        };

        Self {
            phase: initial_phase,
            config,
            sample_rate: 48_000,
            segment_index: 1,
            saved_count: 0,
            session_stamp: Local::now().format("%Y%m%d_%H%M%S").to_string(),
            active_source_label,
            pre_roll: VecDeque::with_capacity(48_000 * 2),
            segment_elapsed_secs: 0.0,
            consecutive_active_chunks: 0,
            consecutive_silence_samples: 0,
            timer_limit_secs,
            timer_elapsed_secs: 0.0,
            split_limit_secs,
            manual_split_requested: false,
        }
    }

    fn build_output_path(&self, seg_idx: u32) -> PathBuf {
        let clean_prefix: String = self
            .config
            .file_prefix
            .trim()
            .chars()
            .map(|c| {
                if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let prefix = if clean_prefix.is_empty() {
            "錄音".to_string()
        } else {
            clean_prefix
        };
        let ext = self.config.format.extension();
        let filename = format!("{}_{}_{:02}.{}", prefix, self.session_stamp, seg_idx, ext);
        PathBuf::from(&self.config.output_dir).join(filename)
    }
}

/// Sliding-tail real-time disk streamer.
/// Keeps only the recent few seconds in RAM (for exact trailing-silence trimming)
/// and streams everything older directly into the open MP3/WAV file on disk!
struct SegmentStreamer {
    encoder: Option<StreamingEncoder>,
    tail_buffer: VecDeque<f32>,
    drain_scratch: Vec<f32>,
    committed_samples: usize,
}

impl SegmentStreamer {
    fn new() -> Self {
        Self {
            encoder: None,
            tail_buffer: VecDeque::with_capacity(48_000 * 2 * 4),
            drain_scratch: Vec::with_capacity(16_384),
            committed_samples: 0,
        }
    }

    fn total_samples(&self) -> usize {
        self.committed_samples + self.tail_buffer.len()
    }

    fn elapsed_secs(&self, sample_rate: u32) -> f64 {
        if sample_rate == 0 {
            return 0.0;
        }
        (self.total_samples() as f64) / (sample_rate as f64 * 2.0)
    }

    fn push_and_stream(
        &mut self,
        samples: &[f32],
        tail_cap_samples: usize,
        sample_rate: u32,
        format: OutputFormat,
        path_builder: impl FnOnce() -> PathBuf,
    ) -> Result<(), String> {
        self.tail_buffer.extend(samples.iter().copied());

        // Flush excess older than sliding tail window in ~4096-sample batches straight to disk
        if self.tail_buffer.len() > tail_cap_samples + 4096 {
            let mut to_commit = self.tail_buffer.len() - tail_cap_samples;
            // Keep stereo pair alignment
            to_commit -= to_commit % 2;
            if to_commit > 0 {
                if self.encoder.is_none() {
                    let path = path_builder();
                    self.encoder = Some(StreamingEncoder::create(path, sample_rate, format)?);
                }
                self.drain_scratch.clear();
                self.drain_scratch.extend(self.tail_buffer.drain(0..to_commit));
                if let Some(enc) = self.encoder.as_mut() {
                    enc.write_samples(&self.drain_scratch)?;
                    self.committed_samples += self.drain_scratch.len();
                }
            }
        }
        Ok(())
    }

    fn trim_trailing_silence(&mut self, silence_samples: usize, keep_tail_samples: usize) {
        let mut trim = silence_samples.saturating_sub(keep_tail_samples);
        trim -= trim % 2;
        let actual_trim = trim.min(self.tail_buffer.len());
        let new_len = self.tail_buffer.len() - actual_trim;
        self.tail_buffer.truncate(new_len);
    }

    fn discard(&mut self) {
        if let Some(enc) = self.encoder.take() {
            let path = enc.path().to_path_buf();
            let _ = enc.finalize();
            let _ = std::fs::remove_file(path);
        }
        self.tail_buffer.clear();
        self.committed_samples = 0;
    }

    fn finalize_segment(
        &mut self,
        min_samples: usize,
        sample_rate: u32,
        format: OutputFormat,
        seg_idx: u32,
        reason: &str,
        path_builder: impl FnOnce() -> PathBuf,
    ) -> Result<Option<SavedSegmentEvent>, String> {
        if self.encoder.is_none() && self.total_samples() < min_samples {
            self.tail_buffer.clear();
            self.committed_samples = 0;
            return Ok(None);
        }

        if self.encoder.is_none() {
            let path = path_builder();
            self.encoder = Some(StreamingEncoder::create(path, sample_rate, format)?);
        }

        let mut enc = self.encoder.take().unwrap();
        if !self.tail_buffer.is_empty() {
            self.drain_scratch.clear();
            self.drain_scratch.extend(self.tail_buffer.drain(..));
            if self.drain_scratch.len() % 2 != 0 {
                self.drain_scratch.push(0.0);
            }
            enc.write_samples(&self.drain_scratch)?;
        }

        let path_buf = enc.path().to_path_buf();
        let (size_bytes, duration_secs) = enc.finalize()?;
        self.committed_samples = 0;
        self.tail_buffer.clear();

        let file_name = path_buf
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();

        Ok(Some(SavedSegmentEvent {
            path: path_buf.to_string_lossy().into_owned(),
            file_name,
            duration_secs,
            size_bytes,
            segment_index: seg_idx,
            reason: reason.to_string(),
        }))
    }
}

/// Transparent soft-knee limiter: completely linear below 0.90, smoothly saturates toward ±1.0 above.
#[inline]
fn soft_limit(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.90 {
        x
    } else {
        let excess = a - 0.90;
        let compressed = 0.90 + 0.10 * (excess / (excess + 0.10));
        x.signum() * compressed.min(1.0)
    }
}

pub struct AudioEngine {
    stop_flag: Arc<AtomicBool>,
    mic_muted: Arc<AtomicBool>,
    mic_gain_bits: Arc<AtomicU32>,
    runtime: Arc<Mutex<Option<SessionRuntime>>>,
    last_stop_event: Arc<Mutex<Option<SavedSegmentEvent>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl AudioEngine {
    pub fn new() -> Self {
        Self {
            stop_flag: Arc::new(AtomicBool::new(false)),
            mic_muted: Arc::new(AtomicBool::new(false)),
            mic_gain_bits: Arc::new(AtomicU32::new(1.0f32.to_bits())),
            runtime: Arc::new(Mutex::new(None)),
            last_stop_event: Arc::new(Mutex::new(None)),
            worker: Mutex::new(None),
        }
    }

    pub fn set_mic_live(&self, muted: bool, gain: f32) {
        self.mic_muted.store(muted, Ordering::Relaxed);
        let clamped = gain.clamp(0.0, 2.5);
        self.mic_gain_bits.store(clamped.to_bits(), Ordering::Relaxed);
    }

    pub fn get_status(&self) -> EngineStatusSnapshot {
        let guard = self.runtime.lock();
        if let Some(rt) = guard.as_ref() {
            EngineStatusSnapshot {
                phase: rt.phase,
                segment_index: rt.segment_index,
                saved_count: rt.saved_count,
                elapsed_secs: rt.segment_elapsed_secs,
                active_source_label: rt.active_source_label.clone(),
            }
        } else {
            EngineStatusSnapshot {
                phase: EnginePhase::Idle,
                segment_index: 0,
                saved_count: 0,
                elapsed_secs: 0.0,
                active_source_label: String::new(),
            }
        }
    }

    pub fn start(&self, app: AppHandle, config: RecordingConfig) -> Result<EngineStatusSnapshot, String> {
        if self.runtime.lock().is_some() {
            return Err("目前已在錄音或待命中".to_string());
        }
        if let Some(old_handle) = self.worker.lock().take() {
            let _ = old_handle.join();
        }

        std::fs::create_dir_all(&config.output_dir)
            .map_err(|e| format!("無法建立存檔資料夾: {e}"))?;

        let is_pure_mic = config.source_mode == "mic";
        let mix_mic = !is_pure_mic && config.include_mic;
        let mic_device_id = config.mic_device_id.clone();

        let target = match config.source_mode.as_str() {
            "app" => {
                let pid = config
                    .target_pid
                    .ok_or_else(|| "請先選擇要錄製的應用程式".to_string())?;
                CaptureTarget::Process(pid)
            }
            "mic" => CaptureTarget::Microphone(config.mic_device_id.clone()),
            _ => CaptureTarget::System,
        };

        self.set_mic_live(config.mic_muted, config.mic_gain);

        let rt = SessionRuntime::new(config);
        let initial_snapshot = EngineStatusSnapshot {
            phase: rt.phase,
            segment_index: rt.segment_index,
            saved_count: 0,
            elapsed_secs: 0.0,
            active_source_label: rt.active_source_label.clone(),
        };

        *self.runtime.lock() = Some(rt);
        *self.last_stop_event.lock() = None;
        self.stop_flag.store(false, Ordering::SeqCst);

        let stop_flag = self.stop_flag.clone();
        let mic_muted = self.mic_muted.clone();
        let mic_gain_bits = self.mic_gain_bits.clone();
        let runtime = self.runtime.clone();
        let last_stop_event = self.last_stop_event.clone();
        let app_clone = app.clone();

        let (init_tx, init_rx) = std::sync::mpsc::channel::<Result<(), String>>();

        let handle = std::thread::spawn(move || {
            let mut init_sent = false;
            let mut last_telemetry = Instant::now();
            let mut recent_window: Vec<f32> = Vec::with_capacity(4096);
            let mut mixed_buf: Vec<f32> = Vec::with_capacity(4096);
            let mut pre_roll_flush: Vec<f32> = Vec::with_capacity(48_000);
            let mut streamer = SegmentStreamer::new();
            let mut timer_expired = false;

            let mic_ring: Arc<Mutex<VecDeque<f32>>> =
                Arc::new(Mutex::new(VecDeque::with_capacity(48_000)));
            let mut mic_worker: Option<JoinHandle<()>> = None;

            let res = run_capture_loop(
                target,
                stop_flag.clone(),
                |sr| {
                    if let Some(rt) = runtime.lock().as_mut() {
                        rt.sample_rate = sr;
                    }

                    if mix_mic {
                        let (mic_tx, mic_rx) = std::sync::mpsc::channel::<Result<(), String>>();
                        let stop_mic = stop_flag.clone();
                        let ring_writer = mic_ring.clone();
                        let dev_id = mic_device_id.clone();
                        let max_ring_samples = ((sr as usize) / 4) * 2;

                        let mh = std::thread::spawn(move || {
                            let mut mic_init_sent = false;
                            let mres = run_mic_mix_loop(
                                dev_id,
                                sr,
                                stop_mic,
                                |_| {
                                    if !mic_init_sent {
                                        let _ = mic_tx.send(Ok(()));
                                        mic_init_sent = true;
                                    }
                                },
                                |mic_chunk| {
                                    let mut q = ring_writer.lock();
                                    for &s in mic_chunk {
                                        q.push_back(s);
                                    }
                                    while q.len() > max_ring_samples {
                                        q.pop_front();
                                    }
                                },
                            );
                            if let Err(err) = mres {
                                if !mic_init_sent {
                                    let _ = mic_tx.send(Err(err));
                                }
                            }
                        });

                        match mic_rx.recv_timeout(Duration::from_secs(4)) {
                            Ok(Ok(())) => {
                                mic_worker = Some(mh);
                                if !init_sent {
                                    let _ = init_tx.send(Ok(()));
                                    init_sent = true;
                                }
                            }
                            Ok(Err(e)) => {
                                stop_flag.store(true, Ordering::SeqCst);
                                let _ = mh.join();
                                if !init_sent {
                                    let _ = init_tx.send(Err(e));
                                    init_sent = true;
                                }
                            }
                            Err(_) => {
                                stop_flag.store(true, Ordering::SeqCst);
                                let _ = mh.join();
                                if !init_sent {
                                    let _ = init_tx.send(Err("麥克風啟動逾時".to_string()));
                                    init_sent = true;
                                }
                            }
                        }
                    } else if !init_sent {
                        let _ = init_tx.send(Ok(()));
                        init_sent = true;
                    }
                },
                |raw_chunk| {
                    let muted = mic_muted.load(Ordering::Relaxed);
                    let gain = f32::from_bits(mic_gain_bits.load(Ordering::Relaxed));

                    let chunk: &[f32] = if is_pure_mic {
                        mixed_buf.clear();
                        mixed_buf.reserve(raw_chunk.len());
                        if muted {
                            mixed_buf.resize(raw_chunk.len(), 0.0);
                        } else {
                            for &s in raw_chunk {
                                mixed_buf.push(soft_limit(s * gain));
                            }
                        }
                        &mixed_buf
                    } else if mix_mic {
                        mixed_buf.clear();
                        mixed_buf.reserve(raw_chunk.len());
                        let mut q = mic_ring.lock();
                        if muted {
                            let drain_n = raw_chunk.len().min(q.len());
                            q.drain(0..drain_n);
                            mixed_buf.extend_from_slice(raw_chunk);
                        } else {
                            for &sys_s in raw_chunk {
                                let mic_s = q.pop_front().unwrap_or(0.0);
                                mixed_buf.push(soft_limit(sys_s + mic_s * gain));
                            }
                        }
                        &mixed_buf
                    } else {
                        raw_chunk
                    };

                    let (rms_db, peak) = compute_levels(chunk);

                    recent_window.extend_from_slice(chunk);
                    if recent_window.len() > 4096 {
                        let excess = recent_window.len() - 4096;
                        recent_window.drain(0..excess);
                    }

                    let mut saved_events: Vec<SavedSegmentEvent> = Vec::new();
                    let mut error_msg: Option<String> = None;
                    let mut telemetry_to_emit: Option<AudioTelemetry> = None;

                    {
                        let mut guard = runtime.lock();
                        if let Some(rt) = guard.as_mut() {
                            let sr = rt.sample_rate;
                            let fmt = rt.config.format;
                            let threshold = rt.config.silence_threshold_db;
                            let pre_roll_max = ((sr as f32 * 0.35) as usize) * 2;
                            let tail_cap_secs = if rt.config.auto_split_on_silence {
                                rt.config.silence_duration_secs + 0.5
                            } else {
                                0.5
                            };
                            let tail_cap_samples = ((tail_cap_secs * sr as f32) as usize) * 2;

                            // 1. Handle Manual Split request
                            if rt.manual_split_requested {
                                rt.manual_split_requested = false;
                                let min_manual = ((sr as f32 * 0.25) as usize) * 2;
                                let seg_idx = rt.segment_index;
                                match streamer.finalize_segment(
                                    min_manual,
                                    sr,
                                    fmt,
                                    seg_idx,
                                    "manual_split",
                                    || rt.build_output_path(seg_idx),
                                ) {
                                    Ok(Some(ev)) => {
                                        rt.segment_index += 1;
                                        rt.saved_count += 1;
                                        rt.consecutive_silence_samples = 0;
                                        rt.segment_elapsed_secs = 0.0;
                                        saved_events.push(ev);
                                    }
                                    Ok(None) => {}
                                    Err(e) => error_msg = Some(e),
                                }
                            }

                            // 2. Main State Machine
                            match rt.phase {
                                EnginePhase::WaitingForAudio => {
                                    if rt.timer_limit_secs.is_some() {
                                        rt.timer_elapsed_secs +=
                                            (chunk.len() as f64) / (sr as f64 * 2.0);
                                    }
                                    for &s in chunk {
                                        rt.pre_roll.push_back(s);
                                    }
                                    while rt.pre_roll.len() > pre_roll_max {
                                        rt.pre_roll.pop_front();
                                    }

                                    if rms_db >= threshold {
                                        rt.consecutive_active_chunks += 1;
                                        if rt.consecutive_active_chunks >= 2 || rms_db >= threshold + 4.0 {
                                            rt.phase = EnginePhase::Recording;
                                            rt.consecutive_active_chunks = 0;
                                            rt.consecutive_silence_samples = 0;
                                            pre_roll_flush.clear();
                                            pre_roll_flush.extend(rt.pre_roll.drain(..));
                                            let seg_idx = rt.segment_index;
                                            if let Err(e) = streamer.push_and_stream(
                                                &pre_roll_flush,
                                                tail_cap_samples,
                                                sr,
                                                fmt,
                                                || rt.build_output_path(seg_idx),
                                            ) {
                                                error_msg = Some(e);
                                            }
                                        }
                                    } else {
                                        rt.consecutive_active_chunks = 0;
                                    }
                                }
                                EnginePhase::Recording => {
                                    if rt.timer_limit_secs.is_some() {
                                        rt.timer_elapsed_secs +=
                                            (chunk.len() as f64) / (sr as f64 * 2.0);
                                    }

                                    let seg_idx = rt.segment_index;
                                    if let Err(e) = streamer.push_and_stream(
                                        chunk,
                                        tail_cap_samples,
                                        sr,
                                        fmt,
                                        || rt.build_output_path(seg_idx),
                                    ) {
                                        error_msg = Some(e);
                                    }

                                    rt.segment_elapsed_secs = streamer.elapsed_secs(sr);

                                    // 2a. Automatic Time-Based Split & Continue (seamless!)
                                    if let Some(split_limit) = rt.split_limit_secs {
                                        if rt.segment_elapsed_secs >= split_limit {
                                            let seg_idx = rt.segment_index;
                                            let min_samples = ((sr as f32 * 0.5) as usize) * 2;
                                            match streamer.finalize_segment(
                                                min_samples,
                                                sr,
                                                fmt,
                                                seg_idx,
                                                "time_split",
                                                || rt.build_output_path(seg_idx),
                                            ) {
                                                Ok(Some(ev)) => {
                                                    rt.segment_index += 1;
                                                    rt.saved_count += 1;
                                                    rt.consecutive_silence_samples = 0;
                                                    rt.segment_elapsed_secs = 0.0;
                                                    saved_events.push(ev);
                                                }
                                                Ok(None) => {}
                                                Err(e) => error_msg = Some(e),
                                            }
                                        }
                                    }

                                    // 2b. Silence-Based Auto-Split (for BAND voice messages, etc.)
                                    if rt.config.auto_split_on_silence {
                                        if rms_db < threshold {
                                            rt.consecutive_silence_samples += chunk.len();
                                            let silence_secs = (rt.consecutive_silence_samples as f32)
                                                / (sr as f32 * 2.0);
                                            if silence_secs >= rt.config.silence_duration_secs {
                                                let keep_tail = ((sr as f32 * 0.25) as usize) * 2;
                                                streamer.trim_trailing_silence(
                                                    rt.consecutive_silence_samples,
                                                    keep_tail,
                                                );

                                                let min_samples = ((sr as f32 * 0.8) as usize) * 2;
                                                let seg_idx = rt.segment_index;
                                                if streamer.total_samples() >= min_samples {
                                                    match streamer.finalize_segment(
                                                        min_samples,
                                                        sr,
                                                        fmt,
                                                        seg_idx,
                                                        "auto_split",
                                                        || rt.build_output_path(seg_idx),
                                                    ) {
                                                        Ok(Some(ev)) => {
                                                            rt.segment_index += 1;
                                                            rt.saved_count += 1;
                                                            saved_events.push(ev);
                                                        }
                                                        Ok(None) => {}
                                                        Err(e) => error_msg = Some(e),
                                                    }
                                                } else {
                                                    streamer.discard();
                                                }

                                                rt.consecutive_silence_samples = 0;
                                                rt.segment_elapsed_secs = 0.0;
                                                rt.pre_roll.clear();
                                                rt.phase = EnginePhase::WaitingForAudio;
                                            }
                                        } else {
                                            rt.consecutive_silence_samples = 0;
                                        }
                                    }
                                }
                                EnginePhase::Paused | EnginePhase::Idle => {}
                            }

                            // 3. Check Auto-Stop Countdown Timer
                            let timer_remaining_secs = rt.timer_limit_secs.map(|limit| {
                                let rem = (limit - rt.timer_elapsed_secs).max(0.0);
                                if rem <= 0.0 {
                                    timer_expired = true;
                                    stop_flag.store(true, Ordering::SeqCst);
                                }
                                rem
                            });

                            let next_split_remaining_secs = rt.split_limit_secs.map(|limit| {
                                (limit - rt.segment_elapsed_secs).max(0.0)
                            });

                            if last_telemetry.elapsed() >= Duration::from_millis(33) {
                                last_telemetry = Instant::now();
                                let bars = compute_waveform_bars(&recent_window, 32);
                                let silence_countdown = if rt.phase == EnginePhase::Recording
                                    && rt.config.auto_split_on_silence
                                    && rt.consecutive_silence_samples > 0
                                {
                                    let s_secs = (rt.consecutive_silence_samples as f32)
                                        / (sr as f32 * 2.0);
                                    (rt.config.silence_duration_secs - s_secs).max(0.0)
                                } else {
                                    0.0
                                };
                                telemetry_to_emit = Some(AudioTelemetry {
                                    phase: rt.phase,
                                    rms_db,
                                    peak,
                                    bars,
                                    elapsed_secs: rt.segment_elapsed_secs,
                                    silence_countdown_secs: silence_countdown,
                                    timer_remaining_secs,
                                    next_split_remaining_secs,
                                    segment_index: rt.segment_index,
                                    saved_count: rt.saved_count,
                                });
                            }
                        }
                    }

                    for ev in saved_events {
                        let _ = app_clone.emit("segment-saved", ev);
                    }
                    if let Some(err) = error_msg {
                        let _ = app_clone.emit("engine-error", err);
                    }
                    if let Some(t) = telemetry_to_emit {
                        let _ = app_clone.emit("audio-telemetry", t);
                    }
                },
            );

            // Ensure secondary mic thread stops cleanly
            stop_flag.store(true, Ordering::SeqCst);
            if let Some(mh) = mic_worker.take() {
                let _ = mh.join();
            }

            // Unified finalization on BOTH manual stop and auto-stop timer expiry!
            let maybe_rt = runtime.lock().take();
            if let Some(rt) = maybe_rt {
                let sr = rt.sample_rate;
                if rt.config.auto_split_on_silence && rt.consecutive_silence_samples > 0 {
                    let keep_tail = ((sr as f32 * 0.25) as usize) * 2;
                    streamer.trim_trailing_silence(rt.consecutive_silence_samples, keep_tail);
                }
                let min_samples = ((sr as f32 * 0.25) as usize) * 2;
                let reason = if timer_expired { "timer_stop" } else { "stop" };
                let seg_idx = rt.segment_index;
                match streamer.finalize_segment(
                    min_samples,
                    sr,
                    rt.config.format,
                    seg_idx,
                    reason,
                    || rt.build_output_path(seg_idx),
                ) {
                    Ok(Some(ev)) => {
                        *last_stop_event.lock() = Some(ev.clone());
                        let _ = app_clone.emit("segment-saved", ev);
                    }
                    Ok(None) => {}
                    Err(err) => {
                        let _ = app_clone.emit("engine-error", err);
                    }
                }
            } else {
                streamer.discard();
            }

            if timer_expired {
                let _ = app_clone.emit("timer-auto-stopped", ());
            }

            let _ = app_clone.emit(
                "audio-telemetry",
                AudioTelemetry {
                    phase: EnginePhase::Idle,
                    rms_db: -80.0,
                    peak: 0.0,
                    bars: vec![0.0; 32],
                    elapsed_secs: 0.0,
                    silence_countdown_secs: 0.0,
                    timer_remaining_secs: None,
                    next_split_remaining_secs: None,
                    segment_index: 0,
                    saved_count: 0,
                },
            );

            if let Err(err) = res {
                if !init_sent {
                    let _ = init_tx.send(Err(err.clone()));
                } else {
                    let _ = app_clone.emit("engine-error", err);
                }
            }
        });

        match init_rx.recv_timeout(Duration::from_secs(6)) {
            Ok(Ok(())) => {
                *self.worker.lock() = Some(handle);
                Ok(initial_snapshot)
            }
            Ok(Err(e)) => {
                let _ = handle.join();
                *self.runtime.lock() = None;
                Err(e)
            }
            Err(_) => {
                self.stop_flag.store(true, Ordering::SeqCst);
                let _ = handle.join();
                *self.runtime.lock() = None;
                Err("音訊引擎啟動逾時".to_string())
            }
        }
    }

    pub fn pause(&self) -> Result<(), String> {
        let mut guard = self.runtime.lock();
        let rt = guard.as_mut().ok_or_else(|| "目前沒有進行中的錄音".to_string())?;
        if rt.phase == EnginePhase::Recording || rt.phase == EnginePhase::WaitingForAudio {
            rt.phase = EnginePhase::Paused;
        }
        Ok(())
    }

    pub fn resume(&self) -> Result<(), String> {
        let mut guard = self.runtime.lock();
        let rt = guard.as_mut().ok_or_else(|| "目前沒有進行中的錄音".to_string())?;
        if rt.phase == EnginePhase::Paused {
            rt.phase = EnginePhase::Recording;
            rt.consecutive_silence_samples = 0;
        }
        Ok(())
    }

    pub fn request_manual_split(&self) -> Result<(), String> {
        let mut guard = self.runtime.lock();
        let rt = guard.as_mut().ok_or_else(|| "目前沒有進行中的錄音".to_string())?;
        if rt.phase == EnginePhase::Recording || rt.phase == EnginePhase::Paused {
            rt.manual_split_requested = true;
            if rt.phase == EnginePhase::Paused {
                rt.phase = EnginePhase::Recording;
            }
        }
        Ok(())
    }

    pub fn stop(&self, _app: &AppHandle) -> Result<Option<SavedSegmentEvent>, String> {
        self.stop_flag.store(true, Ordering::SeqCst);

        if let Some(handle) = self.worker.lock().take() {
            let _ = handle.join();
        }

        // Worker thread already finalized & emitted events cleanly
        Ok(self.last_stop_event.lock().take())
    }
}

fn compute_levels(samples: &[f32]) -> (f32, f32) {
    if samples.is_empty() {
        return (-80.0, 0.0);
    }
    let mut sum_sq: f64 = 0.0;
    let mut peak: f32 = 0.0;
    for &s in samples {
        let a = s.abs();
        if a > peak {
            peak = a;
        }
        sum_sq += (s as f64) * (s as f64);
    }
    let rms = (sum_sq / samples.len() as f64).sqrt() as f32;
    let rms_db = if rms <= 1e-5 {
        -80.0
    } else {
        (20.0 * rms.log10()).clamp(-80.0, 0.0)
    };
    (rms_db, peak.clamp(0.0, 1.0))
}

fn compute_waveform_bars(samples: &[f32], num_bars: usize) -> Vec<f32> {
    if samples.is_empty() || num_bars == 0 {
        return vec![0.0; num_bars];
    }
    let chunk_size = (samples.len() / num_bars).max(1);
    let mut bars = Vec::with_capacity(num_bars);
    for i in 0..num_bars {
        let start = i * chunk_size;
        let end = ((i + 1) * chunk_size).min(samples.len());
        if start >= samples.len() {
            bars.push(0.0);
            continue;
        }
        let mut sum_sq: f32 = 0.0;
        for &s in &samples[start..end] {
            sum_sq += s * s;
        }
        let rms = (sum_sq / (end - start) as f32).sqrt();
        let boosted = (rms * 3.8).powf(0.72).clamp(0.0, 1.0);
        bars.push(boosted);
    }
    bars
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn test_recording_config_json_deserialization() {
        let json = r#"{
            "sourceMode": "app",
            "targetPid": 1234,
            "targetAppName": "Google Chrome",
            "includeMic": true,
            "micDeviceId": null,
            "micGain": 1.25,
            "micMuted": false,
            "autoStopMins": 120,
            "autoSplitMins": 60,
            "format": "mp3_192",
            "outputDir": "C:\\Users\\test\\Music\\Sonara",
            "filePrefix": "BAND",
            "autoStartOnAudio": true,
            "autoSplitOnSilence": true,
            "silenceThresholdDb": -45,
            "silenceDurationSecs": 3.0
        }"#;
        let cfg: RecordingConfig =
            serde_json::from_str(json).expect("RecordingConfig JSON parse failed");
        assert_eq!(cfg.format, OutputFormat::Mp3192);
        assert_eq!(cfg.auto_stop_mins, 120);
        assert_eq!(cfg.auto_split_mins, 60);
    }

    #[test]
    fn test_streaming_segment_writer_and_tail_trim() {
        let sr = 48_000u32;
        let tmp = std::env::temp_dir().join("sonara_stream_test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let mut streamer = SegmentStreamer::new();
        let tail_cap = ((3.5 * sr as f32) as usize) * 2;
        let out_path = tmp.join("streamed_01.mp3");

        // Feed 5 seconds of 440Hz tone in 100ms chunks (forcing real-time disk streaming past tail_cap!)
        let chunk_frames = (sr / 10) as usize;
        let mut chunk = Vec::with_capacity(chunk_frames * 2);
        for sec10 in 0..50 {
            chunk.clear();
            for f in 0..chunk_frames {
                let idx = sec10 * chunk_frames + f;
                let t = idx as f32 / sr as f32;
                let s = (2.0 * PI * 440.0 * t).sin() * 0.35;
                chunk.push(s);
                chunk.push(s);
            }
            streamer
                .push_and_stream(&chunk, tail_cap, sr, OutputFormat::Mp3192, || {
                    out_path.clone()
                })
                .unwrap();
        }

        // Verify disk streaming already started while recording (RAM stayed bounded!)
        assert!(streamer.encoder.is_some(), "Should have started streaming to disk!");
        assert!(streamer.committed_samples > 0);
        assert!(streamer.tail_buffer.len() <= tail_cap + 4096);

        // Feed 3 seconds of silence and trim it back to 0.25s tail
        let silence_chunk = vec![0.0f32; chunk_frames * 2];
        for _ in 0..30 {
            streamer
                .push_and_stream(&silence_chunk, tail_cap, sr, OutputFormat::Mp3192, || {
                    out_path.clone()
                })
                .unwrap();
        }
        let silence_samples = (sr as usize) * 3 * 2;
        let keep_tail = ((sr as f32 * 0.25) as usize) * 2;
        streamer.trim_trailing_silence(silence_samples, keep_tail);

        let ev = streamer
            .finalize_segment(sr as usize, sr, OutputFormat::Mp3192, 1, "auto_split", || {
                out_path.clone()
            })
            .unwrap()
            .expect("Expected saved event");

        println!(
            "Streamed MP3 OK: {} ({:.2}s, {} bytes)",
            ev.file_name, ev.duration_secs, ev.size_bytes
        );
        // Should be ~5.25s (5s tone + 0.25s trimmed silence tail), NOT 8.0s!
        assert!(
            ev.duration_secs > 5.0 && ev.duration_secs < 5.6,
            "Unexpected duration: {}",
            ev.duration_secs
        );
        assert!(ev.size_bytes > 100_000);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
