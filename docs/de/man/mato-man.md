# mato-man(1)

## NAME

mato-man - macht aus Markdown eine Handbuchseite

## ÜBERSICHT

`mato man` _DATEI.md_ [`-o` _AUS_]\
`mato man install` [_VERZEICHNIS_]

## BESCHREIBUNG

**mato man** _DATEI.md_ schreibt ein Dokument als Handbuchseite, in der Sprache, die **man**(1) liest, auf die Standardausgabe.

**mato man install** installiert die Seiten über mato selbst, die es auf Englisch gibt, im Verzeichnis `man1` unter
_VERZEICHNIS_. Ohne _VERZEICHNIS_ ist das `~/.local/share/man`.

## Eine Seite schreiben

Das Dokument ist gewöhnliches Markdown. Einiges hat hier eine Bedeutung:

- `# name(1)`\
  Die erste Überschrift ist Name und Abschnitt der Seite.

- `## NAME`\
  Überschriften zweiter Ebene sind die Abschnitte, die dritter ihre Teile. Unter NAME stehen der Name, ein Strich und ein
  Satz, für **whatis**(1).

- ein Listenpunkt, dessen erste Zeile auf `\` endet\
  Die erste Zeile ist eine Option, der Rest des Punktes steht eingerückt darunter. Andere Punkte haben einen Listenpunkt.

- `code`, `_kursiv_`\
  Code ist fett, für das, was man genau so tippt. Kursiv ist, was man durch Eigenes ersetzt.

- Metadaten\
  `date`, `source` und `manual` kommen in Kopf und Fuß der Seite.

Ein Bild hat auf einer Handbuchseite keinen Platz; seine Unterschrift bleibt. Von Links bleibt der Text, und die Adresse, wenn es eine im Web ist.

## OPTIONEN

- `-o` _AUS_\
  schreibt in diese Datei.

- `-h`, `--help`\
  gibt eine Übersicht aus.

## RÜCKGABEWERT

`0`, wenn die Seite geschrieben ist, `1`, wenn es nicht ging, `2`, wenn die Kommandozeile falsch ist.

## BEISPIELE

```
# greet(1)

## NAME

greet - says hello

## SYNOPSIS

`greet` [`-l`] _NAME_

## OPTIONS

- `-l`, `--loud`\
  says it loudly.
```

```sh
mato man greet.md -o greet.1
man ./greet.1
```

## SIEHE AUCH

[**mato**(1)](mato.md), **man**(1)
