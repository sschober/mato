# mato-html(1)

## NAME

mato-html - schreibt ein Markdown-Dokument als Webseite

## ÜBERSICHT

`mato html` _DATEI.md_ [`-o` _AUS.html_] [`-w`] [`--style` _STIL_]... [`--no-style`] [`--lang` `en`|`de`|`fr`|`es`|`it`|`nl`] [`--justif`]

## BESCHREIBUNG

**mato html** schreibt das Dokument als eine HTML-Seite auf die Standardausgabe. Der
Stil steht in der Seite selbst, und es ist dasselbe Stilblatt wie für das PDF. Bilder bleiben, wo sie sind, und heißen wie im Dokument.

Was nur Papier hat, etwa Seitenzahlen, fällt weg; Notizen und
Spalten setzt `mato html` dorthin, wo ein Browser sie zeigen kann.

## OPTIONEN

- `-o` _AUS.html_\
  schreibt in diese Datei.

- `-w`, `--watch`\
  schreibt sie neu, sobald das Dokument, sein Stilblatt oder seine Quellen gespeichert werden. Braucht `-o`.

- `-s`, `--style` _STIL_\
  ein eingebauter Seitenstil oder ein Stilblatt, wie bei [**mato**(1)](mato.md).

- `--no-style`\
  matos Vorgaben, welche `style.css` es auch gibt.

- `-l`, `--lang` `en`|`de`|`fr`|`es`|`it`|`nl`\
  die Sprache, für Anführungszeichen und Silbentrennung.

- `--justif`\
  lässt die Seite ein Skript von cdn.jsdelivr.net laden, das die Zeilen
  so gleichmäßig verteilt wie im PDF. Ohne diese Option lädt die Seite nichts von anderen Servern.

## RÜCKGABEWERT

`0`, wenn die Seite geschrieben ist, `1`, wenn es nicht ging, `2`, wenn die Kommandozeile falsch ist.

## BEISPIELE

```sh
mato html report.md > report.html
mato html -w -o report.html report.md
```

## SIEHE AUCH

[**mato**(1)](mato.md), [**mato-styles**(1)](mato-styles.md)
