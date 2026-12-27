# mato-lsp(1)

## NAME

mato-lsp - helps an editor with mato documents

## SYNOPSIS

`mato lsp`

## DESCRIPTION

**mato lsp** is a language server: editors that speak the Language Server Protocol start it themselves. In the
editor it

- shows the warnings of [**mato-lint**(1)](mato-lint.md) as you type,
- completes links to headings, figures and files (`[there](#`), citations (`[@`), pictures (`![x](`), commands (`//`),
  alerts (`> [!`) and the meta data with its styles and languages,
- goes from a link to the heading or figure, from a citation to its entry in the bibliography, and from `//include` to the file,
- says which work a citation means, and which heading a link,
- lists the headings.

It reads the document and the files it uses and writes nothing.

## EDITORS

An editor starts the server for every Markdown file, also for those that are not for mato, unless it is told which are. The
examples below want a `style.css` or a `.mato`, an empty file, in the document's directory or above it.

Neovim (0.11 or later), in `init.lua`:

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

Emacs, with Eglot, for the documents where `M-x eglot` is called:

```lisp
(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs '(markdown-mode . ("mato" "lsp"))))
```

Kate, in the settings of the LSP client:

```json
{ "servers": { "markdown": { "command": ["mato", "lsp"], "highlightingModeRegex": "^Markdown$" } } }
```

## OPTIONS

- `-h`, `--help`\
  prints a summary.

## SEE ALSO

[**mato**(1)](mato.md), [**mato-lint**(1)](mato-lint.md), [**mato-serve**(1)](mato-serve.md)
