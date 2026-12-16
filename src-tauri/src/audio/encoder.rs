use std::fs::File;
use std::io::{BufWriter, Write};
use std::mem::MaybeUninit;
use std::path::{Path, PathBuf};

use mp3lame_encoder::{Bitrate, Builder, FlushNoGap, InterleavedPcm, Quality};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum OutputFormat {
    #[serde(rename = "mp3_192", alias = "mp3192")]
    Mp3192,
    #[serde(rename = "mp3_320", alias = "mp3320")]
    Mp3320,
    #[serde(rename = "wav")]
    Wav,
}

impl OutputFormat {
    pub fn extension(self) -> &'static str {
        match self {
            OutputFormat::Mp3192 | OutputFormat::Mp3320 => "mp3",
            OutputFormat::Wav => "wav",
        }
    }
}

#[inline]
fn f32_to_i16(s: f32) -> i16 {
    let clamped = s.clamp(-1.0, 1.0);
    (clamped * 32767.0).round() as i16
}

enum StreamingBackend {
    Wav(hound::WavWriter<BufWriter<File>>),
    Mp3 {
        encoder: mp3lame_encoder::Encoder,
        file: BufWriter<File>,
        pcm_chunk: Vec<i16>,
        mp3_out: Vec<MaybeUninit<u8>>,
    },
}

/// Real-time streaming audio file writer.
/// Encodes and flushes audio continuously to disk so RAM usage stays tiny (< 5 MB)
/// even across multi-hour recordings, and data is safely persisted periodically.
pub struct StreamingEncoder {
    path: PathBuf,
    sample_rate: u32,
    total_frames: u64,
    frames_since_flush: u64,
    backend: StreamingBackend,
}

const STREAM_CHUNK_FRAMES: usize = 8_192;

impl StreamingEncoder {
    pub fn create(path: PathBuf, sample_rate: u32, format: OutputFormat) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("無法建立輸出資料夾: {e}"))?;
        }

        let backend = match format {
            OutputFormat::Wav => {
                let spec = hound::WavSpec {
                    channels: 2,
                    sample_rate,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                };
                let writer = hound::WavWriter::create(&path, spec)
                    .map_err(|e| format!("建立 WAV 檔案失敗: {e}"))?;
                StreamingBackend::Wav(writer)
            }
            OutputFormat::Mp3192 | OutputFormat::Mp3320 => {
                let bitrate = if format == OutputFormat::Mp3320 {
                    Bitrate::Kbps320
                } else {
                    Bitrate::Kbps192
                };
                let mut builder =
                    Builder::new().ok_or_else(|| "無法初始化 LAME MP3 編碼器".to_string())?;
                builder
                    .set_num_channels(2)
                    .map_err(|e| format!("設定聲道數失敗: {e:?}"))?;
                builder
                    .set_sample_rate(sample_rate)
                    .map_err(|e| format!("設定取樣率失敗: {e:?}"))?;
                builder
                    .set_brate(bitrate)
                    .map_err(|e| format!("設定位元率失敗: {e:?}"))?;
                builder
                    .set_quality(Quality::Best)
                    .map_err(|e| format!("設定音質失敗: {e:?}"))?;

                let encoder = builder
                    .build()
                    .map_err(|e| format!("建立 MP3 編碼器失敗: {e:?}"))?;
                let file = File::create(&path).map_err(|e| format!("建立 MP3 檔案失敗: {e}"))?;
                let mp3_out = vec![
                    MaybeUninit::uninit();
                    mp3lame_encoder::max_required_buffer_size(STREAM_CHUNK_FRAMES) + 8192
                ];

                StreamingBackend::Mp3 {
                    encoder,
                    file: BufWriter::with_capacity(64 * 1024, file),
                    pcm_chunk: Vec::with_capacity(STREAM_CHUNK_FRAMES * 2),
                    mp3_out,
                }
            }
        };

        Ok(Self {
            path,
            sample_rate,
            total_frames: 0,
            frames_since_flush: 0,
            backend,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn write_samples(&mut self, stereo_f32: &[f32]) -> Result<(), String> {
        if stereo_f32.is_empty() {
            return Ok(());
        }
        let frames = (stereo_f32.len() / 2) as u64;

        match &mut self.backend {
            StreamingBackend::Wav(writer) => {
                for &s in stereo_f32 {
                    writer
                        .write_sample(f32_to_i16(s))
                        .map_err(|e| format!("寫入 WAV 樣本失敗: {e}"))?;
                }
            }
            StreamingBackend::Mp3 {
                encoder,
                file,
                pcm_chunk,
                mp3_out,
            } => {
                let chunk_samples = STREAM_CHUNK_FRAMES * 2;
                for slice in stereo_f32.chunks(chunk_samples) {
                    pcm_chunk.clear();
                    pcm_chunk.extend(slice.iter().map(|&s| f32_to_i16(s)));
                    if pcm_chunk.len() % 2 != 0 {
                        pcm_chunk.push(0);
                    }
                    let written = encoder
                        .encode(InterleavedPcm(pcm_chunk), mp3_out)
                        .map_err(|e| format!("MP3 串流編碼錯誤: {e:?}"))?;
                    if written > 0 {
                        let bytes = unsafe {
                            std::slice::from_raw_parts(mp3_out.as_ptr() as *const u8, written)
                        };
                        file.write_all(bytes)
                            .map_err(|e| format!("寫入 MP3 檔案失敗: {e}"))?;
                    }
                }
            }
        }

        self.total_frames += frames;
        self.frames_since_flush += frames;

        // Flush OS buffers roughly every 2 seconds for crash resilience
        if self.frames_since_flush >= (self.sample_rate as u64) * 2 {
            self.frames_since_flush = 0;
            self.flush_disk()?;
        }

        Ok(())
    }

    fn flush_disk(&mut self) -> Result<(), String> {
        match &mut self.backend {
            StreamingBackend::Wav(writer) => {
                writer.flush().map_err(|e| format!("同步 WAV 失敗: {e}"))
            }
            StreamingBackend::Mp3 { file, .. } => {
                file.flush().map_err(|e| format!("同步 MP3 失敗: {e}"))
            }
        }
    }

    pub fn finalize(self) -> Result<(u64, f64), String> {
        let dur_secs = (self.total_frames as f64) / (self.sample_rate.max(1) as f64);

        match self.backend {
            StreamingBackend::Wav(writer) => {
                writer
                    .finalize()
                    .map_err(|e| format!("完成 WAV 寫入失敗: {e}"))?;
            }
            StreamingBackend::Mp3 {
                mut encoder,
                mut file,
                mut mp3_out,
                ..
            } => {
                let flushed = encoder
                    .flush::<FlushNoGap>(&mut mp3_out)
                    .map_err(|e| format!("MP3 結尾寫入失敗: {e:?}"))?;
                if flushed > 0 {
                    let bytes = unsafe {
                        std::slice::from_raw_parts(mp3_out.as_ptr() as *const u8, flushed)
                    };
                    file.write_all(bytes)
                        .map_err(|e| format!("寫入 MP3 結尾失敗: {e}"))?;
                }
                file.flush()
                    .map_err(|e| format!("同步 MP3 檔案失敗: {e}"))?;
            }
        }

        let meta = std::fs::metadata(&self.path)
            .map_err(|e| format!("讀取檔案大小失敗: {e}"))?;
        Ok((meta.len(), dur_secs))
    }
}

/// Convenience one-shot encoder built on top of `StreamingEncoder` (also used by unit tests).
#[allow(dead_code)]
pub fn encode_audio_file(
    path: &Path,
    samples_stereo_f32: &[f32],
    sample_rate: u32,
    format: OutputFormat,
) -> Result<u64, String> {
    let mut enc = StreamingEncoder::create(path.to_path_buf(), sample_rate, format)?;
    enc.write_samples(samples_stereo_f32)?;
    let (size, _) = enc.finalize()?;
    Ok(size)
}
