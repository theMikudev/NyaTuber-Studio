//! Native, video-only camera preview. COM and Media Foundation live on a
//! dedicated MTA thread. Rune only sees the most recent, already mirrored image.
//! Opening the device is an explicit action, independent of enumerating it.

use std::{
    ptr,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{implement, Error, Interface, Ref, Result as WinResult, GUID, HRESULT, PCWSTR},
    Win32::{
        Foundation::{E_ACCESSDENIED, E_FAIL, E_POINTER},
        Media::MediaFoundation::*,
        System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED},
    },
};

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const ALL: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const UNAVAILABLE: &str =
    "Keine Kamera verfügbar. Bitte prüfe die Verbindung und aktualisiere die Liste.";
const STOPPED: &str = "Der Kameradienst wurde beendet. Bitte starte die Kamera erneut.";

/// Top-down, straight RGBA, mirrored once here. The fourth channel is opaque.
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// Small relative impulse in preview coordinates, zero unless opted in.
    pub gesture: (f32, f32),
}

#[derive(Default)]
pub struct Camera {
    worker: Option<Worker>,
    devices: Vec<Device>,
    current: Option<Arc<Session>>,
    motion: Option<Motion>,
    discovery_error: Option<String>,
}

impl Camera {
    /// Enumeration reads only metadata. Keep the symbolic links in RAM so a
    /// hot-plug between selection and start can never open a different device.
    pub fn devices(&mut self) -> Vec<String> {
        let mut query = || -> Result<Vec<Device>, String> {
            let (send, receive) = mpsc::sync_channel(1);
            self.command(Action::List(send))?;
            receive
                .recv_timeout(Duration::from_secs(3))
                .map_err(|_| "Kamerasuche abgebrochen. Bitte versuche es erneut.".to_owned())?
        };
        match query() {
            Ok(devices) => {
                self.discovery_error = None;
                self.devices = devices;
            }
            Err(error) => {
                self.discovery_error = Some(error);
                self.devices.clear();
            }
        }
        self.devices.iter().map(|d| d.name.clone()).collect()
    }

    /// Queue a start or switch. Poll for the first frame or a device error.
    pub fn start(&mut self, index: usize) -> Result<(), String> {
        self.stop();
        if self.devices.is_empty() {
            self.devices();
        }
        let link = self
            .devices
            .get(index)
            .ok_or_else(|| {
                self.discovery_error
                    .clone()
                    .unwrap_or_else(|| UNAVAILABLE.to_owned())
            })?
            .link
            .clone();
        let session = Arc::new(Session::default());
        self.command(Action::Start(link, session.clone()))?;
        self.current = Some(session);
        Ok(())
    }

    /// Disable to discard even the small previous luminance grid immediately.
    pub fn set_gesture(&mut self, enabled: bool) {
        if enabled != self.motion.is_some() {
            self.motion = enabled.then(Motion::default);
        }
    }

    pub fn stop(&mut self) {
        if let Some(session) = self.current.take() {
            session.stopped.store(true, Ordering::Release);
            session
                .latest
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            if let Some(worker) = &self.worker {
                let _ = worker.tx.send(Action::Stop);
            }
        }
        if let Some(motion) = self.motion.as_mut() {
            *motion = Motion::default();
        }
    }

    /// Nonblocking. A slow UI never accumulates a backlog of camera images.
    pub fn poll(&mut self) -> Result<Option<Frame>, String> {
        let Some(session) = &self.current else {
            return Ok(None);
        };
        let latest = session
            .latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        match latest {
            Some(Ok(mut frame)) => {
                if let Some(motion) = self.motion.as_mut() {
                    frame.gesture = motion.sample(&frame);
                }
                Ok(Some(frame))
            }
            Some(Err(message)) => {
                self.stop();
                Err(message)
            }
            None if self.worker.as_ref().is_some_and(|w| w.thread.is_finished()) => {
                self.stop();
                Err(STOPPED.into())
            }
            None => Ok(None),
        }
    }

    fn command(&mut self, command: Action) -> Result<(), String> {
        if self.worker.as_ref().is_none_or(|w| w.thread.is_finished()) {
            self.worker = Some(Worker::new()?);
        }
        self.worker
            .as_ref()
            .ok_or(STOPPED)?
            .tx
            .send(command)
            .map_err(|_| STOPPED.into())
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Device {
    name: String,
    link: Vec<u16>,
}

#[derive(Default)]
struct Session {
    stopped: AtomicBool,
    latest: Mutex<Option<Result<Frame, String>>>,
    layout: Mutex<Option<Layout>>,
}

impl Session {
    fn cancelled(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    fn publish(&self, frame: Result<Frame, String>) {
        let mut slot = self.latest.lock().unwrap_or_else(|e| e.into_inner());
        if !self.cancelled() {
            *slot = Some(frame);
        }
    }
}

enum Action {
    List(mpsc::SyncSender<Result<Vec<Device>, String>>),
    Start(Vec<u16>, Arc<Session>),
    Stop,
    Read(Arc<Session>, Result<Sample, String>),
    Quit,
}

struct Worker {
    tx: Sender<Action>,
    thread: thread::JoinHandle<()>,
    done: Receiver<()>,
}

impl Worker {
    fn new() -> Result<Self, String> {
        let (tx, rx) = mpsc::channel();
        let (done_tx, done) = mpsc::channel();
        let sender = tx.clone();
        let thread = thread::Builder::new()
            .name("NyaTuber Kamera".into())
            .spawn(move || {
                run(rx, sender);
                let _ = done_tx.send(());
            })
            .map_err(|_| "Kameradienst konnte nicht starten.".to_owned())?;
        Ok(Self { tx, thread, done })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.tx.send(Action::Quit);
        // Let normal device shutdown finish. A faulty USB driver must not
        // prevent the application from closing indefinitely.
        let _ = self.done.recv_timeout(Duration::from_millis(750));
    }
}

fn run(rx: Receiver<Action>, sender: Sender<Action>) {
    let runtime = Runtime::new().map_err(explain);
    let mut capture: Option<Capture> = None;
    loop {
        if let Some(c) = &capture {
            if c.last_frame.elapsed() > Duration::from_secs(10) {
                c.session.publish(Err(
                    "Die Kamera liefert kein Bild. Bitte prüfe die Verbindung.".into(),
                ));
                capture = None;
            }
        }
        match rx.recv_timeout(Duration::from_secs(1)) {
            Err(RecvTimeoutError::Disconnected) | Ok(Action::Quit) => break,
            Err(RecvTimeoutError::Timeout) => continue,
            Ok(Action::List(reply)) => {
                let result = match &runtime {
                    Ok(_) => enumerate().map_err(explain),
                    Err(error) => Err(error.clone()),
                };
                let _ = reply.send(result);
            }
            Ok(Action::Stop) => capture = None,
            Ok(Action::Start(link, session)) => {
                // Close the previous source before asking the driver to reopen.
                capture = None;
                if session.cancelled() {
                    continue;
                }
                if let Err(message) = &runtime {
                    session.publish(Err(message.clone()));
                    continue;
                }
                match Capture::open(&link, session.clone(), sender.clone()) {
                    Ok(live) => capture = Some(live),
                    Err(error) => session.publish(Err(explain(error))),
                }
            }
            Ok(Action::Read(session, sample)) => {
                let Some(live) = capture.as_mut() else {
                    continue;
                };
                if !Arc::ptr_eq(&session, &live.session) || session.cancelled() {
                    continue;
                }
                if let Err(message) = sample.and_then(|sample| live.accept(sample).map_err(explain))
                {
                    session.publish(Err(message));
                    capture = None;
                }
            }
        }
    }
    // Drop the reader and device before MFShutdown and CoUninitialize.
    drop(capture);
}

struct Runtime;

impl Runtime {
    fn new() -> WinResult<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            if let Err(error) = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) {
                CoUninitialize();
                return Err(error);
            }
        }
        Ok(Self)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

fn attributes(capacity: u32) -> WinResult<IMFAttributes> {
    let mut attrs = None;
    unsafe { MFCreateAttributes(&mut attrs, capacity)? };
    attrs.ok_or_else(|| Error::from_hresult(E_POINTER))
}

fn video_attributes() -> WinResult<IMFAttributes> {
    let a = attributes(2)?;
    unsafe {
        a.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )?;
    }
    Ok(a)
}

fn text_attribute(device: &IMFAttributes, key: &GUID) -> Option<Vec<u16>> {
    let len = unsafe { device.GetStringLength(key).ok()? };
    if !(1..=65535).contains(&len) {
        return None;
    }
    let mut value = vec![0u16; len as usize + 1];
    unsafe { device.GetString(key, &mut value, None).ok()? };
    Some(value)
}

fn enumerate() -> WinResult<Vec<Device>> {
    let attrs = video_attributes()?;
    let mut list = ptr::null_mut();
    let mut count = 0;
    let mut devices: Vec<Device> = Vec::new();
    unsafe {
        MFEnumDeviceSources(&attrs, &mut list, &mut count)?;
        if list.is_null() {
            return Ok(devices);
        }
        // Each returned pointer owns one COM reference. Move those references
        // out before freeing the separate CoTaskMem array, including failures.
        let items: Vec<_> = std::slice::from_raw_parts_mut(list, count as usize)
            .iter_mut()
            .filter_map(Option::take)
            .collect();
        CoTaskMemFree(Some(list.cast()));
        for item in items {
            let Some(link) = text_attribute(
                &item,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
            ) else {
                continue;
            };
            let base = text_attribute(&item, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)
                .map(|s| String::from_utf16_lossy(&s[..s.len() - 1]))
                .unwrap_or_else(|| format!("Kamera {}", devices.len() + 1));
            let mut name = base.clone();
            let mut n = 2;
            while devices.iter().any(|d| d.name == name) {
                name = format!("{base} ({n})");
                n += 1;
            }
            devices.push(Device { name, link });
        }
    }
    Ok(devices)
}

/// Explicit ownership also covers errors between source activation and the
/// first asynchronous read. The reader itself is told to leave shutdown to us.
struct Source(IMFMediaSource);

impl Drop for Source {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Shutdown();
        }
    }
}

struct Capture {
    reader: IMFSourceReader,
    _source: Source,
    session: Arc<Session>,
    last_frame: Instant,
}

impl Capture {
    fn open(link: &[u16], session: Arc<Session>, tx: Sender<Action>) -> WinResult<Self> {
        let input = video_attributes()?;
        let callback: IMFSourceReaderCallback = ReaderCallback {
            tx,
            session: session.clone(),
        }
        .into();
        let settings = attributes(3)?;
        unsafe {
            // link is the terminated UTF-16 symbolic link from GetString.
            input.SetString(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
                PCWSTR(link.as_ptr()),
            )?;
            settings.SetUnknown(&MF_SOURCE_READER_ASYNC_CALLBACK, &callback)?;
            settings.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            settings.SetUINT32(&MF_SOURCE_READER_DISCONNECT_MEDIASOURCE_ON_SHUTDOWN, 1)?;
            if session.cancelled() {
                return Err(Error::from_hresult(MF_E_SHUTDOWN));
            }
            let source = Source(MFCreateDeviceSource(&input)?);
            if session.cancelled() {
                return Err(Error::from_hresult(MF_E_SHUTDOWN));
            }
            let reader = MFCreateSourceReaderFromMediaSource(&source.0, &settings)?;
            reader.SetStreamSelection(ALL, false)?;
            reader.SetStreamSelection(VIDEO, true)?;
            configure(&reader)?;
            let capture = Self {
                reader,
                _source: source,
                session,
                last_frame: Instant::now(),
            };
            capture.accept_initial()?;
            Ok(capture)
        }
    }

    fn accept_initial(&self) -> WinResult<()> {
        let layout = Layout::read(&self.reader)?;
        *self
            .session
            .layout
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(layout);
        self.request()
    }

    fn accept(&mut self, sample: Sample) -> WinResult<()> {
        match sample {
            Sample::Image(frame) => {
                self.last_frame = Instant::now();
                self.session.publish(Ok(frame));
            }
            Sample::FormatChanged => return self.accept_initial(),
            Sample::Tick => (),
        }
        self.request()
    }

    fn request(&self) -> WinResult<()> {
        if self.session.cancelled() {
            return Ok(());
        }
        // Exactly one outstanding async read. The UI can cancel even if the
        // camera driver never replies, without blocking on ReadSample.
        unsafe { self.reader.ReadSample(VIDEO, 0, None, None, None, None) }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        unsafe {
            let _ = self.reader.Flush(ALL);
        }
    }
}

fn configure(reader: &IMFSourceReader) -> WinResult<()> {
    // Prefer a small native source around VGA at 30 Hz over decoding a full
    // 4K feed for the panel. Keep the driver's default if it rejects a hint.
    unsafe {
        let mut best: Option<(u32, IMFMediaType)> = None;
        for i in 0..256 {
            let Ok(media) = reader.GetNativeMediaType(VIDEO, i) else {
                break;
            };
            let Ok(size) = media.GetUINT64(&MF_MT_FRAME_SIZE) else {
                continue;
            };
            let (w, h) = ((size >> 32) as u32, size as u32);
            if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) {
                continue;
            }
            let rate = media.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0);
            let fps = ((rate >> 32) as u32 / (rate as u32).max(1)).min(240);
            let score = w.abs_diff(640) + h.abs_diff(480) + 10 * fps.abs_diff(30);
            if best.as_ref().is_none_or(|(old, _)| score < *old) {
                best = Some((score, media));
            }
        }
        if let Some((_, native)) = best {
            let _ = reader.SetCurrentMediaType(VIDEO, None, &native);
        }
        let rgb = MFCreateMediaType()?;
        rgb.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        rgb.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        reader.SetCurrentMediaType(VIDEO, None, &rgb)
    }
}

enum Sample {
    Image(Frame),
    FormatChanged,
    Tick,
}

#[implement(IMFSourceReaderCallback)]
struct ReaderCallback {
    tx: Sender<Action>,
    session: Arc<Session>,
}

#[allow(non_snake_case)]
impl IMFSourceReaderCallback_Impl for ReaderCallback_Impl {
    fn OnReadSample(
        &self,
        status: HRESULT,
        _stream: u32,
        flags: u32,
        _timestamp: i64,
        sample: Ref<'_, IMFSample>,
    ) -> WinResult<()> {
        if self.session.cancelled() {
            return Ok(());
        }
        let result = status.ok().and_then(|_| {
            let has = |flag: MF_SOURCE_READER_FLAG| flags & (flag.0 as u32) != 0;
            if has(MF_SOURCE_READERF_ERROR) || has(MF_SOURCE_READERF_ENDOFSTREAM) {
                return Err(Error::from_hresult(MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED));
            }
            if has(MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED)
                || has(MF_SOURCE_READERF_NATIVEMEDIATYPECHANGED)
            {
                // Never reinterpret a new format using stale dimensions.
                return Ok(Sample::FormatChanged);
            }
            let Some(sample) = sample.as_ref() else {
                return Ok(Sample::Tick);
            };
            let layout = *self
                .session
                .layout
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            layout
                .ok_or_else(invalid_format)?
                .decode(sample)
                .map(Sample::Image)
        });
        if !self.session.cancelled() {
            let _ = self
                .tx
                .send(Action::Read(self.session.clone(), result.map_err(explain)));
        }
        Ok(())
    }

    fn OnFlush(&self, _stream: u32) -> WinResult<()> {
        Ok(())
    }

    fn OnEvent(&self, _stream: u32, event: Ref<'_, IMFMediaEvent>) -> WinResult<()> {
        if let Some(event) = event.as_ref() {
            if !self.session.cancelled() && unsafe { event.GetType() } == Ok(MEError.0 as u32) {
                let status = unsafe { event.GetStatus() }.unwrap_or(E_FAIL);
                let _ = self.tx.send(Action::Read(
                    self.session.clone(),
                    Err(explain(Error::from_hresult(status))),
                ));
            }
        }
        Ok(())
    }
}

fn invalid_format() -> Error {
    Error::from_hresult(MF_E_INVALIDMEDIATYPE)
}

#[derive(Clone, Copy)]
struct Layout {
    width: u32,
    height: u32,
    stride: i32,
}

impl Layout {
    fn read(reader: &IMFSourceReader) -> WinResult<Self> {
        unsafe {
            let media = reader.GetCurrentMediaType(VIDEO)?;
            if media.GetGUID(&MF_MT_SUBTYPE)? != MFVideoFormat_RGB32 {
                return Err(invalid_format());
            }
            let size = media.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (width, height) = ((size >> 32) as u32, size as u32);
            if !(1..=16384).contains(&width) || !(1..=16384).contains(&height) {
                return Err(invalid_format());
            }
            let stride = media
                .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                .map(|s| s as i32)
                .or_else(|_| MFGetStrideForBitmapInfoHeader(MFVideoFormat_RGB32.data1, width))?;
            Ok(Self {
                width,
                height,
                stride,
            })
        }
    }

    fn decode(self, sample: &IMFSample) -> WinResult<Frame> {
        unsafe {
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut start, mut len) = (ptr::null_mut(), 0);
            if let Ok(surface) = buffer.cast::<IMF2DBuffer2>() {
                // This reports the actual signed pitch and address of the top
                // row, including surface padding and bottom-up RGB images.
                let (mut top, mut pitch) = (ptr::null_mut(), 0);
                if surface
                    .Lock2DSize(
                        MF2DBuffer_LockFlags_Read,
                        &mut top,
                        &mut pitch,
                        &mut start,
                        &mut len,
                    )
                    .is_ok()
                {
                    let result = (top as usize)
                        .checked_sub(start as usize)
                        .ok_or_else(invalid_format)
                        .and_then(|offset| self.copy(start, len, offset, pitch));
                    let _ = surface.Unlock2D();
                    return result;
                }
            }
            // Contiguous system-memory buffers can expose only IMFMediaBuffer.
            buffer.Lock(&mut start, None, Some(&mut len))?;
            let offset = if self.stride < 0 {
                (self.height as usize - 1).saturating_mul(self.stride.unsigned_abs() as usize)
            } else {
                0
            };
            let result = self.copy(start, len, offset, self.stride);
            let _ = buffer.Unlock();
            result
        }
    }

    /// SAFETY: data must remain locked and readable for len bytes throughout
    /// this call. No borrowed pointer or slice escapes into the event queue.
    unsafe fn copy(
        self,
        data: *const u8,
        len: u32,
        first_row: usize,
        pitch: i32,
    ) -> WinResult<Frame> {
        let length = len as usize;
        if data.is_null()
            || length > isize::MAX as usize
            || first_row >= length
            || pitch.unsigned_abs() < self.width * 4
        {
            return Err(invalid_format());
        }
        let row_bytes = self.width as i64 * 4;
        let last = first_row as i64 + (self.height as i64 - 1) * pitch as i64;
        if last < 0 || last.max(first_row as i64) + row_bytes > length as i64 {
            return Err(invalid_format());
        }
        let ratio = (480.0 / self.width as f64)
            .min(360.0 / self.height as f64)
            .min(1.0);
        let width = ((self.width as f64 * ratio).round() as u32).max(1);
        let height = ((self.height as f64 * ratio).round() as u32).max(1);
        let mut rgba = Vec::with_capacity((4 * width * height) as usize);
        // Sample source pixel centres and mirror x exactly once, including
        // for gestures. Row and column bounds were checked above.
        let mut columns = [0usize; 480];
        for x in 0..width {
            let source = (2 * x + 1) * self.width / (2 * width);
            columns[x as usize] = 4 * (self.width - 1 - source) as usize;
        }
        for y in 0..height {
            let source = (2 * y + 1) * self.height / (2 * height);
            let offset = (first_row as i64 + source as i64 * pitch as i64) as usize;
            let row = unsafe { std::slice::from_raw_parts(data.add(offset), row_bytes as usize) };
            for &i in &columns[..width as usize] {
                // MFVideoFormat_RGB32 is BGRX in little-endian memory.
                rgba.extend_from_slice(&[row[i + 2], row[i + 1], row[i], 255]);
            }
        }
        Ok(Frame {
            width,
            height,
            rgba,
            gesture: (0.0, 0.0),
        })
    }
}

fn explain(error: Error) -> String {
    let code = error.code();
    if code == E_ACCESSDENIED {
        "Zugriff verweigert. Erlaube Desktop-Apps den Kamerazugriff in den Windows-Datenschutzeinstellungen.".into()
    } else if code == MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED || code == MF_E_NOT_FOUND {
        UNAVAILABLE.into()
    } else if code == MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED
        || code == MF_E_HW_MFT_FAILED_START_STREAMING
        || matches!(code.0 as u32, 0x80070020 | 0x800700AA)
    {
        "Kamera belegt. Schließe andere Kamera-Apps und versuche es erneut.".into()
    } else if code == MF_E_INVALIDMEDIATYPE {
        "Das Bildformat dieser Kamera wird nicht unterstützt.".into()
    } else {
        format!(
            "Kamera nicht erreichbar. Prüfe Gerät und Freigabe. (0x{:08X})",
            code.0 as u32
        )
    }
}

// Global optical flow, no facial landmarks. Only this tiny luminance grid
// survives between samples, and only while the user has enabled gestures.
const GRID_W: usize = 48;
const GRID_H: usize = 32;
const GRID: usize = GRID_W * GRID_H;

#[derive(Default)]
struct Motion {
    previous: Option<Box<[f32; GRID]>>,
    last: Option<Instant>,
}

impl Motion {
    fn sample(&mut self, frame: &Frame) -> (f32, f32) {
        let now = Instant::now();
        if let Some(last) = self.last {
            let elapsed = now.duration_since(last);
            if elapsed < Duration::from_millis(80) {
                return (0.0, 0.0);
            }
            if elapsed > Duration::from_millis(500) {
                self.previous = None;
            }
        }
        self.last = Some(now);
        let mut current = Box::new([0.0; GRID]);
        let w = frame.width as usize;
        let h = frame.height as usize;
        for y in 0..GRID_H {
            for x in 0..GRID_W {
                let mut sum = 0.0;
                for dy in [1, 3, 5] {
                    let sy = (6 * y + dy) * h / (6 * GRID_H);
                    for dx in [1, 3, 5] {
                        let sx = (6 * x + dx) * w / (6 * GRID_W);
                        let i = (sy * w + sx) * 4;
                        let rgb = &frame.rgba[i..i + 3];
                        sum +=
                            0.299 * rgb[0] as f32 + 0.587 * rgb[1] as f32 + 0.114 * rgb[2] as f32;
                    }
                }
                current[y * GRID_W + x] = sum / 9.0;
            }
        }
        let impulse = self
            .previous
            .as_ref()
            .map(|previous| flow(previous, &current))
            .unwrap_or_default();
        self.previous = Some(current);
        impulse
    }
}

fn flow(previous: &[f32; GRID], current: &[f32; GRID]) -> (f32, f32) {
    let mean = current
        .iter()
        .zip(previous)
        .map(|(a, b)| a - b)
        .sum::<f32>()
        / GRID as f32;
    let (mut xx, mut xy, mut yy, mut xt, mut yt) = (1200.0, 0.0, 1200.0, 0.0, 0.0);
    let mut moving = 0;
    for y in 1..GRID_H - 1 {
        for x in 1..GRID_W - 1 {
            let i = y * GRID_W + x;
            let dt = previous[i] - current[i] + mean;
            if dt.abs() < 5.0 {
                continue;
            }
            let gradient = |d: usize| {
                (current[i + d] - current[i - d] + previous[i + d] - previous[i - d]) * 0.25
            };
            let (dx, dy) = (gradient(1), gradient(GRID_W));
            moving += 1;
            xx += dx * dx;
            xy += dx * dy;
            yy += dy * dy;
            xt += dx * dt;
            yt += dy * dt;
        }
    }
    let det = xx * yy - xy * xy;
    if moving <= 12 || det <= 0.0 {
        return (0.0, 0.0);
    }
    let (vx, vy) = ((xt * yy - yt * xy) / det, (yt * xx - xt * xy) / det);
    if vx.hypot(vy) < 0.044 {
        return (0.0, 0.0);
    }
    let scale = 0.118 * (moving as f32 / 92.0).min(1.0);
    (scale * vx.tanh(), scale * vy.tanh())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrored_rgba_accepts_padded_and_bottom_up_rows() {
        let layout = Layout {
            width: 2,
            height: 2,
            stride: 12,
        };
        let src: [u8; 20] = [
            0, 0, 255, 0, 0, 255, 0, 0, 99, 99, 99, 99, 255, 0, 0, 0, 255, 255, 255, 0,
        ];
        let a = unsafe { layout.copy(src.as_ptr(), 20, 0, 12) }.unwrap();
        let b = unsafe { layout.copy(src.as_ptr(), 20, 12, -12) }.unwrap();
        assert_eq!(&a.rgba[..8], &[0, 255, 0, 255, 255, 0, 0, 255]);
        assert_eq!(&b.rgba[..8], &[255, 255, 255, 255, 0, 0, 255, 255]);
        assert_eq!(&a.rgba[..8], &b.rgba[8..]);
        assert!(unsafe { layout.copy(src.as_ptr(), 19, 0, 12) }.is_err());
        assert!(unsafe { layout.copy(src.as_ptr(), 20, 0, -12) }.is_err());
        assert!(unsafe { layout.copy(src.as_ptr(), 20, 0, 4) }.is_err());
    }

    #[test]
    fn stationary_and_exposure_changes_are_ignored() {
        let a = [10.0; GRID];
        assert_eq!(flow(&a, &a), (0.0, 0.0));
        assert_eq!(flow(&a, &[180.0; GRID]), (0.0, 0.0));
        let mut b = [0.0; GRID];
        let mut c = [0.0; GRID];
        for y in 0..GRID_H {
            for x in 10..25 {
                b[y * GRID_W + x] = 200.0;
                c[y * GRID_W + x + 1] = 200.0;
            }
        }
        let (x, y) = flow(&b, &c);
        assert!(x > 0.0 && x <= 0.118 && y == 0.0);
        assert!(flow(&c, &b).0 < 0.0);
    }

    #[test]
    fn stopping_invalidates_queued_frames_without_opening_a_camera() {
        let mut camera = Camera::default();
        let session = Arc::new(Session::default());
        camera.current = Some(session.clone());
        let frame = |value| Frame {
            width: 1,
            height: 1,
            rgba: vec![value, 0, 0, 255],
            gesture: (0.0, 0.0),
        };
        session.publish(Ok(frame(1)));
        session.publish(Ok(frame(2)));
        assert_eq!(camera.poll().unwrap().unwrap().rgba[0], 2);
        assert!(camera.poll().unwrap().is_none());
        assert!(camera.motion.is_none());
        camera.set_gesture(true);
        session.publish(Ok(frame(3)));
        assert_eq!(camera.poll().unwrap().unwrap().gesture, (0.0, 0.0));
        assert!(camera.motion.as_ref().unwrap().previous.is_some());
        camera.stop();
        session.publish(Ok(frame(4)));
        assert!(camera.motion.as_ref().unwrap().previous.is_none());
        assert!(session.latest.lock().unwrap().is_none());
        assert!(camera.poll().unwrap().is_none());
    }
}
