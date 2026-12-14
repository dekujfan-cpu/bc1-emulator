# macOS packaging

Emulatore non ufficiale in stile Teenage Engineering BC–1; progetto non
affiliato a Teenage Engineering.

Il `.dmg` va creato su macOS: il linking di Cocoa/Metal e `hdiutil` non sono
disponibili su Linux.

```bash
bash packaging/macos/build_dmg.sh
```

Lo script:

1. compila `cargo build --release`;
2. crea `dist/BC-1 Emulator.app` con `Contents/MacOS/bc1-emulator`, `Info.plist` e
   `AppIcon.icns` (generata da `packaging/make_icon.py`);
3. firma ad-hoc il bundle;
4. crea `dist/bc1-emulator-<versione>-macos-<arch>.dmg` con il bundle e il symlink
   `/Applications`.

Nota: il backend audio/dischi di questa versione usa comandi Linux (`aplay`,
`gio`, `udisksctl`, `eject`, `xdg-open`, `sh`). Su macOS l'app si avvia ma la
riproduzione dei CD richiede un port del backend (CoreAudio + IOKit/DiskArbitration).

In CI il workflow `.github/workflows/packages.yml` esegue lo script su un runner
macOS e carica il `.dmg` come artifact.
