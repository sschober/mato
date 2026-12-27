# mato-completions(1)

## NAME

mato-completions - gibt aus, was eine Shell zum Ergänzen der Befehle braucht

## ÜBERSICHT

`mato completions` `fish`|`bash`|`zsh`

## BESCHREIBUNG

Ist die Ergänzung eingerichtet, bietet die Tabulatortaste die Befehle von mato, ihre Optionen und die Namen der Seitenstile an.

## OPTIONEN

- `-h`, `--help`\
  gibt eine Übersicht aus.

## BEISPIELE

Für fish:

```sh
mato completions fish > ~/.config/fish/completions/mato.fish
```

Für bash:

```sh
mato completions bash > ~/.local/share/bash-completion/completions/mato
```

Für zsh, in ein Verzeichnis aus `$fpath`:

```sh
mato completions zsh > ~/.zfunc/_mato
```

## SIEHE AUCH

[**mato**(1)](mato.md)
