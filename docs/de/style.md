# Stilblätter

Das Aussehen eines Dokuments ist ein Stilblatt: ein kleiner, fester Teil von CSS. Eine
`style.css` gilt für das PDF und die Webseite.

```css
@import "modern";

:root { --lang: de; --accent: #127CA6; }

@page { size: A5; margin: 2cm 2cm 2.5cm; }

body { font: 11pt/15pt Alegreya; }
h2   { color: var(--accent); }
```

## Wo mato nach Stilen sucht

Du musst nicht jedes Mal einen Stil nennen: mato sucht an mehreren Stellen und nimmt den ersten, den es findet.

1. **Die Kommandozeile.** `mato --style modern doc.md` nimmt den eingebauten Stil `modern`; auch der Name einer Datei geht.
   Mit mehr als einem `--style` ergänzt jeder die davor und gewinnt, wo sie sich unterscheiden.
2. **Der Ordner des Dokuments.** Eine Datei `style.css` dort gilt für jedes Dokument im Ordner.
3. **Dein eigener Standard.** `~/.config/mato/style.css` gilt für alle Dokumente, die keinen eigenen Stil haben.

Gibt es an keiner dieser Stellen einen, nimmt mato seine Vorgaben: eine A4-Seite in Alegreya, 11 pt, mit der Silbentrennung und
den Anführungszeichen der Sprache, in der der Text geschrieben ist. Ein Stilblatt muss nur sagen, was anders sein soll.

Zwei weitere Optionen ändern das für einen einzelnen Lauf:

- `--no-style` übergeht beide `style.css`, es gelten also die Vorgaben.
- `--lang de`, `--lang en` oder `--lang fr` setzt die Sprache, was auch immer Stil und Dokument sagen.

## Eingebaute Stile

mato bringt fünf fertige Stile mit. Um einen zu verwenden, nenne ihn auf der Kommandozeile, etwa `mato --style book doc.md`.

| Name | Wie er aussieht |
|---|---|
| `classic` | eine ruhige Buchseite in Alegreya, Blocksatz, eingezogene Absätze |
| `book` | eine A5-Leseseite in Source Serif, großzügiger Zeilenabstand |
| `modern` | IBM Plex Sans, linksbündig, Abstand zwischen den Absätzen, roter Akzent |
| `letter` | ein A4-[Brief](syntax.md#letters) in Source Serif, linksbündig, eine Leerzeile zwischen den Absätzen |
| `slides` | farbige 16:9-Folien in Roboto Condensed, eine neue bei jedem `#`, siehe [unten](#slides) |

Ein eingebauter Stil ist auch ein guter Anfang für einen eigenen. Dafür gibt es zwei Wege, hier mit `modern`:

- **Darauf aufbauen.** Beginne deine `style.css` mit `@import "modern";` und schreibe darunter nur, was anders sein soll.
- **Ihn kopieren.** `mato styles show modern > style.css` speichert den ganzen Stil als Datei, die du dann bearbeiten kannst.

Ohne `> style.css` gibt `mato styles show modern` den Stil nur aus, damit du siehst, wie er gemacht ist.

## Selektoren und Eigenschaften

Das ist, was das PDF kennt. Jedes Blatt beginnt mit matos Vorgaben, und
die letzte Angabe gewinnt.

| Selektor | Eigenschaften |
|---|---|
| `:root` | `--lang: en`, `de`, `fr`, `es`, `it` oder `nl` (Silbentrennung und Anführungszeichen; ein [`lang` im Dokument](syntax.md#meta-data-block) geht vor); `--name: FARBE` benennt eine Farbe; `--citations: author-year`, `numbers`, `footnotes` oder `margin-notes` sagt, wie [Werke zitiert werden](syntax.md#citations-and-bibliography); `--numbering: chapters`, `sections` oder `none` [nummeriert die Überschriften](syntax.md#numbered-chapters-and-sections); `--math-font: "NAME"` ist die Schrift für [Formeln](syntax.md#formulas); `--image-dpi: 300` lässt [Fotos](syntax.md#images) nicht mehr Pixel je Zoll (36 bis 2400 oder `none`) |
| `@page` | `size` (`A3` `A4` `A5` `B4` `B5` `letter` `legal` `ledger`, mit `landscape`, oder zwei Längen), `margin` und seine vier Seiten, `background`; Randfelder, siehe [unten](#page-numbers-headers-and-footers) |
| `body` | `color`, `font`, `font-family`, `font-size`, `line-height`, `text-align`, `hyphens`, `quotes`, `columns`, `column-gap` |
| `p` | `text-indent`, `margin` (der Abstand zwischen Absätzen), `text-align`, `hyphens`, `orphans` und `widows` (die wenigsten Zeilen eines Absatzes am Ende einer Seite und am Anfang der nächsten, je 2; Spalten beachten sie nicht) |
| `h1` `h2` `h3` (auch für `####` und tiefer) | `font` und seine Teile (`font-family`, `font-size`, `font-weight`, `font-style`), `color`, `text-transform: uppercase`, `letter-spacing`, `margin-top`, `margin-bottom`, `border-bottom` (eine Linie oder `none`), `break-before: page` (eine neue Seite für jede), `column-span: all` oder `none` |
| `code` | `font-family`, `font-size`, `font-weight` |
| `a` | `color` |
| `img` | `width` und `max-height` von Diagrammen und von Bildern ohne eigene Größe |
| `pre` | `background` und `color` von Codeblöcken |
| `pre .keyword` `.string` `.comment` `.number` `.added` `.removed` | `color` dieser Teile des Codes, siehe [unten](#code-in-colors) |
| `pre .marked` | `background` der hervorgehobenen Codezeilen |
| `li::marker` | `color` der Listenpunkte |
| `.title-page` | `display: block` setzt `title` und `author` des Dokuments auf eine eigene Seite; `font-size`, `width`, `color`, `background` |
| `.section-page` | dasselbe für eine Seite, auf der nur eine Überschrift steht, wenn Überschriften neue Seiten beginnen |
| `.address` | der Kopf eines [Briefs](syntax.md#letters): `display: block` setzt ihn bei Dokumenten mit einem `to`; `top` und `left` des Anschriftfelds |
| `.note` | Randnotizen und Kapitelzeichen: `font` und seine Teile, `width`, `margin` (der linke Wert ist der Abstand zum Text) |
| `.index` | `columns` des Registers |

- `text-align` ist `justify` oder `left`. Bei linksbündigem Text achtet mato
  auf einen ruhigen rechten Rand.
- `hyphens` ist `auto` oder `none`.
- `quotes: "„" "“"` setzt deutsche Anführungszeichen in einen englischen Text, `quotes: "“" "”"`
  umgekehrt, `quotes: "«" "»"` französische.

## Längen, Farben, Schriften

**Längen** stehen in `pt`, `pc`, `in`, `cm`, `mm`, `px`, `em`, `%` oder `lh` (die
Zeilenhöhe), und `calc(1em - 1pt)` zählt zusammen und zieht ab. In einer Schriftgröße beziehen sich `em` und
`%` auf die Größe des Textes.

**Farben** sind `#127CA6`, `#17A`, `rgb(18 124 166)`, einer der Grundnamen
(`black`, `gray`, `red`, `navy` …) oder `var(--name)`. Eine in `:root` benannte Farbe
lässt sich auch im Dokument verwenden, in Kapitelzeichen und Randnotizen:
`>>(\{accent}m)`. Die Vorgaben benennen `mato_dark_red`, `mato_dark_blue`,
`mato_dark_green` und `mato_dark_yellow`, kurz `mdr`, `mdb`, `mdg` und `mdy`,
und `mato_dark_brown`.

**Hintergründe** von Seiten sind eine Farbe oder Farbbänder mit harten Kanten, geschrieben
als CSS-Verlauf, in dem jede Farbe da beginnt, wo die letzte endet:
`linear-gradient(to right, red 10pt, white 10pt)` ist ein roter Streifen an der linken
Seite, `linear-gradient(105deg, red 80%, navy 80%)` eine schräge Kante. mato lässt
Farben nicht ineinander übergehen.

**Schriften** sind die, die `mato fonts install` gemacht hat; `mato fonts` führt sie
unter den Namen auf, die ein Stilblatt verwendet.
Aus einer Liste, `font-family: "Iosevka Curly Slab", "IBM Plex Mono", monospace`,
nimmt mato die erste, die installiert ist. `serif`, `sans-serif` und
`monospace` stehen für Source Serif, IBM Plex Sans und IBM Plex Mono. Ein
`font-weight` ab 600 ist fett.

`mato fonts install` lädt die Schriften der eingebauten Stile, Alegreya, IBM
Plex Sans und Mono, Source Serif, Roboto Condensed und Grenze Gotisch, und STIX Two Math für Formeln, in festen
Versionen und mit SHA-256 geprüft. Was dein System schon hat, wird stattdessen genommen;
mit `--no-download` nur das. Iosevka, Inter und IBM Plex Serif
werden vom System genommen, wenn sie da sind, aber nicht geladen.

## Das Zeilenraster

mato setzt jede Zeile auf ein Raster, damit die Zeilen gegenüberliegender Seiten auf gleicher Höhe stehen.
Senkrechter Abstand zählt deshalb in ganzen Zeilen: `margin: 1lh 0 0` ist eine Leerzeile
zwischen Absätzen, andere Werte werden auf Zeilen gerundet. Eine große Überschrift
nimmt so viele Zeilen, wie sie braucht. Die Zeilenhöhe selbst wächst minimal, bis
die letzte Zeile einer vollen Seite genau auf dem unteren Rand sitzt.

## Seitenzahlen, Kopf- und Fußzeilen

Sagt man nichts dazu, steht die Seitenzahl mittig unter dem Text. Die
Randfelder von CSS setzen dort etwas anderes hin: `@top-left`, `@top-center`,
`@top-right`, `@bottom-left`, `@bottom-center` und `@bottom-right` innerhalb von
`@page`:

```css
@page {
  @top-left     { content: "Über Werkzeuge"; font-size: 8pt; color: gray; }
  @bottom-right { content: counter(page) " / " counter(pages); }
}
```

`content` ist Text in Anführungszeichen, `counter(page)`, `counter(pages)` oder `none`. Sobald
es ein Randfeld gibt, entfällt die übliche Seitenzahl;
`@page { @bottom-center { content: none; } }` lässt die Seiten also ohne
Zahlen. Eine Titelseite hat ohnehin keine.

`string(chapter)` ist die Hauptüberschrift (`#`), unter der die Seite steht, `string(section)` die darunter
(`##`), mit ihren Nummern, wenn sie welche haben. Beginnt auf der Seite eine, ist es die erste,
die dort beginnt. Mit `first-except` hat eine solche Seite keine, wie es am Kapitelanfang üblich ist:

```css
@page {
  @top-left      { content: string(chapter, first-except); }
  @top-right     { content: string(section, first-except); }
  @bottom-center { content: counter(page); }
}
```

## Spalten

Ein Stilblatt kann den ganzen Text in Spalten setzen und sagen, was über alle hinweggeht:

```css
body   { columns: 2; column-gap: 1.5em; }
h1     { column-span: all; }
.index { columns: 2; }
```

- `columns` bei `body` ist die Zahl der Spalten, bis zu sechs. Diese Zeile genügt: Der Abstand zwischen den Spalten und die
  beiden Zeilen darunter stehen hier mit den Werten, die sie ohnehin haben.
- `column-span: all` setzt die Hauptüberschriften über alle Spalten; mit `none` bleiben sie in ihrer Spalte.
- `.index` ist das [Register](syntax.md#index), das eigene Spalten hat.

Um nur einen Teil des Textes in Spalten zu setzen, verwende [`//columns`](syntax.md#columns) im Dokument.

## Code in Farbe

Code, dessen [Sprache angegeben ist](syntax.md#code-in-colors), ist auch ohne Stilblatt farbig. Auf dunklem Grund nimmt mato von selbst
hellere Farben. Um eigene zu wählen, nenne den Teil des Codes:

```css
pre .keyword { color: #7A3E9D; }
pre .string  { color: #448C27; }
pre .comment { color: #777777; }
pre .number  { color: #0F6A8F; }
pre .marked  { background: #E4F0FA; }
```

- `.added` und `.removed` sind die Zeilen eines `diff`.
- `.marked` ist der Grund hinter [hervorgehobenen Zeilen](syntax.md#lines-that-stand-out).
- `color: inherit` gibt einem Teil die Farbe des übrigen Codes.

Eine Zeile schaltet alle diese Farben ab, zum Beispiel für einen Schwarzweißdruck:

```css
:root { --code-colors: none; }
```

## Folien

`mato --style slides vortrag.md` macht Folien, 16 mal 9 Zentimeter, die jedes
PDF-Programm bildschirmfüllend zeigt:

````markdown
---
title: Seiten setzen
author: A. Autor
---

# Warum

- einfacher Text hinein
- eine Seite heraus

# Wie

```pikchr
box "Markdown" fit; arrow; box "PDF" fit
```
````

`title` und `author` werden zur Titelfolie, jedes `#` beginnt eine neue Folie mit
dem Titel an derselben Stelle, ein `#` ohne etwas darunter wird zur Abschnittsfolie, und `//pagebreak` beginnt eine ohne Titel. Diagramme
und Bilder sind so breit, wie die Folie es zulässt; `![…|200x120](…)` gibt stattdessen eine Größe
an. Was nicht passt, geht auf der nächsten Folie weiter.

Die Farben haben Namen. Ein eigenes Blatt neben dem Vortrag ändert sie alle:

```css
@import "slides";
:root { --accent: #00A676; --second: #F9C80E; --ink: #1B1B3A; }
```

Alles andere ist ebenfalls eine Zeile im Stilblatt, und deines kann dasselbe: Die
Kapitel eines Buches zum Beispiel beginnen mit
`h1 { break-before: page; }` auf neuen Seiten.

## Farben der Hinweise

[Hinweise](syntax.md#alerts) wie `> [!NOTE]` haben je eine Farbe, für ihren Titel und den Balken daneben. Ein Stilblatt nennt andere:

```css
:root {
  --alert-note: #0F6A8F;
  --alert-tip: #35701F;
  --alert-important: #7A3E9D;
  --alert-warning: #8F5A00;
  --alert-caution: #A32A2A;
}
```

Das sind matos eigene. Wo der Text hell auf dunkel steht, sind sie heller.

## Die Webseite

`mato html` nimmt dasselbe Blatt in die Seite auf, zusätzlich zu seinem eigenen, einfachen.
Was nur für das Web gedacht ist, kommt in `@media screen { … }`; dort ist jedes CSS
erlaubt, und das PDF beachtet es nicht. `@media print { … }` ist nur für das
PDF. Auch `@font-face`-Regeln sind für das Web.

Außerhalb von `@media screen` sagt mato, wenn es etwas nicht kennt:

```
mato: style.css:4: 'text-decoration' of h2 does nothing in the PDF (for the web alone: @media screen { … })
```

## Von preamble.mom

Bis Version 0.2 stand die Seiteneinrichtung in einer Datei `preamble.mom`. mato liest sie noch,
wenn es keine `style.css` gibt, und `mato styles convert preamble.mom >
style.css` macht daraus ein Stilblatt, das dieselben Seiten ergibt.
