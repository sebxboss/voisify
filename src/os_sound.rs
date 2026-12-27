//! Carries sound between Windows and `sound::Chain`: a copy of the player's sound in, the finished sound out, and the volume of
//! the original. Runs on a thread of its own, only while the equalizer or more than 100 % is wanted.
use crate::sound::{Chain, Store, Tap};
use std::{fs, path::PathBuf, sync::{atomic::{AtomicU32, Ordering::Relaxed}, mpsc::{channel, RecvTimeoutError, Sender}, Arc, Mutex}, time::{Duration, Instant}};
use windows::{
    core::{implement, w, Interface, Ref, GUID, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_FAILED},
        Media::Audio::*,
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, StructuredStorage::PROPVARIANT, BLOB, CLSCTX_ALL, COINIT_MULTITHREADED},
            Threading::{
                AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, GetCurrentThread, SetEvent, SetThreadInformation, ThreadPowerThrottling, WaitForMultipleObjects, WaitForSingleObject,
                THREAD_POWER_THROTTLING_CURRENT_VERSION, THREAD_POWER_THROTTLING_EXECUTION_SPEED, THREAD_POWER_THROTTLING_STATE,
            },
            Variant::VT_BLOB,
        },
    },
};
type R<T> = windows::core::Result<T>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wish { pub on: bool, pub pid: u32, pub bands: [f32; 10], pub boost: f32, pub watch: bool }
#[derive(Clone, PartialEq, Debug)]
pub enum State { Off, Waiting, On, Failed(String) }

pub struct Sound { wish: Arc<Mutex<Wish>>, pub state: Arc<Mutex<State>>, meters: Arc<[AtomicU32; 10]>, kick: Sender<()>, thread: Option<std::thread::JoinHandle<()>>, end: Arc<AtomicU32> }
impl Sound {
    pub fn new(wake: impl Fn() + Send + 'static, note: impl Fn(&str) + Send + 'static) -> Self {
        let wish = Arc::new(Mutex::new(Wish { on: false, pid: 0, bands: [0.; 10], boost: 1., watch: false }));
        let (state, meters, end) = (Arc::new(Mutex::new(State::Off)), Arc::new(std::array::from_fn(|_| AtomicU32::new(0))), Arc::new(AtomicU32::new(0)));
        let (kick, kicked) = channel();
        let mut w = Worker { wish: wish.clone(), state: state.clone(), meters: meters.clone(), end: end.clone(), wake: Box::new(wake), note: Box::new(note), tap: None };
        let thread = std::thread::Builder::new().stack_size(512 << 10).spawn(move || w.main(kicked)).ok();
        Sound { wish, state, meters, kick, thread, end }
    }
    pub fn set(&self, w: Wish) { let mut o = self.wish.lock().unwrap(); if *o != w { let wake = o.on != w.on || o.pid != w.pid; *o = w; drop(o); if wake { let _ = self.kick.send(()); } } }
    pub fn state(&self) -> State { self.state.lock().unwrap().clone() }
    pub fn meters(&self) -> [f32; 10] { std::array::from_fn(|n| f32::from_bits(self.meters[n].load(Relaxed))) }
    /// Gives the original its volume back before the program ends.
    pub fn end(&mut self) {
        self.end.store(1, Relaxed);
        let _ = self.kick.send(());
        let until = Instant::now() + Duration::from_millis(900);
        while let Some(t) = &self.thread { if t.is_finished() || Instant::now() > until { break; } std::thread::sleep(Duration::from_millis(10)); }
    }
}

/// While the original is turned down, its real volume is written here. Windows remembers volumes, so a crash must not leave it silent.
fn owed() -> PathBuf { crate::store::dir().join("soloist/volume") }
/// How this Windows takes the copy; measured once.
fn known() -> PathBuf { crate::store::dir().join("soloist/tap") }

enum End { Again, Done }
struct Worker { wish: Arc<Mutex<Wish>>, state: Arc<Mutex<State>>, meters: Arc<[AtomicU32; 10]>, end: Arc<AtomicU32>, wake: Box<dyn Fn() + Send>, note: Box<dyn Fn(&str) + Send>, tap: Option<Tap> }
impl Worker {
    fn wish(&self) -> Wish { let mut w = *self.wish.lock().unwrap(); if self.end.load(Relaxed) == 1 { w.on = false; } w }
    fn say(&self, s: State) { let mut o = self.state.lock().unwrap(); if *o != s { (self.note)(&format!("equalizer: {s:?}")); *o = s; drop(o); (self.wake)(); } }
    fn main(&mut self, kicked: std::sync::mpsc::Receiver<()>) {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        self.tap = fs::read_to_string(known()).ok().and_then(|t| match t.trim() { "after" => Some(Tap::After), "before" => Some(Tap::Before), _ => None });
        let mut fails = 0u32;
        loop {
            let w = self.wish();
            if w.on && w.pid != 0 && fails < 4 {
                match self.run(w.pid) {
                    Ok(End::Done) => fails = 0,
                    Ok(End::Again) => { std::thread::sleep(Duration::from_millis(120)); }
                    Err(e) => {
                        fails += 1;
                        (self.note)(&format!("equalizer: {e} ({})", e.code()));
                        self.give_back(w.pid);
                        if fails >= 4 { self.say(State::Failed(if e.code().0 as u32 == 0x8007_0002 || e.code().0 as u32 == 0x8007_0057 || e.code().0 as u32 == 0x8000_4001 { "This Windows cannot do it. The equalizer needs Windows 10 version 2004 or newer, or Windows 11.".into() } else { format!("Windows did not hand over the sound ({}).", e.message()) })); }
                        std::thread::sleep(Duration::from_millis(400 * fails as u64));
                    }
                }
                continue;
            }
            if self.end.load(Relaxed) == 1 { break; }
            if !w.on { fails = 0; self.say(State::Off); }
            // left turned down by a crash?
            let mend = w.pid != 0 && owed().exists() && self.give_back(w.pid);
            let _ = mend;
            match kicked.recv_timeout(Duration::from_millis(if owed().exists() && w.pid != 0 { 500 } else { 3_600_000 })) { Ok(()) => { if self.wish().on != w.on || self.wish().pid != w.pid { fails = 0; } } Err(RecvTimeoutError::Timeout) => {} Err(_) => break }
        }
        unsafe { CoUninitialize(); }
    }
    /// The original at its own volume again. True when there was one to give it back to.
    fn give_back(&self, pid: u32) -> bool {
        let Some(own) = fs::read_to_string(owed()).ok().and_then(|t| t.trim().parse::<f32>().ok()) else { return false };
        let s = sessions(pid).unwrap_or_default();
        for v in &s { let _ = unsafe { v.SetMasterVolume(own.clamp(0.05, 1.), std::ptr::null()) }; }
        if !s.is_empty() { let _ = fs::remove_file(owed()); }
        !s.is_empty()
    }

    fn run(&mut self, pid: u32) -> R<End> {
        self.say(State::Waiting);
        let _quick = Quick::new();
        let list: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        let device = unsafe { list.GetDefaultAudioEndpoint(eRender, eMultimedia)? };
        let id = name(&device)?;
        let out: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None)? };
        let rate = unsafe { let f = out.GetMixFormat()?; let r = (*f).nSamplesPerSec; CoTaskMemFree(Some(f as *const _)); r };
        let format = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 }; // 3: floating point
        const CONVERT: u32 = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;

        let copy = copy_of(pid, &list)?;
        let (came, room) = (Event::new()?, Event::new()?);
        unsafe {
            copy.Initialize(AUDCLNT_SHAREMODE_SHARED, CONVERT | if cfg!(debug_assertions) && std::env::var_os("VOISIFY_TEST_FROM").is_some() { 0 } else { AUDCLNT_STREAMFLAGS_LOOPBACK }, 2_000_000, 0, &format, None)?;
            copy.SetEventHandle(came.0)?;
            out.Initialize(AUDCLNT_SHAREMODE_SHARED, CONVERT, 400_000, 0, &format, None)?;
            out.SetEventHandle(room.0)?;
        }
        let (from, to): (IAudioCaptureClient, IAudioRenderClient) = unsafe { (copy.GetService()?, out.GetService()?) };
        let size = unsafe { out.GetBufferSize()? };
        unsafe { copy.Start()? };

        let mut volumes: Vec<ISimpleAudioVolume> = vec![];
        let mut chain: Option<Chain> = None;
        let mut store = Store::new(rate as f32);
        let (mut looked, mut volume, mut sounding, mut playing) = (None::<Instant>, 1f32, Instant::now(), false);
        let mut x: Vec<f32> = Vec::with_capacity(9600);
        let mut result = Ok(End::Done);
        'on: loop {
            if unsafe { WaitForMultipleObjects(&[came.0, room.0], false, 100) } == WAIT_FAILED { result = Err(windows::core::Error::from_thread()); break; }
            let w = self.wish();
            if !w.on || w.pid != pid { break; }
            if looked.is_none_or(|t| t.elapsed() > Duration::from_millis(250)) {
                looked = Some(Instant::now());
                volumes = sessions(pid).unwrap_or_default();
                match unsafe { list.GetDefaultAudioEndpoint(eRender, eMultimedia) }.and_then(|d| name(&d)) { Ok(n) if n == id => {} Ok(_) => { result = Ok(End::Again); break; } Err(e) => { result = Err(e); break; } } // headphones in or out
            }
            volume = volumes.iter().filter_map(|v| unsafe { v.GetMasterVolume() }.ok()).fold(if volumes.is_empty() { volume } else { 0. }, f32::max);
            if chain.is_none() && !volumes.is_empty() {
                let own = fs::read_to_string(owed()).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(volume);
                chain = Some(Chain::new(rate as f32, own, self.tap));
            }
            loop {
                let n = match unsafe { from.GetNextPacketSize() } { Ok(n) => n, Err(e) => { result = Err(e); break 'on; } };
                if n == 0 { break; }
                let (mut p, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                if let Err(e) = unsafe { from.GetBuffer(&mut p, &mut frames, &mut flags, None, None) } { result = Err(e); break 'on; }
                x.clear();
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null() { x.resize(frames as usize * 2, 0.); } else { x.extend_from_slice(unsafe { std::slice::from_raw_parts(p as *const f32, frames as usize * 2) }); }
                let _ = unsafe { from.ReleaseBuffer(frames) };
                if x.iter().any(|v| v.abs() > 1e-6) { sounding = Instant::now(); }
                let Some(c) = &mut chain else { continue };
                let told = c.feed(&mut x, volume, &w.bands, w.boost);
                if (told.original - volume).abs() > 1e-4 {
                    if told.original < volume && !owed().exists() { let _ = fs::write(owed(), format!("{volume}")); } // first the note, then the deed
                    for v in &volumes { let _ = unsafe { v.SetMasterVolume(told.original, std::ptr::null()) }; }
                    volume = told.original;
                }
                if c.on() {
                    if self.tap != c.tap { self.tap = c.tap; let t = if c.tap == Some(Tap::After) { "after" } else { "before" }; (self.note)(&format!("equalizer: the copy is taken {t} the volume, {rate} Hz")); let _ = fs::write(known(), t); }
                    self.say(State::On);
                }
                if c.hopeless() { result = Err(windows::core::Error::new(windows::core::HRESULT(0x8000_FFFFu32 as i32), "the copy could not be told from the original")); break 'on; }
                if w.watch { let m = c.dsp.meters(&x); for (a, v) in self.meters.iter().zip(m) { a.store(v.to_bits(), Relaxed); } }
                store.put(&x);
            }
            // nothing to hear for some seconds: let the sound card sleep
            let quiet = sounding.elapsed() > Duration::from_secs(5);
            if playing && quiet { unsafe { let _ = out.Stop(); let _ = out.Reset(); } playing = false; }
            if quiet || (!playing && store.len() < rate as usize / 25) { continue; }
            let free = match unsafe { out.GetCurrentPadding() } { Ok(p) => size - p, Err(e) => { result = Err(e); break; } };
            if free > 0 {
                match unsafe { to.GetBuffer(free) } {
                    Ok(p) => { store.take(unsafe { std::slice::from_raw_parts_mut(p as *mut f32, free as usize * 2) }); let _ = unsafe { to.ReleaseBuffer(free, 0) }; }
                    Err(e) => { result = Err(e); break; }
                }
            }
            if !playing { if let Err(e) = unsafe { out.Start() } { result = Err(e); break; } playing = true; }
        }
        self.give_back(pid);
        unsafe { let _ = copy.Stop(); let _ = out.Stop(); }
        for a in self.meters.iter() { a.store(0, Relaxed); }
        // a card that was pulled out is no failure, only a reason to start over with the next one
        if matches!(&result, Err(e) if e.code() == AUDCLNT_E_DEVICE_INVALIDATED || e.code() == AUDCLNT_E_SERVICE_NOT_RUNNING) { return Ok(End::Again); }
        result
    }
}

fn name(d: &IMMDevice) -> R<String> { unsafe { let p = d.GetId()?; let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as *const _)); Ok(s) } }
/// The volume knobs of everything the player plays through, on every sound card.
fn sessions(pid: u32) -> R<Vec<ISimpleAudioVolume>> {
    #[cfg(test)] // Wine has no list of them
    if let Some(v) = tests::KNOB.get() { return Ok(vec![v.0.clone()]); }
    let mut out = vec![];
    unsafe {
        let list: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let all = list.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for n in 0..all.GetCount()? {
            let Ok(m) = all.Item(n).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)) else { continue };
            let Ok(e) = m.GetSessionEnumerator() else { continue };
            for k in 0..e.GetCount().unwrap_or(0) {
                let Ok(c) = e.GetSession(k).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                if c.GetProcessId().ok() == Some(pid) && c.GetState().ok() != Some(AudioSessionStateExpired) { if let Ok(v) = c.cast() { out.push(v); } }
            }
        }
    }
    Ok(out)
}

#[cfg(debug_assertions)]
fn called(d: &IMMDevice) -> String {
    use windows::Win32::{Devices::FunctionDiscovery::PKEY_Device_FriendlyName, System::Com::STGM_READ};
    unsafe { d.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.Anonymous.Anonymous.Anonymous.pwszVal.to_string().unwrap_or_default()).unwrap_or_default() }
}
#[cfg(debug_assertions)]
fn test_card(list: &IMMDeviceEnumerator, way: EDataFlow, before: &str) -> R<Option<IMMDevice>> {
    let Ok(part) = std::env::var("VOISIFY_TEST_FROM") else { return Ok(None) };
    let part = format!("{before}{part}");
    let all = unsafe { list.EnumAudioEndpoints(way, DEVICE_STATE_ACTIVE)? };
    for n in 0..unsafe { all.GetCount()? } { let d = unsafe { all.Item(n)? }; if called(&d).contains(&part) { return Ok(Some(d)); } }
    Ok(None)
}
/// The copy of what one program plays.
fn copy_of(pid: u32, _list: &IMMDeviceEnumerator) -> R<IAudioClient> {
    #[cfg(debug_assertions)] // Wine has no copies of single programs; there the tests listen to a whole sound card, which is a microphone to it
    if let Some(d) = test_card(_list, eCapture, "Monitor of ")? { return unsafe { d.Activate(CLSCTX_ALL, None) }; }
    #[implement(IActivateAudioInterfaceCompletionHandler)]
    struct Done(HANDLE);
    impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl { fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> R<()> { unsafe { SetEvent(self.0) } } }
    let mut p = AUDIOCLIENT_ACTIVATION_PARAMS::default();
    p.ActivationType = AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK;
    p.Anonymous.ProcessLoopbackParams = AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE };
    let mut v = std::mem::ManuallyDrop::new(PROPVARIANT::default()); // points to `p`, so Windows must not free it
    unsafe {
        let inner = &mut *v.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB { cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32, pBlobData: &mut p as *mut _ as *mut u8 };
        let ready = Event::new()?;
        let handler: IActivateAudioInterfaceCompletionHandler = Done(ready.0).into();
        let iid: GUID = IAudioClient::IID;
        let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &iid, Some(&*v as *const PROPVARIANT), &handler)?;
        if WaitForSingleObject(ready.0, 4000).0 != 0 { std::mem::forget(ready); return Err(windows::core::Error::new(windows::core::HRESULT(0x8007_05B4u32 as i32), "Windows did not answer")); } // it may still answer later: the event has to stay
        let (mut code, mut got) = (windows::core::HRESULT(0), None);
        op.GetActivateResult(&mut code, &mut got)?;
        code.ok()?;
        got.ok_or_else(windows::core::Error::empty)?.cast()
    }
}

struct Event(HANDLE);
impl Event { fn new() -> R<Self> { Ok(Event(unsafe { CreateEventW(None, false, false, PCWSTR::null())? })) } }
impl Drop for Event { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }

/// Windows runs this thread on time, whatever else happens, and Gaming Mode does not slow it down.
struct Quick(Option<HANDLE>);
impl Quick {
    fn new() -> Self {
        let mut n = 0;
        unsafe {
            let s = THREAD_POWER_THROTTLING_STATE { Version: THREAD_POWER_THROTTLING_CURRENT_VERSION, ControlMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED, StateMask: 0 };
            let _ = SetThreadInformation(GetCurrentThread(), ThreadPowerThrottling, &s as *const _ as *const _, size_of_val(&s) as u32);
            Quick(AvSetMmThreadCharacteristicsW(w!("Audio"), &mut n).ok())
        }
    }
}
impl Drop for Quick { fn drop(&mut self) { if let Some(h) = self.0 { unsafe { let _ = AvRevertMmThreadCharacteristics(h); } } } }

/// Needs two sound cards: `VOISIFY_TEST_FROM` names the one the test tone is played on, the default one is the other. See tests/sound.sh.
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    pub struct Knob(pub ISimpleAudioVolume);
    unsafe impl Send for Knob {}
    unsafe impl Sync for Knob {}
    pub static KNOB: std::sync::OnceLock<Knob> = std::sync::OnceLock::new();
    fn client(d: &IMMDevice, flags: u32) -> R<(IAudioClient, WAVEFORMATEX)> {
        unsafe {
            let c: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
            let f = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: 48000, nAvgBytesPerSec: 384000, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
            c.Initialize(AUDCLNT_SHAREMODE_SHARED, flags | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 2_000_000, 0, &f, None)?;
            Ok((c, f))
        }
    }
    /// Listens to the default card for a while: how loud, and the highest peak.
    fn listen(ms: u64) -> (f32, f32) { listen_to(ms, None) }
    fn listen_to(ms: u64, d: Option<IMMDevice>) -> (f32, f32) {
        unsafe {
            let list: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let (c, _) = client(&d.unwrap_or_else(|| list.GetDefaultAudioEndpoint(eCapture, eMultimedia).unwrap()), 0).unwrap();
            let g: IAudioCaptureClient = c.GetService().unwrap();
            c.Start().unwrap();
            let (t, mut sum, mut n, mut peak) = (Instant::now(), 0f64, 0usize, 0f32);
            while t.elapsed() < Duration::from_millis(ms) {
                std::thread::sleep(Duration::from_millis(5));
                while g.GetNextPacketSize().unwrap() > 0 {
                    let (mut p, mut f, mut fl) = (std::ptr::null_mut(), 0, 0);
                    g.GetBuffer(&mut p, &mut f, &mut fl, None, None).unwrap();
                    for v in std::slice::from_raw_parts(p as *const f32, f as usize * 2) { sum += (*v as f64).powi(2); peak = peak.max(v.abs()); n += 1; }
                    g.ReleaseBuffer(f).unwrap();
                }
            }
            c.Stop().unwrap();
            ((sum / n.max(1) as f64).sqrt() as f32, peak)
        }
    }
    #[test]
    #[ignore]
    fn carries_sound() {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).unwrap(); }
        let _ = fs::create_dir_all(owed().parent().unwrap());
        let _ = fs::remove_file(known()); let _ = fs::remove_file(owed());
        let list: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap() };
        let card = test_card(&list, eRender, "").unwrap().expect("the card for the test tone");
        // the "player": 440 Hz at half of full scale
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let (c, _) = client(&card, 0).unwrap();
        let mine: ISimpleAudioVolume = unsafe { c.GetService().unwrap() };
        let _ = KNOB.set(Knob(mine.clone()));
        let send = Carrier(c.clone());
        let play = std::thread::spawn(move || unsafe {
            let send = send;
            let c = &send.0;
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let (r, size, mut t): (IAudioRenderClient, u32, u64) = (c.GetService().unwrap(), c.GetBufferSize().unwrap(), 0);
            c.Start().unwrap();
            while !s.load(Relaxed) {
                let n = (size - c.GetCurrentPadding().unwrap()).min(2400);
                if n > 0 {
                    let p = std::slice::from_raw_parts_mut(r.GetBuffer(n).unwrap() as *mut f32, n as usize * 2);
                    for f in p.chunks_exact_mut(2) { let v = 0.5 * (t as f32 * 440. / 48000. * std::f32::consts::TAU).sin(); t = (t + 1) % 48000; (f[0], f[1]) = (v, v); }
                    r.ReleaseBuffer(n, 0).unwrap();
                }
                std::thread::sleep(Duration::from_millis(8));
            }
            c.Stop().unwrap();
        });
        struct Carrier(IAudioClient);
        unsafe impl Send for Carrier {}
        std::thread::sleep(Duration::from_millis(400));
        let db = |v: f32| 20. * (v / (0.5 / 2f32.sqrt())).max(1e-6).log10();
        println!("the player: {:.1} dB on its own card", db(listen_to(400, test_card(&list, eCapture, "Monitor of ").unwrap()).0));
        println!("before: {:.1} dB on the other card", db(listen(400).0));
        let mut e = Sound::new(|| {}, |l| println!("{l}"));
        let w = Wish { on: true, pid: std::process::id(), bands: [0.; 10], boost: 1., watch: true };
        e.set(w);
        let t = Instant::now();
        while e.state() != State::On { assert!(t.elapsed() < Duration::from_secs(12), "{:?}", e.state()); std::thread::sleep(Duration::from_millis(20)); }
        println!("took over after {} ms", t.elapsed().as_millis());
        std::thread::sleep(Duration::from_millis(400));
        let (level, peak) = listen(3000);
        println!("flat: {:.2} dB, peak {peak:.2}, original at {:.4}", db(level), unsafe { mine.GetMasterVolume().unwrap() });
        assert!(db(level).abs() < 0.6 && peak < 0.6);
        assert!(unsafe { mine.GetMasterVolume().unwrap() } < 0.01 && owed().exists());
        let mut b = [0.; 10]; b[4] = 6.;
        e.set(Wish { bands: b, ..w });
        std::thread::sleep(Duration::from_millis(500));
        let want = crate::sound::response(&b, 440.);
        let got = db(listen(1000).0);
        println!("500 Hz +6: {got:.2} dB, the curve says {want:.2}; meters {:?}", e.meters().map(|m| (m * 10.) as i32));
        assert!((got - want).abs() < 0.7);
        e.set(Wish { boost: 4., ..w });
        std::thread::sleep(Duration::from_millis(500));
        let (level, peak) = listen(1000);
        println!("400 %: {:.2} dB, peak {peak:.3}", db(level));
        assert!(peak <= 1.0 && db(level) > 4.);
        // off: the original is back, and nothing is owed
        e.set(Wish { on: false, ..w });
        std::thread::sleep(Duration::from_millis(500));
        assert!((unsafe { mine.GetMasterVolume().unwrap() } - 1.).abs() < 0.01 && !owed().exists() && e.state() == State::Off);
        // a crash leaves the original turned down; the next start makes up for it, with the equalizer off as well
        unsafe { mine.SetMasterVolume(crate::sound::LOW, std::ptr::null()).unwrap(); }
        fs::write(owed(), "1").unwrap();
        let mut e2 = Sound::new(|| {}, |l| println!("{l}"));
        e2.set(Wish { on: false, ..w });
        std::thread::sleep(Duration::from_millis(900));
        assert!((unsafe { mine.GetMasterVolume().unwrap() } - 1.).abs() < 0.01 && !owed().exists());
        // known from last time: quicker, and ending the program gives the volume back
        let t = Instant::now();
        e2.set(w);
        while e2.state() != State::On { assert!(t.elapsed() < Duration::from_secs(8)); std::thread::sleep(Duration::from_millis(20)); }
        println!("second time after {} ms", t.elapsed().as_millis());
        e2.end(); e.end();
        assert!((unsafe { mine.GetMasterVolume().unwrap() } - 1.).abs() < 0.01 && !owed().exists());
        stop.store(true, Relaxed);
        play.join().unwrap();
    }
}
