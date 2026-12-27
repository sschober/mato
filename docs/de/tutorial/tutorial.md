---
title: Eine Einführung in mato
lang: de
---

# Eine Einführung in mato
>>(\{mato_dark_blue}M)

%Markdown hinein, ein gesetztes PDF oder eine Webseite heraus. Du
schreibst einfachen Text mit ein paar Zeichen darin, und mato setzt ihn mit richtiger
Typografie: gleichmäßiger Blocksatz, Silbentrennung,
Mediävalziffern, Fußnoten, Notizen am Rand und große Initialen.
Listen, Tabellen, Zitate und Links
schreibt man wie auf GitHub; die wenigen Unterschiede stehen in der
Referenz. Diese Einführung geht vom ersten Dokument bis zu einem ganzen Tagebucheintrag. Diese
Seite ist selbst ein mato-Dokument, `docs/de/tutorial/tutorial.md`.

## Der Befehl mato

Alles ist ein Programm, `mato`. Installiere es aus matos Repository
und hole seine Schriften und Trennmuster:

```sh
cargo install --git https://github.com/sschober/mato matoset
mato fonts install
mato check
```

Die zweite Zeile lädt die freien Schriften, die deinem System fehlen, und
legt sie mit den Trennmustern in matos
Datenverzeichnis, `~/.local/share/mato`. Die dritte sagt, ob alles
da ist.

Neben dem Setzen von Dokumenten hat `mato` ein paar Befehle:

- `mato html` schreibt eine Webseite, `mato epub` ein E-Book.
- `mato new` legt ein kurzes Dokument zum Anfangen an: `mato new vortrag --style slides`.
- `mato lint` prüft ein Dokument, ohne es zu setzen.
- `mato fmt` schreibt es in einheitlicher Form neu.
- `mato serve` zeigt die Seiten beim Schreiben im Browser.
- `mato lsp` zeigt Warnungen und Vorschläge in deinem Editor.
- `mato edit` öffnet einen Editor neben einer laufenden PDF-Vorschau.
- `mato styles` führt die Seitenstile auf, `mato fonts` die Schriften.
- `mato man` schreibt eine Handbuchseite.

`mato help` nennt sie alle. Nach `mato man install` erklärt `man mato` sie,
und `man mato-html` und so weiter jeden einzelnen.

## Ein erstes Dokument

Schreibe eine Datei `hallo.md`:

```markdown
---
lang: de
---

# Hallo

Das ist mein erstes Dokument. Es hat zwei Absätze, und dieser
Zeilenumbruch ist nur da, wo ich die Eingabetaste gedrückt habe.

Hier beginnt der zweite Absatz.
```

und setze sie:

```sh
mato hallo.md
mato html hallo.md > hallo.html
```

Die erste Zeile macht `hallo.pdf`, die zweite eine Webseite. Beide lesen denselben Text und kennen dieselbe Auszeichnung, mit
wenigen Ausnahmen, die in den Beispielen stehen. `mato -w hallo.md` setzt die Datei
neu, sobald du sie oder ihr Stilblatt speicherst. Das `lang: de` am Anfang sagt, dass der Text deutsch ist; ohne es trennt mato nach englischen Regeln.

Eine Leerzeile trennt Absätze. Ein einzelner Zeilenumbruch im
Absatz bewirkt nichts; du kannst in der Quelle neue Zeilen beginnen, wo du willst.

## Text auszeichnen

Die meisten Zeichen sehen aus wie gewöhnliches Markdown:

```markdown
_kursiv_, **fett**, `Code`, "Zitate", 1990--1999 und ein Strich -- so wie hier.
```

ergibt _kursiv_, **fett**, `Code`, "Zitate", 1990--1999 und ein Strich -- so
wie hier. Aus geraden Anführungszeichen werden typografische, aus zwei Bindestrichen ein Halbgeviertstrich
und aus dreien ein Geviertstrich.

Zwei Zeichen sind matos eigene. Eine Fußnote folgt direkt auf ihr Wort, mit einem
Zirkumflex und der Notiz in Klammern:

```markdown
Knuth^(Donald E. Knuth, der TeX geschrieben hat.) betrachtete beim Zeilenumbruch den ganzen Absatz.
```

Knuth^(Donald E. Knuth, der TeX geschrieben hat.) betrachtete beim Zeilenumbruch den ganzen Absatz.
Die Notiz kommt an den Fuß der Seite und kann selbst
Auszeichnung und sogar Klammern enthalten.

>(So wie diese.) Eine Notiz am Rand schreibt man mit `>(...)`. Sie
erscheint im rechten Rand neben der Zeile, in der sie geschrieben ist.
`<(...)` setzt eine in den linken Rand, neben die erste Zeile ihres
Absatzes; sie kann auf einer eigenen Zeile darüber stehen.

## Überschriften und Links

Überschriften gliedern einen Text, und Links führen von einer Stelle zur anderen. Eine Überschrift beginnt mit `#`, einem für jede Ebene:

```markdown
# Ebene eins
## Ebene zwei
### Ebene drei
```

Es gibt sechs Ebenen, wie in Markdown; vier bis sechs sehen aus wie drei.

Ein Link kann mit dem Text einer Überschrift auf sie zeigen, klein geschrieben und mit
Bindestrichen: `[siehe unten](#wie-es-weitergeht)` führt zu `## Wie es weitergeht`. Eine
Überschrift kann auch einen eigenen Namen tragen, `## Wie es weitergeht/weiter/`, für
`[siehe unten](#weiter)`. Links ins Web gehen wie in
Markdown, `[Pikchr](https://pikchr.org/)`.

In einem längeren Text wird `[Seite #](#name)` zur Nummer der Seite, auf der
die Überschrift steht, und die Zeile `//toc` zum Inhaltsverzeichnis: alle Überschriften
darunter mit ihren Seiten. Eine Webseite hat keine Seitenzahlen; dort nennt der Link
die Überschrift.

Auf Abbildungen und Tabellen verweist man mit ihrer Nummer. Gib einem Bild am Ende seiner Unterschrift
einen Namen, `![Eine Seite/seite/](seite.svg)`, und `[Abbildung #](#seite)` wird zu
„Abbildung 1“. Eine Tabelle nimmt ihre Beschriftung aus dem Absatz darunter, der
mit einem Doppelpunkt beginnt, etwa `: Preise/preise/`.

## Zitieren

Lege die Werke, die du zitierst, in eine Datei `references.bib` neben deinem Text;
Zotero und Bibliothekskataloge geben sie aus. Dann wird `[@knuth1981, S. 1119]`
zu (Knuth und Plass 1981, S. 1119), `@knuth1981` zum selben innerhalb eines
Satzes und die Zeile `//bibliography` zur Liste aller zitierten Werke.
Mit `:root { --citations: numbers; }` im Stilblatt sind sie
nummeriert, und mit `footnotes` stehen sie am Fuß der Seite.

## Typografische Feinheiten

Ein Prozentzeichen vor dem ersten Buchstaben eines Absatzes macht eine große
Initiale, zwei Zeilen tief, und zwei Prozentzeichen machen sie drei Zeilen
tief. Diese Einführung beginnt mit einer:

```markdown
%Markdown hinein, ein gesetztes PDF ...
```

Ein Kapitelzeichen ist eine eigene Zeile, `>>(M)`, die einen großen Buchstaben
in den rechten Rand setzt und einen riesigen blassen weiter unten auf die Seite. Es
kann eine Farbe aus dem Stilblatt haben, wie oben auf dieser Seite:
`>>(\{mato_dark_blue}M)`.

Geschweifte Klammern setzen Kapitälchen: `{Kapitälchen}` behält die Großbuchstaben und macht aus
den kleinen Kapitälchen. Ein Wort nur aus Großbuchstaben, wie
Abkürzungen es sind, wird ganz zu Kapitälchen: `{USB}`.

Ziffern im laufenden Text nehmen die Mediävalziffern der Schrift, die
in der Zeile stehen wie Kleinbuchstaben: 1984 oder 3,14159. Überschriften und Code
bleiben, wie sie sind, und zeigen die Standardziffern der Schrift.

## Stile

mato bringt Seitenstile mit: `mato styles` führt sie auf, und

```sh
mato --style modern hallo.md
```

setzt das Dokument in einem davon, hier linksbündig in einer serifenlosen Schrift mit
Abstand zwischen den Absätzen. Die anderen sind `classic`, `book`, `letter`
und, für Vorträge, `slides`.

Das Aussehen eines Dokuments kann auch daneben liegen, in einem Stilblatt namens
`style.css`. Es ist in CSS geschrieben, von dem mato einen kleinen Teil kennt:

```css
@import "classic";

:root { --lang: de; --accent: #127CA6; }

@page { size: A5; margin: 2cm; }

body { font: 11pt/14pt Alegreya; }
h2   { color: var(--accent); }
p    { text-indent: 1.5em; }
```

Es geht vom Stil `classic` aus und legt fest: die Sprache für die
Silbentrennung, eine benannte Farbe, das Papier mit seinen Rändern, die Schrift mit
Größe und Zeilenhöhe, die Farbe der zweiten Überschriften und den
Absatzeinzug. Dasselbe Stilblatt gilt auch für die Webseite, die `mato html` schreibt.

mato sucht auch in `~/.config/mato/style.css`, und `--style DATEI` nennt
ein anderes. Die Referenz der Stilblätter, `docs/de/style.md`, führt
alles auf, was es festlegen kann.

Auch für Folien gibt es einen Stil: `mato --style slides vortrag.md` beginnt
bei jeder Überschrift erster Ebene eine neue.

## Ein Tagebucheintrag

Alles zusammen, auf einer Seite eines Tagebuchs:

```markdown
# 29. November 2026
>>(\{mato_dark_green}s)

## Sonntag

<(Morgen)
%Lange geschlafen, dann ein Gang am Fluss entlang^(Dem hinter der
alten Mühle, nicht am Kanal.). >(Kalt, 2 °C) Der Nebel blieb bis
Mittag.

<(Abend)
Über {pdf}-Schriften gelesen und _warum_ Kapitälchen eigene
Glyphen brauchen.
```

Das Datum ist die Überschrift, das Kapitelzeichen zeigt den Anfangsbuchstaben des Wochentags,
und die Tageszeiten kommen in den linken Rand.

## Wenn etwas schiefgeht

Ein Fehler in der Auszeichnung hält mato nie auf. Ein Zeichen ohne sein Gegenstück vor
dem Ende des Absatzes bleibt einfacher Text, und mato sagt es auf
stderr, mit Datei, Zeile und Spalte:

```
entry.md:7:41: warning: footnote '^(' without closing ')', taken as text
```

`mato lint` gibt dieselben Warnungen aus, ohne etwas zu setzen, und
findet auch Links auf Anker, die es nicht gibt, und Farben außerhalb von
Kapitelzeichen. Es endet mit 1, wenn es etwas gefunden hat, und lässt sich deshalb gut in
Skripten und Editoren verwenden.

Drei Fehler sind häufig:

- Zwei Unterstriche in einem Absatz, wie in `_name und titel_`,
  machen den Text dazwischen kursiv. Setze solche Wörter in `Code`.
- Eine Fußnote mit einer unpaarigen Klammer darin endet zu früh oder
  nie.
- `>(m)` statt `>>(m)` macht eine Randnotiz statt eines
  Kapitelzeichens.

## Wie es weitergeht

Die Beispiele zeigen jede Möglichkeit für sich, die Referenz der Auszeichnung nennt
jedes Zeichen mit seinen genauen Regeln, und die Referenz der Stilblätter tut
dasselbe für die Seite.
