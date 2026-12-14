use crate::backend::{sh_quote, Track};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const RATE: f64 = 44_100.0;
const FRAMES_PER_CHUNK: usize = 512; // ~11.6 ms

struct PlayState {
    pos: f64,     // frames, fractional
    speed: f64,   // 1.0 = normal; negative = reverse (scratch)
    paused: bool,
    finished: bool,
    volume: f64,  // 0..100
    scratching: bool,
    error: Option<String>,
}

pub struct Player {
    track: Option<Track>,
    shared: Option<Arc<Mutex<PlayState>>>,
    stop_flag: Option<Arc<AtomicBool>>,
    audio_thread: Option<JoinHandle<()>>,
    loading: Option<Receiver<Result<Arc<Vec<i16>>, String>>>,
    pending_offset: f64,
    pending_paused: bool,
    speed: i32,
    volume: i32,
    scratching: bool,
    paused_before_scratch: bool,
    error: Option<String>,
    cache_map: Arc<Mutex<HashMap<String, PathBuf>>>,
    cache_dir: PathBuf,
    preload_done: Arc<AtomicUsize>,
    preload_total: usize,
    preload_stop: Option<Arc<AtomicBool>>,
    preload_join: Option<JoinHandle<()>>,
}

impl Player {
    pub fn new() -> Self {
        Self {
            track: None,
            shared: None,
            stop_flag: None,
            audio_thread: None,
            loading: None,
            pending_offset: 0.0,
            pending_paused: false,
            speed: 100,
            volume: 80,
            scratching: false,
            paused_before_scratch: false,
            error: None,
            cache_map: Arc::new(Mutex::new(HashMap::new())),
            cache_dir: std::env::temp_dir().join(format!("bc1-emulator-preload-{}", std::process::id())),
            preload_done: Arc::new(AtomicUsize::new(0)),
            preload_total: 0,
            preload_stop: None,
            preload_join: None,
        }
    }

    pub fn track(&self) -> Option<&Track> {
        self.track.as_ref()
    }

    pub fn is_playing(&self) -> bool {
        self.shared
            .as_ref()
            .map(|s| {
                let st = s.lock().unwrap();
                !st.paused && !st.finished
            })
            .unwrap_or(false)
    }

    pub fn is_paused(&self) -> bool {
        self.shared
            .as_ref()
            .map(|s| s.lock().unwrap().paused)
            .unwrap_or(self.pending_paused)
    }

    pub fn is_loading(&self) -> bool {
        self.loading.is_some()
    }

    pub fn take_error(&mut self) -> Option<String> {
        if self.error.is_some() {
            return self.error.take();
        }
        if let Some(shared) = &self.shared {
            if let Some(e) = shared.lock().unwrap().error.take() {
                return Some(e);
            }
        }
        None
    }

    pub fn position(&self) -> f64 {
        if let Some(shared) = &self.shared {
            let st = shared.lock().unwrap();
            return st.pos.max(0.0) / RATE;
        }
        self.pending_offset
    }

    pub fn play(&mut self, track: &Track, offset: f64) -> Result<(), String> {
        self.stop_audio();
        self.track = Some(track.clone());
        self.pending_offset = offset.max(0.0);
        self.pending_paused = false;
        self.scratching = false;
        self.error = None;

        // If the background preloader already prepared this track, load the
        // cached PCM file instead of decoding it again with ffmpeg.
        let cached = self
            .cache_map
            .lock()
            .unwrap()
            .get(&track.source)
            .cloned();
        let track_clone = track.clone();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let res = match cached {
                Some(path) => read_pcm_file(&path),
                None => decode_pcm(&track_clone),
            };
            let _ = tx.send(res);
        });
        self.loading = Some(rx);
        Ok(())
    }

    /// Must be called frequently from the UI thread.
    pub fn tick(&mut self) {
        if let Some(rx) = self.loading.take() {
            match rx.try_recv() {
                Ok(Ok(pcm)) => {
                    self.start_audio(pcm);
                }
                Ok(Err(e)) => {
                    self.error = Some(e);
                }
                Err(TryRecvError::Empty) => {
                    self.loading = Some(rx);
                }
                Err(TryRecvError::Disconnected) => {
                    self.error = Some("Decodifica interrotta".to_string());
                }
            }
        }
    }

    fn start_audio(&mut self, pcm: Arc<Vec<i16>>) {
        self.stop_audio();
        let frames = (pcm.len() / 2) as f64;
        let start = (self.pending_offset * RATE).clamp(0.0, (frames - 1.0).max(0.0));
        let speed = if self.pending_paused { 0.0 } else { self.speed as f64 / 100.0 };
        let shared = Arc::new(Mutex::new(PlayState {
            pos: start,
            speed,
            paused: self.pending_paused,
            finished: false,
            volume: self.volume as f64,
            scratching: false,
            error: None,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let shared2 = shared.clone();
        let stop2 = stop.clone();

        let join = thread::spawn(move || audio_loop(pcm, shared2, stop2));
        self.shared = Some(shared);
        self.stop_flag = Some(stop);
        self.audio_thread = Some(join);
    }

    fn stop_audio(&mut self) {
        if let Some(flag) = &self.stop_flag {
            flag.store(true, Ordering::Relaxed);
        }
        if let Some(join) = self.audio_thread.take() {
            let _ = join.join();
        }
        self.stop_flag = None;
        self.shared = None;
    }

    pub fn pause(&mut self) {
        if self.loading.is_some() {
            self.pending_paused = true;
            return;
        }
        if let Some(shared) = &self.shared {
            let mut st = shared.lock().unwrap();
            if !st.finished {
                st.paused = true;
                st.speed = 0.0;
            }
        }
    }

    pub fn resume(&mut self) {
        if self.loading.is_some() {
            self.pending_paused = false;
            return;
        }
        if let Some(shared) = &self.shared {
            let mut st = shared.lock().unwrap();
            if !st.finished {
                st.paused = false;
                st.speed = self.speed as f64 / 100.0;
            }
        }
    }

    pub fn stop(&mut self) {
        self.stop_audio();
        self.loading = None;
        self.track = None;
        self.pending_offset = 0.0;
        self.pending_paused = false;
        self.scratching = false;
    }

    pub fn seek(&mut self, position: f64) -> Result<(), String> {
        let pos = (position.max(0.0) * RATE).max(0.0);
        if let Some(shared) = &self.shared {
            let mut st = shared.lock().unwrap();
            st.pos = pos;
            st.finished = false;
            return Ok(());
        }
        self.pending_offset = position.max(0.0);
        Ok(())
    }

    pub fn set_speed(&mut self, speed: i32) {
        self.speed = speed.clamp(50, 150);
        if !self.scratching {
            if let Some(shared) = &self.shared {
                let mut st = shared.lock().unwrap();
                st.speed = self.speed as f64 / 100.0;
            }
        }
    }

    pub fn set_volume(&mut self, volume: i32) {
        self.volume = volume.clamp(0, 100);
        if let Some(shared) = &self.shared {
            shared.lock().unwrap().volume = self.volume as f64;
        }
    }

    /// Start a scratch gesture (drag). Playback continues forward/backward
    /// according to `scratch_rate` until `scratch_end`.
    pub fn scratch_begin(&mut self) {
        if self.loading.is_some() {
            self.scratching = true;
            self.pending_paused = false;
            return;
        }
        if let Some(shared) = &self.shared {
            let mut st = shared.lock().unwrap();
            self.paused_before_scratch = st.paused;
            self.scratching = true;
            st.paused = false;
            st.finished = false;
            st.scratching = true;
            st.speed = 0.0;
        }
    }

    pub fn scratch_rate(&mut self, rate: f64) {
        if let Some(shared) = &self.shared {
            let mut st = shared.lock().unwrap();
            st.paused = false;
            st.speed = rate.clamp(-3.0, 3.0);
        }
    }

    pub fn scratch_end(&mut self) {
        if !self.scratching {
            return;
        }
        self.scratching = false;
        if let Some(shared) = &self.shared {
            let mut st = shared.lock().unwrap();
            st.scratching = false;
            st.speed = self.speed as f64 / 100.0;
            st.paused = self.paused_before_scratch;
            if st.paused {
                st.speed = 0.0;
            }
        }
    }

    /// True exactly once when the track reached its end.
    pub fn finished(&mut self) -> bool {
        let finished = self
            .shared
            .as_ref()
            .map(|s| s.lock().unwrap().finished)
            .unwrap_or(false);
        if finished {
            self.stop_audio();
            return true;
        }
        false
    }

    /// Decode every track to a temporary PCM file in the background, so that
    /// playback can start instantly without waiting for ffmpeg.
    pub fn preload_tracks(&mut self, tracks: &[Track]) {
        self.cancel_preload();
        if tracks.is_empty() {
            return;
        }
        let _ = fs::create_dir_all(&self.cache_dir);

        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let cache = self.cache_map.clone();
        let done = self.preload_done.clone();
        let dir = self.cache_dir.clone();
        let tracks: Vec<Track> = tracks.to_vec();
        let total = tracks.len();

        self.preload_total = total;
        done.store(0, Ordering::Relaxed);

        let join = thread::spawn(move || {
            for (i, track) in tracks.iter().enumerate() {
                if stop2.load(Ordering::Relaxed) {
                    break;
                }
                let already = cache.lock().unwrap().contains_key(&track.source);
                if !already {
                    let out = dir.join(format!("{:03}.pcm", i));
                    if decode_to_file(track, &out).is_ok()
                        && !stop2.load(Ordering::Relaxed)
                    {
                        cache.lock().unwrap().insert(track.source.clone(), out);
                    }
                }
                done.fetch_add(1, Ordering::Relaxed);
            }
        });

        self.preload_stop = Some(stop);
        self.preload_join = Some(join);
    }

    pub fn is_preloading(&self) -> bool {
        self.preload_join
            .as_ref()
            .map(|j| !j.is_finished())
            .unwrap_or(false)
    }

    /// (decoded tracks, total tracks) of the current preload run.
    pub fn preload_progress(&self) -> (usize, usize) {
        let done = self.preload_done.load(Ordering::Relaxed);
        (done.min(self.preload_total), self.preload_total)
    }

    /// Stop the background preloader and throw away the decoded cache.
    /// The worker is detached: a currently decoding track may keep running
    /// briefly, but it will not touch the cache once `stop` is set.
    pub fn cancel_preload(&mut self) {
        if let Some(stop) = self.preload_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        self.preload_join = None;
        self.preload_total = 0;
        self.preload_done.store(0, Ordering::Relaxed);
        self.cache_map.lock().unwrap().clear();
        let _ = fs::remove_dir_all(&self.cache_dir);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop_audio();
        self.cancel_preload();
        let _ = fs::remove_dir_all(&self.cache_dir);
    }
}

fn bytes_to_samples(bytes: &[u8]) -> Vec<i16> {
    let mut samples = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        samples.push(i16::from_le_bytes([chunk[0], chunk[1]]));
    }
    samples
}

fn read_pcm_file(path: &Path) -> Result<Arc<Vec<i16>>, String> {
    let bytes = fs::read(path).map_err(|e| format!("Cache PCM non leggibile: {e}"))?;
    if bytes.len() < 4 {
        return Err("Cache PCM vuota".to_string());
    }
    Ok(Arc::new(bytes_to_samples(&bytes)))
}

/// Decode a track to a raw s16le PCM file used by the preloader.
fn decode_to_file(track: &Track, out: &Path) -> Result<(), String> {
    let out_s = out.to_string_lossy();
    let cmd = if track.is_cdda() {
        format!(
            "gio cat {} | ffmpeg -hide_banner -loglevel error -i pipe:0 \
             -vn -sn -dn -f s16le -ar 44100 -ac 2 -y {}",
            sh_quote(&track.source),
            sh_quote(&out_s)
        )
    } else {
        format!(
            "ffmpeg -hide_banner -loglevel error -i {} \
             -vn -sn -dn -f s16le -ar 44100 -ac 2 -y {}",
            sh_quote(&track.source),
            sh_quote(&out_s)
        )
    };
    let output = Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Precaricamento fallito: {e}"))?;
    if !output.status.success() {
        let msg = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let _ = fs::remove_file(out);
        return Err(if msg.is_empty() {
            "Precaricamento fallito".to_string()
        } else {
            msg
        });
    }
    match fs::metadata(out) {
        Ok(m) if m.len() >= 4 => Ok(()),
        _ => {
            let _ = fs::remove_file(out);
            Err("Precaricamento vuoto".to_string())
        }
    }
}

fn decode_pcm(track: &Track) -> Result<Arc<Vec<i16>>, String> {
    let cmd = if track.is_cdda() {
        format!(
            "gio cat {} | ffmpeg -hide_banner -loglevel error -i pipe:0 \
             -vn -sn -dn -f s16le -ar 44100 -ac 2 -",
            sh_quote(&track.source)
        )
    } else {
        format!(
            "ffmpeg -hide_banner -loglevel error -i {} \
             -vn -sn -dn -f s16le -ar 44100 -ac 2 -",
            sh_quote(&track.source)
        )
    };
    let output = Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Decodifica fallita: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    if output.stdout.len() < 4 {
        return Err("Decodifica vuota".to_string());
    }
    Ok(Arc::new(bytes_to_samples(&output.stdout)))
}

fn sample_at(pcm: &[i16], pos: f64, volume: f64) -> (i16, i16) {
    let frames = (pcm.len() / 2) as isize;
    if frames <= 0 || pos < 0.0 {
        return (0, 0);
    }
    let i = pos.floor() as isize;
    let frac = pos - i as f64;
    let at = |idx: isize| -> i16 {
        if idx < 0 || idx >= frames {
            0
        } else {
            pcm[idx as usize * 2]
        }
    };
    let at_r = |idx: isize| -> i16 {
        if idx < 0 || idx >= frames {
            0
        } else {
            pcm[idx as usize * 2 + 1]
        }
    };
    let gain = (volume / 100.0).clamp(0.0, 1.5);
    let l = at(i) as f64 * (1.0 - frac) + at(i + 1) as f64 * frac;
    let r = at_r(i) as f64 * (1.0 - frac) + at_r(i + 1) as f64 * frac;
    (
        (l * gain).clamp(i16::MIN as f64, i16::MAX as f64) as i16,
        (r * gain).clamp(i16::MIN as f64, i16::MAX as f64) as i16,
    )
}

fn audio_loop(pcm: Arc<Vec<i16>>, shared: Arc<Mutex<PlayState>>, stop: Arc<AtomicBool>) {
    let mut child: Child = match Command::new("aplay")
        .args(["-q", "-f", "cd", "-B", "60000", "-F", "15000"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            let mut st = shared.lock().unwrap();
            st.finished = true;
            st.error = Some(format!("aplay non disponibile: {e}"));
            return;
        }
    };
    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.wait();
        return;
    };
    let total_frames = (pcm.len() / 2) as f64;
    let mut next = Instant::now();

    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let (pos, speed, paused, volume) = {
            let st = shared.lock().unwrap();
            (st.pos, st.speed, st.paused, st.volume)
        };
        let active = !paused && speed.abs() > 0.00001;
        let mut buffer = Vec::with_capacity(FRAMES_PER_CHUNK * 4);
        let mut p = pos;
        for _ in 0..FRAMES_PER_CHUNK {
            let (l, r) = if active { sample_at(&pcm, p, volume) } else { (0, 0) };
            buffer.extend_from_slice(&l.to_le_bytes());
            buffer.extend_from_slice(&r.to_le_bytes());
            p += speed;
        }

        {
            let mut st = shared.lock().unwrap();
            // Advance from the latest position (a seek may have arrived meanwhile)
            if !st.paused {
                st.pos += st.speed * FRAMES_PER_CHUNK as f64;
            }
            if st.pos < 0.0 {
                st.pos = 0.0;
                st.speed = 0.0;
            }
            if st.pos >= total_frames {
                st.pos = (total_frames - 1.0).max(0.0);
                st.speed = 0.0;
                if !st.scratching {
                    st.finished = true;
                }
            }
        }

        if let Err(e) = stdin.write_all(&buffer) {
            let mut st = shared.lock().unwrap();
            st.error = Some(format!("Errore output audio: {e}"));
            st.finished = true;
            break;
        }

        next += Duration::from_secs_f64(FRAMES_PER_CHUNK as f64 / RATE);
        let now = Instant::now();
        if next > now {
            thread::sleep(next - now);
        } else {
            // avoid runaway if the system was stalled
            next = now;
        }
    }
    drop(stdin);
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::TrackKind;

    #[test]
    fn preload_all_tracks_then_play_from_cache() {
        let path = "/tmp/test440.wav";
        if !std::path::Path::new(path).exists() {
            return;
        }
        let track = Track {
            label: "test".to_string(),
            source: path.to_string(),
            kind: TrackKind::File,
        };
        let mut p = Player::new();
        p.preload_tracks(std::slice::from_ref(&track));
        assert!(p.is_preloading());
        for _ in 0..80 {
            if !p.is_preloading() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(!p.is_preloading(), "preload did not finish in time");
        assert_eq!(p.preload_progress(), (1, 1));
        assert!(p.cache_map.lock().unwrap().contains_key(path));

        p.play(&track, 0.0).unwrap();
        for _ in 0..40 {
            p.tick();
            if !p.is_loading() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(!p.is_loading(), "cached track did not start");
        assert!(p.track().is_some());
        p.stop();
    }

    #[test]
    fn decode_and_positions() {
        let path = "/tmp/test440.wav";
        if !std::path::Path::new(path).exists() {
            return;
        }
        let track = Track {
            label: "test".to_string(),
            source: path.to_string(),
            kind: TrackKind::File,
        };
        let mut p = Player::new();
        p.play(&track, 0.5).unwrap();
        for _ in 0..40 {
            p.tick();
            if !p.is_loading() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(!p.is_loading());
        std::thread::sleep(Duration::from_millis(200));
        assert!(p.position() >= 0.5);
        p.seek(2.0).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        let before = p.position();
        p.scratch_begin();
        p.scratch_rate(-2.0);
        std::thread::sleep(Duration::from_millis(300));
        let after = p.position();
        assert!(after < before, "reverse scratch must move backwards: {before} -> {after}");
        p.scratch_end();

        p.set_speed(150);
        std::thread::sleep(Duration::from_millis(100));
        p.seek(1.0).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert!(p.position() >= 0.9);
        p.stop();
    }
}

pub fn rip(track: &Track, out_wav: &str) -> std::thread::JoinHandle<Result<(), String>> {
    let track = track.clone();
    let out = out_wav.to_string();
    std::thread::spawn(move || {
        let cmd = if track.is_cdda() {
            format!(
                "gio cat {} | ffmpeg -hide_banner -loglevel error -i pipe:0 \
                 -vn -sn -dn -ar 44100 -ac 2 -sample_fmt s16 -y {}",
                sh_quote(&track.source),
                sh_quote(&out)
            )
        } else {
            format!(
                "ffmpeg -hide_banner -loglevel error -i {} \
                 -vn -sn -dn -ar 44100 -ac 2 -sample_fmt s16 -y {}",
                sh_quote(&track.source),
                sh_quote(&out)
            )
        };
        let status = Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() && std::path::Path::new(&out).exists() {
            Ok(())
        } else {
            Err("Rip fallito".to_string())
        }
    })
}
