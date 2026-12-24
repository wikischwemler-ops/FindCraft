# FindCraft

Sehr schnelle Dateisuche für Windows, geschrieben in Rust: nach **Namen** (Text, Platzhalter, reguläre Ausdrücke) und nach **Inhalten**, in Ordnern und auf ganzen Laufwerken.

![Namenssuche mit Dateitypen nach Häufigkeit](docs/images/namen.png)
*Namenssuche: links die Dateitypen nach Häufigkeit, ein Klick filtert.*

![Inhaltssuche mit Vorschau der Fundstellen](docs/images/inhalt.png)
*Inhaltssuche: unten die Fundstellen der gewählten Datei.*

## Funktionen

- **Name**: mehrere Wörter, Platzhalter (`*.hex;*.bin`), `ODER`, `NICHT`, Klammern oder Regex (`^fw_\d+\.(hex|bin)$`). Treffer erscheinen beim Tippen.
- **Filter** wie in der Explorer-Suche: Art, Änderungsdatum, Größe, Endung, mit oder ohne Unterordner, versteckte Dateien, Namen in ZIP-Archiven.
- **Inhalt**: Klartext oder Regex, Start mit Enter. Liest Textdateien (UTF-8, UTF-16, alte Windows-Kodierung) sowie Word, Excel, PowerPoint, OpenDocument, EPUB und PDF. Binärdateien nur auf Wunsch.
- **Verlauf** der letzten Suchen und gespeicherte Suchen.
- **Dateitypen nach Häufigkeit** in der Seitenleiste; Strg+Klick wählt mehrere. Alle Spalten sind sortierbar.
- **Explorer**: Rechtsklick auf Ordner oder Laufwerk → „Mit FindCraft durchsuchen“ (Windows 11: unter „Weitere Optionen anzeigen“).
- Öffnen, im Explorer zeigen, Pfade kopieren, Liste speichern. Deutsch und Englisch.
- Dateien, die nur in der Cloud liegen, werden nicht heruntergeladen; die Statuszeile nennt sie.

Tasten: Enter sucht oder öffnet, Pfeiltasten wählen, F1 erklärt die Suchbegriffe, F5 liest neu ein, Esc stoppt.

## Suchbegriffe

| Eingabe im Feld Name | Bedeutung |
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
findc "art:bild größe:>5MB datum:jahr" D:\
```

## So ist es schnell

Ein paralleler Durchlauf liest alle Namen in einen Index im Speicher; er bleibt unter `%LOCALAPPDATA%\FindCraft` auf dem PC erhalten und wird im Hintergrund aufgefrischt. Inhalte liest die Suchtechnik von ripgrep (`grep-searcher`) auf allen Kernen.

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
