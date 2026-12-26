# NyaTuber Studio

Eine portable Windows-Anwendung für lokale NyaTube-Modelle. Die einzelne EXE enthält den Rust-Dateileser, die Oberfläche, die Bewegungsdaten und den WebGL-Renderer. Eine Figur kommt separat als `.nyatube`-Datei dazu.

## Start

1. **NyaTuber-Studio.exe** auf einem Windows-PC mit x64-Prozessor öffnen.
2. **Modell öffnen** wählen oder eine `.nyatube`-Datei ins Fenster ziehen. Du kannst sie auch direkt auf die EXE ziehen. Mit **Strg + O** wechselst du die Figur. Beim Wechsel gehen die aktuellen Pose-Einstellungen verloren.
3. **Neutral**, **Winken** oder **Bühne** testen. Unter **Rig** drehst du einzelne Gelenke und blendest die Hautgewichte ein. **PNG speichern** exportiert eine freigestellte Ansicht mit 2.400 Pixeln an der langen Seite.

Vorausgesetzt werden Windows 10 oder 11 x64, ein WebGL-2-fähiger Grafiktreiber und die [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). Auf Windows 11 gehört sie zum System. Der Loader und die C-Laufzeit sind statisch eingebunden. Für die EXE brauchst du weder Node noch Rust. WebView2 legt Profildaten im temporären Windows-Verzeichnis unter `NyaTuberStudio` ab. Der Programmordner bleibt frei von Begleitdateien.

## Kamera

**Kamera** öffnet die Vorschau. **Kamera starten** fordert die Freigabe an. Wähle im Menü eine andere Kamera, falls mehrere Geräte vorhanden sind. Manche Treiber liefern die Gerätenamen erst nach der Freigabe. **Kamera stoppen**, Schließen der Vorschau, **Esc** oder der Wechsel in die reine Modellansicht beendet die Übertragung.

Die gespiegelte Vorschau bleibt lokal. Das Studio fordert keinen Mikrofonzugriff an, zeichnet keine Bilder auf und zeigt die Kamera im PNG-Export nicht an. **Auf Bewegung reagieren** misst optional den Bildfluss in stark verkleinerten Bildern und gibt den Federn leichte Impulse. Dafür unter **Körper → Bewegung** die Einstellung **An** verwenden. Das Studio erkennt keine Gesichter und überträgt keine Mimik. Bei verweigertem Zugriff die Windows-Datenschutzeinstellungen für den Kamerazugriff von Desktop-Apps prüfen.

## Modell und Bewegung

- Ziehen dreht die Figur. Mit dem Mausrad zoomst du. Die Tasten **1–4** wechseln zwischen Vorderseite, Seite, Rückseite und Porträt. **H** blendet die Bedienung aus, **Esc** holt sie zurück.
- **P** pausiert den aktuellen Bewegungszustand. **Aus** stellt die Pose ohne zusätzliche Bewegung dar. **Stärke je Bereich** regelt Schweif, Ohren, Haare, Krawatte, Haltung, Brust, Bauch und Oberschenkel getrennt.
- Die zwölfsekündige Grundbewegung läuft zyklisch. Auf Gesten und Posenwechsel reagiert ein lokales Federmodell. **B** löst das Blinzeln aus. **W** zeigt die Augenwelle bei offenen Augen. Unter **Gesicht → Jelly je Detail** ist die Richtung **Nach unten** mit 97 Prozent pro Teil voreingestellt. **R** stellt die Startwerte wieder her.
- Ein anderer Name oder eine andere Dateiendung genügt für fremde Figuren nicht. Das [Dateiformat NyaTube v1](docs/FORMAT.md) setzt ein kompatibles Skelett mit dem Profil `aoi-v1` voraus. Eingebettete GLB-Clips bleiben im Container erhalten. Das Studio verwendet die eigenen Pose- und Bewegungsdaten. Modell und Anwendung werden unabhängig voneinander verteilt.

## Entwickeln

Für den Windows-Build werden aktuelles stabiles Rust für MSVC, Visual Studio Build Tools mit dem C++-Desktop-Paket und Windows SDK sowie Node.js 22 mit npm benötigt. Im Projektordner in PowerShell ausführen.

```powershell
.\build.ps1
```

Die Ausgabe befindet sich unter `target\x86_64-pc-windows-msvc\release\NyaTuber-Studio.exe`. Der Build erzeugt zuerst die lokalen Web-Ressourcen in `dist`. Rust bindet diese inklusive des Icons direkt ein. Das Sperrfile von Cargo und das von npm gehören zum Projekt.

```powershell
cargo test --locked --lib
npx playwright install chromium
npm test
npm test -- "C:\Modelle\AOI.nyatube"
node tests/camera.cjs
```

Die Webtests simulieren die native Dateiauswahl und zwei Kameras. Ein Test mit echter Kamera und Windows-Fenster ist separat erforderlich. Auf Linux können die Formatprüfungen und der Packer mit `cargo run --release -- --check Modell.nyatube` oder `--pack Vorlage.glb Ausgabe.nyatube Name` ausgeführt werden.

Der Rust-Code in `src` verarbeitet das Format, native Dialoge und das eingebettete Protokoll. `web` enthält die Ansicht mit Three.js, Bedienung und Federmodell. Die Anwendung lädt die Ressourcen über einen privaten WebView2-Protokollhandler ohne HTTP-Server. Es gibt keine allgemeine Schnittstelle zum Lesen beliebiger Dateipfade aus JavaScript.
