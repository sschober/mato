# Barrierefreiheit

Nicht alle lesen ein PDF mit den Augen. Diese Seite zeigt, was mato in seine PDFs und Webseiten für Menschen schreibt, die sie
sich vorlesen lassen, vergrößern oder in Braille lesen, wie das geprüft wird und was an dir liegt.

## Was im PDF steht

Für ein Programm sind die Seiten eines einfachen PDFs Buchstaben an bestimmten Stellen und sonst nichts. Was eine Überschrift ist, wo eine Spalte
endet und welche Zahl zu welcher Tabelle gehört, muss es raten. mato schreibt das neben die Seiten, in ein
sogenanntes getaggtes PDF. Du musst dafür nichts einschalten. Dieser Text:

```markdown
# Tomaten

Sie kamen aus Mexiko^(Wie auch das Wort.) mit dem Schiff.

- San Marzano
- Ochsenherz

![Eine reife Tomate](tomate.svg)
```

hat in seinem PDF diesen Aufbau:

```
Document
  H1          Tomaten
  P           Sie kamen aus Mexiko1 mit dem Schiff.
  Note        1 Wie auch das Wort.
  L
    LI
      Lbl     •
      LBody   San Marzano
    LI
      Lbl     •
      LBody   Ochsenherz
  Figure      in Worten: "Eine reife Tomate"
    Caption   Eine reife Tomate
```

Ein Vorleseprogramm kann damit von Überschrift zu Überschrift springen, sagen, wie viele Punkte eine Liste hat, und eine Tabelle Zelle für
Zelle mit dem Namen ihrer Spalte lesen. Diese Teile haben eine eigene Marke:

| Im Dokument | Im PDF |
|---|---|
| Überschriften | `H1` bis `H6`, nach ihrer Ebene |
| Absätze, Zitate | `P`, `BlockQuote` |
| Listen, auch in Listen | `L`, mit Zeichen und Text jedes Punktes getrennt; das Kästchen einer Aufgabe wird als abgehakt oder offen vorgelesen |
| Tabellen | `Table`, mit den Zellen der ersten Zeile als Spaltenköpfen und der Beschriftung |
| Bilder und Diagramme | `Figure`, mit der Unterschrift als Bildbeschreibung, bei einem Diagramm auch mit dessen Beschriftungen |
| Fußnoten und Randnotizen | `Note`, nach dem Absatz, zu dem sie gehören |
| Code | `Code`, Zeile für Zeile, mit seiner Einrückung |
| Links | `Link`, mit der Adresse oder dem Text des Links |
| Inhalt, Register | `TOC`, `Index` |

- **Die Lesereihenfolge** ist die deines Textes, auch wo die Seite Spalten hat oder ein Bild auf die nächste Seite gewandert ist.
- **Die Wörter** sind ganz: Die Leerzeichen dazwischen stehen im Text und sind nicht nur Lücken auf der Seite.
- **Die Sprache** steht im PDF, damit es mit der richtigen Stimme vorgelesen wird.
- **Was nur für das Auge da ist**, etwa Linien, Seitenzahlen, der wiederholte Tabellenkopf auf der nächsten Seite oder ein großer
  Kapitelbuchstabe am Rand, ist so gekennzeichnet und wird nicht vorgelesen.

## Was auf der Webseite und im E-Book steht

`mato html` schreibt die Elemente, die HTML für diese Dinge hat: `<h1>`, `<ul>`, `<table>` mit `<th>`, `<figure>` mit der
Unterschrift als `alt`-Text des Bildes und die Sprache der Seite. Ihre Farben folgen der Wahl der Lesenden, hell oder dunkel.

Ein E-Book von `mato epub` hat dieselben Elemente und ein Inhaltsverzeichnis aus seinen Überschriften. In seinen Daten steht,
ob man es lesen kann, ohne die Bilder zu sehen. Notizen sind als Notizen gekennzeichnet, damit ein Lesegerät sie dort zeigen kann, wo
auf sie verwiesen wird.

## Wie es geprüft wird

[veraPDF](https://verapdf.org) ist ein freies Programm, das PDFs an den ISO-Normen prüft. matos PDFs geben an, dass sie
PDF/A-2a sind, die Archivnorm in der Stufe für barrierefreie Dokumente, und veraPDF bestätigt das für die
Einführung, die Referenz und alle [Beispiele](showcase.html).

PDF/UA ist eine Norm nur für Barrierefreiheit. matos PDFs behaupten nicht, sie zu erfüllen, denn einen Teil davon kann kein Programm
prüfen, etwa ob die Beschreibung eines Bildes das Bild beschreibt. Die Regeln, die ein Programm prüfen kann, sind eingehalten, wenn
das Dokument einen Titel oder eine Überschrift hat und seine Überschriften keine Ebene auslassen.

## Was an dir liegt

Einiges kann nur tun, wer den Text schreibt:

- **Beschreibe deine Bilder.** Der Text in den Klammern von `![…](bild.jpg)` ist das, was anstelle des Bildes vorgelesen wird. Ein
  Bild ohne ihn gilt als Schmuck und wird übergangen.
- **Lass keine Ebene aus.** Beginne mit `#` und setze ein `###` nur unter ein `##`.
- **Nenne die Sprache.** Voreingestellt ist Englisch; Deutsch wird es mit `lang: de` in den Metadaten, `--lang: de` im Stilblatt oder `--lang de` beim
  Aufruf von mato.
- **Gib dem Dokument einen Titel** in den [Metadaten](syntax.html#meta-data-block). Ohne ihn ist die erste Überschrift sein Titel.
- **Achte auf den Kontrast.** Dein Stilblatt kann jede Farbe setzen. Blassgrau auf Weiß ist für viele schwer zu lesen.

## Was fehlt

Drei Dinge gehen noch nicht:

- Kursiv und fett sind nicht gekennzeichnet: Ein Vorleseprogramm sagt nicht, dass ein Wort hervorgehoben ist.
- Wörter einer anderen Sprache im Text werden mit der Stimme der Dokumentsprache gelesen.
- mato ist nicht mit jedem Vorleseprogramm erprobt. Wird etwas falsch vorgelesen,
  [melde es](https://github.com/sschober/mato/issues) bitte.
