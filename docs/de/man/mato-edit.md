# mato-edit(1)

## NAME

mato-edit - bearbeitet ein Dokument neben einer laufenden Vorschau

## ÜBERSICHT

`mato edit` _DATEI.md_

## BESCHREIBUNG

**mato edit** öffnet das Dokument in einem Editor, sein PDF daneben. Das PDF wird nach
jedem Speichern neu gesetzt. Wird der Editor geschlossen, geht auch die Vorschau. Ein Dokument, das es nicht gibt, wird angelegt.

Es arbeitet in zwei Terminals: WezTerm, wo `termpdf.py` das PDF in einem Teil desselben Fensters zeigt,
und Alacritty.

## OPTIONEN

- `-h`, `--help`\
  gibt eine Übersicht aus.

## UMGEBUNG

- `EDITOR`\
  der Editor.

## SIEHE AUCH

[**mato**(1)](mato.md), dessen Option `-w` dasselbe ohne Hilfe eines Terminals tut.
