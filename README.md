# NyaTuber Studio

[Windows x64 herunterladen](https://github.com/theMikudev/NyaTuber-Studio/releases/latest) · [GitHub Actions](https://github.com/theMikudev/NyaTuber-Studio/actions/workflows/studio.yml) · [NyaTube-Dateiformat](docs/FORMAT.md)

NyaTuber Studio ist ein portables Figurenstudio für Windows. Die Oberfläche verwendet [Rune von Anomaly](https://github.com/anomalyco/rune/tree/fe9b5cfd5409a32d66958d3ecad4645197ae2c75). Modellimport, 3D-Renderer, Rig, Bewegung, Kameravorschau und PNG-Ausgabe sind in Rust geschrieben. Die einzelne EXE enthält die Bedienelemente und die Bewegungsdaten. Deine Figur bleibt in einer eigenen Datei.

## In einer Minute zum Bewegungstest

1. **NyaTuber-Studio.exe** auf Windows 10 oder 11 x64 öffnen. Rune nutzt DirectX 12. Für Kameras ist Windows Media Foundation erforderlich.
2. **Modell öffnen** wählen oder eine kompatible **.nyatube**-Datei auf das Fenster oder die EXE ziehen. **Strg + O** öffnet eine andere Figur. Beim Wechsel werden die Einstellungen zurückgesetzt.
3. **Bewegungstest** oder **L** drücken. Auf kleinen Fenstern heißt die Schaltfläche **Test**. Die Figur federt ein, springt und dreht sich viermal um je 90 Grad. Bei der Landung folgen Haare und Schweif verzögert. Die Schleife dauert sechs Sekunden. **P** hält die Bewegung an. **L** beendet den Test.
4. Rechts **Jiggle** wählen. Änderungen wirken sofort, auch in einer angehaltenen Sprungphase.

## Licht, Texturen und Pfoten

Für Modelle mit eingebetteten Malflächen und Cel-Paletten brauchst du **Studio ab 0.5.0**. Die Texturen liegen mit dem Modell in der NyaTube-Datei. Drehe die Figur im Porträt mit der Maus, um den Schatten des Ponys und die Glanzflächen im Haar zu prüfen. Das Gesichtslicht folgt der Kopfdrehung. Ältere Dateien mit reinen Vertexfarben behalten ihre bisherige Darstellung.

Wenn die Datei den Gruß enthält, erscheint **Pfoten** rechts neben **Pose**. Ein Klick spielt die Schleife mit V-Zeichen, Katzenpfoten und Winken ab. Mit **P** hältst du sie an. Ein weiterer Klick auf **Pfoten** beendet die Wiedergabe. Die vier Jiggle-Regler funktionieren auch während des Grußes. Für die eigene Mimik beendest du den Clip oder wählst einen Ausdruck.

## Haare und Kleidung

Öffne mit einer Figur mit Stoffdaten **Körper → Bewegung und Stoff im Detail**. Ab **0.7.0** findest du dort Regler für Ärmel, Rock, Bänder und Krawatte. Mit **0 %** schaltest du den jeweiligen freien Schwung aus. Feste Nähte und die Anpassung an gebeugte Gliedmaßen bleiben erhalten. **100 %** ergibt die volle im Modell vorgesehene Bewegung.

Für einen direkten Vergleich drückst du **L**, hältst kurz nach dem Absprung mit **P** an und ziehst den Ärmelregler auf null und wieder zurück. Im Gruß **Pfoten** siehst du die Bewegung beim Anheben der Hände. Mit **Haare** steuerst du die Zöpfe und Stirnlocken. Ihre Spitzen reagieren verzögert auf Drehung, Sprung und Landung. Beim Wenden weicht der Schweif den langen Haaren aus.

Der Stoff folgt beweglichen Ankern mit gedämpften Federn. Die gewählten Falten, Richtungen und Bewegungsgrenzen sind im Modell gespeichert. Hierfür brauchst du eine entsprechend vorbereitete Datei. Bei älteren Modellen bleiben die bisherigen Bedienelemente erhalten.

## Jiggle

Bei entsprechend vorbereiteten Modellen zeigt Studio ab **0.6.0** unter den vier Federungen einen separaten Schieber **Brustgröße**. Die Skala reicht von **65 bis 150 %**. Bei **100 %** bleibt die modellierte Ausgangsform erhalten. Darüber nimmt die Absenkung sanft zu. Körper, Oberteil, Träger und Krawatte verwenden denselben Wert. Die Einstellung wirkt auch im Bewegungstest, beim Gruß und in der Pause. **R** stellt die Größe und die übrigen Einstellungen zurück.

| Regler | Wirkung |
| --- | --- |
| Augen | Skaliert die Welle von Pupille, Iris und Reflexen. Das Lid behält seinen eigenen Verlauf. Mit **W** die Welle bei offenen Augen auslösen. |
| Bauch | Steuert die Verformung unterhalb des Oberteils. |
| Beine | Regelt die beiden Oberschenkel gemeinsam. Die Seiten reagieren beim Gewichtswechsel unterschiedlich. |
| Brustfederung bzw. Brust / Oberweite | Steuert die Bewegung von Oberkörper und eng anliegenden Kleidungsstücken. |

**0 %** schaltet die jeweilige Federung vollständig aus. Die normale Pose und Gelenkbewegung bleiben erhalten. **100 %** ist die Standardstärke. Oberhalb der Markierung bis **300 %** kannst du die Bewegung gezielt überzeichnen. Extreme Kombinationen mit manuellen Gelenkwinkeln können Stoff und Konturen überschneiden. **Jiggle zurück** bzw. **Jiggle auf 100 % setzen** stellt nur diese vier Regler zurück. Deine eingestellte Größe bleibt dabei erhalten.

Die tatsächlich sichtbare Strecke hängt vom Modell ab. Die aktualisierte AOI-Datei hat deutlich größere Verformungen an Bauch, Oberschenkeln und Oberkörper. Ältere Dateien behalten ihre ursprünglichen Formschlüssel.

## Bedienung

| Aktion | Bedienung |
| --- | --- |
| Drehen, verschieben, zoomen | Ziehen, Umschalt + Ziehen, Mausrad |
| Vorne, Seite, hinten, Porträt | **1**, **2**, **3**, **4** |
| Ansicht von unten | **Tief** in der Leiste unter der Figur |
| Ansicht einpassen | **F** oder Doppelklick |
| Kamera um die Figur drehen | **S** oder **Drehen** |
| Oberfläche ausblenden | **H** oder **Ansicht**, zurück mit **Esc** |
| Blinzeln, Augenwelle | **B**, **W** |
| Pose und Regler zurücksetzen | **R** |
| Transparentes PNG exportieren | **PNG speichern**, 2.400 Pixel an der langen Seite |

Unter **Körper und Bewegung im Detail** regelst du Haare, Schweif, Ohren, Krawatte und Haltung. **An** lässt die Grundbewegung laufen. **Pause** hält die aktuelle Bewegung fest. **Aus** beendet den Sprungtest und schaltet die zusätzlichen Körperbewegungen aus.

Bei Modellen mit `hairFlow` verteilt das Studio eine Drehung auf mehrere Gelenke je Strähne. Für einen weichen Bogen steuerst du weiter die Zöpfe unter **Körper**. Unter **Rig** kannst du zusätzlich einzelne Segmente der äußeren Strähnen, der inneren Haarlage und der seitlichen Locken drehen.

Unter **Gesicht → Augen und Mund im Detail** kannst du die Welle für jedes der 52 Augendetails einzeln testen. Acht Laufrichtungen, Solo und Zeitlupe stehen zur Verfügung. Voreingestellt sind die Welle nach unten und 97 % Federweg je Detail. Die fünf Vokale steuern die Mundform.

Unter **Rig → Rig-Details öffnen** ein Gelenk direkt am Modell oder mit den Pfeiltasten im Panel auswählen. Die Achsenregler drehen es relativ zur Pose. Die Gewichtsansicht zeigt die Stärke der Bindung von Blau bis Rot.

## Kamera

**Kamera** öffnet die Geräteauswahl. Mit den Pfeilen das Gerät wählen und **Starten** drücken. Das Studio zeigt ein lokal gespiegeltes Livebild. **Auf Bewegung reagieren** misst optional den Bildfluss in einer verkleinerten Vorschau und sendet Bewegungsimpulse an die Federn. Es gibt keine Gesichtserkennung, Tonaufnahme oder Speicherung der Kamerabilder. Die Kamera erscheint auch nicht im PNG. **Stoppen**, das Schließen der Vorschau, **Esc** und der Wechsel in die reine Modellansicht beenden die Übertragung.

Bei Zugriffsproblemen die Windows-Datenschutzeinstellungen für Desktop-Apps und die Belegung der Kamera durch andere Anwendungen prüfen. Bei Windows N kann das Media Feature Pack erforderlich sein.

## Architektur und Releases

Die Anwendung benutzt den nativen Rune-Layer in einem Tao-Fenster. Der parallelisierte Rust-Renderer arbeitet mit Tiefenpuffer, Vertexfarben, trilinear gefilterten PNG-Texturen, materialabhängigen Lichtstufen, Konturen, Formschlüsseln und bis zu vier Gelenkgewichten pro Vertex. Für Bewegungen kann das Modell eine zweite Dreiecksliste bereitstellen. Nahansichten, Gewichte, pausierte Bilder und der PNG-Export verwenden das volle Netz. Das Programm benötigt weder eine Browserlaufzeit noch einen lokalen Server.

**GitHub Actions** führt die Builds aus. Der [Workflow](.github/workflows/studio.yml) prüft den gesperrten Cargo-Abhängigkeitsbaum, die Formatierung und die Rust-Tests. Der Windows-Job erstellt die portable EXE mit statischer C-Laufzeit. Ein separater Linux-Job erzeugt die Testversion für gerenderte Vergleiche. Beide nutzen dieselben Rust-Module. Die Kamera wird mit synthetischen Testbildern geprüft. Ein echter Treiber muss am Zielgerät getestet werden.

Eine neue Paketversion auf **main** wird erst nach erfolgreichen Prüfungen veröffentlicht. Freitags um 17.17 Uhr UTC veröffentlicht der Workflow weitere Änderungen, wenn der aktuelle Commit noch kein Release hat. Alternativ lässt sich der Workflow auf **main** manuell starten. Die Releases enthalten die EXE und ihre SHA-256-Prüfsumme. Modelle werden separat verteilt.

[Komponenten und Lizenzen](docs/THIRD_PARTY.txt)
