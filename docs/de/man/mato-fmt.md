# mato-fmt(1)

## NAME

mato-fmt - schreibt ein Dokument in einheitlicher Form

## ÜBERSICHT

`mato fmt` [`--width` _N_] [_DATEI.md_]

## BESCHREIBUNG

**mato fmt** schreibt das Dokument auf die Standardausgabe, jedes Zeichen auf eine Art geschrieben und
die Absätze auf gleichmäßige Zeilen gefüllt. Was das Dokument sagt und wie es gesetzt wird, bleibt gleich. Code,
Tabellen und Kommentare behalten ihre Zeilen. Ohne Datei liest es die Standardeingabe.

Die Datei selbst ändert sich nicht, und Dateien, die sie mit `//include` einfügt, bleiben unberührt.

## OPTIONEN

- `--width` _N_\
  füllt die Absätze auf _N_ Spalten. Sonst sind es 42.

- `-h`, `--help`\
  gibt eine Übersicht aus.

## BEISPIELE

```sh
mato fmt --width 80 report.md > new.md && mv new.md report.md
```

## SIEHE AUCH

[**mato**(1)](mato.md), [**mato-lint**(1)](mato-lint.md)
