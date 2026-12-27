# mato-lsp(1)

## NAME

mato-lsp - hilft dem Editor bei mato-Dokumenten

## ÜBERSICHT

`mato lsp`

## BESCHREIBUNG

**mato lsp** ist ein Sprachserver. Editoren, die das Language Server Protocol beherrschen, starten ihn selbst. Im
Editor

- erscheinen die Warnungen von [**mato-lint**(1)](mato-lint.md) schon beim Tippen,
- gibt es Vorschläge für Links auf Überschriften, Abbildungen und Dateien (`[dort](#`), Literaturverweise (`[@`), Bilder (`![x](`), Befehle (`//`),
  Hinweise (`> [!`) und für die Metadaten mit ihren Stilen und Sprachen,
- springt man vom Link zur Überschrift oder Abbildung, vom Literaturverweis zum Eintrag in der Bibliografie und von `//include` zur Datei,
- sieht man, welches Werk ein Literaturverweis meint und welche Überschrift ein Link,
- gibt es eine Liste der Überschriften.

Der Server liest das Dokument und die Dateien, die es verwendet, und schreibt nichts.

## EDITOREN

Editoren starten den Server für jede Markdown-Datei, auch wenn sie gar nicht für mato gedacht ist, solange man es nicht einschränkt. Die
Beispiele setzen deshalb voraus, dass im Verzeichnis des Dokuments oder darüber eine `style.css` oder eine leere Datei `.mato` liegt.

Neovim (ab 0.11), in `init.lua`:

```lua
vim.lsp.config('mato', {
  cmd = { 'mato', 'lsp' },
  filetypes = { 'markdown' },
  root_markers = { '.mato', 'style.css' },
  workspace_required = true,
})
vim.lsp.enable('mato')
```

Helix, in `languages.toml`:

```toml
[language-server.mato]
command = "mato"
args = ["lsp"]
required-root-patterns = [".mato", "style.css"]

[[language]]
name = "markdown"
language-servers = ["mato"]
```

Emacs mit Eglot, für Dokumente, in denen man `M-x eglot` aufruft:

```lisp
(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs '(markdown-mode . ("mato" "lsp"))))
```

Kate, in den Einstellungen des LSP-Clients:

```json
{ "servers": { "markdown": { "command": ["mato", "lsp"], "highlightingModeRegex": "^Markdown$" } } }
```

## OPTIONEN

- `-h`, `--help`\
  gibt eine kurze Hilfe aus.

## SIEHE AUCH

[**mato**(1)](mato.md), [**mato-lint**(1)](mato-lint.md), [**mato-serve**(1)](mato-serve.md)
