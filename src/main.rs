#![cfg_attr(windows, windows_subsystem = "windows")]

mod backend;
mod player;

use backend::{DiscState, Track, TrackKind};
use eframe::egui;
use egui::{Align, Color32, Frame, Layout, RichText, Sense, Stroke, Vec2};
use player::Player;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const BG: Color32 = Color32::from_rgb(0xd8, 0xd6, 0xcf);
const BG2: Color32 = Color32::from_rgb(0xcf, 0xca, 0xc0);
const PANEL: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
const LCD_BG: Color32 = Color32::from_rgb(0x1a, 0x1a, 0x18);
const LCD_FG: Color32 = Color32::from_rgb(0xf2, 0xf2, 0xea);
const ORANGE: Color32 = Color32::from_rgb(0xff, 0x6a, 0x2a);
const BTN: Color32 = Color32::from_rgb(0xec, 0xea, 0xe4);
const BTN_DARK: Color32 = Color32::from_rgb(0xb8, 0xb4, 0xaa);
const TEXT: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x1f);
const MUTED: Color32 = Color32::from_rgb(0x5a, 0x5a, 0x5a);
const GREEN: Color32 = Color32::from_rgb(0x6a, 0xd3, 0x6a);
const YELLOW: Color32 = Color32::from_rgb(0xf2, 0xd3, 0x5a);
const RED: Color32 = Color32::from_rgb(0xff, 0x5a, 0x4a);

#[derive(Clone, Copy, PartialEq, Eq)]
enum DiscKind {
    None,
    Audio,
    Data,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RepeatMode {
    Off,
    One,
    All,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TimeField {
    Track,
    Min,
    Sec,
}

struct BC1App {
    devices: Vec<String>,
    device: Option<String>,
    disc: DiscState,
    disc_kind: DiscKind,
    tracks: Vec<Track>,
    selected: usize,
    current: Option<usize>,
    player: Player,
    status: String,
    varispeed: i32,
    repeat: RepeatMode,
    cue_points: [Option<f64>; 3],
    cue_store: HashMap<String, [Option<f64>; 3]>,
    time_field: TimeField,
    entry: [String; 3],
    bpm: i32,
    taps: Vec<Instant>,
    sync_on: bool,
    power: bool,
    volume: i32,
    last_poll: Instant,
    last_key: String,
    jog_x: f32,
    pending_play: Option<(usize, f64)>,
    preload_was_running: bool,
}

impl BC1App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut visuals = egui::Visuals::light();
        visuals.panel_fill = BG;
        visuals.window_fill = BG;
        visuals.override_text_color = Some(TEXT);
        cc.egui_ctx.set_visuals(visuals);

        let mut app = Self {
            devices: Vec::new(),
            device: None,
            disc: DiscState::default(),
            disc_kind: DiscKind::None,
            tracks: Vec::new(),
            selected: 0,
            current: None,
            player: Player::new(),
            status: "Pronto. Inserisci un CD.".to_string(),
            varispeed: 100,
            repeat: RepeatMode::Off,
            cue_points: [None; 3],
            cue_store: HashMap::new(),
            time_field: TimeField::Track,
            entry: [String::new(), String::new(), String::new()],
            bpm: 120,
            taps: Vec::new(),
            sync_on: false,
            power: true,
            volume: 80,
            last_poll: Instant::now() - Duration::from_secs(10),
            last_key: String::new(),
            jog_x: 0.5,
            pending_play: None,
            preload_was_running: false,
        };
        app.load_cues();
        app
    }

    fn cue_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        PathBuf::from(home).join(".config").join("bc1_emulator_cues.txt")
    }

    fn legacy_cue_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        PathBuf::from(home).join(".config").join("bc1_rust_cues.txt")
    }

    fn load_cues(&mut self) {
        let path = if Self::cue_path().exists() {
            Self::cue_path()
        } else {
            // Keep cues created before the project was renamed.
            Self::legacy_cue_path()
        };
        let Ok(text) = fs::read_to_string(path) else { return };
        for line in text.lines() {
            let mut parts = line.split('\t');
            let Some(key) = parts.next() else { continue };
            let Some(vals) = parts.next() else { continue };
            let mut arr = [None; 3];
            for (i, v) in vals.split(',').enumerate().take(3) {
                if let Ok(n) = v.trim().parse::<f64>() {
                    arr[i] = Some(n);
                }
            }
            self.cue_store.insert(key.to_string(), arr);
        }
    }

    fn save_cues(&self) {
        let path = Self::cue_path();
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let mut text = String::new();
        for (key, arr) in &self.cue_store {
            let vals: Vec<String> = arr
                .iter()
                .map(|v| v.map(|n| format!("{n:.2}")).unwrap_or_default())
                .collect();
            text.push_str(key);
            text.push('\t');
            text.push_str(&vals.join(","));
            text.push('\n');
        }
        let _ = fs::write(path, text);
    }

    fn disc_key(&self) -> String {
        let label = self.disc.label.clone().unwrap_or_else(|| "disc".to_string());
        format!(
            "{}|{}|{}|{}",
            self.device.clone().unwrap_or_default(),
            label,
            self.tracks.len(),
            self.disc.mountpoint.clone().unwrap_or_default()
        )
    }

    // ---------- polling ----------
    fn tick_poll(&mut self) {
        if self.last_poll.elapsed() < Duration::from_millis(1800) {
            return;
        }
        self.last_poll = Instant::now();

        let devs = backend::list_devices();
        if devs != self.devices {
            self.devices = devs;
            if self
                .device
                .as_ref()
                .map(|d| !self.devices.contains(d))
                .unwrap_or(true)
            {
                self.device = self.devices.first().cloned();
                self.last_key.clear();
            }
        }
        let Some(dev) = self.device.clone() else {
            if self.disc_kind != DiscKind::None {
                self.clear_disc();
                self.status = "Nessun lettore CD rilevato.".to_string();
            }
            return;
        };

        let st = backend::disc_state(&dev);
        let key = format!(
            "{}|{}|{}|{}|{}",
            dev,
            st.present,
            st.label.clone().unwrap_or_default(),
            st.mountpoint.clone().unwrap_or_default(),
            st.fstype.clone().unwrap_or_default()
        );
        if key == self.last_key {
            return;
        }
        self.last_key = key;
        self.disc = st.clone();
        if !st.present {
            self.clear_disc();
            self.status = "Nessun disco inserito.".to_string();
        } else if st.mountpoint.is_some() || st.fstype.is_some() {
            self.load_data_disc(&dev, false);
        } else {
            self.load_audio_disc(&dev);
        }
    }

    fn clear_disc(&mut self) {
        self.player.cancel_preload();
        self.player.stop();
        self.pending_play = None;
        self.preload_was_running = false;
        self.tracks.clear();
        self.current = None;
        self.selected = 0;
        self.disc_kind = DiscKind::None;
        self.cue_points = [None; 3];
    }

    fn load_audio_disc(&mut self, dev: &str) {
        self.player.cancel_preload();
        self.player.stop();
        self.pending_play = None;
        self.preload_was_running = false;
        self.status = "Lettura CD audio...".to_string();
        if let Err(e) = backend::mount_cdda(dev) {
            self.status = format!("Errore CD audio: {e}");
        }
        match backend::list_cdda_tracks(dev) {
            Ok(names) if !names.is_empty() => {
                self.disc_kind = DiscKind::Audio;
                self.tracks = names
                    .into_iter()
                    .map(|n| Track {
                        label: n.clone(),
                        source: format!("{}{}", backend::cdda_uri(dev), n),
                        kind: TrackKind::Cdda,
                    })
                    .collect();
                self.current = None;
                self.selected = 0;
                self.restore_cues();
                self.status = format!("CD audio pronto: {} tracce.", self.tracks.len());
                self.start_preload();
            }
            Ok(_) => {
                self.load_data_disc(dev, true);
            }
            Err(e) => {
                self.clear_disc();
                self.status = format!("Disco non leggibile come audio: {e}");
            }
        }
    }

    fn load_data_disc(&mut self, dev: &str, auto_mount: bool) {
        self.player.cancel_preload();
        self.player.stop();
        self.pending_play = None;
        self.preload_was_running = false;
        let mp = if auto_mount {
            backend::mount_data(dev).ok().flatten()
        } else {
            self.disc
                .mountpoint
                .clone()
                .or_else(|| backend::find_mountpoint(dev))
        };
        let Some(mp) = mp else {
            self.disc_kind = DiscKind::Data;
            self.tracks.clear();
            self.status = "Disco dati rilevato. Premi MONTA CD DATI.".to_string();
            return;
        };
        self.disc.mountpoint = Some(mp.clone());
        self.disc_kind = DiscKind::Data;
        self.tracks = backend::scan_audio_files(&mp);
        self.current = None;
        self.selected = 0;
        self.restore_cues();
        if self.tracks.is_empty() {
            self.status = format!("Disco dati montato in {mp}. Nessun file audio, usa APRI CARTELLA.");
        } else {
            self.status = format!("Disco dati montato in {mp}: {} file audio.", self.tracks.len());
            self.start_preload();
        }
    }

    fn start_preload(&mut self) {
        self.pending_play = None;
        self.player.preload_tracks(&self.tracks);
        if self.player.is_preloading() {
            self.preload_was_running = true;
            let (done, total) = self.player.preload_progress();
            self.status = format!("Precaricamento {}/{} tracce...", done, total);
        } else {
            self.preload_was_running = false;
        }
    }

    fn restore_cues(&mut self) {
        let key = self.disc_key();
        self.cue_points = *self.cue_store.get(&key).unwrap_or(&[None; 3]);
    }

    fn persist_cues(&mut self) {
        let key = self.disc_key();
        self.cue_store.insert(key, self.cue_points);
        self.save_cues();
    }

    // ---------- player / transport ----------
    fn require_power(&self) -> bool {
        if !self.power {
            return false;
        }
        true
    }

    fn tick_player(&mut self) {
        let was_loading = self.player.is_loading();
        self.player.tick();
        if let Some(e) = self.player.take_error() {
            self.status = format!("Errore audio: {e}");
        }
        if was_loading && !self.player.is_loading() && self.player.track().is_some() {
            if let Some(idx) = self.current {
                if let Some(track) = self.tracks.get(idx) {
                    self.status = format!("PLAY  T{:02}  {}", idx + 1, track.label);
                }
            }
        }

        let preloading = self.player.is_preloading();
        if preloading {
            let (done, total) = self.player.preload_progress();
            self.status = format!("Precaricamento {done}/{total} tracce...");
        } else if self.preload_was_running {
            self.preload_was_running = false;
            let (_, total) = self.player.preload_progress();
            self.status = format!("Precaricamento completato: {total} tracce pronte.");
            if let Some((idx, offset)) = self.pending_play.take() {
                self.play_track_at(idx, offset);
            }
        }

        if self.player.finished() {
            self.on_track_end();
        }
    }

    fn play_track_at(&mut self, idx: usize, offset: f64) {
        if !self.require_power() {
            self.status = "Accendi il dispositivo (POWER).".to_string();
            return;
        }
        let Some(track) = self.tracks.get(idx).cloned() else { return };
        // All tracks are prepared before playback: queue the request until the
        // background preloader has finished decoding the whole disc.
        if self.player.is_preloading() {
            self.pending_play = Some((idx, offset));
            self.selected = idx;
            let (done, total) = self.player.preload_progress();
            self.status = format!(
                "In coda T{:02}  ·  precaricamento {}/{}",
                idx + 1,
                done,
                total
            );
            return;
        }
        self.player.set_speed(self.varispeed);
        match self.player.play(&track, offset) {
            Ok(_) => {
                self.current = Some(idx);
                self.selected = idx;
                self.status = format!(
                    "Caricamento  T{:02}  {}{}",
                    idx + 1,
                    track.label,
                    if offset > 0.01 {
                        format!("  @ {}", fmt_time(offset))
                    } else {
                        String::new()
                    }
                );
            }
            Err(e) => self.status = e,
        }
    }

    fn play_selected(&mut self) {
        self.play_track_at(self.selected, 0.0);
    }

    fn toggle_play(&mut self) {
        if !self.require_power() {
            return;
        }
        if self.player.is_loading() {
            self.status = "Caricamento traccia in corso...".to_string();
            return;
        }
        if self.player.is_playing() {
            self.player.pause();
            self.status = "Pausa.".to_string();
        } else if self.player.is_paused() {
            self.player.resume();
            self.status = "Riproduzione.".to_string();
        } else {
            self.play_selected();
        }
    }

    fn stop_action(&mut self) {
        if !self.require_power() {
            return;
        }
        self.pending_play = None;
        if self.player.is_loading() {
            self.player.stop();
            self.status = "Caricamento annullato.".to_string();
            return;
        }
        if self.player.is_playing() || self.player.is_paused() {
            self.player.stop();
            self.status = "STOP.".to_string();
        } else if !self.tracks.is_empty() {
            self.current = Some(0);
            self.selected = 0;
            self.status = "Reset al primo brano.".to_string();
        }
    }

    fn prev_track(&mut self) {
        if !self.require_power() || self.tracks.is_empty() {
            return;
        }
        let idx = self.current.unwrap_or(self.selected).saturating_sub(1);
        self.play_track_at(idx, 0.0);
    }

    fn next_track(&mut self) {
        if !self.require_power() || self.tracks.is_empty() {
            return;
        }
        let idx = (self.current.unwrap_or(self.selected) + 1).min(self.tracks.len() - 1);
        self.play_track_at(idx, 0.0);
    }

    fn on_track_end(&mut self) {
        if self.tracks.is_empty() {
            return;
        }
        let idx = self.current.unwrap_or(0);
        match self.repeat {
            RepeatMode::One => self.play_track_at(idx, 0.0),
            RepeatMode::All => self.play_track_at((idx + 1) % self.tracks.len(), 0.0),
            RepeatMode::Off => {
                if idx + 1 < self.tracks.len() {
                    self.play_track_at(idx + 1, 0.0);
                } else {
                    self.status = "Fine disco.".to_string();
                }
            }
        }
    }

    fn jog_seconds(&mut self, seconds: f64) {
        if !self.require_power() || self.tracks.is_empty() {
            return;
        }
        if self.player.track().is_none() {
            let step = if seconds >= 0.0 { 1 } else { -1 };
            self.selected = (self.selected as i64 + step).clamp(0, self.tracks.len() as i64 - 1) as usize;
            self.status = format!("Selezione T{:02}", self.selected + 1);
            return;
        }
        let pos = (self.player.position() + seconds).max(0.0);
        match self.player.seek(pos) {
            Ok(_) => self.status = format!("JOG -> {}", fmt_time(pos)),
            Err(e) => self.status = e,
        }
    }

    // ---------- numpad ----------
    fn numpad_press(&mut self, key: &str) {
        if key == "TIME" {
            self.time_field = match self.time_field {
                TimeField::Track => TimeField::Min,
                TimeField::Min => TimeField::Sec,
                TimeField::Sec => TimeField::Track,
            };
            return;
        }
        if key == "CANCEL" {
            self.entry = [String::new(), String::new(), String::new()];
            self.status = "Input annullato.".to_string();
            return;
        }
        if key == "ENTER" {
            self.confirm_jump();
            return;
        }
        if let Some(ch) = key.chars().next() {
            if ch.is_ascii_digit() {
                let slot = match self.time_field {
                    TimeField::Track => 0,
                    TimeField::Min => 1,
                    TimeField::Sec => 2,
                };
                let max_len = if slot == 0 { 3 } else { 2 };
                if self.entry[slot].len() >= max_len {
                    self.entry[slot].remove(0);
                }
                self.entry[slot].push(ch);
            }
        }
    }

    fn confirm_jump(&mut self) {
        if self.tracks.is_empty() {
            return;
        }
        let mut idx = self.current.unwrap_or(self.selected);
        if let Ok(t) = self.entry[0].parse::<usize>() {
            if t >= 1 {
                idx = (t - 1).min(self.tracks.len() - 1);
            }
        }
        let mm: f64 = self.entry[1].parse().unwrap_or(0.0);
        let ss: f64 = self.entry[2].parse().unwrap_or(0.0);
        let offset = mm * 60.0 + ss;
        self.entry = [String::new(), String::new(), String::new()];
        self.play_track_at(idx, offset);
    }

    // ---------- cues ----------
    fn cue_press(&mut self, i: usize) {
        if !self.require_power() || self.tracks.is_empty() {
            return;
        }
        if let Some(pos) = self.cue_points[i] {
            if let Err(e) = self.player.seek(pos) {
                self.status = e;
            } else {
                self.status = format!("CUE {} -> {}", i + 1, fmt_time(pos));
            }
        } else {
            let pos = self.player.position();
            self.cue_points[i] = Some(pos.max(0.0));
            self.persist_cues();
            self.status = format!("CUE {} impostato a {}", i + 1, fmt_time(pos));
        }
    }

    fn cue_clear(&mut self, i: usize) {
        if self.cue_points[i].is_some() {
            self.cue_points[i] = None;
            self.persist_cues();
            self.status = format!("CUE {} rimosso.", i + 1);
        }
    }

    // ---------- misc ----------
    fn toggle_repeat(&mut self) {
        self.repeat = match self.repeat {
            RepeatMode::Off => RepeatMode::One,
            RepeatMode::One => RepeatMode::All,
            RepeatMode::All => RepeatMode::Off,
        };
    }

    fn tap_tempo(&mut self) {
        let now = Instant::now();
        self.taps.retain(|t| now.duration_since(*t) < Duration::from_secs(3));
        self.taps.push(now);
        if self.taps.len() >= 2 {
            let intervals: Vec<f64> = self.taps.windows(2).map(|w| w[1].duration_since(w[0]).as_secs_f64()).collect();
            let avg = intervals.iter().sum::<f64>() / intervals.len() as f64;
            if avg > 0.0 {
                self.bpm = ((60.0 / avg).round() as i32).clamp(40, 240);
            }
        }
    }

    fn rip_current(&mut self) {
        let Some(idx) = self.current.or_else(|| Some(self.selected)) else { return };
        let Some(track) = self.tracks.get(idx).cloned() else {
            self.status = "Nessuna traccia da rippare.".to_string();
            return;
        };
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        let base = PathBuf::from(home).join("Music").join("BC1-RIP");
        let _ = fs::create_dir_all(&base);
        let name = format!(
            "BC1-{}.wav",
            track
                .label
                .replace(['/', '\\'], "_")
                .trim_end_matches(".wav")
                .trim_end_matches(".mp3")
                .trim_end_matches(".flac")
        );
        let out = base.join(name);
        let out_str = out.to_string_lossy().to_string();
        let _ = player::rip(&track, &out_str);
        self.status = format!("Rip avviato: {out_str}");
    }

    fn mount_data(&mut self) {
        let Some(dev) = self.device.clone() else { return };
        match backend::mount_data(&dev) {
            Ok(Some(mp)) => {
                self.disc.mountpoint = Some(mp.clone());
                self.load_data_disc(&dev, false);
                self.status = format!("Montato: {mp}");
            }
            Ok(None) => self.status = "Montato, percorso non trovato.".to_string(),
            Err(e) => self.status = format!("Mount fallito: {e}"),
        }
    }

    fn open_folder(&mut self) {
        if let Some(mp) = &self.disc.mountpoint {
            backend::open_path(mp);
        } else if let Some(mp) = self.device.as_ref().and_then(|d| backend::find_mountpoint(d)) {
            backend::open_path(&mp);
        } else {
            self.status = "Nessun CD dati montato.".to_string();
        }
    }

    fn eject(&mut self) {
        if let Some(dev) = self.device.clone() {
            self.player.stop();
            match backend::eject(&dev) {
                Ok(_) => {
                    self.clear_disc();
                    self.last_key.clear();
                    self.status = "Disco espulso.".to_string();
                }
                Err(e) => self.status = e,
            }
        }
    }

    fn toggle_power(&mut self) {
        self.power = !self.power;
        if !self.power {
            self.player.stop();
            self.sync_on = false;
        }
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let (space, left, right, shift) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.modifiers.shift,
            )
        });
        if space {
            self.toggle_play();
        }
        if left {
            self.jog_seconds(if shift { -16.0 } else { -4.0 });
        }
        if right {
            self.jog_seconds(if shift { 16.0 } else { 4.0 });
        }
    }

    // ---------- UI ----------
    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("BC–1 Emulator").size(24.0).strong().color(TEXT));
            ui.label(
                RichText::new("emulatore non ufficiale  ·  in stile Teenage Engineering  ·  Rust edition")
                    .size(11.0)
                    .color(MUTED),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(btn("EJECT", BTN)).clicked() {
                    self.eject();
                }
                if ui.add(btn("SCAN", BTN)).clicked() {
                    self.last_key.clear();
                    self.last_poll = Instant::now() - Duration::from_secs(10);
                }
                let current = self
                    .device
                    .clone()
                    .unwrap_or_else(|| "nessun lettore".to_string());
                egui::ComboBox::from_id_salt("device_combo")
                    .selected_text(current)
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        let mut chosen = self.device.clone();
                        for dev in &self.devices {
                            ui.selectable_value(&mut chosen, Some(dev.clone()), dev);
                        }
                        if chosen != self.device {
                            self.device = chosen;
                            self.last_key.clear();
                        }
                    });
                ui.label(RichText::new("DISPOSITIVO").size(9.0).strong().color(MUTED));
            });
        });
    }

    fn display_ui(&mut self, ui: &mut egui::Ui) {
        Frame::NONE
            .fill(PANEL)
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let track_no = self
                        .current
                        .map(|i| format!("T {:02}", i + 1))
                        .unwrap_or_else(|| "T --".to_string());
                    ui.label(
                        RichText::new(track_no)
                            .monospace()
                            .size(30.0)
                            .strong()
                            .color(LCD_FG),
                    );
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(fmt_time(self.player.position()))
                            .monospace()
                            .size(30.0)
                            .strong()
                            .color(LCD_FG),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.vertical(|ui| {
                            let rep = match self.repeat {
                                RepeatMode::Off => "OFF",
                                RepeatMode::One => "ONE",
                                RepeatMode::All => "ALL",
                            };
                            ui.label(RichText::new(format!("REPEAT: {rep}")).size(9.0).strong().color(Color32::from_gray(150)));
                            let mode = match self.disc_kind {
                                DiscKind::None => "NO DISC",
                                DiscKind::Audio => "AUDIO CD",
                                DiscKind::Data => "DATA CD",
                            };
                            ui.label(RichText::new(mode).size(9.0).strong().color(Color32::from_gray(150)));
                            let conf = if self.sync_on { "ON" } else { "--" };
                            ui.label(
                                RichText::new(format!("BPM {:3}  SYNC {conf}", self.bpm))
                                    .size(9.0)
                                    .strong()
                                    .color(Color32::from_gray(150)),
                            );
                        });
                    });
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("VU").size(9.0).strong().color(Color32::from_gray(150)));
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(250.0, 16.0), Sense::hover());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 2.0, LCD_BG);
                    let active = self.player.is_playing();
                    let t = ui.ctx().input(|i| i.time);
                    let base = if active {
                        (self.volume as f32 / 100.0) * 18.0 + ((t * 9.0).sin() as f32 * 1.8)
                    } else {
                        0.0
                    };
                    let on = base.clamp(0.0, 18.0) as usize;
                    for i in 0..18 {
                        let x = rect.left() + 2.0 + i as f32 * 13.5;
                        let r = egui::Rect::from_min_size(
                            egui::pos2(x, rect.top() + 2.0),
                            Vec2::new(10.0, rect.height() - 4.0),
                        );
                        let color = if i >= on {
                            Color32::from_gray(45)
                        } else if i < 11 {
                            GREEN
                        } else if i < 15 {
                            YELLOW
                        } else {
                            RED
                        };
                        painter.rect_filled(r, 0.0, color);
                    }
                    ui.add_space(14.0);
                    ui.label(RichText::new("VARISPEED").size(9.0).strong().color(Color32::from_gray(150)));
                    ui.label(
                        RichText::new(format!("{}%", self.varispeed))
                            .monospace()
                            .size(16.0)
                            .strong()
                            .color(ORANGE),
                    );
                    let resp = ui.add(
                        egui::Slider::new(&mut self.varispeed, 50..=150)
                            .show_value(false)
                            .trailing_fill(true),
                    );
                    if resp.changed() {
                        self.player.set_speed(self.varispeed);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = if self.power { "POWER ON" } else { "POWER OFF" };
                        if ui.add(btn(label, if self.power { ORANGE } else { BTN_DARK })).clicked() {
                            self.toggle_power();
                        }
                        ui.label(RichText::new("BATT 100%").size(9.0).strong().color(Color32::from_gray(150)));
                    });
                });
                ui.add_space(6.0);
                let title = if self.disc.present {
                    format!(
                        "{}  |  {}",
                        self.disc.label.clone().unwrap_or_else(|| "CD".to_string()),
                        self.tracks.len()
                    )
                } else {
                    "NO DISC".to_string()
                };
                ui.label(RichText::new(title).size(11.0).strong().color(Color32::from_gray(190)));
                if self.player.is_preloading() {
                    let (done, total) = self.player.preload_progress();
                    let frac = if total > 0 { done as f32 / total as f32 } else { 0.0 };
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .text(format!("PRELOAD {done}/{total}"))
                            .fill(ORANGE),
                    );
                }
            });
    }

    fn tracklist_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("TRACKLIST / FILES").size(9.0).strong().color(MUTED));
        Frame::NONE.fill(PANEL).inner_margin(3.0).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(260.0)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    for i in 0..self.tracks.len() {
                        let label = self.tracks[i].label.clone();
                        let tag = if self.tracks[i].kind == TrackKind::Cdda { "T" } else { "F" };
                        let text = format!("{:02}  {}  {}", i + 1, tag, label);
                        let resp = ui.selectable_label(
                            self.selected == i,
                            RichText::new(text).monospace().size(12.0).color(LCD_FG),
                        );
                        if resp.clicked() {
                            self.selected = i;
                        }
                        if resp.double_clicked() {
                            self.play_track_at(i, 0.0);
                        }
                    }
                    if self.tracks.is_empty() {
                        ui.label(RichText::new("Nessuna traccia / disco non inserito").size(11.0).color(Color32::from_gray(120)));
                    }
                });
        });
        ui.label(
            RichText::new("Doppio click = play. Per CD dati: APRI CARTELLA. MP3 su CD-ROM supportati.")
                .size(9.0)
                .color(MUTED),
        );
    }

    fn controls_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("TRANSPORT").size(9.0).strong().color(MUTED));
        ui.horizontal_wrapped(|ui| {
            if ui.add(btn("◀ PREV", BTN)).clicked() {
                self.prev_track();
            }
            if ui.add(btn("PLAY / PAUSE", ORANGE)).clicked() {
                self.toggle_play();
            }
            if ui.add(btn("STOP", BTN)).clicked() {
                self.stop_action();
            }
            if ui.add(btn("NEXT ▶", BTN)).clicked() {
                self.next_track();
            }
        });

        ui.add_space(8.0);
        ui.label(RichText::new("JOG STICK (scrub / scratch)").size(9.0).strong().color(MUTED));
        ui.horizontal_wrapped(|ui| {
            for (label, mult) in [
                ("◀◀ 8x", -8),
                ("◀ 4x", -4),
                ("‹ 2x", -2),
                ("2x ›", 2),
                ("4x ▶", 4),
                ("8x ▶▶", 8),
            ] {
                if ui.add(btn(label, BTN_DARK)).clicked() {
                    self.jog_seconds((mult * 2) as f64);
                }
            }
        });
        self.jog_pad_ui(ui);

        ui.add_space(8.0);
        ui.label(RichText::new("NUMPAD / TIME JUMP").size(9.0).strong().color(MUTED));
        let t = if self.entry[0].is_empty() { "--".to_string() } else { self.entry[0].clone() };
        let m = if self.entry[1].is_empty() { "--".to_string() } else { self.entry[1].clone() };
        let s = if self.entry[2].is_empty() { "--".to_string() } else { self.entry[2].clone() };
        let field = match self.time_field {
            TimeField::Track => "TRK",
            TimeField::Min => "MIN",
            TimeField::Sec => "SEC",
        };
        Frame::NONE.fill(LCD_BG).inner_margin(6.0).show(ui, |ui| {
            ui.label(
                RichText::new(format!("TRK:{t:>2}  MIN:{m:>2}  SEC:{s:>2}   [{field}]"))
                    .monospace()
                    .size(13.0)
                    .strong()
                    .color(LCD_FG),
            );
        });
        egui::Grid::new("numpad").num_columns(4).spacing([4.0, 4.0]).show(ui, |ui| {
            for key in ["1", "2", "3", "TIME"] {
                if ui.add(btn(key, BTN)).clicked() {
                    self.numpad_press(key);
                }
            }
            ui.end_row();
            for key in ["4", "5", "6", "CANCEL"] {
                if ui.add(btn(key, BTN)).clicked() {
                    self.numpad_press(key);
                }
            }
            ui.end_row();
            for key in ["7", "8", "9", "ENTER"] {
                let fill = if key == "ENTER" { ORANGE } else { BTN };
                if ui.add(btn(key, fill)).clicked() {
                    self.numpad_press(key);
                }
            }
            ui.end_row();
            if ui.add(btn("0", BTN)).clicked() {
                self.numpad_press("0");
            }
            ui.end_row();
        });

        ui.add_space(8.0);
        ui.label(RichText::new("CUE MARKERS").size(9.0).strong().color(MUTED));
        ui.horizontal_wrapped(|ui| {
            for i in 0..3 {
                let fill = if self.cue_points[i].is_some() { ORANGE } else { BTN };
                let resp = ui.add(btn(&format!("CUE {}", i + 1), fill));
                if resp.clicked() {
                    self.cue_press(i);
                }
                if resp.secondary_clicked() {
                    self.cue_clear(i);
                }
            }
            if ui.add(btn("REPEAT", BTN_DARK)).clicked() {
                self.toggle_repeat();
            }
        });

        ui.add_space(8.0);
        ui.label(RichText::new("EXTRA").size(9.0).strong().color(MUTED));
        ui.horizontal_wrapped(|ui| {
            if ui.add(btn("TAP TEMPO", BTN)).clicked() {
                self.tap_tempo();
            }
            let sync_fill = if self.sync_on { ORANGE } else { BTN_DARK };
            if ui.add(btn(if self.sync_on { "SYNC OUT: ON" } else { "SYNC OUT: OFF" }, sync_fill)).clicked() {
                self.sync_on = !self.sync_on;
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.add(btn("RIP TRACCIA", BTN)).clicked() {
                self.rip_current();
            }
            if ui.add(btn("MONTA CD DATI", BTN)).clicked() {
                self.mount_data();
            }
            if ui.add(btn("APRI CARTELLA", BTN)).clicked() {
                self.open_folder();
            }
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("LEVEL").size(9.0).strong().color(MUTED));
            let resp = ui.add(egui::Slider::new(&mut self.volume, 0..=100));
            if resp.changed() {
                self.player.set_volume(self.volume);
            }
        });
        ui.label(
            RichText::new("Progetto non ufficiale, non affiliato a Teenage Engineering. BT/Auracast/MIDI USB non hardware. Audio via ffmpeg + aplay.")
                .size(8.0)
                .color(MUTED),
        );
    }

    fn jog_pad_ui(&mut self, ui: &mut egui::Ui) {
        let desired = Vec2::new(ui.available_width().max(180.0), 42.0);
        let (rect, resp) = ui.allocate_exact_size(desired, Sense::drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, LCD_BG);
        painter.text(
            rect.left_center() + Vec2::new(8.0, 0.0),
            egui::Align2::LEFT_CENTER,
            "◀  SCRATCH / JOG  ▶",
            egui::FontId::proportional(10.0),
            Color32::from_gray(140),
        );
        if resp.drag_started() {
            self.player.scratch_begin();
        }
        if resp.dragged() {
            let dx = resp.drag_delta().x;
            self.jog_x = (self.jog_x + dx / rect.width()).clamp(0.0, 1.0);
            // Real-time scratch: the further/faster the drag, the faster the
            // forward/reverse playback. No pipeline restart.
            let rate = (dx as f64 * 0.14).clamp(-3.0, 3.0);
            self.player.scratch_rate(rate);
            self.status = if rate < 0.0 {
                format!("SCRATCH ◀  {:.2}x", rate.abs())
            } else {
                format!("SCRATCH ▶  {:.2}x", rate)
            };
        } else {
            self.jog_x += (0.5 - self.jog_x) * 0.2;
        }
        if resp.drag_stopped() {
            self.player.scratch_end();
            self.status = "SCRATCH end".to_string();
        }
        let x = rect.left() + rect.width() * self.jog_x;
        painter.line_segment(
            [egui::pos2(x, rect.top() + 5.0), egui::pos2(x, rect.bottom() - 5.0)],
            Stroke::new(3.0_f32, ORANGE),
        );
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(&self.status).size(10.0).color(TEXT));
    }
}

impl eframe::App for BC1App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick_poll();
        self.tick_player();
        self.handle_keys(ctx);

        egui::TopBottomPanel::top("top")
            .frame(Frame::NONE.fill(BG).inner_margin(12.0))
            .show(ctx, |ui| self.top_bar(ui));

        egui::TopBottomPanel::bottom("status")
            .frame(Frame::NONE.fill(BG2).inner_margin(8.0))
            .show(ctx, |ui| self.status_bar(ui));

        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(BG).inner_margin(12.0))
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    let total = ui.available_width();
                    let left_w = (total * 0.60).max(500.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, ui.available_height()),
                        Layout::top_down(Align::Min),
                        |ui| {
                            self.display_ui(ui);
                            ui.add_space(8.0);
                            self.tracklist_ui(ui);
                        },
                    );
                    ui.separator();
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), ui.available_height()),
                        Layout::top_down(Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                self.controls_ui(ui);
                            });
                        },
                    );
                });
            });

        ctx.request_repaint_after(Duration::from_millis(33));
    }
}

fn btn(text: &str, fill: Color32) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(text)
            .size(10.0)
            .strong()
            .color(if fill == ORANGE { Color32::WHITE } else { TEXT }),
    )
    .fill(fill)
    .min_size(Vec2::new(72.0, 30.0))
}

fn fmt_time(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

fn app_icon() -> egui::IconData {
    egui::IconData {
        rgba: include_bytes!("../assets/icon_256.rgba").to_vec(),
        width: 256,
        height: 256,
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(app_icon())
            .with_inner_size([1120.0, 700.0])
            .with_min_inner_size([980.0, 620.0])
            .with_title("BC–1 Emulator (Rust)"),
        ..Default::default()
    };
    eframe::run_native(
        "BC–1 Emulator (Rust)",
        options,
        Box::new(|cc| Ok(Box::new(BC1App::new(cc)))),
    )
}
