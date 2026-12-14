# BC–1 Emulator (Rust edition)

Emulatore **non ufficiale** di un lettore CD con interfaccia in stile Teenage
Engineering BC–1, riscritto in Rust con egui/eframe.

> Progetto indipendente, non affiliato a Teenage Engineering. Non usa loghi,
> marchi o asset proprietari TE: l’interfaccia è un’imitazione funzionale.

## Requisiti
- Rust (cargo/rustc)
- `ffmpeg`, `aplay` (alsa-utils)
- `gio` (gvfs, per i CD audio)
- `udisksctl` (udisks2), `eject`
- `xdg-open`

Su Ubuntu/Debian:

```bash
sudo apt install ffmpeg alsa-utils gvfs-backends udisks2 eject xdg-utils
```

## Build e avvio

```bash
cd bc1-rs
cargo run --offline
```

Oppure direttamente:

```bash
./target/debug/bc1-emulator
```

Per una build ottimizzata:

```bash
cargo build --release --offline
./target/release/bc1-emulator
```

## Funzioni
- Rilevamento lettore/disco e inserimento/rimozione
- **Precaricamento di tutte le tracce** all'inserimento del disco (barra `PRELOAD`)
- CD audio: elenco tracce via GVFS (`cdda://`), play/pausa/stop/prev/next
- CD dati: mount, scansione file audio, apertura cartella, riproduzione MP3/WAV/FLAC/OGG
- Jog/scrub: pulsanti 2x/4x/8x + barra trascinabile
- Varispeed 50–150% in tempo reale (nessun riavvio del brano)
- Numpad track/min/sec + ENTER/CANCEL
- 3 cue marker per disco, persistiti in `~/.config/bc1_emulator_cues.txt`
  (lettura di fallback dal vecchio `bc1_rust_cues.txt`)
- Repeat off/one/all, tap tempo, sync indicator
- Rip in WAV 44.1 kHz/16-bit in `~/Music/BC1-RIP`
- Power/batteria/volume/VU emulati

## Motore audio
Il brano viene decodificato in PCM (44.1 kHz, 16-bit stereo) e riprodotto da un
motore campione-per-campione verso `aplay`. Questo permette:

- varispeed reattivo (il valore cambia mentre suona, senza restart)
- scratch vero con velocità anche negativa (reverse)
- seek immediato sulla posizione
- volume software applicato in tempo reale

La barra `SCRATCH / JOG` controlla la velocità di riproduzione in base al
movimento del mouse: a sinistra va in reverse, a destra in avanti.

## Precaricamento
Appena viene inserito un disco, l'app decodifica **tutte** le tracce in file PCM
temporanei (44.1 kHz, 16-bit stereo) in background. La barra `PRELOAD` e la barra
di stato mostrano l'avanzamento (`Precaricamento X/Y`).

- Play richiesto durante il preload → viene messo **in coda** e parte appena
  tutte le tracce sono pronte.
- A preload completato ogni traccia si avvia leggendo il PCM già decodificato:
  nessuna attesa di ffmpeg, seek/varispeed/scratch subito reattivi.
- I file temporanei stanno in `/tmp/bc1-emulator-preload-<pid>/` e vengono rimossi
  al cambio disco, all'espulsione e alla chiusura dell'app.

Nota: su un CD audio completo il primo preload può richiedere un po' di tempo
(dipende dal lettore e da GVFS) e occupa spazio temporaneo su disco.

## Icona

L'icona è originale e disegnata da `packaging/make_icon.py`: rappresenta un
lettore CD portatile (corpo chiaro, disco arancione, LCD, tasti trasporto e jog
wheel), senza usare logo o asset proprietari Teenage Engineering. Richiede
Pillow (`python3-pil` / `pip install pillow`).

```bash
python3 packaging/make_icon.py
```

Genera:

- `assets/icon.png` — master 1024×1024
- `assets/icon.ico` — Windows multi-risoluzione (incorporata nell'`.exe`)
- `assets/icon.icns` — macOS (usata nel bundle `.app`)
- `assets/icon_256.rgba` — icona finestra egui
- `packaging/icons/hicolor/<size>/apps/bc1-emulator.png` — tema Linux

## Pacchetti

Gli artefatti finiscono in `dist/`.

### Linux `.deb`

```bash
bash packaging/linux/build_deb.sh
# -> dist/bc1-emulator_0.1.0_amd64.deb
```

Installa binario, desktop entry, icone hicolor e dipendenze runtime Debian.
Installazione: `sudo apt install ./dist/bc1-emulator_0.1.0_amd64.deb`.

### Windows `.exe`

```bash
# Richiede mingw-w64 (x86_64-w64-mingw32-gcc + windres) e il target Rust
rustup target add x86_64-pc-windows-gnu
MINGW_BIN=/percorso/mingw/bin bash packaging/windows/build_exe.sh
# -> dist/bc1-emulator.exe e dist/bc1-emulator-0.1.0-windows-x86_64.zip
```

L'icona e le informazioni di versione sono incorporate nella risorsa PE.
**Attenzione:** grafica e packaging sono multipiattaforma, ma il backend audio
e dischi di questa versione usa comandi Linux (`aplay`, `gio`, `udisksctl`,
`eject`, `xdg-open`, `sh`). Su Windows l'app si avvia ma non riproduce CD finché
non viene fatto il port del backend (es. WASAPI/cpal e lettura dischi nativa).

### macOS `.dmg`

```bash
# Da eseguire su macOS (serve l'SDK Apple e hdiutil)
bash packaging/macos/build_dmg.sh
# -> dist/bc1-emulator-0.1.0-macos-<arch>.dmg
```

Crea `BC-1 Emulator.app` con `Info.plist` e `AppIcon.icns`, firma ad-hoc e DMG
compresso. Non è possibile produrre un `.dmg` funzionante da Linux: il linking
delle framework Cocoa/Metal richiede macOS. Stesso avviso del backend Linux-only
vale per macOS.

Il workflow `.github/workflows/packages.yml` compila i tre artefatti su runner
nativi (Ubuntu, Windows, macOS) e li carica come artifact.

## Licenza

Rilasciato sotto licenza **MIT** — vedi [`LICENSE`](LICENSE).

Copyright © 2026 Matteo Falbo.

BC–1 Emulator è un progetto non ufficiale, non affiliato a Teenage Engineering.

