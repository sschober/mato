# Auszeichnung: die Referenz

mato liest Markdown und dazu einige eigene Zeichen: Fußnoten, Randnotizen, Initialen,
Kapitelzeichen, Kapitälchen und `//`-Befehle. Diese Seite führt alles auf, was es gibt, und sagt,
was daraus im PDF wird (`mato doc.md`) und, wo es sich unterscheidet, auf der Webseite
(`mato html doc.md`). Wie das alles aussieht, ist Sache des [Stilblatts](style.md).

`mato lint DATEI…` prüft eine Datei, ohne sie zu setzen.

## Im Vergleich zu Markdown

Fast alles aus GitHubs Markdown funktioniert. Diese Zeichen bedeuten in mato etwas anderes oder nichts:

| Markdown | in mato |
|---|---|
| Code durch Einrückung | gibt es nicht: setze ihn zwischen Zeilen aus drei Backticks oder `~~~` |
| HTML | ist Text, bis auf `<br>` und `<!-- Kommentare -->` |
| Bilder | PNG, JPEG, WebP, GIF, SVG und PDF im PDF, keine Webadressen |

Dafür hat mato Fußnoten und Randnotizen, die dort stehen, wo man sie schreibt, Initialen,
Kapitälchen, Kapitelzeichen, Anker an Überschriften, Zitate, Pikchr-Diagramme und `//`-Befehle.

### CommonMark

[CommonMark](https://spec.commonmark.org/0.31.2/) ist die genaue Beschreibung von Markdown, mit 652 Beispielen. mato liest
476 davon wie beschrieben, 73 %. Die volle Punktzahl ist nicht das Ziel: Zwei von fünf der übrigen sind Beispiele für
HTML und für Code durch Einrückung, und beides lässt mato mit Absicht weg.

| Beispiele für | wie beschrieben gelesen |
|---|---|
| Absätze, Text und Zeilenumbrüche | 28 von 31 |
| Hervorhebungen | 129 von 132 |
| Code in der Zeile und in Blöcken | 47 von 51 |
| Überschriften mit `#` | 17 von 18 |
| unterstrichene Überschriften und Linien | 36 von 46 |
| Listen | 50 von 74 |
| Zitate | 16 von 25 |
| Links, Adressen und ihre Definitionen | 113 von 136 |
| Backslashes und Namen von Zeichen wie `&copy;` | 19 von 30 |
| Bilder | 3 von 22 |
| HTML, Code durch Einrückung, Tabulatoren | 17 von 87 |

Die Beispiele prüfen eher die Ecken jeder Regel als das Übliche. Was abseits von HTML und eingerücktem Code anders gelesen wird, ist vor allem dies:

- Eine Adresse mit Leerzeichen gilt als eine Adresse: `[text](my file.pdf)` ist ein Link.
- Ein Bild ist in mato eine Abbildung und seine Beschreibung die Unterschrift; in den Beispielen steht das bloße Bild. Zählte man
  die Abbildung als das Bild darin, kämen 22 Beispiele dazu, 497 insgesamt, und alle zu Bildern.
- Ein Zitat geht nur in Zeilen weiter, die mit `>` beginnen, und eine unterstrichene Überschrift ist eine Zeile lang.
- `\-`, `\~` und `\%` haben in mato eine Bedeutung.

Verglichen wird die Webseite, die `mato html` schreibt, wobei ihre Anführungszeichen und Striche als einfache zählen. Das
[Skript](https://github.com/sschober/mato/blob/main/docs/benchmarks/commonmark.py) zeigt, wie.

## Blöcke

Ein Dokument besteht aus Blöcken: Absätzen, Überschriften, Listen, Bildern und so weiter. Meist trennt eine Leerzeile einen vom nächsten.

### Absätze und Zeilenumbrüche

Eine Leerzeile beginnt einen neuen Absatz. Ein einzelner Zeilenumbruch im Absatz
hat keine Wirkung; der Text läuft weiter.
Eine Leerzeile direkt vor einer Überschrift beginnt keinen zusätzlichen Absatz.

### Überschriften

Eine Überschrift beginnt mit ein bis sechs `#` und einem Leerzeichen. Je mehr Zeichen, desto tiefer die Ebene:

```markdown
# Ebene eins
## Ebene zwei
### Ebene drei
#### Ebene vier
```

| Quelle | Ergebnis |
|---|---|
| `#` | Überschrift 1, im Standardstil mit einer Linie darunter |
| `##` | Überschrift 2 |
| `###` | Überschrift 3 |
| `####`, `#####`, `######` | Überschriften 4 bis 6: Im PDF sehen sie aus wie Überschrift 3 und stehen tiefer in den Lesezeichen |

Auch eine Zeile, die mit `===` oder `---` (drei oder mehr) unterstrichen ist, ist eine Überschrift 1 oder 2.

Folgt eine Überschrift direkt auf eine andere, steht kein zusätzlicher Abstand
dazwischen.

**Anker.** Jede Überschrift ist ein Ziel für interne Links. Ihr Anker ist ihr Text
wie auf GitHub: klein geschrieben, ein Bindestrich für jedes Leerzeichen, ohne Satzzeichen.
`[dort](#wie-es-weitergeht)` führt zu `## Wie es weitergeht`. Haben mehrere Überschriften
denselben Text, heißt die zweite `#notizen-1`, die dritte `#notizen-2`.

`# Titel/name/` gibt der Überschrift stattdessen den Anker `name`, der bleibt, wenn sich
der Text ändert. Der Name hat keine Leerzeichen. Nur ein `/name/` am Ende zählt
als Anker, also ist `### CI / CD` eine gewöhnliche Überschrift mit einem Schrägstrich.

**Lesezeichen.** Im PDF ist jede Überschrift
ein Lesezeichen, nach Ebenen verschachtelt, und das PDF öffnet sich
mit den Lesezeichen.

### Listen

Listen haben Punkte oder Nummern, können weitere Listen enthalten und Kästchen zum Abhaken haben:

```markdown
- erster Punkt
  geht auf einer eingerückten Zeile weiter
  - Unterpunkt (zwei Leerzeichen mehr)
- zweiter Punkt
```

```markdown
1. erster Schritt
2. zweiter Schritt
   - mit einer Einzelheit
3. dritter Schritt

- [x] erledigt
- [ ] zu tun
```

Ein Punkt beginnt mit `- `, `* ` oder `+ ` oder mit einer Zahl und `.` oder `)`. Eine Liste
zählt von ihrer ersten Zahl weiter. Ein Punkt, der um zwei oder mehr Leerzeichen oder einen Tabulator eingerückt ist, gehört
zu dem darüber. Die Zeilen unter einem Punkt setzen seinen Absatz fort, eingerückt oder
nicht, bis zu einer Leerzeile oder einem anderen Block. Leerzeilen zwischen den Punkten rücken sie
auseinander; es bleibt eine Liste.

Nach einer Leerzeile gehört alles zum Punkt, was bis zu dessen Text eingerückt ist:
Absätze, Zitate, Code zwischen Backticks, Listen.

```markdown
1. Packen

   Stiefel, eine Karte und etwas zu essen.

2. Aufsteigen
```

Eine Zeile im Absatz, die zufällig mit einer Zahl beginnt (`2008. Dann`),
bleibt Text: Eine nummerierte Liste beginnt nach einer Leerzeile oder mit `1.` und `2.`
untereinander.

### Zitate

Ein Zitat ist vom Text ringsum abgesetzt. Jede seiner Zeilen beginnt mit `>`:

```markdown
> Zitierter Text, auf beiden Seiten eingerückt.
>
> - er kann Listen enthalten, Überschriften und
> > weitere Zitate
```

#### Hinweise

Ein Zitat, dessen erste Zeile `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` oder `[!CAUTION]` ist, hebt sich vom Text ab,
wie auf GitHub:

```markdown
> [!WARNING]
> Den Ofen in den ersten zwanzig Minuten nicht öffnen.
```

Es bekommt einen Titel und einen Balken in eigener Farbe. In einem deutschen Dokument heißen die Titel Hinweis, Tipp, Wichtig, Warnung und
Vorsicht, in einem französischen Note, Astuce, Important, Avertissement und Attention. Der Name kann groß oder klein geschrieben sein, und der Text kann gleich dahinter beginnen, `> [!WARNING] Den Ofen nicht …`; GitHub zeigt
einen Hinweis nur, wenn der Name allein auf seiner Zeile steht. Mit einem anderen Namen oder ohne Text bleibt es ein Zitat. Fehlt das
`>`, sagt mato es. Das [Stilblatt](style.md#colors-of-alerts) kann die Farben ändern.

### Tabellen

Eine Tabelle schreibt man mit Strichen zwischen den Spalten und einer Zeile aus Bindestrichen unter dem Kopf:

```markdown
| Name   | Menge | Notiz  |
|:-------|------:|:------:|
| Äpfel  |    12 | frisch |
```

Die Zeile unter dem Kopf sagt, wie jede Spalte ausgerichtet ist: links, rechts oder mittig.
Die Striche an den Zeilenenden können wegfallen; `\|` ist ein Strich in einer Zelle. Eine
Tabelle ist so breit wie ihr Text. Ist er breiter als die Seite, verteilt sich der Text in den
breiten Spalten auf mehrere Zeilen. Geht eine Tabelle auf der nächsten Seite weiter, wiederholt sie ihren Kopf.

#### Zellen über mehrere Spalten oder Zeilen

Eine Zelle kann den Platz ihrer Nachbarn einnehmen. Zwei Striche ohne etwas dazwischen verbinden eine Zelle mit der davor, und `^^` verbindet sie mit der darüber:

```markdown
| Zug   |     ab |     an |
|:------|-------:|-------:|
| ICE 5 |   8:02 |  11:40 |
| ^^    |  10:02 |  13:40 |
| IC 7  | nicht sonntags  ||
```

Der ICE steht vor zwei Zeilen, und der Hinweis zum IC geht über zwei Spalten. Eine leere Zelle hat ein Leerzeichen zwischen den Strichen.
Der Kopf lässt sich nicht mit den Zeilen darunter verbinden. Ein langer Text in einer Zelle über mehrere Zeilen verteilt sich auf sie alle.

### Linien und Kommentare

`***`, `---` oder `___` auf einer eigenen Zeile ist eine kurze Linie. `<!-- … -->` ist ein Kommentar,
den nur die Quelle hat.

### Codeblöcke

Programmcode und anderer Text, der genau so bleiben soll, steht zwischen zwei Zeilen aus drei Backticks:

````markdown
```rust
fn main() {}
```
````

Der Block endet mit einer Zeile aus drei Backticks, oder aus so vielen, wie er begonnen hat; so kann ein Block zwischen
vieren einen zwischen dreien zeigen. Die Sprache hinter den ersten
Backticks ist freigestellt. Mit ihr ist der Code [farbig](#code-in-colors). Zeilen aus `~~~` tun dasselbe. Die Sprache `pikchr` (oder `pic`) zeichnet den Block als
Diagramm mit [Pikchr](https://pikchr.org/), einer Sprache im Geist von pic:
mittig wie ein Bild, in Pikchrs Maßstab und höchstens so breit wie die Zeile,
Beschriftungen in der Textschrift (mit `mono` in der Codeschrift), auf der Webseite als SVG. Was Pikchr nicht zeichnen kann, bleibt
Code, mit einer Warnung, die auf die Stelle zeigt. Der Text in anderen Blöcken bleibt,
wie er ist, samt Backticks, in der Codeschrift und um den
Absatzeinzug eingerückt.

Eine Zeile, die zu lang für die Seite ist, geht in der nächsten weiter, etwas mehr eingerückt
und mit einem kleinen grauen Pfeil, der beim Kopieren des Codes nicht mitkommt. Der Zeilenwechsel kommt
an einem Leerzeichen, wenn es eines gibt, sonst nach einem Zeichen wie `/` oder `,`.
Auf einer Webseite lässt sich der Block stattdessen verschieben.

#### Code in Farbe

Nennt ein Block seine Sprache, setzt mato deren Schlüsselwörter, Zeichenketten, Kommentare und Zahlen farbig, im PDF wie auf der Webseite.
Diese Sprachen kennt es, auch unter den üblichen Kurznamen wie `rs`, `py` oder `ts`:

Rust, Python, JavaScript, TypeScript, Java, C, C++, Go, Shell-Skripte, SQL, JSON, YAML, TOML, HTML, XML, CSS, BibTeX, `diff` und
Markdown mit matos eigenen Zeichen.

Code in jeder anderen Sprache bleibt einfarbig, ebenso ein Block ohne Sprache. mato erkennt nur Wörter und Zeichen und versteht
den Code nicht; Typen und Funktionsnamen haben deshalb keine Farbe. Das [Stilblatt](style.md#code-in-colors) kann die
Farben ändern oder abschalten.

#### Hervorgehobene Zeilen

Um auf einige Zeilen eines Blocks zu zeigen, gib ihre Nummern in geschweiften Klammern hinter der Sprache an. Sie bekommen einen farbigen Grund:

````markdown
```rust {2,4-5}
let mut n = 0;
for word in text.split(' ') {
    // a word such as "Rome", but not "I"
    if word.starts_with(char::is_uppercase) && word != "I" {
        n += 1;
    }
}
```
````

Das sieht dann so aus:

```rust {2,4-5}
let mut n = 0;
for word in text.split(' ') {
    // a word such as "Rome", but not "I"
    if word.starts_with(char::is_uppercase) && word != "I" {
        n += 1;
    }
}
```

Hier sind es Zeile 2 und die Zeilen 4 bis 5, gezählt von der ersten Zeile des Codes. Es geht auch ohne Sprache: ```` ``` {2} ````. Der
Code selbst bleibt, wie er ist, und lässt sich ohne Zusätze kopieren.

#### Nummerierte Zeilen

Um über eine Zeile mit ihrer Nummer zu sprechen, schreibe `numbers` in die Klammern, und vor jeder Zeile steht ihre Nummer. `numbers=40` zählt ab 40, für
einen Ausschnitt aus einer längeren Datei:

````markdown
```python {3,numbers=40}
def mean(values):
    """the average"""
    return sum(values) / len(values)
```
````

Das sieht dann so aus:

```python {3,numbers=40}
def mean(values):
    """the average"""
    return sum(values) / len(values)
```

Hervorgehobene Zeilen zählen weiterhin ab der ersten Zeile des Blocks. Auf einer Webseite werden die Nummern nicht mitkopiert, und im
PDF lassen Vorleseprogramme sie aus. Eine lange Zeile, die in der nächsten weitergeht, hat nur eine Nummer.

### Metadaten

Was man über ein Dokument wissen soll, etwa Titel und Autor, kann in einem Block ganz am Anfang stehen:

```markdown
---
title: Warum mato?
author: Sven Schober
lang: de
---
```

Der Block ist eine Zeile `---`, dann Zeilen `schlüssel: wert`, dann eine schließende
Zeile `---`. `title` und `author` werden zu den Eigenschaften des PDFs,
`title` auch zum Titel der Webseite. Manche Stile setzen beide auf eine Titelseite. In einem E-Book
(`mato epub`) nennt `cover: bild.jpg` das Bild für den Umschlag. Andere Schlüssel bleiben unbeachtet, aber was nach einem Tippfehler aussieht (`titel`), wird gemeldet.

`lang` ist die Sprache: `en`, `de`, `fr`, `es` (Spanisch), `it` (Italienisch) oder `nl` (Niederländisch); auch `de-AT` ist Deutsch. Sie entscheidet über Silbentrennung, Anführungszeichen und die Wörter, die mato ergänzt.
Sie geht dem `--lang` des Stilblatts vor, aber nicht dem `--lang` auf der Kommandozeile.
Steht sie nirgends, erkennt mato sie an den Wörtern: Ein Text mit *der*, *und* und *nicht* ist deutsch. Ein Text aus
nur wenigen Wörtern gilt als englisch, ebenso einer in einer Sprache, die mato nicht kennt.

`style` ist der [Seitenstil](style.md) des Dokuments: `style: letter` oder ein Stilblatt daneben, `style: meins.css`. Er ersetzt
das `style.css`, das mato sonst fände, aber nicht ein `--style` auf der Kommandozeile.

Ein französischer Text (`lang: fr`) bekommt auch französische Abstände, im PDF, auf Webseiten und in E-Books, ob man sie tippt oder nicht:
einen schmalen vor `;`, `!` und `?`, einen breiten vor `:` und innerhalb von « », und an keinem endet eine Zeile. Aus `"Oui!"` wird
« Oui ! », und ein Zitat im Zitat steht in “oui”. „M. Dupont“, „3 mai“ und „10 000“ bleiben auf einer Zeile. Code, Formeln, Adressen und
Uhrzeiten wie 10:30 bleiben unberührt.

### Briefe

Ein Dokument im Stil `letter` bekommt einen Briefkopf, wenn in den Metadaten ein `to` steht:

```markdown
---
title: Ihr Angebot vom 3. März
lang: de
style: letter
from: Erika Mustermann, Musterstraße 1, 12345 Musterstadt
to: Beispiel GmbH, Einkauf, Beispielweg 2, 54321 Beispielhausen
phone: 0123 456789
email: erika@example.org
info: Kundennummer 4711
date: 27. Dezember 2026
---

Sehr geehrte Damen und Herren,
```

Die Anschrift steht dort, wo der Umschlag sein Fenster hat (DIN 5008, Form B, auf A4), darüber klein der Absender.
Rechts stehen noch einmal der Absender, dann `phone`, `email`, `info` und `date`, darunter der `title` als Betreff. Marken am linken Rand zeigen, wo
das Blatt gefaltet und gelocht wird. Alles außer `to` kann fehlen. Kommas trennen die Zeilen; enthält eine Zeile selbst ein Komma, schreibst du
`;` dazwischen: `to: Müller, Schmidt & Co; Beispielweg 2; 54321 Beispielhausen`.

`mato new brief.md --style letter` legt ein solches Dokument an. Für andere Umschläge verschiebt das [Stilblatt](style.md#selectors-and-properties) die Anschrift:
`.address { top: 27mm; }` ist Form A.

### Bilder

Ein Bild schreibt man wie einen Link mit einem `!` davor. Der Text in den Klammern wird zur Bildunterschrift:

```markdown
![Unterschrift](bild.jpg)
![Unterschrift|200x120](zeichnung.svg)
![Unterschrift|50%](bild.jpg)
![Unterschrift](bild.jpg "Titel")
![Unterschrift][hafen]
[![Unterschrift](bild.jpg)](https://example.org)

[hafen]: bilder/hafen.jpg
```

Steht ein Bild in den Klammern eines Links wie in der letzten Zeile, führt ein Klick darauf zum Ziel des Links.

Das optionale `|BREITExHÖHE` gibt die Größe in Punkt an; mit nur einem davon, `|200x` oder `|x120`, behält das Bild seine
Proportionen. Eine Breite kann auch allein stehen, `|50%` der Zeile, oder eine Einheit haben: `|8cm`, `|80mm`, `|3in`, `|300px`. Ohne Angabe ist eine Zeichnung so groß wie im Browser und ein Foto so groß wie bei 144 dpi, beide höchstens so breit
wie die Zeile, wenn das [Stilblatt](style.md) nichts anderes sagt. Das Bild steht mittig, die Unterschrift darunter in kleiner grauer
Kursive. Passt es nicht mehr auf die Seite, wandert es an den Anfang der nächsten,
und der Text danach füllt die Seite. mato bettet PNG, JPEG und WebP ein (aufrecht,
wie die Kamera es vermerkt hat), GIF (das erste Bild), SVG und PDF (die erste Seite); andere Formate lassen den Platz leer, mit einer Warnung. Die Webseite
nimmt ein `<img>`, das zeigt, was der Browser kann, und beachtet Größen in Prozent oder mit Einheit.

Bilder auf derselben Zeile der Quelle stehen nebeneinander, jedes mit seiner Unterschrift:

```markdown
![Der Hafen](hafen.jpg) ![Der Turm](turm.jpg)
```

Sie sind gleich hoch und zusammen so breit wie die Zeile. Viele verteilen sich auf mehrere Reihen. Eigene
Größen bleiben, solange Platz ist. Auf eigenen Zeilen geschrieben stehen Bilder untereinander.

Auch wo ein Bild steht, lässt sich sagen, mit einem Wort hinter dem `|`, allein oder zusammen mit einer Größe:

```markdown
![Der Hafen|right 40%](hafen.jpg)
![Der Turm|page](turm.jpg)
```

- `left` und `right`: am Rand, und der Text läuft daneben weiter, wenn nötig über mehrere Absätze und Listen. Eine Überschrift,
  eine Tabelle oder anderes, was kein Text ist, beginnt darunter. Ohne Größe ist es höchstens 40 % der Zeile breit.
- `here`: wo es geschrieben ist. Passt es dort nicht, wandert der Text danach mit auf die nächste Seite, statt diese zu füllen.
- `top` und `bottom`: oben oder unten auf dieser Seite, wenn Platz ist, sonst auf der nächsten.
- `page`: auf einer eigenen Seite nach der, auf der es geschrieben ist.

`top`, `bottom` und `page` bewirken nichts in [Spalten](#commands), `left` und `right` nichts, wenn das Bild keinen Platz für Text lässt;
mato sagt es und nennt die Zeile. Webseiten und E-Books haben keine Seiten: Dort zählen nur `left` und `right`.
Auch Tabellen und Diagramme können sagen, [wo sie stehen](#numbered-figures-and-tables).

Ein Foto kommt mit allen Pixeln ins PDF, und nur einmal, so oft es auch gezeigt wird. `mato --image-dpi 300 doc.md`
lässt ihm nur so viele, wie 300 je Zoll brauchen, und das PDF wird viel kleiner: 300 reichen für den Druck, 150 für
den Bildschirm. Ein [Stilblatt](style.md) kann dasselbe sagen. Die Bilddatei selbst bleibt, wie sie ist.

Die Unterschrift ist auch das, was ein Vorleseprogramm anstelle des Bildes sagt. Ein Bild ohne sie wird übergangen, siehe
[Barrierefreiheit](accessibility.html).

Der Pfad kann anderswo unter einem Namen stehen, wie die Adresse eines Links. Ein Titel erscheint auf Webseiten, wenn der Zeiger über dem
Bild steht.

### Kapitelzeichen

Ein Kapitelzeichen ist ein großer Schmuckbuchstabe am Rand, der zeigt, wo etwas Neues beginnt:

```markdown
>>(\{mato_dark_green}s)
```

Es steht auf einer eigenen Zeile. Der Buchstabe steht im rechten
Rand und weiter unten auf der Seite noch einmal riesig und blass als Wasserzeichen. Das
optionale `\{farbe}` am Anfang färbt ihn. Die
Farbnamen kommen aus dem `:root` des Stilblatts. Ein Tagebuch kann Kapitelzeichen
für den Anfangsbuchstaben des Wochentags nehmen.

### Befehle

Manches ist kein Text, sondern eine Anweisung für den Satz, etwa eine neue Seite zu beginnen. Jede ist eine Zeile, die mit `//` beginnt:

```markdown
//pagebreak
//space 2
//keep 5
```

Das sind alle Befehle:

| Befehl | Was er tut |
|---|---|
| `//pagebreak` | beginnt eine neue Seite |
| `//space N` | N Zeilen zusätzlicher Abstand (sonst 1); ein negatives N schiebt den Text nach oben |
| `//keep N` | beginnt eine neue Seite, wenn auf diese keine N Zeilen mehr passen |
| `//columns N` | setzt das Folgende in N Spalten (sonst 2), siehe [Spalten](#columns) |
| `//toc` | ein Inhaltsverzeichnis, siehe [Inhalt und Seitenzahlen](#contents-and-page-numbers) |
| `//figures`, `//tables` | Verzeichnisse der nummerierten Abbildungen und Tabellen |
| `//index` | das Register der markierten Begriffe, siehe [Register](#index) |
| `//bibliography` | die Liste der zitierten Werke, siehe [Zitate und Literaturverzeichnis](#citations-and-bibliography) |
| `//include DATEI` | fügt eine andere Datei ein, siehe [Mehrere Dateien](#several-files) |

Jeder andere Befehl wird mit einer Warnung ausgelassen. Die Webseite lässt die ersten drei weg,
`mato fmt` behält sie. Die Namen aus Versionen vor 0.3 (`.NEWPAGE`,
`.SP`, `.ne` …) funktionieren weiterhin.

### Mehrere Dateien

Ein langer Text kann auf mehrere Dateien verteilt sein, zum Beispiel eine für jedes Kapitel. Die Hauptdatei sagt, wohin die anderen gehören:

```markdown
---
title: Über Schrift
bibliography: buecher.bib
---

//toc

//include kapitel/zeilen.md
//include kapitel/seiten.md

//bibliography
```

`mato buch.md` setzt das dann, als stünde alles in einer Datei: Überschriften, Abbildungen und Fußnoten sind
durchgezählt, und Links führen von einem Kapitel ins andere. Ebenso `mato html`, `mato epub` und `mato lint`, das die
Datei nennt, in der ein Fehler steht. Mit `-w` wird das Dokument neu gesetzt, wenn eine der Dateien gespeichert wird.

- Der Pfad gilt von der Datei aus, in der die Zeile steht, ebenso die Pfade von Bildern und Links in der eingefügten Datei. Sie
  sieht allein gesetzt genauso aus wie als Teil.
- Eine Datei besteht aus eigenen Absätzen, mit oder ohne Leerzeilen um den Befehl. In einer Liste, einem Zitat oder einer
  Zeile kann keine stehen.
- Eine eingefügte Datei kann andere einfügen. Eine, die sich selbst einfügen würde oder die es nicht gibt, wird mit einer Warnung ausgelassen.
- Metadaten an ihrem Anfang bleiben weg: Titel, Sprache und Literatur sind die der Hauptdatei,
  ebenso das Stilblatt.
- Die Namen von [Fußnoten](#inline-markup) und Links, die anderswo definiert sind, `[^1]: …` und `[name]: …`, gelten nur in ihrer eigenen Datei;
  jedes Kapitel kann also ein `[^1]` haben. Befehle aus `\newcommand` gelten auch in den folgenden Dateien.
- `mato fmt` lässt die Zeile stehen und formatiert eine Datei nach der anderen.

mato liest jede Textdatei, die dort genannt ist. Setzt du Texte von Leuten, die du nicht kennst, dann lass es dort laufen, wo es nur
deren Dateien sieht.

### Spalten

Ein Teil eines Textes oder der ganze kann in mehreren Spalten nebeneinander stehen, wie in einer Zeitung:

```markdown
//columns 2

Text in zwei Spalten …

//columns 1
```

`//columns N` setzt den Text danach in bis zu sechs Spalten, bis zur nächsten solchen Zeile
oder zum Ende. Sie enden auf gleicher Höhe, und der Text nach `//columns 1` geht darunter weiter.

- Eine Überschrift mit `#` geht über alle Spalten, der Text danach steht wieder in Spalten.
  Kleinere Überschriften stehen in ihrer Spalte.
- Tabellen, Bilder und Code werden so breit wie eine Spalte. Was die ganze
  Breite braucht, setze hinter ein `//columns 1`.
- Eine Fußnote steht unter ihrer eigenen Spalte, die des oberen Textes weiter oben und die des
  unteren weiter unten. Randnotizen kommen an den äußeren Rand, die der
  linken Spalte nach links, mit welchem Zeichen sie auch geschrieben sind.
- `//pagebreak` beendet die Seite, nicht die Spalte.

Unter etwa dreißig Buchstaben je Zeile bekommt Blocksatz Löcher, und mato sagt es. Kleinere Schrift oder
`text-align: left` hilft. Einen ganzen Text in Spalten setzt das
[Stilblatt](style.md#columns). Auch auf einer Webseite sind es Spalten, auf dem Telefon
eine einzige.

### Inhalt und Seitenzahlen

mato kann das Inhaltsverzeichnis machen und Seitenzahlen einsetzen; du musst sie nie zählen oder nachführen:

```markdown
## Inhalt

//toc

## Schrift

Mehr zum Zeilenumbruch auf [Seite #](#absätze).
```

An die Stelle von `//toc` tritt eine Übersicht der Überschriften, die danach kommen, mit ihren
Seitenzahlen; was davor steht, etwa der Titel und die Überschrift „Inhalt“
selbst, ist nicht dabei. Sie nennt drei Ebenen, mit `//toc 2` nur zwei.
Tiefere Ebenen sind eingerückt, und jeder Eintrag ist ein Link. Ein Dokument hat ein solches Verzeichnis.

`//figures` führt die [Abbildungen](#numbered-figures-and-tables) auf, die eine Nummer haben, `//tables` die Tabellen, beide mit
Unterschriften und Seiten. Sie können überall stehen, zum Beispiel unter dem Inhalt:

```markdown
# Abbildungen

//figures
```

Ein `#`, das für sich im Text eines internen Links steht, wird zur Nummer
der Seite, auf der die Überschrift steht:

| Quelle | Ergebnis | auf einer Webseite |
|---|---|---|
| `siehe [Seite #](#absätze)` | siehe Seite 12 | siehe „Absätze“ |
| `[Absätze (S. #)](#absätze)` | Absätze (S. 12) | Absätze |
| `S. [#](#absätze)` | S. 12 | S. „Absätze“ |

Eine Webseite hat keine Seitenzahlen. Der Text der Überschrift tritt an die Stelle der
Zahl und des Wortes davor (Seite, S., page, p.), oder beide fallen weg, wenn der Link
die Überschrift schon nennt. Das Wort gehört deshalb in den Link. `#3` und
`C#` bleiben stehen, und `\#` ist immer das Zeichen.

Die Zahlen sind die am Fuß der Seite: Sie zählen ab der ersten Seite
des PDFs, eine Titelseite eingeschlossen.

### Nummerierte Kapitel und Abschnitte

Mit `--numbering` im [Stilblatt](style.md) bekommen die Überschriften Nummern:

```css
:root { --numbering: chapters; }
h1    { break-before: page; }
```

| | `#` | `##` | `###` | Abbildungen und Tabellen |
|---|---|---|---|---|
| `chapters` | „Kapitel 1“ auf einer Zeile darüber | 1.1 | 1.1.1 | Abbildung 1.1, in jedem Kapitel wieder ab 1 |
| `sections` | 1 | 1.1 | 1.1.1 | Abbildung 1 |

„Kapitel 1“ steht da mit `--lang: de`, sonst „Chapter 1“, mit `--lang: fr` „Chapitre 1“. Die Nummern stehen auch im Inhaltsverzeichnis,
wo die Kapitel fett sind, und in den Lesezeichen des PDFs. Hat ein Dokument kein
`#`, gelten seine `##` als oberste Ebene.

```markdown
# Vorwort {-}

Siehe [Kapitel #](#schriften) und [Abschnitt #](#unterschneidung).
```

Ein `{-}` hinter einer Überschrift lässt sie ohne Nummer, und mit ihr die Überschriften
darunter. Eine Überschrift direkt über `//toc`, `//figures`, `//tables`, `//index` oder `//bibliography` hat nie
eine. In einem Link auf eine Überschrift ist `#` deren Nummer; nach dem Wort für eine Seite
(Seite, S., page, p.) bleibt es die Seite. Eine Überschrift ohne Nummer hat nur ihre Seite.

### Nummerierte Abbildungen und Tabellen

Bilder und Tabellen können Nummern haben, und der Text kann mit Namen auf sie verweisen. mato zählt und setzt überall die richtige Nummer ein:

```markdown
[Abbildung #](#seite) zeigt eine Seite, [Tabelle #](#preise), was sie kostet.

![Eine Seite/seite/](seite.svg)

| Papier | Preis |
|:--|--:|
| Bütten | 4,10 |

: Preis eines Bogens/preise/
```

Ein Bild mit einem `/name/` am Ende seiner Unterschrift, geschrieben wie bei einer Überschrift,
ist nummeriert: „Abbildung 1: Eine Seite“. Eines ohne Namen behält seine Unterschrift und bekommt
keine Nummer. Eine Größe steht hinter dem Namen: `![Eine Seite/seite/|200x120](seite.svg)`.

Eine Tabelle bekommt ihre Überschrift vom Absatz direkt darunter, wenn er mit
Doppelpunkt und Leerzeichen beginnt. Sie steht dann über der Tabelle und hat mit einem Namen eine
Nummer: „Tabelle 1: Preis eines Bogens“. Derselbe Absatz unter einem `pikchr`-Diagramm
ist dessen Unterschrift; Diagramme und Bilder zählen zusammen, Tabellen für
sich. In einem englischen Text heißen die Wörter „Figure“ und „Table“, in einem französischen „Figure“ und „Tableau“, in einem spanischen „Figura“ und „Tabla“.

Eine Tabelle oder ein Diagramm kann überall stehen, wo ein [Bild](#images) stehen kann, nur nicht neben dem Text, mit dem Wort am Ende der
Beschriftung, `: Preis eines Bogens/preise/|top`: `here`, `top`, `bottom` oder `page`. Ohne Beschriftung schreibt man `: |top`.
Eine Tabelle mit Fußnoten oder eine, die länger als eine Seite ist, bleibt mit einer Warnung dort, wo sie geschrieben ist.

Ein `#` in einem Link auf einen solchen Namen ist die Nummer, auf Papier und auf der Webseite:

| Quelle | Ergebnis |
|---|---|
| `siehe [Abbildung #](#seite)` | siehe Abbildung 1 |
| `[Tab. #](#preise)` | Tab. 1 |
| `auf [Seite #](#preise)` | auf Seite 3 (auf einer Webseite: auf Tabelle 1) |

Nach dem Wort für eine Seite (Seite, S., page, p.) ist es die Seitenzahl.
`mato lint` meldet Links auf einen Namen, den es nicht gibt, und doppelt vergebene Namen.

### Formeln

Eine Formel steht zwischen Dollarzeichen und wird wie in LaTeX geschrieben. mato setzt sie selbst, mit einer OpenType-Schrift für Mathematik:

```markdown
Einsteins $E = mc^2$ ist kurz. Die Lösungen einer quadratischen Gleichung sind länger:

$$x_{1,2} = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}$$/loesungen/

[Gleichung (#)](#loesungen) hat zwei davon, außer wenn $b^2 = 4ac$ ist.
```

Ein Dollarzeichen auf jeder Seite setzt die Formel in die Zeile, wo sie auch
nach `=` oder `+` in die nächste Zeile übergehen kann. Zwei setzen sie auf eine eigene Zeile, in die Mitte und mit
größeren Zeichen. Ein Geldbetrag ist keine Formel: Nach dem ersten `$` kommt kein Leerzeichen, vor dem
letzten auch nicht und dahinter keine Ziffer. Wo das nicht reicht, schreibe `\$`.

Ein `/name/` direkt hinter dem schließenden `$$` gibt der Formel eine Nummer am rechten Rand, und ein `#` in einem
Link darauf wird zu dieser Nummer, wie bei [Abbildungen und Tabellen](#numbered-figures-and-tables).

mato kennt die Mathematik von LaTeX selbst und seinem Paket amsmath und fast alle Zeichen aus amssymb:

| Quelle | Was es ist |
|---|---|
| `x_i^2`, `f'(x)` | Index, Exponent, Strich |
| `\frac{a}{b}`, `\dfrac`, `\tfrac`, `\cfrac`, `\binom{n}{k}`, `{n \choose k}` | Brüche, Binomialkoeffizienten |
| `\sqrt{x}`, `\sqrt[3]{x}` | Wurzeln |
| `\sum`, `\prod`, `\int`, `\oint`, `\bigcup`, `\limits`, `\substack{…}` | große Zeichen mit ihren Grenzen |
| `\alpha`, `\Omega`, `\varepsilon` | griechische Buchstaben |
| `\le`, `\ne`, `\in`, `\subset`, `\to`, `\infty`, `\partial` | Zeichen; `\not` streicht eines durch |
| `\sin`, `\log`, `\lim`, `\operatorname{rank}` | Funktionen, aufrecht |
| `\left( … \right)`, `\big(`, `\langle` | Klammern, die mitwachsen |
| `\begin{pmatrix} … \end{pmatrix}` | Matrizen: `matrix`, `bmatrix`, `vmatrix`, `smallmatrix` … |
| `\begin{array}{l\|r}`, `\hline`, `\cline{2-3}` | Tabellen mit Linien; `[5pt]` direkt nach dem Ende einer Zeile gibt Abstand darunter |
| `\begin{cases}`, `rcases`, `dcases` | Fallunterscheidungen |
| `\begin{align}`, `aligned`, `alignedat`, `gather`, `multline` | mehrere Zeilen, an `&` ausgerichtet oder nicht; `\intertext{und}` setzt Worte dazwischen |
| `\hat x`, `\vec v`, `\overline{AB}`, `\underbrace{…}_{…}` | Akzente, Linien und Klammern |
| `\xrightarrow[below]{above}`, `\overset{a}{=}` | Pfeile, so lang wie ihre Worte, etwas über einem Zeichen |
| `\ce{H2SO4}`, `\qty{9.81}{m/s^2}` | [Chemie und Größen mit Einheit](#chemistry-and-quantities) |
| `\boxed{…}`, `\cancel{…}`, `\color{red}`, `\textcolor{#0F6A8F}{…}` | ein Rahmen, durchgestrichen, Farben |
| `\mathbb{R}`, `\mathcal{L}`, `\mathbf{v}`, `\mathrm{d}` | andere Alphabete |
| `\text{falls $x > 0$}`, `\textbf{…}` | Worte in der Textschrift, und Formeln darin |
| `\,`, `\quad`, `\hspace{2em}`, `\phantom{…}`, `\displaystyle` | Abstände und Größen |

In Matrizen, Fallunterscheidungen und Ähnlichem trennt `&` die Zellen, und zwei Backslashes beenden eine Zeile:

```markdown
$$\begin{pmatrix} a & b \\ c & d \end{pmatrix}$$
```

Eigene Befehle gelten von da, wo sie stehen, bis zum Ende des Dokuments. Eine Formel, die nur
welche definiert, hinterlässt nichts auf der Seite:

```markdown
$$\newcommand{\R}{\mathbb{R}}
\newcommand{\norm}[2][2]{\lVert #2 \rVert_{#1}}
\DeclareMathOperator{\rank}{rank}$$

Für $x \in \R$ ist die Norm $\norm{x}$ oder $\norm[1]{x}$.
```

`\def` und `\renewcommand` tun dasselbe.

In `align` und Verwandten gibt `\label{name}` einer Zeile eine Nummer, die Links nennen können, und `\tag{A}` eine Nummer nach Wahl.
Zeilen ohne beides haben keine:

```markdown
$$\begin{align}
(a + b)^2 &= (a + b)(a + b) \\
          &= a^2 + 2ab + b^2 \label{quadrat}
\end{align}$$

Nach [(#)](#quadrat) …
```

Eine Formel, die breiter ist als der Text, geht im PDF in der nächsten Zeile weiter, vor einem Vergleichszeichen oder einem Plus. Gibt es keine solche
Stelle, wird sie kleiner, und mato sagt es, wenn es viel ist. Mit `multline`, `split` und `aligned` bestimmst du selbst, wo eine neue Zeile beginnt.

Andere Pakete gehören nicht dazu, etwa das für kommutative Diagramme (`tikzcd`). Einen Befehl, den mato
nicht kennt, setzt es, wie er geschrieben ist, und nennt ihn. In einer Markdown-Tabelle schreibe `\mid` oder `\vert` für ein `|`.

Die Schrift ist STIX Two Math; `mato fonts install` installiert sie mit den anderen. Ein Stilblatt kann mit `--math-font` eine andere
nennen, die auf dem Rechner installiert ist, etwa Libertinus Math oder Latin Modern Math. Ohne eine Schrift für Mathematik
bleibt die Formel, wie sie getippt ist, und mato sagt es.

Auf Webseiten und in E-Books sind Formeln MathML, das die Browser selbst setzen. Im PDF ist das LaTeX
ihre Beschreibung für Vorleseprogramme, und man bekommt es, wenn man eine Formel kopiert.

### Chemie und Größen mit Einheit

In einer Formel setzt `\ce{…}` Chemie, wie es das LaTeX-Paket mhchem und GitHub tun. Die Zahlen kommen von selbst an ihren Platz:

```markdown
$$\ce{2 H2 + O2 -> 2 H2O}$$

$$\ce{N2 + 3 H2 <=>[{Eisen}][{450 °C, 300 bar}] 2 NH3}$$

Sulfat ist $\ce{SO4^2-}$ und Kohlenstoff-14 ist $\ce{^{14}_{6}C}$.
```

| Quelle | Was es ist |
|---|---|
| `\ce{H2SO4}`, `\ce{[Fe(CN)6]^4-}`, `\ce{Na+}` | Anzahlen und Ladungen |
| `\ce{2 H2O}`, `\ce{1/2 O2}`, `\ce{n CO2}` | Mengen, vor einem Leerzeichen |
| `->`, `<-`, `<->`, `<=>`; `->[oben][unten]` | Pfeile, so lang wie das, was daran steht: Chemie, oder Worte in `{…}` |
| `\ce{CH3-CH=CH2}`, `\ce{C#N-}` | Bindungen |
| `\ce{CuSO4 * 5 H2O}`, `\ce{NaCl(aq)}` | Kristallwasser, Zustände |
| `\ce{BaSO4 v}`, `\ce{H2 ^}` | fällt aus, entweicht als Gas |
| `\ce{^{227}_{90}Th}`, `\ce{C_nH_{2n+2}}` | Isotope, Anzahlen mit Buchstaben |

Eine Größe ist eine Zahl mit ihrer Einheit, aufrecht gesetzt und mit einem schmalen Abstand dazwischen. mato kennt beide Schreibweisen:
`\pu{9.81 m/s2}` wie in mhchem und `\qty{9.81}{m/s^2}` oder `\qty{9.81}{\metre\per\second\squared}` wie in siunitx, dazu
`\unit{…}`, `\num{1.5e3}`, `\ang{45}` und die älteren `\SI` und `\si`. Die Optionen von siunitx fallen weg.

Im Fließtext ist nichts nötig: Im PDF bleiben „5 kg“, „230 V“, „75 %“ oder „189 €“ in einer Zeile, mit einem schmalen Abstand vor der Einheit.
„14 Uhr“ und „20 Meter“ sind Wörter und behalten den gewöhnlichen.

### Register

Ein Register führt Begriffe mit den Seiten auf, auf denen sie stehen. Du markierst die Begriffe im Text, und mato macht die Liste:

```markdown
Keine #(Zeile) fällt durch breite #(Abstände = Wortabstand) auf. Wo es sein muss,
wird ein Wort geteilt: Die #(Trennung = Zeile > Trennung) folgt der Sprache.
Kapitälchen#(= Schrift > Kapitälchen) halten das Bild ruhig.

## Register

//index
```

An die Stelle von `//index` tritt die Liste der markierten Begriffe in der Reihenfolge eines
Wörterbuchs, jeder mit seinen Seiten:

| Quelle | im Text | im Register |
|---|---|---|
| `#(Zeile)` | Zeile | Zeile, 3 |
| `#(Abstände = Wortabstand)` | Abstände | Wortabstand, 3 |
| `#(Trennung = Zeile > Trennung)` | Trennung | Trennung, 3, eingerückt unter „Zeile“ |
| `Kapitälchen#(= Schrift > Kapitälchen)` | Kapitälchen | Kapitälchen, 3, eingerückt unter „Schrift“ |

Vor und nach dem `=` und dem `>` steht ein Leerzeichen, oder davor die Klammer. Ein
Begriff kann Hervorhebungen haben. Eine Marke, die ein Wort zeigt, beginnt nicht mitten in einem anderen:
`C#(x)` ist Text.

Eine Seite steht einmal da, drei oder mehr hintereinander als 5–7. Jede Zahl ist ein Link.
Eine Leerzeile trennt die Buchstaben. Groß und klein macht keinen Unterschied: Ein Begriff am
Satzanfang ist derselbe wie anderswo, und das Register schreibt ihn klein,
wenn er irgendwo klein steht. Das Register hat zwei Spalten oder so viele, wie das
[Stilblatt](style.md#columns) sagt. Es hat keine eigene Überschrift, und ein Dokument hat eines;
ohne es sind die Marken nur ihr Text, und `mato lint` sagt es.

Eine Webseite hat keine Seitenzahlen: Dort nennt das Register die Abschnitte, in denen der Begriff steht.

### Zitate und Literaturverzeichnis

mato kann Bücher und Artikel aus einer Datei zitieren, die sie beschreibt, und die zitierten am Ende auflisten:

```markdown
---
bibliography: buecher.bib
---

Den Zeilenumbruch bestimmt der ganze Absatz [@knuth1981, S. 1119], wie
@bringhurst2012 empfiehlt [siehe auch @tschichold, Kap. 2; @ruder].

# Literatur

//bibliography
```

Die Werke stehen in einer `.bib`-Datei, wie Zotero, JabRef und Bibliothekskataloge sie
ausgeben. Die Metadaten nennen sie, oder mehrere mit Kommas dazwischen, vom
Dokument aus gesehen. Fehlt das, nimmt mato `references.bib` oder `quellen.bib` neben dem
Dokument. Ein Eintrag sieht so aus, und das Wort nach der Klammer ist sein Schlüssel:

```
@book{ruder,
  author    = {Ruder, Emil},
  title     = {Typographie},
  publisher = {Niggli},
  address   = {Teufen},
  year      = 1967
}
```

| Quelle | Ergebnis | mit Nummern |
|---|---|---|
| `[@knuth1981]` | (Knuth und Plass 1981) | [1] |
| `[@knuth1981, 1119-1121]` | (Knuth und Plass 1981, S. 1119–1121) | [1, S. 1119–1121] |
| `[siehe @knuth1981; @ruder]` | (siehe Knuth und Plass 1981; Ruder 1967) | [siehe 1; 2] |
| `[-@knuth1981]` | (1981) | [1] |
| `@knuth1981` | Knuth und Plass (1981) | Knuth und Plass [1] |
| `@knuth1981 [Kap. 2]` | Knuth und Plass (1981, Kap. 2) | Knuth und Plass [1, Kap. 2] |

Bloße Zahlen nach dem Komma sind Seiten; alles andere wird gesetzt, wie es ist. Ab drei
Autoren steht der erste für alle: „Knuth u. a.“. Werke derselben Leute
aus demselben Jahr werden zu 1984a und 1984b.

An die Stelle von `//bibliography` tritt die Liste der zitierten Werke, auf die jedes
Zitat verlinkt. Sie hat keine eigene Überschrift. `//bibliography all` führt
alles aus der Datei auf. Die Liste folgt dem Alphabet, oder der Reihenfolge im Text,
wenn das [Stilblatt](style.md) `--citations: numbers` sagt. Mit `--lang de` spricht sie
Deutsch („S.“, „Hrsg.“, „u. a.“), mit `--lang fr` Französisch („et“, „éd.“, „consulté le“), ebenso Spanisch, Italienisch und Niederländisch, sonst Englisch.

#### Quellen in Notizen

Mit `--citations: footnotes` im Stilblatt stehen die Werke am Fuß der
Seite, mit `--citations: margin-notes` im rechten Rand, der dann
etwa 4 cm breit sein sollte. Der Text wird geschrieben wie zuvor:

| Quelle | Im Text | In der Notiz |
|---|---|---|
| `als Ganzes [@knuth1981, 1119].` | als Ganzes.¹ | Knuth und Plass 1981, S. 1119. |
| `@ruder empfiehlt` | Ruder¹ empfiehlt | Ruder 1967. |

Die Nummer steht hinter dem Satzzeichen; eine Randnotiz hat keine. Hat das Dokument
ein `//bibliography`, sind die Notizen kurz und verlinken darauf. Hat es keines, nennt die erste Notiz
ein Werk vollständig, wie die Liste es täte, und die späteren kurz. Wo keine Notiz
stehen kann, in Überschriften, Unterschriften und anderen Notizen, bei Randnotizen auch in Tabellen, steht das
Werk mit Autor und Jahr im Text.

Ein Dokument ohne `.bib`-Datei hat keine Zitate: `@name` ist dort Text. Ebenso ein
Schlüssel, der nicht in der Datei steht, mit einer Warnung; `\@name` ist immer Text.

Für die Liste gibt es ein Format, nahe an dem, was Bücher verwenden. Die Stile von Zeitschriften
(APA, Chicago …) kennt mato nicht, ebenso wenig `crossref` und Formeln in Titeln.

## Auszeichnung in der Zeile

Das sind die Zeichen innerhalb einer Textzeile: was du schreibst, was daraus wird und worauf zu achten ist.

| Quelle | Ergebnis | Anmerkungen |
|---|---|---|
| `_kursiv_` oder `*kursiv*` | *kursiv* | im Wort zählt nur der Stern: `un*frei*willig`, aber `snake_case` |
| `**fett**` oder `__fett__` | **fett** | `***beides***` oder `_**beides**_` ist fett und kursiv |
| `~~gestrichen~~` | durchgestrichen | |
| `{Kapitälchen}` | Kapitälchen | Großbuchstaben bleiben, Kleinbuchstaben werden Kapitälchen; ein Wort aus zwei oder mehr Großbuchstaben ohne kleine (`{USB}`, `{USB-C}`) wird ganz zu Kapitälchen. Braucht eine Schrift mit `.sc`-Glyphen |
| `` `code` `` | Codeschrift | der Inhalt wird nicht ausgewertet; zwei Backslashes werden einer; zwischen doppelten Backticks kann ein Backtick stehen |
| `"zitiert"`, `'zitiert'` | typografische Anführungszeichen | die der Sprache; ein Zitat in einem anderen bekommt die jeweils andere Art: `"a "b" c"` wird zu „a ‚b‘ c“. Das `'` in `geht's` und `'rum` bleibt ein Apostroph |
| `$x^2$`, `$$x^2$$` | Formel | wie in LaTeX, siehe [Formeln](#formulas) |
| `--` / `---` | Halbgeviertstrich – / Geviertstrich — | |
| `wort^(Text der Fußnote)` | Fußnote | direkt hinter das Wort schreiben, ohne Leerzeichen |
| `wort[^1]` und `[^1]: Text` | Fußnote | der Text steht irgendwo auf eigener Zeile; der Name erscheint nicht, die Fußnoten sind der Reihe nach nummeriert |
| `<(Randnotiz)` | Notiz im linken Rand | neben der ersten Zeile ihres Absatzes; kann auf eigener Zeile darüber stehen. `\<(` ist der Text |
| `>(Randnotiz)` | Notiz im rechten Rand | ein Leerzeichen nach der schließenden `)` fällt weg; ein `\{farbe}` am Anfang färbt sie |
| `%Initiale` | Initiale, zwei Zeilen tief | nur am Zeilenanfang; mit `%%I` drei Zeilen tief |
| `[text](https://…)` | Link | die Adresse kann paarige Klammern enthalten; im PDF anklickbar, in der Linkfarbe |
| `[text][name]`, `[name]` | Link | mit einer Zeile `[name]: https://…` irgendwo |
| `<https://…>`, `https://…`, `<ich@example.com>` | Link | lange Adressen gehen nach `/` und `.` in der nächsten Zeile weiter |
| zwei Leerzeichen oder `\` am Zeilenende, `<br>` | Zeilenumbruch | |
| `\*` | das Zeichen selbst | für jedes Zeichen; nicht vor `(`, `%`, `~` und `-`: `\%` ist eine Trennstelle, `\~` ein geschütztes Leerzeichen, an dem keine Zeile endet, `\-` ein Minus |
| `&copy;`, `&#8364;` | ©, € | alle Namen, die HTML hat |
| `[text](#name)` | interner Link | zur Überschrift mit diesem Anker, siehe [Überschriften](#headings) |
| `[Seite #](#name)` | Seite 12 | die Seite dieser Überschrift, siehe [Inhalt und Seitenzahlen](#contents-and-page-numbers) |

Fußnoten, Randnotizen und Kapitelzeichen können andere Auszeichnung enthalten
und paarige Klammern: `^(siehe (S. 3) dort)`.

**Mediävalziffern.** Ziffern im laufenden Text nehmen von selbst die Mediävalziffern
der Schrift. Überschriften und Code bleiben, wie sie sind, und zeigen
die Standardziffern der Schrift.

### Zeichen, die der Schrift fehlen

Ein Emoji, ein Pfeil oder ein griechisches Wort, das der Schrift des Stils fehlt, kommt aus einer anderen
Schrift, die auf dem Rechner installiert ist: `🍅`, `⇒`, `λόγος`, `日本`. mato sucht zuerst in
derselben Schriftfamilie, dann nach einer, die zum Text passt, und nimmt immer dieselbe.
Emojis sind farbig, wo der Rechner eine Farbschrift dafür hat (Noto Color Emoji,
Apple Color Emoji); Flaggen, Hauttöne und Familien sind ein Bild. In chinesischem und
japanischem Text kann nach jedem Zeichen eine neue Zeile beginnen.

Ein Zeichen, das keine Schrift hat, fällt weg, und mato sagt es. Ebenso Arabisch, Hebräisch,
Thai und die Schriften Indiens, deren Buchstaben sich verbinden, stapeln oder von rechts nach links laufen;
das kann mato nicht. Eine Webseite überlässt all das dem Browser.

## Fehler

Ein Fehler in der Auszeichnung hält mato nie auf. Ein öffnendes Zeichen ohne schließendes
vor dem Ende des Absatzes bleibt Text: `_`, `*`, `"`, `{`,
`^(`, `>(`, `[`, `![`, `` ` `` und `\{`. mato gibt dann eine
Warnung auf stderr aus, und `mato lint` meldet dasselbe:

```
entry.md:12:7: warning: unclosed italic '_', taken as text
```

`mato lint` prüft auch das fertige Dokument:

- Links auf einen `#anker`, den keine Überschrift hat
- ein `\{farbe}` außerhalb eines Kapitelzeichens oder einer Randnotiz (es wirkt nur an deren Anfang)
- ein `[^name]` ohne seinen Text
- `//`-Befehle, die mato nicht kennt, mit dem, der wahrscheinlich gemeint ist
- Bilder, die es nicht gibt
- Zitate von Werken, die nicht in der `.bib`-Datei stehen, und unlesbare Einträge darin
- eine Initiale mit `%`, auf die kein Buchstabe folgt

Es endet mit 1, wenn es etwas gefunden hat, und mit 2, wenn eine Datei nicht lesbar war.

Um ein Auszeichnungszeichen als Text zu schreiben, setze einen Backslash davor oder schreibe es in
`code`. Ein Unterstrich im Wort (`snake_case`) ist ohnehin Text.
