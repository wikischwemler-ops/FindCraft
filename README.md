# FindCraft

Sehr schnelle Dateisuche für Windows, geschrieben in Rust: nach **Namen** (Text, Platzhalter, reguläre Ausdrücke) und nach **Inhalten**, in Ordnern und auf ganzen Laufwerken.

![Namenssuche mit Dateitypen nach Häufigkeit](docs/images/namen.png)
*Namenssuche: links die Dateitypen nach Häufigkeit, ein Klick filtert.*

![Inhaltssuche mit Vorschau der Fundstellen](docs/images/inhalt.png)
*Inhaltssuche: unten die Fundstellen der gewählten Datei.*

## Funktionen

- **Text in files** (Inhalt): Klartext oder Regex, Start mit Enter. Liest Textdateien (UTF-8, UTF-16, alte Windows-Kodierung) sowie Word, Excel, PowerPoint, OpenDocument, EPUB und PDF. Binärdateien nur auf Wunsch.
- **File / extension** (Name): mehrere Wörter, Platzhalter (`*.hex;*.bin`), `ODER`, `NICHT`, Klammern oder Regex (`^fw_\d+\.(hex|bin)$`). Treffer erscheinen beim Tippen.
- **Filter** wie in der Explorer-Suche: Art, Änderungsdatum, Größe, Endung, mit oder ohne Unterordner, versteckte Dateien, Namen in ZIP-Archiven.
- **Exclude** (Ausschließen): Dateien, Endungen und Ordner weglassen, z. B. `*.log; map; package-lock.json; build\`. Gilt auch für die Textsuche. Schneller geht es per Rechtsklick auf einen Dateityp oder Treffer.
- **Schalter wie in VS Code** direkt im Feld: `Aa` Groß-/Kleinschreibung (Alt+C), `ab` ganzes Wort (Alt+W), `.*` regulärer Ausdruck (Alt+R). Ein ungültiger Ausdruck wird sofort rot angezeigt.
- **Startseite** mit Beispielen zum Anklicken; ohne Treffer nennt FindCraft mögliche Gründe, z. B. aktive Filter.
- **Verlauf** der letzten Suchen und gespeicherte Suchen.
- **Dateitypen nach Häufigkeit** in der Seitenleiste; Strg+Klick wählt mehrere. Standard ist die Sortierung nach den meisten Fundstellen (Matches), bei reiner Namenssuche nach Name. Jede Spalte ist sortierbar, mit Strg+Klick oder dem Pfeil auch nach mehreren zugleich; `#` setzt zurück.
- **Explorer**: Rechtsklick auf Ordner oder Laufwerk → „Mit FindCraft durchsuchen“ (Windows 11: unter „Weitere Optionen anzeigen“).
- **Trefferliste** mit Nummern; mehrere Treffer mit Strg, Umschalt oder Strg+A markieren. Strg+C kopiert die Dateien (im Explorer einfügen) und ihre Pfade (in Text einfügen); per Rechtsklick auch als Tabelle für Excel, die Dateinamen oder nur die Fundstellen. Die Vorschau unten lässt sich am Griff in der Höhe ziehen und mit × schließen; Doppelklick auf einen Treffer öffnet sie wieder. Auch die Spalten „Name“ und „Folder“ lassen sich ziehen; Doppelklick auf die Linie rechts neben „Folder“ zeigt die ganzen Pfade. Das Ordner-Symbol hinter dem Namen zeigt die Datei markiert im Explorer.
- Öffnen, im Explorer zeigen, Liste speichern. Oberfläche Englisch, im Menü auf Deutsch umstellbar; Tooltips an allen Feldern und Knöpfen.
- Dateien, die nur in der Cloud liegen, werden nicht heruntergeladen; die Statuszeile nennt sie.

Tasten: Enter sucht oder öffnet, Pfeiltasten, Bild auf/ab, Pos1 und Ende wählen, F1 erklärt Suchbegriffe, reguläre Ausdrücke und Tasten, F5 liest neu ein, Esc stoppt.

## Suchbegriffe

| Eingabe im Namensfeld | Bedeutung |
|---|---|
| `rechnung 2026` | beide Wörter im Namen |
| `"rechnung 2026"` | genau dieser Text |
| `usb ODER kabel`, `bericht -alt` | eines der Wörter, ohne dieses Wort |
| `größe:>10MB`, `größe:1MB..5MB`, `größe:leer` | Dateigröße |
| `datum:heute`, `datum:7d`, `datum:2026-12`, `datum:>1.6.2026` | zuletzt geändert |
| `erstellt:2025` | Erstelldatum |
| `art:bild`, `art:dokument`, `art:musik`, `art:code` | Art der Datei |
| `endung:c,h`, `ordner:projekte` | Endung, Teil des Ordnerpfads |
| `inhalt:"void main"` | Text in der Datei |

Englisch geht genauso (`size:`, `date:`, `kind:`, `ext:`, `OR`, `NOT` …). F1 zeigt die Liste im Programm.

## Kommandozeile

```
findc "*.hex" D:\projekte
findc -r "^fw_\d+\.(hex|bin)$" D:\
findc "" D:\projekte -t "c;h" -c TODO
findc "" D:\projekte -c TODO -E "log;map;build/"
findc "art:bild größe:>5MB datum:jahr" D:\
```

## So ist es schnell

Ein paralleler Durchlauf liest alle Namen in einen Index im Speicher; er bleibt unter `%LOCALAPPDATA%\FindCraft` auf dem PC erhalten und wird im Hintergrund aufgefrischt. Inhalte liest die Suchtechnik von ripgrep (`grep-searcher`) mit mehreren Threads.

Einlesen, Suchen und Sortieren laufen neben der Oberfläche, mit niedriger Priorität und auf höchstens der Hälfte der Prozessorkerne. So bleiben Fenster und andere Programme während einer großen Suche bedienbar.

Gemessen auf einem Laptop mit 8 Threads, während andere Programme liefen:

| Suche | Umfang | Zeit |
|---|---|---|
| Namen, ganz neu eingelesen | 431.000 Einträge | 3 s |
| Namen, ganz neu eingelesen | 1.788.000 Einträge | 55 s |
| `größe:>10MB`, ganz neu eingelesen | 432.000 Einträge | 1,3 s |
| Inhalt, Dateien zum ersten Mal gelesen | 1.615 Dateien, 28 MB | 5,2 s |
| Inhalt, danach | 2.772 Dateien, 45 MB | 0,2 s |

## Installieren und bauen

`FindCraft-Setup-<Version>.exe` installiert ohne Administratorrechte. Beim Start fragt FindCraft bei GitHub nach einer neuen Version (im Menü abschaltbar).

Selbst bauen: `cargo build --release`, Installer: `tools\build_installer.bat` (Rust, Python mit Pillow, Inno Setup 6).

## Branch-Namen

Nur zweistufig und klein: `feat/…`, `fix/…`, `docs/…`, `chore/…`, `refactor/…`, `test/…`, `ci/…`. Einmalig `tools\git_hooks_einrichten.bat` ausführen, dann prüft der pre-push-Hook die Namen.
