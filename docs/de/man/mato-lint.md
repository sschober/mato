# mato-lint(1)

## NAME

mato-lint - findet Fehler in der Auszeichnung eines Dokuments

## ÜBERSICHT

`mato lint` [_DATEI_]...

## BESCHREIBUNG

mato weist kein Dokument zurück: Wo die Auszeichnung falsch ist, rät es und macht weiter. **mato lint** sagt, wo es
das musste. Ohne Datei oder mit `-` liest es die Standardeingabe.

Es findet

- Zeichen, die geöffnet und nie geschlossen werden: `_`, `*`, `"`, `{`, `^(`, `>(`, `[`, einen Backtick und `\{`,
- Bilder ohne richtige Beschreibung oder ohne Ziel,
- `---`-Zeilen, die keine Metadaten umschließen,
- `//`-Befehle, die mato nicht kennt, und Tippfehler in den Metadaten,
- Bilder, die es nicht gibt,
- Initialen, die nicht am Anfang eines Absatzes stehen,
- Links auf eine Überschrift, die es nicht gibt,
- Zitate von Werken, die nicht in der Literaturdatei stehen,
- Farben außerhalb eines Kapitelzeichens.

Jeder Fehler ist eine Zeile in der Form, die Editoren und **grep**(1) `-n` verwenden:

```
report.md:12:5: warning: ...
```

Die Zahlen sind Zeile und Spalte. Dateien, die das Dokument mit `//include` einfügt, werden mitgeprüft und genannt.

## OPTIONEN

- `-h`, `--help`\
  gibt eine Übersicht aus.

## RÜCKGABEWERT

- `0`\
  Es gibt nichts zu melden.

- `1`\
  Es gibt Fehler.

- `2`\
  Eine Datei ließ sich nicht lesen.

## SIEHE AUCH

[**mato**(1)](mato.md), [**mato-fmt**(1)](mato-fmt.md)
