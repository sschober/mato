# Messungen

Wie lange mato, groff und LaTeX brauchen, um dieselben Texte zu setzen, und Pandoc, das wie mato von Markdown ausgeht. Es gibt zwei Arten
von Dokumenten: einen Roman, der nur aus Absätzen besteht, und eine Abschlussarbeit mit Bildern, Tabellen und Verweisen überall.

Diesen Vergleich hat matos eigener Autor gemacht. Die Skripte und der Text liegen in
[docs/benchmarks](https://github.com/sschober/mato/tree/main/docs/benchmarks), du kannst ihn also nachprüfen. Hier geht es um die Zeit;
[Typografie](typography.html) vergleicht, wie die Seiten aussehen.

## Ein Roman

*Die Zeitmaschine* von H. G. Wells aus dem Jahr 1895, im englischen Original: zuerst die ersten vier Kapitel, dann das ganze Buch.
Alle drei Programme bekommen eine A5-Seite mit 108 mm breiten Zeilen, Alegreya in 11 Punkt auf 14, englische
Silbentrennung und ein Leerzeichen nach dem Satz.

[[chapters]]

[[book]]

Jeder Balken ist der Median aus zehn Läufen bei den Kapiteln und aus dreien beim Buch, von der Quelle bis zum
fertigen PDF, nach einem Lauf, der nicht zählt.

Bei kurzen Texten ist matos Vorsprung am größten. Viel von LuaLaTeXs Zeit vergeht vor der ersten
Seite: Es lädt sein Format, seine Pakete und die Schriften. pdfLaTeX startet viel schneller, braucht aber
für jede weitere Seite doppelt so lange wie mato. Diese OpenType-Schriften kann es allerdings nicht lesen; es setzt
den Text in seiner eigenen Computer Modern und steht hier nur wegen seiner Zeit. LaTeX läuft hier einmal,
weil nichts im Text auf eine andere Seite verweist.

## Eine Abschlussarbeit

Noch einmal das ganze Buch, auf A4, mit allem, was eine Abschlussarbeit hat: nummerierte Kapitel und Abschnitte, Inhaltsverzeichnis, Verzeichnisse der Abbildungen und Tabellen, 36 Kurven und 12 Fotos,
20 Tabellen, nummerierte Beschriftungen, Verweise darauf und auf Seiten, 60 Fußnoten, 120 Zitate aus 40 Werken, ein
Literaturverzeichnis und ein Register. Bilder und Verweise sind erfunden und zufällig über den Text verteilt.

[[thesis]]

LaTeX erfährt die Seitenzahlen nur, indem es den Text setzt. Es läuft also einmal, BibTeX und makeindex tun ihren
Teil, und es läuft wieder, bis sich nichts mehr ändert. Die Balken zeigen alles zusammen. mato wird
einmal aufgerufen. Auch es muss den Text noch einmal setzen, wenn sich eine Seitenzahl ändert, aber im Speicher, und
Schriften und Bilder hat es dann schon gelesen. Nach einer kleinen Änderung kommt LaTeX oft mit einem Lauf aus.
Mehr als ein Viertel von pdfLaTeXs Zeit geht hier in den Kapitelnamen in Großbuchstaben oben auf den Seiten;
ohne ihn braucht es etwa vier Sekunden.

[[thesis pages]]

Der Inhalt, eine Seite mit einem Bild und das Register. Ein Klick öffnet das ganze PDF; seine Fotos haben hier weniger
Pixel als in der Messung, damit es schnell lädt. LaTeX setzt es mit seiner Klasse *report*, mato
auf seine eigene Art, deshalb stimmen die Seiten nicht Zeile für Zeile überein. Beide rücken Abbildungen und Tabellen dorthin,
wo Platz ist. Bei mato steht keine Zeile eines Absatzes allein am Ende oder am Anfang einer Seite; LaTeX
vermeidet das, lässt es aber zu. pdfLaTeX nimmt Computer Modern, LuaLaTeX Alegreya
wie mato. groff fehlt: Seine *ms*-Makros nummerieren Beschriftungen und Verweise nicht selbst, und eine
von Hand gemachte Fassung würde etwas anderes vergleichen.

Die Zeiten sind der Median aus fünf Läufen, bei LuaLaTeX aus zweien.

## Von Markdown aus, mit Pandoc

[Pandoc](https://pandoc.org) setzt Seiten nicht selbst: Für ein PDF gibt es den
Text an ein anderes Programm weiter, hier an LaTeX oder [Typst](https://typst.app). Noch einmal der Roman, auf derselben Seite, vom Markdown bis zur fertigen Datei:

[[pandoc line]]

[[pandoc chapters]]

[[pandoc book]]

Typst sieht zuerst alle Schriften des Systems durch, und dieser Rechner hat 2600 davon; der kürzere Balken ist Typst nur mit
dem Ordner, den es braucht. Pandoc lädt mehr Pakete als die LaTeX-Dateien oben und ruft LaTeX mehr als einmal auf, deshalb dauert es länger als LaTeX allein. Die Balken sind
der Median aus acht Läufen, beim Buch aus fünf und bei LuaLaTeX aus zweien.

Webseiten und E-Books schreibt Pandoc selbst:

[[pandoc web]]

## Was das nicht zeigt

- Wie gut die Seiten sind: Das steht auf der Seite [Typografie](typography.html).
- LaTeX und groff können weit mehr als mato: LaTeX hat Tausende Pakete, unter anderem für Chemie, Einheiten und kommutative Diagramme, und groff hat
  Zeichnungen und Formate für jede Art von Papier. Von LaTeXs Mathematik setzt mato, [was LaTeX selbst und amsmath haben](syntax.html#formulas). Wer das braucht, sollte nicht wegen des Bruchteils einer Sekunde
  darauf verzichten.
- Pandoc hat andere Stärken. Es liest und schreibt Dutzende Formate, darunter Word, und mit LaTeX dahinter hat es dessen ganze
  Mathematik und alle Pakete. Es hält sich enger an den CommonMark-Standard: In seinem CommonMark-Modus liest es [[pandoc commonmark]] Beispiele richtig,
  mato [[mato commonmark]], und Pandocs eigenes Markdown, das es liest, wenn man nichts anderes sagt, [[pandoc markdown]]. mato hat Randnotizen, Diagramme, ein Register, Verweise auf Abbildungen
  und Kästen für Hinweise (`> [!NOTE]`) eingebaut; Pandoc braucht dafür Filter, Vorlagen oder rohes LaTeX.
- Wer sich auskennt, holt aus groff und LaTeX mehr heraus als mit diesen einfachen Einstellungen.
- groff liest Alegreya aus einer Beschreibung, die matos ältere Versionen dafür gemacht haben, mit allen Angaben zu den Buchstabenabständen.
  Eine kürzere wäre schneller geladen.

## Selbst messen

```sh
docs/benchmarks/run.sh
docs/benchmarks/pandoc.sh spec.json
```

Oben in den Skripten steht, was sie brauchen. Die Zahlen auf dieser Seite kommen von diesen Versionen und diesem Rechner:

[[versions]]

Beim Roman und bei der Abschlussarbeit stammen die Zeiten von groff und LaTeX von zwei Tagen vor denen von mato. Noch einmal zusammen mit mato gemessen,
brauchte LaTeX auf drei Prozent genau dieselbe Zeit und groff über ein Viertel länger, aus einem Grund, der sich nicht finden ließ. Gezeigt sind die früheren Zeiten, die für groff besseren.
