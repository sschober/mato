# mato-serve(1)

## NAME

mato-serve - zeigt ein Dokument beim Schreiben im Browser

## ÜBERSICHT

`mato serve` _DATEI.md_ [`--lan`] [`--open`] [`-p` _PORT_] [`--style` _STIL_]... [`--no-style`] [`--lang` `en`|`de`|`fr`|`es`|`it`|`nl`]

## BESCHREIBUNG

**mato serve** zeigt die Seiten des PDFs im Browser, unter der Adresse, die es ausgibt. Sobald du das Dokument,
sein Stilblatt oder seine Quellen speicherst, erscheinen die neuen Seiten, und der Browser bleibt an derselben Stelle. Hat sich
etwas auf einer Seite geändert, die gerade nicht zu sehen ist, führt ein Knopf dorthin. Warnungen stehen oben in der Leiste;
`PDF` öffnet dort das Dokument als PDF. Dateien werden keine geschrieben. `Strg-C` beendet das Programm.

Die Seiten sieht nur dieser Rechner. Mit `--lan` sehen sie auch andere Geräte im selben Netz, zum Beispiel ein Handy oder ein
Tablet, wenn sie die Adresse kennen: Ein Teil davon ist geheim und jedes Mal ein anderer. Die Verbindung ist nicht verschlüsselt.
Läuft auf dem Rechner eine Firewall, muss sie den Port durchlassen.

Bilder, die selbst PDFs sind, erscheinen nur, wenn `pdftocairo` (aus poppler) installiert ist, sonst als leerer Kasten mit ihrem Namen.

## OPTIONEN

- `--lan`\
  lässt andere Geräte im Netz zu.

- `--open`\
  öffnet den Browser.

- `-p`, `--port` _PORT_\
  der Port. Ohne Angabe der erste freie ab 8017.

- `-s`, `--style` _STIL_\
  ein eingebauter Seitenstil oder ein Stilblatt, wie bei [**mato**(1)](mato.md).

- `--no-style`\
  matos Vorgaben, welche `style.css` es auch gibt.

- `-l`, `--lang` `en`|`de`|`fr`|`es`|`it`|`nl`\
  die Sprache, für Anführungszeichen und Silbentrennung.

## RÜCKGABEWERT

`1`, wenn kein Port frei ist, `2`, wenn die Kommandozeile falsch ist.

## BEISPIELE

```sh
mato serve --open report.md
mato serve --lan --style slides talk.md
```

## SIEHE AUCH

[**mato**(1)](mato.md), das mit `-w` nach jedem Speichern das PDF neu schreibt, [**mato-edit**(1)](mato-edit.md)
