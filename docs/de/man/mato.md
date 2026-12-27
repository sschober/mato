# mato(1)

## NAME

mato - setzt Markdown als PDF

## ÜBERSICHT

`mato` _DATEI.md_ [`-o` _AUS.pdf_] [`-w`] [`--style` _STIL_]... [`--no-style`] [`--lang` `en`|`de`|`fr`|`es`|`it`|`nl`] [`--image-dpi` _N_]\
`mato` _BEFEHL_ [_ARGUMENT_]...

## BESCHREIBUNG

**mato** setzt ein Markdown-Dokument wie ein Buch: mit gleichmäßigem
Blocksatz, Silbentrennung und ausgeglichenen Buchstabenabständen. Das PDF schreibt es selbst. Es bekommt den
Namen des Dokuments und liegt daneben.

Das Dokument sagt, was die Dinge sind, ein Stilblatt sagt, wie sie aussehen. Es ist
in CSS geschrieben. mato nimmt das erste, das es findet: `style.css` neben dem Dokument, dann
`~/.config/mato/style.css`; ohne eines setzt es eine A4-Seite in seinen eigenen Schriften.

Vor dem ersten Dokument muss **mato fonts install** die Schriften und
die Trennmuster holen.

## BEFEHLE

- `mato new` _DATEI.md_\
  legt ein kurzes Dokument zum Anfangen an. Siehe [**mato-new**(1)](mato-new.md).

- `mato html` _DATEI.md_\
  schreibt das Dokument als Webseite. Siehe [**mato-html**(1)](mato-html.md).

- `mato epub` _DATEI.md_\
  schreibt das Dokument als E-Book. Siehe [**mato-epub**(1)](mato-epub.md).

- `mato lint` [_DATEI_]...\
  meldet nicht geschlossene Zeichen und andere Fehler. Siehe [**mato-lint**(1)](mato-lint.md).

- `mato fmt` _DATEI.md_\
  schreibt das Dokument in einheitlicher Form. Siehe [**mato-fmt**(1)](mato-fmt.md).

- `mato serve` _DATEI.md_\
  zeigt die Seiten im Browser, nach jedem Speichern neu. Siehe [**mato-serve**(1)](mato-serve.md).

- `mato lsp`\
  ein Sprachserver: Warnungen und Vorschläge im Editor. Siehe [**mato-lsp**(1)](mato-lsp.md).

- `mato edit` _DATEI.md_\
  öffnet einen Editor neben einer laufenden Vorschau. Siehe [**mato-edit**(1)](mato-edit.md).

- `mato styles`\
  führt die eingebauten Seitenstile auf, gibt einen aus oder setzt Muster. Siehe [**mato-styles**(1)](mato-styles.md).

- `mato fonts`\
  führt die Schriften auf und installiert sie. Siehe [**mato-fonts**(1)](mato-fonts.md).

- `mato check`\
  sagt, ob alles installiert ist, was mato braucht. Siehe [**mato-check**(1)](mato-check.md).

- `mato man` _DATEI.md_\
  schreibt eine Handbuchseite; `mato man install` installiert matos eigene. Siehe [**mato-man**(1)](mato-man.md).

- `mato completions` _SHELL_\
  gibt aus, was fish, bash oder zsh zum Ergänzen all dessen braucht. Siehe [**mato-completions**(1)](mato-completions.md).

- `mato help`, `mato version`\
  geben eine Übersicht über all das und die Version aus.

## OPTIONEN

- `-o` _AUS.pdf_\
  der Name des PDFs.

- `-w`, `--watch`\
  setzt das Dokument neu, sobald es, eine eingefügte Datei, sein Stilblatt oder seine Literaturdatei gespeichert wird,
  bis man es abbricht.

- `-s`, `--style` _STIL_\
  ein eingebauter Seitenstil, etwa `modern`, oder ein Stilblatt. Es tritt an die Stelle von `style.css` und eines `style` im Dokument.
  Mehrmals angegeben, ändert das spätere das frühere.

- `--no-style`\
  matos Vorgaben, welche `style.css` es auch gibt.

- `--image-dpi` _N_\
  lässt Fotos nur so viele Pixel, wie _N_ je Zoll brauchen, 36 bis 2400: 300 reichen für den Druck, 150 für den Bildschirm.
  Ohne diese Option oder mit `none` behalten sie alle, wenn das Stilblatt nichts anderes sagt.

- `-l`, `--lang` `en`|`de`|`fr`|`es`|`it`|`nl`\
  die Sprache, für Silbentrennung und Anführungszeichen. Ohne sie zählt `lang` im Dokument, dann die des
  Stilblatts, sonst erkennt mato sie an den Wörtern des Textes.

- `-h`, `--help`\
  gibt eine Übersicht aus, nach einem Befehl die des Befehls.

- `-v`, `--version`\
  gibt die Version aus.

## RÜCKGABEWERT

- `0`\
  Das PDF ist geschrieben. Warnungen dazu, etwa ein fehlendes Bild, kommen auf die Standardfehlerausgabe.

- `1`\
  Es ließ sich nicht setzen oder schreiben.

- `2`\
  Die Kommandozeile ist falsch, oder das Dokument gibt es nicht.

## UMGEBUNG

- `MATO_DATA_DIR`\
  Verzeichnisse mit Schriften und Trennmustern, durch Doppelpunkte getrennt, in denen zuerst gesucht wird.

- `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`\
  treten unten an die Stelle von `~/.local/share`, `~/.config` und `~/.cache`.

- `MATO_NO_FONT_CACHE`\
  Mit `1` merkt sich mato nicht, was es aus den Schriften gelesen hat.

- `MATO_WORDS`\
  eine Wortliste, mit der mato die Fugen langer zusammengesetzter Wörter findet, statt `~/.local/share/mato/words.txt`.

## DATEIEN

- `style.css`\
  das Stilblatt neben dem Dokument.

- `~/.config/mato/style.css`\
  das für Dokumente, die keines haben.

- `~/.local/share/mato`\
  die Schriften und Trennmuster. Danach wird in `/usr/local/share/mato` und `/usr/share/mato` gesucht.

- `~/.cache/mato`\
  kann jederzeit gelöscht werden.

## BEISPIELE

Ein Dokument setzen, und nach jeder Änderung wieder:

```sh
mato -w report.md
```

Es auf Deutsch setzen, in einem anderen Stil und unter einem anderen Namen:

```sh
mato --style modern --lang de -o bericht.pdf report.md
```

Ein eigenes Stilblatt beginnen:

```sh
mato styles show modern > style.css
```

## SIEHE AUCH

[**mato-check**(1)](mato-check.md), [**mato-completions**(1)](mato-completions.md), [**mato-edit**(1)](mato-edit.md), [**mato-lsp**(1)](mato-lsp.md), [**mato-serve**(1)](mato-serve.md), [**mato-fmt**(1)](mato-fmt.md),
[**mato-epub**(1)](mato-epub.md), [**mato-fonts**(1)](mato-fonts.md), [**mato-html**(1)](mato-html.md), [**mato-lint**(1)](mato-lint.md),
[**mato-man**(1)](mato-man.md), [**mato-new**(1)](mato-new.md), [**mato-styles**(1)](mato-styles.md)

Die Auszeichnung und was ein Stilblatt sagen kann, sind beschrieben unter
<https://sschober.github.io/mato/>.
