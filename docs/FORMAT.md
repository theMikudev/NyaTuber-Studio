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
- Vertexfarben bestimmen die Oberfläche. Die einzige zugelassene Erweiterung ist `KHR_materials_unlit`. Felder namens `uri` oder `url`, Bilddaten, Texturen und Textur-Sampler sind ausgeschlossen.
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
| Clips / Kanäle und Sampler je Clip | 64 / je 4 096 |
| Animationszeitpunkte über alle Sampler | 4 000 000 |

## Tests

`cargo test --lib` erzeugt das Testmodell im Speicher. Für einen zusätzlichen lokalen Durchlauf kann `NYATUBE_TEST_GLB` auf eine oder mehrere GLB-Dateien zeigen. Die Liste verwendet den Pfadtrenner des Betriebssystems. Der Test vergleicht die Modellbytes vor und nach dem Verpacken.

```powershell
$env:NYATUBE_TEST_GLB = "C:\Modelle\Figur.glb"
cargo test --lib local_glb_roundtrip -- --nocapture
```
