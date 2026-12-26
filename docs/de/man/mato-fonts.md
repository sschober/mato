# mato-fonts(1)

## NAME

mato-fonts - führt die Schriften auf, die mato verwenden kann, und installiert sie

## ÜBERSICHT

`mato fonts` [`list`]\
`mato fonts install` [`--reinstall`] [`--no-download`] [`--data` _VERZEICHNIS_]

## BESCHREIBUNG

**mato fonts** oder **mato fonts list** gibt die installierten Schriftfamilien aus, unter den Namen, die
`font-family` in einem Stilblatt verwendet, mit ihren Schnitten. Danach kommen die, die mato kennt, aber nicht findet, und
dann die Schrift für Formeln.

**mato fonts install** füllt matos Datenverzeichnis mit Schriften und Trennmustern. Es nimmt die
Schriften, die auf dem System installiert sind. Die freien Schriften der eingebauten Stile und STIX Two Math für Formeln lädt es
herunter, wenn sie fehlen, in festen Versionen und mit SHA-256 geprüft; das braucht **curl**(1) und für eine davon `unzip`. Andere,
etwa Inter und Iosevka, kommen nur vom System.

## OPTIONEN

- `--no-download`\
  verwendet nur Schriftdateien, die auf diesem Rechner liegen.

- `--reinstall`\
  macht auch die schon installierten Schriften neu.

- `--data` _VERZEICHNIS_\
  eine Kopie des Verzeichnisses `data` aus matos Quellen, mit den Trennmustern.

- `-h`, `--help`\
  gibt eine Übersicht aus.

## DATEIEN

- `~/.local/share/mato`\
  das Datenverzeichnis, mit `fonts` und `hyphen` darin. `MATO_DATA_DIR` nennt ein anderes.

## BEISPIELE

```sh
mato fonts install
mato fonts
```

## SIEHE AUCH

[**mato**(1)](mato.md), [**mato-check**(1)](mato-check.md), [**mato-styles**(1)](mato-styles.md)
