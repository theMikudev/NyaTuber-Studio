# NyaTube v1

Eine `.nyatube`-Datei enthält ein UTF-8-Manifest und ein vollständiges GLB. Das Profil `aoi-v1` legt fest, welche Gelenke und Vertexdaten die Steuerung des Studios benötigt. Der Packer prüft das Modell und übernimmt alle GLB-Bytes unverändert. Er erzeugt keine fehlenden Gelenke, Gewichte oder Farben.

## Modell verpacken und prüfen

In PowerShell im Programmordner ausführen. Die Zieldatei muss neu sein.

```powershell
.\NyaTuber-Studio.exe --pack .\Figur.glb .\Figur.nyatube "Meine Figur"
.\NyaTuber-Studio.exe --check .\Figur.nyatube
```

Der Anzeigename kann vom Dateinamen abweichen. Zum Öffnen im Studio genügt die fertige Datei. Das ursprüngliche GLB kann separat aufbewahrt werden.

## Binärer Aufbau

Die ersten 28 Bytes bilden einen festen Kopf. Alle Zahlen sind vorzeichenlose 32-Bit-Ganzzahlen in Little-Endian-Reihenfolge. Alle Offsets und Längen zählen Bytes.

| Offset | Länge | Inhalt |
| ---: | ---: | --- |
| 0 | 8 | ASCII `NYATUBE` gefolgt von einem Nullbyte, hexadezimal `4E 59 41 54 55 42 45 00` |
| 8 | 4 | Versionsnummer `1` |
| 12 | 4 | Länge `M` des Manifests |
| 16 | 4 | Länge `G` des GLB |
| 20 | 4 | CRC-32 über die `M` Manifestbytes |
| 24 | 4 | CRC-32 über die `G` GLB-Bytes |
| 28 | `M` | UTF-8-JSON ohne BOM |
| `28 + M` | `G` | GLB 2.0 mit eigenem Kopf |

Die Dateilänge muss genau `28 + M + G` betragen. Es gibt keine Füllbytes zwischen Manifest und Modell. Alle GLB-internen Offsets beziehen sich auf das eingebettete GLB. Beim direkten Zugriff auf typisierte Arrays kann eine Kopie ab Offset null nötig sein.

Beide Prüfsummen verwenden CRC-32/ISO-HDLC, wie in `crc32fast`. Für die ASCII-Bytes `123456789` lautet der Prüfwert `0xCBF43926`. Die Prüfsummen erkennen Übertragungsfehler. Sie bestätigen weder Urheberschaft noch Herkunft.

### Manifest

```json
{"name":"Meine Figur","profile":"aoi-v1"}
```

Beide Felder sind Pflicht. `name` enthält 1 bis 128 Unicode-Skalarwerte, keine Steuerzeichen und mindestens ein Zeichen, das kein Leerraum ist. `profile` muss exakt `aoi-v1` lauten. Zusätzliche Felder ignoriert der Leser. Unbekannte Dateiversionen oder Profile werden abgewiesen.

## Profil aoi-v1

Das Modell nutzt glTF 2.0 mit einem JSON-Block und einem BIN-Block in dieser Reihenfolge. Beide Blöcke sind auf vier Bytes ausgerichtet. Der einzige Buffer liegt vollständig im BIN-Block. Am Ende des Buffers sind bis zu drei Nullbytes zur Ausrichtung zulässig.

- Eine Szene enthält einen einzigen Skin und alle Modellknoten. Jeder Knoten hat höchstens ein Elternteil. Alle Knoten müssen von der Szene aus erreichbar sein.
- Jedes Mesh ist genau einmal an Skin 0 gebunden. Position, Rotation und Skalierung liegen ausschließlich an den Gelenken. Das Profil verwendet keine Knotenmatrizen. Für jedes Gelenk gibt es eine inverse Bindematrix als `MAT4` mit 32-Bit-Fließkommazahlen.
- Alle Daten stehen in dicht gepackten Accessors mit gültigem `bufferView`, korrekter Ausrichtung und endlichen Zahlen. Das Studio unterstützt weder `byteStride` noch Sparse-Accessors.
- Das Modell liefert Vertexfarben und optional eingebettete PNG-Texturen. Als Erweiterung ist ausschließlich `KHR_materials_unlit` zugelassen. Felder namens `uri` oder `url` sind auch in Metadaten ausgeschlossen.
- `node.extras.inkWidth` kann eine endliche, nicht negative Konturbreite in Metern festlegen.

### Gelenkhierarchie

Die Namen sind innerhalb des Skins eindeutig. `skin.skeleton` verweist auf `root`. Jeder Pfeil bezeichnet ein direktes Kind. Eine nummerierte Folge wie `plume.01 … plume.13` bildet eine lückenlose Kette in aufsteigender Reihenfolge.

```text
root → hips → spine → chest → neck → head
hips → plume.01 … plume.13
plume.11 → plume.ribbon
chest → tie.01 … tie.04
```

Die folgenden Ketten werden für beide Körperseiten benötigt. `S` steht jeweils für `L` oder `R`. `D` wird für jeden der fünf Finger durch `thumb`, `index`, `middle`, `ring` oder `pinky` ersetzt.

```text
chest → clavicle.S → upper_arm.S → forearm.S → hand.S
hand.S → D.01.S → D.02.S → D.03.S
hips → thigh.S → shin.S → foot.S → toe.S
head → eye.S
head → ear.S → ear.tip.S
head → twin.01.S … twin.08.S
head → fringe.01.S → fringe.02.S
```

Weitere Gelenke dürfen an bestehende Gelenke angehängt werden. Ein Hilfsknoten oberhalb von `root` ist zulässig, sofern er selbst kein Gelenk ist und keine Transformation enthält.

### Geometrie und Animation

Das Profil verwendet indizierte Dreiecke. Jede Primitive benötigt gleich viele Einträge für alle Vertexattribute. Alle Indizes müssen auf vorhandene Einträge zeigen.

| Feld | Typ | Komponenten |
| --- | --- | --- |
| `POSITION`, `NORMAL` | `VEC3` | `FLOAT` (5126) |
| `COLOR_0` | `VEC4` | RGBA, `UNSIGNED_SHORT` (5123), normalisiert |
| `JOINTS_0` | `VEC4` | `UNSIGNED_BYTE` (5121) oder `UNSIGNED_SHORT`, unnormalisiert |
| `WEIGHTS_0` | `VEC4` | `UNSIGNED_SHORT`, normalisiert, Rohwertsumme je Vertex 65535 |
| `indices` | `SCALAR` | `UNSIGNED_BYTE`, `UNSIGNED_SHORT` oder `UNSIGNED_INT` (5125), unnormalisiert |
| `TEXCOORD_0` (optional) | `VEC2` | `FLOAT` |
| `TANGENT` (optional) | `VEC4` | `FLOAT` |

Für die Vorschau kann eine Primitive unter `extras.previewIndices` auf einen zweiten Index-Accessor verweisen. Der Wert ist die Nummer des Accessors im GLB, beginnend bei 0. Das Beispiel verwendet Accessor 6 für das vollständige Netz und Accessor 7 für die Vorschau.

```json
{
  "attributes": {"POSITION": 1, "NORMAL": 2, "COLOR_0": 3, "JOINTS_0": 4, "WEIGHTS_0": 5},
  "indices": 6,
  "extras": {"previewIndices": 7}
}
```

Beide Indexlisten greifen auf dieselben Vertices, Farben, Gewichte und Formschlüssel der Primitive zu. Für die Vorschau gelten dieselben Datentypen wie für `indices`. Die Zahl der Einträge muss positiv, durch drei teilbar und höchstens so groß wie in der vollständigen Liste sein. Jeder Index muss kleiner als die Anzahl der Vertices dieser Primitive sein. `indices` bleibt immer Pflicht. Fehlt `previewIndices`, dient das vollständige Netz auch als Vorschau.

Formschlüssel sind optional. Die Reihenfolge der eindeutigen Namen in `mesh.extras.targetNames` gilt für alle Primitives des Meshes. Jedes Ziel liefert `POSITION` und optional `NORMAL` als `VEC3/FLOAT` mit derselben Vertexanzahl wie das Basisnetz. Ein neutraler Avatar kann ohne eingebettete Clips verwendet werden.

Eingebettete Animationen können `translation`, `rotation`, `scale` oder `weights` ansteuern. Die Eingabezeiten sind nicht negative, streng aufsteigende `SCALAR/FLOAT`-Werte. Unterstützt werden `LINEAR`, `STEP` und `CUBICSPLINE`. Der Packer erhält die Clips. Die Live-Steuerung des Studios arbeitet mit den Gelenken und Formschlüsseln des Modells.

### Oberflächen ab Studio 0.5.0

Eine bemalte Primitive benötigt `TEXCOORD_0`. Das Material verweist über `pbrMetallicRoughness.baseColorTexture.index` auf eine Textur mit `source`. Deren Bild enthält `mimeType` mit dem Wert `image/png` und einen `bufferView` auf genau die PNG-Bytes. Der implizite glTF-Sampler wiederholt die Textur in beiden Achsen. Der UV-Ursprung liegt oben links. Andere Bildformate, zusätzliche Texturarten, eigene Sampler, Transparenz und Animation im PNG sind ausgeschlossen.

```json
{
  "images": [{"name": "Portrait", "mimeType": "image/png", "bufferView": 8, "extras": {"maxLod": 3.0}}],
  "textures": [{"source": 0}],
  "materials": [{
    "pbrMetallicRoughness": {
      "baseColorTexture": {"index": 0, "texCoord": 0},
      "baseColorFactor": [1, 1, 1, 1]
    }
  }]
}
```

Der Renderer liest RGB8 oder vollständig deckendes RGBA8 als sRGB. Er multipliziert die Textur in linearem Licht mit dem Farbwert des Netzes und dem optionalen `baseColorFactor`. Dessen RGB-Kanäle liegen zwischen 0 und 1, Alpha ist 1. Das optionale `images[i].extras.maxLod` begrenzt die Verkleinerungsstufe der Textur. Der Beispielwert 3 hält die Filterung bei höchstens achtfach verkleinerten Texturen. Bei eng gepackten UV-Inseln verhindert ein zusätzlicher Rand in den Farben der Insel das Übersprechen an Nähten.

### Cel-Schattierung

Optional kann eine Primitive unter `extras.cel` den Materialtyp `kind`, einen Farb-Accessor `paint` und bei Gesichtern einen Masken-Accessor `mask` angeben. Der Typ ist einer von `portrait`, `skin`, `hair`, `silk`, `cloth`, `leather` oder `metal`. Alle referenzierten Paletten stehen in `asset.extras.celPalette`, jeweils unter dem Typnamen.

- `paint` enthält pro Vertex eine lineare Farbe als normalisiertes `VEC4/UNSIGNED_SHORT`. Die vierte Komponente verschiebt die Lichtgrenze relativ zu 0,5. Bei vollständig aufgemalter Grundfarbe ist RGB weiß. In anderen glTF-Programmen dient `COLOR_0` als vorbereitete Beleuchtung.
- `mask` enthält für `portrait` zwei Werte für die seitlichen Lichtgrenzen als `VEC2/FLOAT` im Bereich 0 bis 1. Der Renderer wählt die Seite aus der Kopfrotation. Glanzpunkte im Gesicht bleiben Teil der Bemalung.
- Die Palette enthält die linearen RGB-Tripel `deep`, `shade`, `light`, `spec` und `rim` mit Werten von 0 bis 3 sowie `ink` als drei sRGB-Bytes für die Kontur. `base`, `cut`, `flash` und `edge` sind je zwei streng aufsteigende Grenzwerte zwischen −1 und 1. Sie bestimmen Tiefenschatten, Lichtgrenze, Glanz und Kantenlicht.

### Pfoten und Gesicht

Studio bietet für einen eingebetteten Clip namens `AOI | 07 Pfoten` eine zusätzliche Abspieltaste. Verwende ausschließlich `LINEAR` mit absoluten Gelenkrotationen, Gelenkpositionen und Formschlüsselgewichten. Die letzte Zeitmarke ergibt die Dauer der Schleife. Geteilte Signale müssen an allen Kleidungsstücken gleich verlaufen. Bei den Augen entsprechen die gespeicherten Werte 97 % Federweg.

Die optionalen Ziele `Cheer.L` und `Cheer.R` heben die Unterlider beim Lächeln. `Joy.L` und `Joy.R` übernehmen den Bogen beim Lidschluss. Das Studio mischt die beiden Formen pro Auge unabhängig von der Stärke der Irisfederung.

### Dichte Haarführung und Passform ab Studio 0.6.0

Zusätzliche Gelenke eines Skins können mit `node.extras.hairFlow` die lokale Biegung aus bis zu vier Steuerknoten übernehmen. Jede Zeile enthält einen **Knotenindex** und einen Anteil größer als 0 und höchstens 1. Keine Quelle darf doppelt vorkommen. Die Anteile ergeben zusammen höchstens 1. Als Quellen dienen ausschließlich die bestehenden Gelenke `twin.01…08` und `fringe.01…02` der beiden Seiten. Die benötigten Hauptgelenke bleiben direkte Kinder wie im Abschnitt Gelenkhierarchie beschrieben.

```json
{"name":"flow.05.L","extras":{"hairFlow":[[18,0.375],[19,0.0625]]}}
```

Der Renderer berechnet die Drehung relativ zur Bindepose, interpoliert sie sphärisch vom neutralen Winkel zum Ziel und überträgt sie in die lokalen Bindungsachsen des Hilfsgelenks. Die Reihenfolge der Einträge bestimmt die Reihenfolge der Drehungen. Manuelle Korrekturen kommen zuletzt. Enthält der Pfoten-Clip Rotationskanäle für Hilfsgelenke, spielt Studio die bereits berechneten Bewegungen direkt ab. Zeichne in diesem Fall alle benötigten Hilfsdrehungen auf.

Der Schieber **Brustgröße** erscheint nur bei Modellen mit allen drei Formschlüsseln `BustSmall`, `BustFull` und `BustGravity`. Verwende dieselben Namen auf allen beteiligten Netzen und speichere ihre Deltas relativ zur Ausgangsform. Für den Prozentwert `s` von 65 bis 150 gelten die folgenden Gewichte.

| Form | Gewicht |
| --- | --- |
| `BustSmall` | `max(0, (100 − s) / 35)` |
| `BustFull` | `max(0, (s − 100) / 50)` |
| `BustGravity` | Quadrat des Gewichts von `BustFull` |

Diese drei Werte gelten zusätzlich zu den Federungen. Die Absenkung ergibt sich aus der Geometrie des Modells. Die Prozentzahl steuert die Form und ist kein gemessenes Volumen.

### Stoff und Haarbewegung ab Studio 0.7.0

Das optionale Objekt `asset.extras.fabric` ergänzt das Profil um die Geometrie eines zweilagigen Ärmelpaars und eines Rocks mit 16 Falten. Mit dieser Angabe wertet Studio die beweglichen Anker in der aktuellen Pose aus. In der Live-Datei bleibt die zusätzliche Dynamik ungebacken. Beim Gruß berechnet Studio die mit `hairFlow` verknüpften Helfer erneut aus den Steuerknochen. Für einen reinen GLB-Player können die fertigen Bewegungen in einem separaten Clip gebacken werden.

| Feld | Inhalt |
| --- | --- |
| `version` | Ganzzahl 1 |
| `sleeves` | Zwei Einträge, zuerst .L, dann .R. Jeder hat `tip` in Metern, `axes` mit drei orthonormalen Richtungen im Binderaum und `limit` sowie `raised` mit je vier Verstärkungen von 0 bis 1. |
| `hem` | 16 Einträge in der Reihenfolge `pleat.01` bis `pleat.16`, vorn beginnend zur linken Körperseite. Jeder enthält `tip`, `angles` mit drei lokalen XYZ-Winkelfolgen in Grad für Hub, radiale Bewegung und Drehung sowie `reserve` von 0 bis 1 für den verbleibenden Schwung beim Beinheben. |
| `ribbons` | 1 bis 24 Einträge mit `name`, einem Anker `parent`, `tip`, `hz` von 1 bis 8 sowie `travel` und `flare` als lokale XYZ-Winkel in Grad. Erlaubte Gelenkpräfixe sind `sleeve_ribbon.`, `waist_ribbon.`, `ribbon.` und `tie.`. |
| `response` | Optionale Verstärkungen. Felder ohne Wert verwenden 1. `hair` liegt zwischen 0 und 1,3. `hairSpeed` liegt zwischen 0,8 und 1,25. `sleeves`, `hem`, `ribbons` und `tie` liegen zwischen 0 und 1. |

Alle Anker verwenden glTF-Bindekoordinaten mit Y nach oben. Jede Komponente darf bis zu vier Meter vom Ursprung abweichen. Die Winkel je Komponente sind auf 20 Grad am Rock und 35 Grad an Bändern begrenzt. Ein kleineres `hairSpeed` verlängert den Nachlauf. Die Parameter verändern den zusätzlichen Bewegungsanteil. Die im Studio einstellbaren Werte wirken darauf. Die Bewegungsrichtungen und Abstände der Kollisionskorrekturen sind auf das AOI-Skelett und seine Proportionen abgestimmt.

Jeder Ärmel benötigt die vier Paare `BellSide`, `BellFront`, `BellLength` und `BellRipple`. Ergänze jeweils `Pos` und `Neg` vor dem Seitenkürzel, etwa `BellSidePos.L` und `BellSideNeg.L`. Die Seitenbewegung und der Vorlauf teilen sich einen begrenzten Bewegungsradius. Oberarm und Naht bleiben in allen Formen verankert.

Die Vorschau aus dem Linux-Job kann mit `--trace Modell.nyatube Ordner` die eingeblendete Figur mit 48 Abtastungen pro Sekunde aufzeichnen. Sie liefert nach einem vollständigen Vorlauf die Hautmatrizen in Spaltenreihenfolge, die tatsächlichen Formgewichte und die Bewegungsimpulse. Der letzte Abtastpunkt wiederholt den Beginn. Die Matrizen enthalten auch die Anpassung an die Haltung.

### Größenlimits

| Bereich | Höchstwert |
| --- | ---: |
| Manifest / GLB / JSON-Block im GLB | 16 KiB / 128 MiB / 8 MiB |
| Gesamte Datei | 134 234 140 Bytes |
| Knoten / Hierarchietiefe / Gelenke | 4 096 / 96 / 512 |
| Meshes / Materialien / Primitives je Mesh | 2 048 / 2 048 / 1 024 |
| BufferViews / Accessors | je 32 768 |
| Einträge je Accessor / Summe aller Accessor-Nutzdaten | 12 000 000 / 256 MiB |
| Vertices insgesamt / Dreiecksindizes je Detailstufe insgesamt | 2 000 000 / 12 000 000 |
| Formschlüssel je Mesh / Zielvertices insgesamt | 64 / 6 000 000 |
| Bilder / Texturverweise / maximale Seitenlänge je Bild | 64 / 2 048 / 4 096 px |
| Pixel aller Bilder zusammen | 18 000 000 |
| Clips / Kanäle und Sampler je Clip | 64 / je 4 096 |
| Animationszeitpunkte über alle Sampler | 4 000 000 |

## Tests

GitHub Actions prüft Packen, Entpacken, Shader, Texturfilterung und Wiedergabe mit synthetischen Modellen. Die Testdaten entstehen im Speicher. Zum Prüfen einer eigenen Datei dient der oben beschriebene Schalter `--check`.
