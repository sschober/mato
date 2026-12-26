# mato-check(1)

## NAME

mato-check - sagt, ob alles installiert ist, was mato braucht

## ÜBERSICHT

`mato check`

## BESCHREIBUNG

**mato check** sucht matos Datenverzeichnisse, die Schriften seiner Voreinstellung und die
Trennmuster und sagt, was fehlt. Von den übrigen Schriften nennt es die, die da sind, sich aber nicht lesen lassen.
[**mato-fonts**(1)](mato-fonts.md) führt alle auf und installiert, was fehlt.

## OPTIONEN

- `-h`, `--help`\
  gibt eine Übersicht aus.

## RÜCKGABEWERT

`0`, wenn mato ein Dokument ohne Stilblatt setzen kann, `1`, wenn dafür etwas fehlt, `2`, wenn
die Kommandozeile falsch ist.

## SIEHE AUCH

[**mato**(1)](mato.md), [**mato-fonts**(1)](mato-fonts.md)
