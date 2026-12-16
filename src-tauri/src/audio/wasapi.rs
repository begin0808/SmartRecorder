use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::core::{implement, Interface, HRESULT, PCWSTR, PROPVARIANT};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, ActivateAudioInterfaceAsync,
    IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, DEVICE_STATE_ACTIVE,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::Media::KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE};
use windows::Win32::Media::Multimedia::{KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, WAVE_FORMAT_IEEE_FLOAT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IAgileObject, BLOB,
    CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;

const WAVE_FORMAT_PCM_TAG: u16 = 1;

#[repr(C)]
struct RawBlobPropVariant {
    vt: u16,
    w_reserved1: u16,
    w_reserved2: u16,
    w_reserved3: u16,
    blob: BLOB,
}

const _: () = assert!(
    std::mem::size_of::<RawBlobPropVariant>() == std::mem::size_of::<PROPVARIANT>()
);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MicDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone)]
pub enum CaptureTarget {
    System,
    Process(u32),
    Microphone(Option<String>),
}

#[derive(Debug, Clone, Copy)]
enum SampleFormat {
    Float32,
    Int16,
    Int32,
}

pub fn list_mic_devices() -> Result<Vec<MicDeviceInfo>, String> {
    unsafe {
        let com_hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let need_uninit = com_hr.is_ok();

        let result = (|| -> Result<Vec<MicDeviceInfo>, String> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("無法建立音訊裝置枚舉器: {e}"))?;

            let default_id: Option<String> = enumerator
                .GetDefaultAudioEndpoint(eCapture, eConsole)
                .ok()
                .and_then(|dev| dev.GetId().ok())
                .and_then(|pwstr| {
                    let s = pwstr.to_string().ok();
                    CoTaskMemFree(Some(pwstr.as_ptr() as *const std::ffi::c_void));
                    s
                });

            let collection = enumerator
                .EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)
                .map_err(|e| format!("無法列舉麥克風裝置: {e}"))?;
            let count = collection
                .GetCount()
                .map_err(|e| format!("無法讀取麥克風數量: {e}"))?;

            let mut devices = Vec::new();
            for i in 0..count {
                let Ok(dev) = collection.Item(i) else {
                    continue;
                };
                let Ok(id_pwstr) = dev.GetId() else {
                    continue;
                };
                let id = id_pwstr.to_string().unwrap_or_default();
                CoTaskMemFree(Some(id_pwstr.as_ptr() as *const std::ffi::c_void));
                if id.is_empty() {
                    continue;
                }

                let name = dev
                    .OpenPropertyStore(STGM_READ)
                    .ok()
                    .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName).ok())
                    .map(|prop| prop.to_string())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("麥克風 #{}", i + 1));

                let is_default = default_id.as_deref() == Some(id.as_str());
                devices.push(MicDeviceInfo {
                    id,
                    name,
                    is_default,
                });
            }

            devices.sort_by(|a, b| {
                b.is_default
                    .cmp(&a.is_default)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });

            Ok(devices)
        })();

        if need_uninit {
            CoUninitialize();
        }
        result
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler, IAgileObject)]
struct ProcessLoopbackHandler {
    event: HANDLE,
    result: Mutex<Option<Result<IAudioClient, String>>>,
}

impl windows::Win32::System::Com::IAgileObject_Impl for ProcessLoopbackHandler_Impl {}

impl IActivateAudioInterfaceCompletionHandler_Impl for ProcessLoopbackHandler_Impl {
    fn ActivateCompleted(
        &self,
        activateoperation: Option<&IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let outcome = (|| -> Result<IAudioClient, String> {
            let op = activateoperation.ok_or_else(|| "Missing activation operation".to_string())?;
            let mut hr_activate = HRESULT(0);
            let mut unknown = None;
            unsafe {
                op.GetActivateResult(&mut hr_activate, &mut unknown)
                    .map_err(|e| format!("GetActivateResult 失敗: {e}"))?;
            }
            hr_activate
                .ok()
                .map_err(|e| format!("應用程式內錄啟動失敗（請確認目標視窗仍在執行）: {e}"))?;
            let unk = unknown.ok_or_else(|| "無法取得音訊介面".to_string())?;
            unk.cast::<IAudioClient>()
                .map_err(|e| format!("無法轉換為 IAudioClient: {e}"))
        })();

        if let Ok(mut guard) = self.result.lock() {
            *guard = Some(outcome);
        }
        unsafe {
            let _ = SetEvent(self.event);
        }
        Ok(())
    }
}

unsafe fn activate_process_loopback_client(pid: u32) -> Result<IAudioClient, String> {
    let event = CreateEventW(None, false, false, PCWSTR::null())
        .map_err(|e| format!("CreateEventW 失敗: {e}"))?;

    let handler_impl = ProcessLoopbackHandler {
        event,
        result: Mutex::new(None),
    };
    let handler: IActivateAudioInterfaceCompletionHandler = handler_impl.into();

    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };

    let raw_prop = RawBlobPropVariant {
        vt: VT_BLOB.0,
        w_reserved1: 0,
        w_reserved2: 0,
        w_reserved3: 0,
        blob: BLOB {
            cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
            pBlobData: &mut params as *mut AUDIOCLIENT_ACTIVATION_PARAMS as *mut u8,
        },
    };

    let _async_op = ActivateAudioInterfaceAsync(
        VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        &IAudioClient::IID,
        Some(&raw_prop as *const RawBlobPropVariant as *const PROPVARIANT),
        &handler,
    )
    .map_err(|e| {
        let _ = CloseHandle(event);
        format!("ActivateAudioInterfaceAsync 失敗（需 Windows 10 2004 / Windows 11 以上）: {e}")
    })?;

    let wait_res = WaitForSingleObject(event, 5000);
    let _ = CloseHandle(event);

    if wait_res != WAIT_OBJECT_0 {
        return Err("等待應用程式音訊介面啟動逾時".to_string());
    }

    let impl_ref: &ProcessLoopbackHandler = windows::core::AsImpl::as_impl(&handler);
    let res = impl_ref
        .result
        .lock()
        .map_err(|_| "Lock poisoned".to_string())?
        .take()
        .ok_or_else(|| "未收到啟動結果".to_string())?;
    res
}

unsafe fn open_mic_device(
    enumerator: &IMMDeviceEnumerator,
    device_id: Option<&str>,
) -> Result<IMMDevice, String> {
    if let Some(id) = device_id.filter(|s| !s.trim().is_empty()) {
        let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
        if let Ok(dev) = enumerator.GetDevice(PCWSTR(wide.as_ptr())) {
            return Ok(dev);
        }
    }
    enumerator
        .GetDefaultAudioEndpoint(eCapture, eConsole)
        .map_err(|e| format!("找不到可用的麥克風裝置（請確認已連接麥克風並允許存取）: {e}"))
}

unsafe fn init_mic_audio_client(
    device_id: Option<&str>,
    desired_sr: u32,
) -> Result<(IAudioClient, u32, u16, SampleFormat), String> {
    let enumerator: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            .map_err(|e| format!("無法建立音訊裝置枚舉器: {e}"))?;
    let device = open_mic_device(&enumerator, device_id)?;
    let client: IAudioClient = device
        .Activate(CLSCTX_ALL, None)
        .map_err(|e| format!("無法啟用麥克風音訊客戶端: {e}"))?;

    // Try requesting exact stereo f32 @ desired_sr via Windows WASAPI high-quality SRC
    let wfex = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
        nChannels: 2,
        nSamplesPerSec: desired_sr,
        nAvgBytesPerSec: desired_sr * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };

    let auto_res = client.Initialize(
        AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
        2_000_000,
        0,
        &wfex,
        None,
    );

    if auto_res.is_ok() {
        return Ok((client, desired_sr, 2, SampleFormat::Float32));
    }

    // Fallback: re-activate and initialize with the device's native mix format
    let client_fb: IAudioClient = device
        .Activate(CLSCTX_ALL, None)
        .map_err(|e| format!("無法啟用麥克風音訊客戶端: {e}"))?;
    let mix_ptr = client_fb
        .GetMixFormat()
        .map_err(|e| format!("無法取得麥克風音訊格式: {e}"))?;
    let fmt_info = detect_format(&*mix_ptr);
    let init_res = client_fb.Initialize(
        AUDCLNT_SHAREMODE_SHARED,
        0,
        2_000_000,
        0,
        mix_ptr,
        None,
    );
    CoTaskMemFree(Some(mix_ptr as *const _ as *const std::ffi::c_void));
    init_res.map_err(|e| format!("麥克風錄音初始化失敗: {e}"))?;
    let (sr, ch, sf) = fmt_info?;
    Ok((client_fb, sr, ch, sf))
}

fn detect_format(wfex: &WAVEFORMATEX) -> Result<(u32, u16, SampleFormat), String> {
    let sample_rate = wfex.nSamplesPerSec;
    let channels = wfex.nChannels;
    let bits = wfex.wBitsPerSample;
    let tag = wfex.wFormatTag;

    let sample_fmt = if tag == WAVE_FORMAT_IEEE_FLOAT as u16 {
        SampleFormat::Float32
    } else if tag == WAVE_FORMAT_PCM_TAG {
        match bits {
            16 => SampleFormat::Int16,
            32 => SampleFormat::Int32,
            _ => return Err(format!("不支援的 PCM 位元深度: {bits}")),
        }
    } else if tag == WAVE_FORMAT_EXTENSIBLE as u16 {
        let ext = unsafe { &*(wfex as *const WAVEFORMATEX as *const WAVEFORMATEXTENSIBLE) };
        let sub = ext.SubFormat;
        if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT {
            SampleFormat::Float32
        } else if sub == KSDATAFORMAT_SUBTYPE_PCM {
            match bits {
                16 => SampleFormat::Int16,
                32 => SampleFormat::Int32,
                _ => return Err(format!("不支援的 Extensible PCM 位元深度: {bits}")),
            }
        } else {
            return Err("不支援的系統音訊格式".to_string());
        }
    } else {
        return Err(format!("不支援的音訊格式標籤: {tag}"));
    };

    Ok((sample_rate, channels, sample_fmt))
}

fn convert_packet_to_stereo_f32(
    data_ptr: *const u8,
    num_frames: usize,
    channels: usize,
    fmt: SampleFormat,
    is_silent: bool,
    out: &mut Vec<f32>,
) {
    out.clear();
    out.reserve(num_frames * 2);

    if is_silent || data_ptr.is_null() {
        out.resize(num_frames * 2, 0.0);
        return;
    }

    let read_sample = |frame: usize, ch: usize| -> f32 {
        let idx = frame * channels + ch;
        unsafe {
            match fmt {
                SampleFormat::Float32 => *(data_ptr as *const f32).add(idx),
                SampleFormat::Int16 => (*(data_ptr as *const i16).add(idx) as f32) / 32768.0,
                SampleFormat::Int32 => (*(data_ptr as *const i32).add(idx) as f32) / 2147483648.0,
            }
        }
    };

    for f in 0..num_frames {
        match channels {
            0 => {
                out.push(0.0);
                out.push(0.0);
            }
            1 => {
                let s = read_sample(f, 0);
                out.push(s);
                out.push(s);
            }
            2 => {
                out.push(read_sample(f, 0));
                out.push(read_sample(f, 1));
            }
            _ => {
                let fl = read_sample(f, 0);
                let fr = read_sample(f, 1);
                let center = if channels >= 3 {
                    read_sample(f, 2) * 0.707
                } else {
                    0.0
                };
                out.push((fl + center).clamp(-1.0, 1.0));
                out.push((fr + center).clamp(-1.0, 1.0));
            }
        }
    }
}

/// Simple linear stereo resampler used only if a mic driver refuses WASAPI AUTOCONVERTPCM.
fn resample_stereo_linear(input: &[f32], src_sr: u32, dst_sr: u32, out: &mut Vec<f32>) {
    out.clear();
    if src_sr == dst_sr || input.len() < 2 {
        out.extend_from_slice(input);
        return;
    }
    let src_frames = input.len() / 2;
    let dst_frames = ((src_frames as f64) * (dst_sr as f64) / (src_sr as f64)).round() as usize;
    out.reserve(dst_frames * 2);
    for i in 0..dst_frames {
        let pos = (i as f64) * (src_sr as f64) / (dst_sr as f64);
        let idx0 = (pos.floor() as usize).min(src_frames.saturating_sub(1));
        let idx1 = (idx0 + 1).min(src_frames.saturating_sub(1));
        let frac = (pos - idx0 as f64) as f32;
        let l = input[idx0 * 2] * (1.0 - frac) + input[idx1 * 2] * frac;
        let r = input[idx0 * 2 + 1] * (1.0 - frac) + input[idx1 * 2 + 1] * frac;
        out.push(l);
        out.push(r);
    }
}

/// Dedicated microphone capture loop targeting `desired_sr` (used for mixing with System/App).
pub fn run_mic_mix_loop<FInit, FSamples>(
    device_id: Option<String>,
    desired_sr: u32,
    stop_flag: Arc<AtomicBool>,
    mut on_init: FInit,
    mut on_samples: FSamples,
) -> Result<(), String>
where
    FInit: FnMut(u32),
    FSamples: FnMut(&[f32]),
{
    unsafe {
        let com_hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let need_uninit = com_hr.is_ok();

        let result = (|| -> Result<(), String> {
            let (audio_client, actual_sr, channels, sample_fmt) =
                init_mic_audio_client(device_id.as_deref(), desired_sr)?;
            let capture_client: IAudioCaptureClient = audio_client
                .GetService()
                .map_err(|e| format!("無法取得麥克風 IAudioCaptureClient: {e}"))?;
            audio_client
                .Start()
                .map_err(|e| format!("無法啟動麥克風錄音: {e}"))?;

            on_init(desired_sr);

            let mut stereo_buf: Vec<f32> = Vec::with_capacity(4096);
            let mut resampled_buf: Vec<f32> = Vec::with_capacity(4096);

            while !stop_flag.load(Ordering::Relaxed) {
                loop {
                    let packet_len = capture_client.GetNextPacketSize().unwrap_or(0);
                    if packet_len == 0 {
                        break;
                    }
                    let mut data_ptr: *mut u8 = std::ptr::null_mut();
                    let mut num_frames: u32 = 0;
                    let mut flags: u32 = 0;

                    if capture_client
                        .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                        .is_ok()
                    {
                        let is_silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
                        convert_packet_to_stereo_f32(
                            data_ptr,
                            num_frames as usize,
                            channels as usize,
                            sample_fmt,
                            is_silent,
                            &mut stereo_buf,
                        );
                        let _ = capture_client.ReleaseBuffer(num_frames);
                        if !stereo_buf.is_empty() {
                            if actual_sr == desired_sr {
                                on_samples(&stereo_buf);
                            } else {
                                resample_stereo_linear(
                                    &stereo_buf,
                                    actual_sr,
                                    desired_sr,
                                    &mut resampled_buf,
                                );
                                on_samples(&resampled_buf);
                            }
                        }
                    } else {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(8));
            }

            let _ = audio_client.Stop();
            Ok(())
        })();

        if need_uninit {
            CoUninitialize();
        }
        result
    }
}

/// Runs the blocking WASAPI capture loop until `stop_flag` becomes true.
/// Calls `on_init(sample_rate)` once initialized, then `on_samples(&[f32])` with stereo interleaved f32 frames.
pub fn run_capture_loop<FInit, FSamples>(
    target: CaptureTarget,
    stop_flag: Arc<AtomicBool>,
    mut on_init: FInit,
    mut on_samples: FSamples,
) -> Result<(), String>
where
    FInit: FnMut(u32),
    FSamples: FnMut(&[f32]),
{
    unsafe {
        let com_hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let need_uninit = com_hr.is_ok();

        let result = (|| -> Result<(), String> {
            let (audio_client, sample_rate, channels, sample_fmt, is_loopback) = match target {
                CaptureTarget::System => {
                    let enumerator: IMMDeviceEnumerator =
                        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                            .map_err(|e| format!("無法建立音訊裝置枚舉器: {e}"))?;
                    let device = enumerator
                        .GetDefaultAudioEndpoint(eRender, eConsole)
                        .map_err(|e| format!("找不到預設播放裝置: {e}"))?;
                    let client: IAudioClient = device
                        .Activate(CLSCTX_ALL, None)
                        .map_err(|e| format!("無法啟用系統音訊客戶端: {e}"))?;
                    let mix_ptr = client
                        .GetMixFormat()
                        .map_err(|e| format!("無法取得系統音訊格式: {e}"))?;
                    let fmt_info = detect_format(&*mix_ptr);
                    let init_res = client.Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        AUDCLNT_STREAMFLAGS_LOOPBACK,
                        2_000_000,
                        0,
                        mix_ptr,
                        None,
                    );
                    CoTaskMemFree(Some(mix_ptr as *const _ as *const std::ffi::c_void));
                    init_res.map_err(|e| format!("系統內錄初始化失敗: {e}"))?;
                    let (sr, ch, sf) = fmt_info?;
                    (client, sr, ch, sf, true)
                }
                CaptureTarget::Process(pid) => {
                    let client = activate_process_loopback_client(pid)?;
                    let sr: u32 = 48_000;
                    let ch: u16 = 2;
                    let wfex = WAVEFORMATEX {
                        wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
                        nChannels: ch,
                        nSamplesPerSec: sr,
                        nAvgBytesPerSec: sr * (ch as u32) * 4,
                        nBlockAlign: ch * 4,
                        wBitsPerSample: 32,
                        cbSize: 0,
                    };
                    client
                        .Initialize(
                            AUDCLNT_SHAREMODE_SHARED,
                            AUDCLNT_STREAMFLAGS_LOOPBACK
                                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                            2_000_000,
                            0,
                            &wfex,
                            None,
                        )
                        .map_err(|e| format!("應用程式內錄初始化失敗: {e}"))?;
                    (client, sr, ch, SampleFormat::Float32, true)
                }
                CaptureTarget::Microphone(ref device_id) => {
                    let (client, sr, ch, sf) =
                        init_mic_audio_client(device_id.as_deref(), 48_000)?;
                    (client, sr, ch, sf, false)
                }
            };

            let capture_client: IAudioCaptureClient = audio_client
                .GetService()
                .map_err(|e| format!("無法取得 IAudioCaptureClient: {e}"))?;

            audio_client
                .Start()
                .map_err(|e| format!("無法啟動音訊擷取: {e}"))?;

            on_init(sample_rate);

            let mut stereo_buf: Vec<f32> = Vec::with_capacity(4096);
            let mut silent_buf: Vec<f32> = Vec::new();
            let mut last_tick = Instant::now();

            while !stop_flag.load(Ordering::Relaxed) {
                let mut got_packet = false;

                loop {
                    let packet_len = capture_client.GetNextPacketSize().unwrap_or(0);
                    if packet_len == 0 {
                        break;
                    }

                    let mut data_ptr: *mut u8 = std::ptr::null_mut();
                    let mut num_frames: u32 = 0;
                    let mut flags: u32 = 0;

                    if capture_client
                        .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                        .is_ok()
                    {
                        got_packet = true;
                        let is_silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
                        convert_packet_to_stereo_f32(
                            data_ptr,
                            num_frames as usize,
                            channels as usize,
                            sample_fmt,
                            is_silent,
                            &mut stereo_buf,
                        );
                        let _ = capture_client.ReleaseBuffer(num_frames);
                        if !stereo_buf.is_empty() {
                            on_samples(&stereo_buf);
                        }
                    } else {
                        break;
                    }
                }

                let now = Instant::now();
                let elapsed = now.duration_since(last_tick);
                last_tick = now;

                // WASAPI Loopback yields zero packets during silence; feed wall-clock silence frames
                // so silence-detection auto-split and recording timers remain accurate!
                if is_loopback && !got_packet {
                    let secs = elapsed.as_secs_f64().min(0.05);
                    let frames = (secs * sample_rate as f64).round() as usize;
                    if frames > 0 {
                        silent_buf.clear();
                        silent_buf.resize(frames * 2, 0.0);
                        on_samples(&silent_buf);
                    }
                }

                std::thread::sleep(Duration::from_millis(10));
            }

            let _ = audio_client.Stop();
            Ok(())
        })();

        if need_uninit {
            CoUninitialize();
        }
        result
    }
}
