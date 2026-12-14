BC–1 Emulator (Rust) — build Windows
================================

Emulatore non ufficiale di un lettore CD in stile Teenage Engineering BC–1.
Progetto indipendente, non affiliato a Teenage Engineering.

Questo eseguibile è stato compilato per Windows x86_64 (GNU toolchain).

IMPORTANTE
----------
La parte grafica (egui/eframe) è multipiattaforma, ma il motore audio e il
backend dei dischi di questa versione usano comandi Unix/Linux:

  - aplay / alsa-utils  (uscita audio)
  - gio / GVFS          (lettura CD audio)
  - udisksctl, eject    (mount/espulsione)
  - xdg-open            (apri cartella)
  - sh                  (pipe di decodifica ffmpeg)

Su Windows, senza questi strumenti, l'app si avvia ma non riesce a rilevare
lettori CD né a riprodurre audio. Per una versione Windows pienamente
funzionante serve un port del backend (WASAPI/cpal + lettura dischi nativa).

Requisiti minimi per l'avvio della GUI: Windows 10/11 x86_64.
