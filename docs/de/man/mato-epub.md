# mato-epub(1)

## NAME

mato-epub - schreibt ein Markdown-Dokument als E-Book

## ÜBERSICHT

`mato epub` _DATEI.md_ [`-o` _AUS.epub_] [`--style` _DATEI.css_]... [`--lang` `en`|`de`|`fr`|`es`|`it`|`nl`]

## BESCHREIBUNG

**mato epub** schreibt das Dokument als EPUB-3-Datei neben das Original, für E-Book-Reader und die Buchprogramme von Telefonen und Rechnern.

Jede Überschrift erster Ebene (`#`) beginnt ein Kapitel auf einer neuen Seite, und die Überschriften ergeben das
Inhaltsverzeichnis. Fußnoten stehen am Ende ihres Kapitels; viele Reader zeigen sie in einem kleinen Fenster. Bilder kommen ins
Buch, wenn sie PNG-, JPEG-, GIF-, WebP- oder SVG-Dateien sind.

Schrift, Größe und Ränder wählen die Lesenden, der Seitenstil des PDFs gilt hier also nicht.

## METADATEN

Der Block am Anfang des Dokuments kann sagen, wie das Buch heißt:

- `title`\
  sein Titel, auch auf einer Titelseite. Ohne ihn ist die erste Überschrift der Titel.

- `author`\
  wer es geschrieben hat.

- `cover`\
  ein Bild für den Umschlag, eine PNG- oder JPEG-Datei.

## OPTIONEN

- `-o` _AUS.epub_\
  schreibt in diese Datei.

- `-s`, `--style` _DATEI.css_\
  ein Stilblatt für das Buch, zusätzlich zu matos eigenem. Es kann mehrmals angegeben werden.

- `-l`, `--lang` `en`|`de`|`fr`|`es`|`it`|`nl`\
  die Sprache, für Anführungszeichen, Silbentrennung und Vorlesen.

## RÜCKGABEWERT

`0`, wenn das Buch geschrieben ist, auch wenn ein Bild oder Link wegbleiben musste (eine Warnung sagt, welches), `1`, wenn es nicht ging, `2`, wenn die Kommandozeile falsch ist.

## BEISPIELE

```sh
mato epub book.md
mato epub --lang de -o roman.epub roman.md
```

## SIEHE AUCH

[**mato**(1)](mato.md), [**mato-html**(1)](mato-html.md)
