# mato-completions(1)

## NAME

mato-completions - prints what a shell needs to complete mato's commands

## SYNOPSIS

`mato completions` `fish`|`bash`|`zsh`

## DESCRIPTION

With the completions installed, the Tab key offers mato's commands, their options and the names of the page styles.

## OPTIONS

- `-h`, `--help`\
  prints a summary.

## EXAMPLES

For fish:

```sh
mato completions fish > ~/.config/fish/completions/mato.fish
```

For bash:

```sh
mato completions bash > ~/.local/share/bash-completion/completions/mato
```

For zsh, into a directory that `$fpath` names:

```sh
mato completions zsh > ~/.zfunc/_mato
```

## SEE ALSO

[**mato**(1)](mato.md)
