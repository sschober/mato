# mato-new(1)

## NAME

mato-new - schreibt ein kurzes Dokument zum Anfangen

## ÜBERSICHT

`mato new` _DATEI.md_ [`--style` _NAME_] [`--lang` `en`|`de`|`fr`|`es`|`it`|`nl`]

## BESCHREIBUNG

**mato new** legt ein Dokument an, in dem alles schon an seinem Platz ist: einen Brief mit beiden Adressen, Folien
mit einem Abschnitt, ein Buch mit Kapiteln und Inhaltsverzeichnis oder einen einfachen Text mit Liste, Tabelle und
Fußnote. Den Inhalt ersetzt du durch deinen eigenen.

Der Stil steht am Anfang des Dokuments (`style: letter`). Zum Setzen genügt deshalb `mato` _DATEI.md_.
Eine vorhandene Datei bleibt unberührt. Fehlt der _DATEI_ die Endung, bekommt sie `.md`.

## OPTIONEN

- `-s`, `--style` _NAME_\
  der Seitenstil, einer von denen, die **mato styles** nennt. Ohne diese Option hat das Dokument keinen eigenen.

- `-l`, `--lang` `en`|`de`|`fr`|`es`|`it`|`nl`\
  die Sprache des Dokuments. Ohne diese Option ist es die des Systems, sonst Englisch.

- `-h`, `--help`\
  gibt eine Übersicht aus.

## BEISPIELE

```sh
mato new vortrag.md --style slides
mato -w vortrag.md
```

## SIEHE AUCH

[**mato**(1)](mato.md), [**mato-edit**(1)](mato-edit.md), [**mato-styles**(1)](mato-styles.md)
