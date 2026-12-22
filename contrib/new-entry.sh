#!/usr/bin/env bash
#
diary_dir=$HOME/src/writing/diary
pushd $diary_dir
filename=$(date "+%Y-%m-%d")
if [[ -n $1 ]]; then
    filename=$1
fi
today=$(LANG=de_DE.UTF-8 date -d "$filename" "+%d. %B %Y")
dow_full=$(LANG=de_DE.UTF-8 date -d "$filename" "+%A")
dow_char=$(echo "${dow_full:0:1}" | tr '[:upper:]' '[:lower:]')
dow_num=$(date -d "$filename" "+%u")
case $dow_num in
    1) color="mdb" ;;
    2) color="mdy" ;;
    3) color="mdr" ;;
    4) color="mdb" ;;
    5) color="mdg" ;;
    6) color="mdg" ;;
    7) color="mdg" ;;
esac
if [[ ! -f "$filename.md" ]]; then
    cat > "$filename.md" << EOF
# $today
>>(\\{$color}$dow_char)

## $dow_full

EOF
fi
mato edit $filename.md
popd
#kill $matogro_pid
# kitty @ close-window --match 'title:^matogro-viewer'
#wezterm cli kill-pane --pane-id $wt_pane
