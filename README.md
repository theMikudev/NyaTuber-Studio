# NyaTuber Studio

Die native Oberfläche nutzt [Rune von Anomaly](https://github.com/anomalyco/rune/tree/fe9b5cfd5409a32d66958d3ecad4645197ae2c75). Das Backend ist in Rust geschrieben. Die einzelne EXE enthält den Rust-Dateileser, die Oberfläche, die Bewegungsdaten und den WebGL-Renderer. Eine Figur kommt separat als `.nyatube`-Datei dazu.

## Start

1. **NyaTuber-Studio.exe** auf einem Windows-PC mit x64-Prozessor öffnen.
2. **Modell öffnen** wählen oder eine `.nyatube`-Datei ins Fenster ziehen. Du kannst sie auch direkt auf die EXE ziehen. Mit **Strg + O** wechselst du die Figur. Beim Wechsel gehen die aktuellen Pose-Einstellungen verloren.
3. **Neutral**, **Winken** oder **Bühne** testen. Über **Körper und Bewegung im Detail** regelst du die Federn einzeln. Unter **Rig** drehst du einzelne Gelenke und blendest die Hautgewichte ein. **PNG speichern** exportiert eine freigestellte Ansicht mit 2.400 Pixeln an der langen Seite.

Vorausgesetzt werden Windows 10 oder 11 x64, ein WebGL-2-fähiger Grafiktreiber und die [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). Auf Windows 11 gehört sie zum System. Rune verwendet DirectX 12. Wenn die native Grafikoberfläche beim Start nicht verfügbar ist, lädt die Anwendung eine kompatible Ansicht in WebView2. Der Loader und die C-Laufzeit sind statisch eingebunden. Für die EXE brauchst du weder Node noch Rust. WebView2 legt Profildaten im temporären Windows-Verzeichnis unter `NyaTuberStudio` ab. Der Programmordner bleibt frei von Begleitdateien.

## Bewegungstest

**Bewegungstest** oben in der Leiste oder die Taste **L** startet vier Sprünge mit je einer Vierteldrehung. In schmalen Fenstern heißt die Schaltfläche **Test**. Nach sechs Sekunden beginnt die Drehung von vorn. Die Kamera lässt sich dabei frei bewegen. **P** hält die Figur für eine genaue Prüfung an und setzt den Test fort. Mit **L** beendest du ihn. Die gewählte Pose und die manuellen Regler bleiben erhalten.

Die Knie federn bei der Landung ab. Der Abstand der Stiefel zum Boden wird für jedes Bein separat berechnet. Der Rock schwingt mit und die Bewegungsimpulse erreichen Haarsträhnen, Ohren, Schweif und Körper zeitversetzt. Unter **Körper und Bewegung im Detail** kannst du die Stärke der einzelnen Bereiche während des Tests anpassen. Bei starker manueller Beugung des Handgelenks weicht der zugehörige Ärmel leicht mit.

## Darstellung

Ab Version 0.3.0 kann eine Figur eine zweite, leichtere Dreiecksliste für die bewegte Ganzkörperansicht enthalten. Sie nutzt dieselben Vertexfarben, Gelenke und Formschlüssel. Bei 165 % Zoom und darüber, im Stand, bei eingeblendeten Gelenken oder Gewichten und beim PNG-Export wird das vollständige Netz verwendet. Ältere Dateien lassen sich weiter öffnen. Wenn die Bildrate längere Zeit niedrig bleibt, reduziert das Studio die interne Auflösung während der Bewegung und erhöht sie wieder, sobald die Darstellung flüssig läuft.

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
cargo test --locked
npx playwright install chromium
npm test
npm test -- "C:\Modelle\AOI.nyatube"
npm test -- "C:\Modelle\AOI.nyatube" --native
node tests/loop.cjs "C:\Modelle\AOI.nyatube"
node tests/camera.cjs
cargo run --features preview -- --snap studio.png --scene studio --scale 1
```

Die Webtests simulieren die native Dateiauswahl und zwei Kameras. Ein Test mit echter Kamera und Windows-Fenster ist separat erforderlich. Auf Linux können die Formatprüfungen und der Packer mit `cargo run --release -- --check Modell.nyatube` oder `--pack Vorlage.glb Ausgabe.nyatube Name` ausgeführt werden.

Die Szene **studio** übergibt die letzte Testaufnahme des 3D-Fensters und die zugehörigen Reglerwerte an Runes Headless-Renderer. Ohne die vorherige Ausführung von `--native` bleibt der Bühnenbereich in der Testaufnahme leer. Die Release-EXE enthält keine Testaufnahme.

## Architektur

Unter `src/ui.rs` und `src/panel.rs` liegen die Startansicht, die Werkzeugleiste und die Bedienelemente für Posen, Ausdrücke, Schieberegler und Bewegungsmodi. `src/host.rs` bindet Runes `LayerHost` in das native Windows-Fenster ein und verarbeitet Größenänderungen, DPI und Eingaben. Die Anwendung verwendet eine festgelegte Revision des Rune-Entwicklungszweigs.

Der Rust-Code in `src` verarbeitet das Format, native Dialoge und das eingebettete Protokoll. Das eingebettete WebView2-Fenster zeichnet die 3D-Bühne über Three.js und enthält die Kameravorschau, die Feineinstellungen und das Federmodell in `web`. Das Studio überträgt Steuerbefehle und Reglerwerte zwischen Rune und dem Bühnenfenster. Die Anwendung lädt die Ressourcen über einen privaten WebView2-Protokollhandler ohne HTTP-Server. Es gibt keine allgemeine Schnittstelle zum Lesen beliebiger Dateipfade aus JavaScript.

Die Lizenzen verwendeter Komponenten findest du in [THIRD_PARTY.txt](docs/THIRD_PARTY.txt) und unter **? → Lizenzen anzeigen**.
