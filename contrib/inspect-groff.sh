#!/usr/bin/env bash
#
diary_dir=$HOME/src/writing/diary
cd "$diary_dir"
filename=${1:-$(date "+%Y-%m-%d")}
matogro "$filename.md" | bat --language=groff --paging=always
