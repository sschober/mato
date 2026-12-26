# Typografie

Wie derselbe Text aussieht, wenn mato, LaTeX, [Typst](https://typst.app) und groff ihn setzen. Es ist der Anfang der *Zeitmaschine* von H. G. Wells
im englischen Original, auf einer A5-Seite mit 108 mm breiten Zeilen, in Alegreya, 11 Punkt auf 14, mit englischer Silbentrennung. Wie lange jedes
Programm braucht, steht auf der Seite [Messungen](benchmarks.html).

Diesen Vergleich hat matos eigener Autor gemacht. Die Skripte und der Text liegen in
[docs/benchmarks](https://github.com/sschober/mato/tree/main/docs/benchmarks), du kannst ihn also nachprüfen.

## Aus der Nähe

Ein Absatz, von jedem gesetzt. Abstände, die deutlich vom Wortabstand
der Schrift abweichen, sind farbig; die dünne rote Linie ist der Rand des Textes. Darunter, größer: ein Wort, das mit
Th beginnt, und die Enden zweier Zeilen.

[[closeups]]

Der Absatz ist typisch: Seine [Fehlerpunkte](#the-badness-score) sind etwa die des ganzen Textes.

## Woher die Unterschiede kommen

- **Zeilenumbruch.** groff füllt eine Zeile nach der anderen und geht nie zurück. Passt das nächste Wort nicht, wird die Zeile
  gedehnt, so breit die Lücken auch werden. mato, LaTeX und Typst betrachten den ganzen Absatz: Sie nehmen am Anfang eine etwas
  schlechtere Zeile in Kauf, wenn das später eine schlechte erspart.
- **Gedehnte Buchstaben.** mato, und LaTeX mit dem Paket microtype, machen Buchstaben minimal breiter oder schmaler, zu wenig, um
  aufzufallen. Die Abstände müssen sich dann weniger ändern. Typst ändert in der Voreinstellung nur die Abstände.
- **Ein gerader Rand.** Ein Trennstrich oder ein Komma am Zeilenende ist so leicht, dass der Rand dort eine Delle zu haben scheint. mato,
  microtype und Typst lassen es ein wenig hinausragen.
- **Verbundene Buchstaben.** T und h sind in Alegreya ein Zeichen. mato, LuaLaTeX und Typst verwenden es; groff kennt nur die
  Ligaturen, die mit f beginnen.

## Die ganze Seite

[[pages]]

Seite 2 von jedem. Ein Klick öffnet das PDF mit allen vier Kapiteln. Auf den ersten Blick sind sie gleich.

## In Zahlen

Gemessen an den PDFs, für alle auf dieselbe Weise: wie breit die Abstände in jeder Blocksatzzeile sind, verglichen
mit dem Abstand, den die Schrift selbst hat.

[[quality]]

mato und LuaLaTeX mit microtype liegen gleichauf: Ihre Zeilen sind gleich gleichmäßig. LuaLaTeX hat etwas weniger weite
Zeilen, mato etwas weniger Trennungen und weniger Absätze, die mit einem Wortrest enden. Dieser Vergleich
hat mato dorthin geholfen. Bis Version 0.17 hatte es mehr weite Zeilen und doppelt so viele Trennungen; seitdem
lässt es Abstände so weit schrumpfen wie TeX und dehnt die Buchstaben vor den Abständen. LuaLaTeX ohne microtype lässt einige Zeilen aus dem
Rand ragen und meldet sie, damit man sich darum kümmert. Die Zeilen von groff haben die größten Lücken.

Typst trennt wenige Wörter, dafür hat jede sechste seiner Zeilen weite Abstände, weniger als halb so viele wie bei groff. Das sind seine Voreinstellungen;
[Pandoc](https://pandoc.org) bekommt von ihm dieselben Seiten.

## Die Fehlerpunkte

Sie sind für diese Seite ausgedacht und fassen die Tabellenzeilen darüber in einer Zahl zusammen. Jede Blocksatzzeile
bekommt so viele Punkte, wie TeX selbst ihr gäbe: 0, wenn ihre Abstände die der Schrift sind, 100, wenn sie um die
Hälfte gewachsen oder um ein Drittel geschrumpft sind, achtmal so viel beim Doppelten davon. Ein Trennstrich am Zeilenende zählt 50, wie
bei LaTeX. Drei Trennungen untereinander, ein Absatz, der mit einem Wortrest endet, eine Zeile, die hinausragt, und ein Wort allein in einer Zeile, die es nicht füllt, zählen je
100. Die Summe wird durch die Zahl der Zeilen geteilt. mato und LuaLaTeX mit microtype sind so gut wie gleichauf; ihre Abstände
sind gleich gut, und mato liegt nur wegen der wenigeren Wortreste vorn, die LaTeX nicht als Fehler zählt.
groffs Zahl ist hoch, weil weite Lücken so schwer wiegen. Mit anderen Gewichten für Trennungen und Fehler, von null bis zum Mehrfachen,
bleibt die Reihenfolge gleich.

## Schwere Fälle

Eine breite Zeile verzeiht viel, weil sich ein Dutzend Abstände den Rest teilen. Bei drei oder vier Wörtern je Zeile gibt es
keinen guten Ausweg, und jedes Programm gibt etwas anderes auf. Jeder Fall ist von mato gesetzt, von LuaLaTeX mit microtype,
von Typst und von groff. Die Farben sind die von oben. LaTeX kann man mit `\sloppy` sagen, dass es eine Zeile lieber dehnen als hinausragen lassen soll;
was dabei herauskommt, steht im Text.

### Eine schmale Spalte

Noch einmal die vier Kapitel, in 46 mm breiten Zeilen. Der Absatz ist der von oben.

[[narrow]]

LaTeX hält in der Voreinstellung die Abstände gleichmäßig. Dafür ragen Zeilen hinaus, um die man sich selbst kümmern muss.
Mit `\sloppy` haben 28 % seiner Zeilen
Abstände über 200 %. Die anderen füllen jede Zeile. mato hat davon die kleinsten Lücken und trennt dafür die meisten Wörter.

### Eine sehr schmale Spalte

Dasselbe in 28 mm, weniger als eine Zeitungsspalte.

[[narrowest]]

Hier gewinnt niemand. In der Hälfte von matos Zeilen und in noch mehr Zeilen der anderen, auch von LaTeX mit `\sloppy`, sind die Abstände mehr als doppelt so breit, wie sie sein sollten, und
mato hat die meisten Trennungen untereinander. So schmaler Text steht besser nicht im Blocksatz; in mato heißt das
`text-align: left` im Stilblatt.

### Lange deutsche Wörter

Ein erfundener Absatz voller Wörter, für die das Deutsche bekannt ist, in 46 mm breiten Zeilen.

[[german]]

Hier dreht sich alles um die Trennung. mato trennt in den meisten Zeilen ein Wort und hat die wenigsten Lücken von denen, die sich an den Rand halten. Typst trennt
ebenso oft, aber seine Zeilen sind trotzdem voller Lücken. Ebenso die von LaTeX mit `\sloppy`, zwei von dreien.

### Adressen

Webadressen im Text, in 67 mm breiten Zeilen. LaTeX bekommt sie in `\url`, die anderen, wie sie sind.

[[addresses]]

Bei mato, LaTeX und Typst geht eine Adresse nach einem Schrägstrich oder Punkt in der nächsten Zeile weiter, ohne Trennstrich, denn der sähe aus wie ein Teil von ihr. groff, dem man nichts
davon sagt, setzt einen. Zwischen zwei Adressen gibt es wenig zu dehnen, deshalb hat auch mato hier weite Lücken. Typst macht es besser: Seine
weitesten sind halb so breit. Auch LaTeX mit `\sloppy` ist etwas gleichmäßiger als mato.

Für eine Zeile, die hinausragt, gibt es keine gerechte Punktzahl; wo viele Zeilen hinausragen, fehlen die Fehlerpunkte deshalb. Bei den deutschen Wörtern und den Adressen
stehen sie für einen einzigen Absatz und sagen weniger als bei den Kapiteln.

Diese Fälle haben auch zwei Fehler in mato gezeigt, die inzwischen behoben sind: Es hielt alle Zeilen mit sehr weiten Lücken für gleich schlecht, und es
begann nach einem als `—` getippten Strich nie eine neue Zeile.

## Was das nicht zeigt

- Abgesehen von den schweren Fällen ist das ein Text in einer Sprache, in bequemer Breite. mato wurde unter anderem an diesem Text abgestimmt, LaTeX nicht.
- Wer sich auskennt, holt aus LaTeX, Typst und groff mehr heraus als mit diesen einfachen Einstellungen.
- Es geht nur um Absätze. Bei [Formeln](syntax.html#formulas) folgt mato den Regeln des TeXbooks und kennt, was LaTeX selbst und amsmath haben, aber nicht, was andere Pakete ergänzen.
