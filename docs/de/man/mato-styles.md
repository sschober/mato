# mato-styles(1)

## NAME

mato-styles - führt die eingebauten Seitenstile auf oder gibt einen aus

## ÜBERSICHT

`mato styles` [`list`]\
`mato styles show` _NAME_\
`mato styles samples` [_VERZEICHNIS_]\
`mato styles convert` _DATEI_

## BESCHREIBUNG

Ein Seitenstil ist ein Stilblatt, das mato mitbringt. `mato --style` _NAME_ setzt ein Dokument darin.

- `list`\
  gibt jeden Stil mit einer kurzen Beschreibung aus. `mato styles` allein tut dasselbe.

- `show` _NAME_\
  gibt das Stilblatt aus, um es als `style.css` zu speichern und zu ändern.

- `samples` [_VERZEICHNIS_]\
  setzt eine Musterseite in jedem Stil, als _VERZEICHNIS_`/`_NAME_`.pdf`. Ohne _VERZEICHNIS_ kommen sie nach `mato-styles`.

- `convert` _DATEI_\
  gibt eine alte `preamble.mom` als Stilblatt aus.

## OPTIONEN

- `-h`, `--help`\
  gibt eine Übersicht aus.

## BEISPIELE

Ein Stilblatt muss den Stil, von dem es ausgeht, nicht wiederholen:

```css
@import "book";

@page { size: A5; }
h2    { color: #D3321D; }
```

## SIEHE AUCH

[**mato**(1)](mato.md), [**mato-fonts**(1)](mato-fonts.md)
