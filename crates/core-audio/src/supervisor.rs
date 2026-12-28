use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use core_common::{AudioEvent, AudioFault};
use crossbeam_channel::{Receiver, Sender, bounded};
use tracing::{debug, info, warn};

use crate::capture::{AudioSource, CpalCapture};
use crate::error::AudioError;
use crate::resample::MonoResampler;
use crate::segmenter::{SegmentEvent, Segmenter, SegmenterConfig};
use crate::vad::{TwoStageVad, VAD_FRAME_MS, VAD_FRAME_SAMPLES, Vad};

/// Thời gian im lặng tuyệt đối (RMS == 0.0) liên tục để coi stream là "câm" và khởi động lại.
const SILENT_STREAM_LIMIT_MS: u32 = 10_000;
/// Đuôi mute sau khi kết thúc TTS/beep để chống tự nghe chính mình (ADR-05).
const FEEDBACK_TAIL_MS: u64 = 150;
/// Backoff khởi đầu và tối đa khi khôi phục micro (mục 5.1).
const BACKOFF_MIN_MS: u64 = 250;
const BACKOFF_MAX_MS: u64 = 4_000;

/// Cờ chia sẻ chống tự nghe chính mình (half-duplex) giữa UI feedback và `dsp-vad`.
#[derive(Debug)]
pub struct FeedbackMute {
    epoch: Instant,
    playing: AtomicBool,
    mute_until_ms: AtomicU64,
}

impl Default for FeedbackMute {
    fn default() -> Self {
        Self::new()
    }
}

impl FeedbackMute {
    #[must_use]
    pub fn new() -> Self {
        Self {
            epoch: Instant::now(),
            playing: AtomicBool::new(false),
            mute_until_ms: AtomicU64::new(0),
        }
    }

    pub fn begin_playback(&self) {
        self.playing.store(true, Ordering::Release);
    }

    pub fn end_playback(&self) {
        let now_ms = self.epoch.elapsed().as_millis() as u64;
        self.mute_until_ms
            .store(now_ms.saturating_add(FEEDBACK_TAIL_MS), Ordering::Release);
        self.playing.store(false, Ordering::Release);
    }

    /// Tạm tắt đầu vào trong `duration_ms + 150 ms` đuôi (phù hợp cho âm beep bất đồng bộ).
    pub fn mute_for_ms(&self, duration_ms: u64) {
        if duration_ms == 0 {
            return;
        }
        let now_ms = self.epoch.elapsed().as_millis() as u64;
        let target = now_ms
            .saturating_add(duration_ms)
            .saturating_add(FEEDBACK_TAIL_MS);
        self.mute_until_ms.fetch_max(target, Ordering::Release);
    }

    #[must_use]
    pub fn is_muted(&self) -> bool {
        if self.playing.load(Ordering::Acquire) {
            return true;
        }
        let until = self.mute_until_ms.load(Ordering::Acquire);
        if until == 0 {
            return false;
        }
        (self.epoch.elapsed().as_millis() as u64) < until
    }
}

/// Cấu hình cho `AudioSupervisor`.
#[derive(Debug, Clone)]
pub struct SupervisorConfig {
    pub device_id: String,
    pub fallback_to_default: bool,
    pub vad_sensitivity: u8,
    pub segmenter: SegmenterConfig,
    /// Bật phát sự kiện `AudioEvent::Level` (~10 Hz) khi trang Audio của Settings đang mở.
    pub emit_levels: bool,
}

impl Default for SupervisorConfig {
    fn default() -> Self {
        Self {
            device_id: String::new(),
            fallback_to_default: true,
            vad_sensitivity: 60,
            segmenter: SegmenterConfig::default(),
            emit_levels: false,
        }
    }
}

/// Lệnh điều khiển runtime gửi tới `AudioSupervisor`.
#[derive(Debug, Clone)]
pub enum SupervisorControl {
    SetDevice {
        device_id: String,
        fallback_to_default: bool,
    },
    SetSensitivity(u8),
    SetSegmenter(SegmenterConfig),
    SetEmitLevels(bool),
    SetPaused(bool),
    RestartStream,
    Shutdown,
}

/// Quản lý vòng đời thu âm, DSP, VAD, segmenter và tự khôi phục lỗi micro trên thread `dsp-vad`.
pub struct AudioSupervisor {
    ctrl_tx: Sender<SupervisorControl>,
    join: Option<JoinHandle<()>>,
}

impl AudioSupervisor {
    /// Khởi chạy thread `dsp-vad` và trả về handle điều khiển.
    pub fn spawn(
        cfg: SupervisorConfig,
        event_tx: Sender<AudioEvent>,
        feedback_mute: Arc<FeedbackMute>,
    ) -> Result<Self, AudioError> {
        let (ctrl_tx, ctrl_rx) = bounded::<SupervisorControl>(32);
        let join = thread::Builder::new()
            .name("vocalis-dsp-vad".to_string())
            .spawn(move || {
                run_dsp_loop(cfg, ctrl_rx, event_tx, feedback_mute);
            })
            .map_err(|e| AudioError::Stream(format!("Không thể tạo thread dsp-vad: {e}")))?;

        Ok(Self {
            ctrl_tx,
            join: Some(join),
        })
    }

    #[must_use]
    pub fn control_sender(&self) -> Sender<SupervisorControl> {
        self.ctrl_tx.clone()
    }

    pub fn stop(mut self) {
        let _ = self.ctrl_tx.send(SupervisorControl::Shutdown);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for AudioSupervisor {
    fn drop(&mut self) {
        let _ = self.ctrl_tx.try_send(SupervisorControl::Shutdown);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

fn run_dsp_loop(
    mut cfg: SupervisorConfig,
    ctrl_rx: Receiver<SupervisorControl>,
    event_tx: Sender<AudioEvent>,
    feedback_mute: Arc<FeedbackMute>,
) {
    #[cfg(windows)]
    let _mmcss = win_helpers::MmcssGuard::enter_audio();

    let (device_changed_tx, device_changed_rx) = bounded::<()>(8);
    #[cfg(windows)]
    let _endpoint_watcher = win_helpers::EndpointWatcher::try_register(device_changed_tx.clone());
    #[cfg(not(windows))]
    let _ = &device_changed_tx;

    let mut vad = TwoStageVad::new(cfg.vad_sensitivity);
    let mut segmenter = Segmenter::new(cfg.segmenter);
    let mut paused = false;
    let mut faulted_notified = false;
    let mut backoff_ms = BACKOFF_MIN_MS;
    let mut next_open_at = Instant::now();

    let mut active: Option<ActivePipeline> = None;

    // Buffer tái sử dụng để tránh cấp phát trong vòng lặp nóng.
    let mut raw_chunk = Vec::<f32>::with_capacity(4096);
    let mut pcm_16k = Vec::<i16>::with_capacity(4096);
    let mut frame_accum = Vec::<i16>::with_capacity(VAD_FRAME_SAMPLES * 4);
    let mut last_level_emit = Instant::now();

    loop {
        // 1. Xử lý tất cả lệnh điều khiển chờ sẵn.
        while let Ok(cmd) = ctrl_rx.try_recv() {
            match cmd {
                SupervisorControl::Shutdown => {
                    info!("dsp-vad thread shutting down");
                    return;
                }
                SupervisorControl::SetDevice {
                    device_id,
                    fallback_to_default,
                } => {
                    cfg.device_id = device_id;
                    cfg.fallback_to_default = fallback_to_default;
                    active = None;
                    next_open_at = Instant::now();
                    backoff_ms = BACKOFF_MIN_MS;
                }
                SupervisorControl::SetSensitivity(s) => {
                    cfg.vad_sensitivity = s;
                    vad.set_sensitivity(s);
                }
                SupervisorControl::SetSegmenter(sc) => {
                    cfg.segmenter = sc;
                    segmenter.set_config(sc);
                }
                SupervisorControl::SetEmitLevels(en) => {
                    cfg.emit_levels = en;
                }
                SupervisorControl::SetPaused(p) => {
                    paused = p;
                    if p {
                        active = None;
                        segmenter.reset();
                        vad.reset();
                        frame_accum.clear();
                    } else {
                        next_open_at = Instant::now();
                        backoff_ms = BACKOFF_MIN_MS;
                    }
                }
                SupervisorControl::RestartStream => {
                    active = None;
                    next_open_at = Instant::now();
                    backoff_ms = BACKOFF_MIN_MS;
                }
            }
        }

        // Kiểm tra thông báo đổi thiết bị mặc định từ Windows COM IMMNotificationClient.
        let mut default_changed = false;
        while device_changed_rx.try_recv().is_ok() {
            default_changed = true;
        }
        if default_changed && cfg.device_id.is_empty() && !paused {
            info!("Windows default capture device changed; reopening stream");
            active = None;
            next_open_at = Instant::now();
            backoff_ms = BACKOFF_MIN_MS;
        }

        if paused {
            match ctrl_rx.recv_timeout(Duration::from_millis(50)) {
                Ok(SupervisorControl::Shutdown) => return,
                Ok(SupervisorControl::SetPaused(false)) => {
                    paused = false;
                    next_open_at = Instant::now();
                    backoff_ms = BACKOFF_MIN_MS;
                }
                _ => {}
            }
            continue;
        }

        // 2. Nếu chưa có stream đang chạy, thử mở theo exponential backoff.
        if active.is_none() {
            let now = Instant::now();
            if now < next_open_at {
                let wait = (next_open_at - now).min(Duration::from_millis(50));
                thread::sleep(wait);
                continue;
            }

            match ActivePipeline::open(&cfg.device_id, cfg.fallback_to_default) {
                Ok(pipe) => {
                    let dev_name = pipe.capture.device_name().to_string();
                    info!(
                        device = %dev_name,
                        sample_rate = pipe.capture.sample_rate(),
                        channels = pipe.capture.channels(),
                        "Audio capture stream started"
                    );
                    if faulted_notified {
                        let _ = event_tx.try_send(AudioEvent::Recovered {
                            device_name: dev_name,
                        });
                        faulted_notified = false;
                    }
                    backoff_ms = BACKOFF_MIN_MS;
                    vad.reset();
                    segmenter.reset();
                    frame_accum.clear();
                    active = Some(pipe);
                }
                Err(err) => {
                    warn!(error = %err, backoff_ms, "Failed to open audio capture stream");
                    if !faulted_notified {
                        let fault = match err {
                            AudioError::PrivacyBlocked(m) => AudioFault::PrivacyBlocked(m),
                            AudioError::DeviceUnavailable(m) => AudioFault::DeviceUnavailable(m),
                            other => AudioFault::StreamError(other.to_string()),
                        };
                        let _ = event_tx.try_send(AudioEvent::Fault(fault));
                        faulted_notified = true;
                    }
                    next_open_at = Instant::now() + Duration::from_millis(backoff_ms);
                    backoff_ms = (backoff_ms * 2).min(BACKOFF_MAX_MS);
                }
            }
            continue;
        }

        // 3. Đọc dữ liệu từ ring buffer & kiểm tra lỗi runtime.
        let mut fault_to_handle: Option<AudioFault> = None;
        if let Some(pipe) = active.as_mut() {
            if let Ok(fault) = pipe.fault_rx.try_recv() {
                fault_to_handle = Some(fault);
            } else {
                raw_chunk.clear();
                let available = pipe.consumer.slots();
                if available > 0 {
                    let to_read = available.min(4096);
                    if let Ok(chunk) = pipe.consumer.read_chunk(to_read) {
                        let (first, second) = chunk.as_slices();
                        raw_chunk.extend_from_slice(first);
                        raw_chunk.extend_from_slice(second);
                        chunk.commit_all();
                    }
                }

                if raw_chunk.is_empty() {
                    // Tránh busy-wait: ngủ ngắn (~8 ms = nửa khung 16 ms).
                    thread::sleep(Duration::from_millis(8));
                    continue;
                }

                pcm_16k.clear();
                if let Err(err) = pipe.resampler.process(&raw_chunk, &mut pcm_16k) {
                    fault_to_handle = Some(AudioFault::StreamError(err.to_string()));
                } else {
                    frame_accum.extend_from_slice(&pcm_16k);
                    let mut offset = 0usize;
                    let muted = feedback_mute.is_muted();

                    while frame_accum.len() - offset >= VAD_FRAME_SAMPLES {
                        let frame = &frame_accum[offset..offset + VAD_FRAME_SAMPLES];
                        offset += VAD_FRAME_SAMPLES;

                        // Phát hiện stream "câm": 10 s liên tục toàn mẫu 0 tuyệt đối.
                        let all_zero = frame.iter().all(|&s| s == 0);
                        if all_zero {
                            pipe.zero_ms = pipe.zero_ms.saturating_add(VAD_FRAME_MS);
                            if pipe.zero_ms >= SILENT_STREAM_LIMIT_MS {
                                fault_to_handle = Some(AudioFault::SilentStream);
                                break;
                            }
                        } else {
                            pipe.zero_ms = 0;
                        }

                        if muted {
                            if segmenter.is_in_speech() {
                                segmenter.reset();
                            }
                            continue;
                        }

                        let is_speech = match vad.is_speech(frame) {
                            Ok(v) => v,
                            Err(err) => {
                                debug!(error = %err, "VAD frame error");
                                false
                            }
                        };

                        if cfg.emit_levels
                            && last_level_emit.elapsed() >= Duration::from_millis(100)
                        {
                            let _ = event_tx.try_send(AudioEvent::Level {
                                rms: vad.last_rms(),
                                vad: is_speech,
                            });
                            last_level_emit = Instant::now();
                        }

                        if let Some(seg_ev) = segmenter.push_frame(frame, is_speech, Instant::now())
                        {
                            match seg_ev {
                                SegmentEvent::SpeechStart { t, initial_frames } => {
                                    let _ = event_tx.send(AudioEvent::SpeechStart { t });
                                    let _ = event_tx.send(AudioEvent::Frames(initial_frames));
                                }
                                SegmentEvent::Frames(frames) => {
                                    let _ = event_tx.send(AudioEvent::Frames(frames));
                                }
                                SegmentEvent::SpeechEnd { t, utterance, .. } => {
                                    let _ = event_tx.send(AudioEvent::SpeechEnd { t, utterance });
                                }
                                SegmentEvent::DiscardedShort => {
                                    let _ = event_tx.send(AudioEvent::SpeechDiscarded);
                                }
                            }
                        }
                    }

                    if offset > 0 {
                        frame_accum.drain(..offset);
                    }
                }
            }
        }

        if let Some(fault) = fault_to_handle {
            warn!(?fault, "Audio stream faulted; scheduling reconnect");
            active = None;
            segmenter.reset();
            vad.reset();
            frame_accum.clear();
            if !faulted_notified {
                let _ = event_tx.try_send(AudioEvent::Fault(fault));
                faulted_notified = true;
            }
            next_open_at = Instant::now() + Duration::from_millis(backoff_ms);
            backoff_ms = (backoff_ms * 2).min(BACKOFF_MAX_MS);
        }
    }
}

struct ActivePipeline {
    capture: CpalCapture,
    consumer: rtrb::Consumer<f32>,
    fault_rx: Receiver<AudioFault>,
    resampler: MonoResampler,
    zero_ms: u32,
}

impl ActivePipeline {
    fn open(device_id: &str, fallback_to_default: bool) -> Result<Self, AudioError> {
        let (fault_tx, fault_rx) = bounded::<AudioFault>(4);
        let (mut capture, consumer) = CpalCapture::open(device_id, fallback_to_default, fault_tx)?;
        let resampler = MonoResampler::new(capture.sample_rate())?;
        capture.start()?;
        Ok(Self {
            capture,
            consumer,
            fault_rx,
            resampler,
            zero_ms: 0,
        })
    }
}

#[cfg(windows)]
mod win_helpers {
    use crossbeam_channel::Sender;
    use tracing::debug;
    use windows::Win32::Foundation::{HANDLE, PROPERTYKEY};
    use windows::Win32::Media::Audio::{
        DEVICE_STATE, EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient,
        IMMNotificationClient_Impl, MMDeviceEnumerator, eCapture,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::Win32::System::Threading::{
        AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW,
    };
    use windows::core::{PCWSTR, Result as WinResult, implement, w};

    /// RAII guard đặt ưu tiên MMCSS `"Audio"` cho thread DSP và tự hoàn trả trong `Drop`.
    pub struct MmcssGuard {
        handle: Option<HANDLE>,
    }

    impl MmcssGuard {
        pub fn enter_audio() -> Self {
            let mut task_index = 0u32;
            // SAFETY: Truyền chuỗi UTF-16 hợp lệ `w!("Audio")` và con trỏ stack `&mut task_index`.
            // Handle trả về được hoàn trả duy nhất một lần trong `Drop`.
            let handle = unsafe { AvSetMmThreadCharacteristicsW(w!("Audio"), &mut task_index) };
            match handle {
                Ok(h) => {
                    debug!(task_index, "MMCSS Audio thread priority enabled");
                    Self { handle: Some(h) }
                }
                Err(err) => {
                    debug!(error = %err, "MMCSS Audio registration unavailable");
                    Self { handle: None }
                }
            }
        }
    }

    impl Drop for MmcssGuard {
        fn drop(&mut self) {
            if let Some(h) = self.handle.take() {
                // SAFETY: `h` là HANDLE hợp lệ nhận từ `AvSetMmThreadCharacteristicsW` trên chính thread này.
                let _ = unsafe { AvRevertMmThreadCharacteristics(h) };
            }
        }
    }

    /// RAII guard khởi tạo COM MTA cho thread hiện tại và gọi `CoUninitialize` khi `Drop`.
    struct ComGuard {
        initialized: bool,
    }

    impl ComGuard {
        fn init_mta() -> Self {
            // SAFETY: Gọi `CoInitializeEx` với `COINIT_MULTITHREADED` trên thread chuyên biệt.
            // Chỉ gọi `CoUninitialize` khi `CoInitializeEx` trả về mã thành công (`is_ok`).
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            Self {
                initialized: hr.is_ok(),
            }
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.initialized {
                // SAFETY: Khớp 1-1 với lời gọi `CoInitializeEx` thành công trên cùng thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    #[implement(IMMNotificationClient)]
    struct CaptureNotifyClient {
        changed_tx: Sender<()>,
    }

    impl IMMNotificationClient_Impl for CaptureNotifyClient_Impl {
        fn OnDeviceStateChanged(
            &self,
            _pwstrdeviceid: &PCWSTR,
            _dwnewstate: DEVICE_STATE,
        ) -> WinResult<()> {
            let _ = self.changed_tx.try_send(());
            Ok(())
        }

        fn OnDeviceAdded(&self, _pwstrdeviceid: &PCWSTR) -> WinResult<()> {
            let _ = self.changed_tx.try_send(());
            Ok(())
        }

        fn OnDeviceRemoved(&self, _pwstrdeviceid: &PCWSTR) -> WinResult<()> {
            let _ = self.changed_tx.try_send(());
            Ok(())
        }

        fn OnDefaultDeviceChanged(
            &self,
            flow: EDataFlow,
            _role: ERole,
            _pwstrdefaultdeviceid: &PCWSTR,
        ) -> WinResult<()> {
            if flow == eCapture {
                let _ = self.changed_tx.try_send(());
            }
            Ok(())
        }

        fn OnPropertyValueChanged(
            &self,
            _pwstrdeviceid: &PCWSTR,
            _key: &PROPERTYKEY,
        ) -> WinResult<()> {
            Ok(())
        }
    }

    /// RAII đăng ký `IMMNotificationClient` theo dõi rút/cắm/đổi micro mặc định trên Windows.
    pub struct EndpointWatcher {
        enumerator: IMMDeviceEnumerator,
        client: IMMNotificationClient,
        _com: ComGuard,
    }

    impl EndpointWatcher {
        pub fn try_register(changed_tx: Sender<()>) -> Option<Self> {
            let com = ComGuard::init_mta();
            // SAFETY: COM đã được khởi tạo trên thread; tạo `MMDeviceEnumerator` chuẩn Windows.
            let enumerator: IMMDeviceEnumerator =
                unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()?;
            let client: IMMNotificationClient = CaptureNotifyClient { changed_tx }.into();
            // SAFETY: `client` là đối tượng COM hợp lệ sống cho đến khi `UnregisterEndpointNotificationCallback` chạy trong `Drop`.
            if unsafe { enumerator.RegisterEndpointNotificationCallback(&client) }.is_err() {
                return None;
            }
            debug!("Registered Windows IMMNotificationClient for capture devices");
            Some(Self {
                enumerator,
                client,
                _com: com,
            })
        }
    }

    impl Drop for EndpointWatcher {
        fn drop(&mut self) {
            // SAFETY: Hủy đăng ký đúng `client` đã đăng ký trước khi `self.client` và COM bị giải phóng.
            let _ = unsafe {
                self.enumerator
                    .UnregisterEndpointNotificationCallback(&self.client)
            };
        }
    }
}
