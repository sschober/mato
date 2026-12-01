#!/bin/bash
# Installs the fonts and hyphenation patterns mato's typesetter (matogrout)
# and gropdf_zig need into mato's own data directory:
#
#   ${MATO_DATA_DIR:-${XDG_DATA_HOME:-~/.local/share}/mato}
#     devpdf/   groff font descriptions + Type1 (.pfa) files + download
#     hyphen/   hyphenation patterns (hyphen.den, hyphen.en, ...)
#
# No groff is needed: the hyphenation patterns and groff's encoding and
# glyph map come from data/ in mato's source tree, and matofont (built
# with mato) reads a font's metrics itself and writes the descriptions as
# fontforge and groff's afmtodit would, and the Type1 outlines gropdf_zig
# embeds (--pfa), and finds a face in a font collection (--faces): no other
# tool is needed.
#
#   --reinstall   regenerate fonts that are already installed
#   --from-groff  copy fonts an older version installed into groff's
#                 site-font instead of regenerating them (same files,
#                 so the same metrics), then install the rest as usual
set -e

OS="$(uname -s)"

REINSTALL=0
FROM_GROFF=0
for arg in "$@"; do
  case "$arg" in
    --reinstall) REINSTALL=1 ;;
    --from-groff) FROM_GROFF=1 ;;
    *) echo "unknown argument: $arg" 1>&2; exit 1 ;;
  esac
done

MATO_DATA="${MATO_DATA_DIR%%:*}"
[[ -z "$MATO_DATA" ]] && MATO_DATA="${XDG_DATA_HOME:-$HOME/.local/share}/mato"

REPO=$(cd "$(dirname "$0")" && pwd)
DATA_SRC="$REPO/data"
if [[ ! -d "$DATA_SRC/afm" || ! -d "$DATA_SRC/hyphen" ]]; then
  echo "run this script from mato's source tree (missing $DATA_SRC)" 1>&2
  exit 1
fi

# where older versions of this script installed into groff (for --from-groff)
if [[ "$OS" == "Darwin" ]]; then
  OLD_SITE_FONT=""
  if command -v groff &>/dev/null; then
    OLD_SITE_FONT="$(dirname "$(dirname "$(command -v groff)")")/etc/groff/site-font/devpdf"
  fi
else
  OLD_SITE_FONT="/usr/local/share/groff/site-font/devpdf"
fi

# the name is historical: this is mato's font directory, not groff's
GROFF_FONT_DIR="$MATO_DATA/devpdf"
HYPHEN_DIR="$MATO_DATA/hyphen"
mkdir -p "$GROFF_FONT_DIR" "$HYPHEN_DIR"
echo "install target: $MATO_DATA"

# ── Hyphenation patterns ───────────────────────────────────────────────────────
echo ""
echo "── Hyphenation patterns ──────────────────────────────────────────────────────"
# hyphen.LANG plus the hyphenex.LANG exception lists they load
for f in "$DATA_SRC"/hyphen/hyphen.* "$DATA_SRC"/hyphen/hyphenex.*; do
  [[ -f "$f" ]] || continue
  cp "$f" "$HYPHEN_DIR/"
done
echo "installed $(ls "$HYPHEN_DIR" | wc -l | tr -d ' ') pattern files into $HYPHEN_DIR"

# ── Fonts from an older install into groff's site-font ─────────────────────────
# Copies each font description with its .pfa (and the PFA aliases) and points
# the download entries at the new place. Regenerating could give different
# metrics if the source font has changed since.
if [[ "$FROM_GROFF" -eq 1 ]]; then
  echo ""
  echo "── Fonts from $OLD_SITE_FONT ──"
  if [[ -z "$OLD_SITE_FONT" || ! -d "$OLD_SITE_FONT" ]]; then
    echo "  nothing there, skipping"
  else
    for desc in "$OLD_SITE_FONT"/*; do
      name=$(basename "$desc")
      case "$name" in download|*.pfa|*.afm) continue ;; esac
      [[ -f "$desc" ]] && grep -q '^name ' "$desc" || continue
      if [[ -f "$GROFF_FONT_DIR/$name" && "$REINSTALL" -eq 0 ]]; then
        echo "  $name already installed, skipping"
        continue
      fi
      cp "$desc" "$GROFF_FONT_DIR/$name"
      [[ -f "$OLD_SITE_FONT/$name.pfa" ]] && cp -L "$OLD_SITE_FONT/$name.pfa" "$GROFF_FONT_DIR/$name.pfa"
      echo "  copied $name"
    done
    # PFA files named after a PostScript name (aliases for gropdf_zig)
    for pfa in "$OLD_SITE_FONT"/*.pfa; do
      [[ -e "$GROFF_FONT_DIR/$(basename "$pfa")" ]] || cp -L "$pfa" "$GROFF_FONT_DIR/"
    done
    if [[ -f "$OLD_SITE_FONT/download" ]]; then
      # lines are TAB ps-name TAB path; read drops the leading tab
      while IFS=$'\t' read -r ps path; do
        [[ -z "$ps" ]] && continue
        new="$GROFF_FONT_DIR/$(basename "$path")"
        [[ -f "$new" ]] || continue
        grep -q "^	$ps	" "$GROFF_FONT_DIR/download" 2>/dev/null && continue
        printf '\t%s\t%s\n' "$ps" "$new" >> "$GROFF_FONT_DIR/download"
      done < "$OLD_SITE_FONT/download"
    fi
  fi
fi

ENC="$DATA_SRC/afm/text.enc"
TEXTMAP="$DATA_SRC/afm/text.map"
DOWNLOAD="$GROFF_FONT_DIR/download"

# ── Check dependencies ─────────────────────────────────────────────────────────
# matofont: the one built in this tree, else the installed one
MATOFONT="$REPO/target/release/matofont"
[[ -x "$MATOFONT" ]] || MATOFONT=$(command -v matofont || true)
if [[ -z "$MATOFONT" ]]; then
  echo "matofont not found: build mato first (cargo build --release or cargo install --path .)" 1>&2
  exit 1
fi

WORK_DIR=$(mktemp -d)
trap 'rm -rf "$WORK_DIR"' EXIT

# sed -i behaves differently on macOS vs GNU
sedi() {
  if [[ "$OS" == "Darwin" ]]; then
    sed -i '' "$@"
  else
    sed -i "$@"
  fi
}

# Build an extended map file: system text.map + mappings for oldstyle numeral
# glyph names not present in the default text.map.
#
# Format: <PostScript-glyph-name> <groff-character-name>
#
# Fonts use different PostScript names for oldstyle figures:
#   .oldstyle    — Minion Pro (e.g. eight.oldstyle)
#   .taboldstyle — Minion Pro tabular variant
#   .tosf        — Alegreya and many other OFL fonts (traditional oldstyle figures)
#
# All variants are mapped to the same groff character names (e.g. eight.oldstyle)
# so mato's \[eight.oldstyle] escapes work regardless of which font is active.
EXTENDED_TEXTMAP="$WORK_DIR/text.map"
{
  cat "$TEXTMAP"
  for base in zero one two three four five six seven eight nine \
              cent dollar Euro franc lira sterling yen \
              colonmonetary florin franc numbersign percent perthousand \
              estimated; do
    echo "${base}.oldstyle    ${base}.oldstyle"
    echo "${base}.taboldstyle ${base}.taboldstyle"
    echo "${base}.tosf        ${base}.oldstyle"
  done
} > "$EXTENDED_TEXTMAP"

# ── Install a font variant into the groff devpdf directory ─────────────────────
# Usage: install_font_variant <groff-name> <font-spec> <afmtodit-opts>
#   font-spec is a plain OTF/TTF file, or file.ttc(N)
#   for a specific face within a TrueType Collection.
#   matofont (afmtodit) options: italics use -i50; monospace variants use -i0 -m.
install_font_variant() {
  local groff_name="$1"
  local font_spec="$2"
  local afmtodit_opts="$3"

  local work_pfa="$WORK_DIR/$groff_name.pfa"
  local pfa="$GROFF_FONT_DIR/$groff_name.pfa"
  local dest="$GROFF_FONT_DIR/$groff_name"

  # Remove broken symlinks (e.g. stale pointers into an old Homebrew Cellar after
  # `brew cleanup`).  -L is true for symlinks whether or not the target exists;
  # -e is false when the target is gone.  A broken symlink causes open() to fail
  # with ENOENT even though the path itself exists in the directory listing.
  if [[ -L "$dest" && ! -e "$dest" ]]; then
    echo "  $groff_name: removing broken symlink (stale cellar reference)"
    rm -f "$dest"
  fi
  if [[ -L "$pfa" && ! -e "$pfa" ]]; then
    rm -f "$pfa"
  fi

  if [[ -f "$dest" ]]; then
    if [[ "$REINSTALL" -eq 0 ]]; then
      echo "  $groff_name already installed, skipping (use --reinstall to force)"
      return 0
    fi
    echo "  $groff_name already installed, reinstalling..."
    rm -f "$dest" "$pfa"
  fi

  echo "  processing $groff_name ($font_spec)..."

  # The metrics and the outlines: matofont reads both from the font itself.
  mkdir -p "$GROFF_FONT_DIR"
  # shellcheck disable=SC2086
  if ! "$MATOFONT" -e "$ENC" -t "$DATA_SRC/afm" $afmtodit_opts --pfa "$work_pfa" "$font_spec" "$EXTENDED_TEXTMAP" "$WORK_DIR/$groff_name.desc" 2>/dev/null; then
    echo "    failed to read $groff_name, skipping" 1>&2
    return 1
  fi
  cp "$work_pfa" "$pfa"
  echo "    installed $pfa"

  local ps_name
  ps_name=$(sed -n 's/^internalname //p' "$WORK_DIR/$groff_name.desc")

  cp "$WORK_DIR/$groff_name.desc" "$dest"
  sedi "s/^name .*/name $groff_name/" "$dest"
  echo "    installed $dest"

  if grep -q "^	$ps_name	" "$DOWNLOAD" 2>/dev/null; then
    sedi "s|^	$ps_name	.*|	$ps_name	$pfa|" "$DOWNLOAD"
    echo "    updated download entry for $ps_name -> $pfa"
  else
    printf '\t%s\t%s\n' "$ps_name" "$pfa" >> "$DOWNLOAD"
    echo "    added download entry for $ps_name -> $pfa"
  fi
}

# Returns the face index within a TTC file that matches the given PostScript
# name, from matofont --faces. Hyphens and a final "Regular" don't count
# (IosevkaCurlySlab matches Iosevka-Curly-Slab). Prints the index, or nothing.
_ttc_index_for_psname() {
  local file="$1"
  local psname="$2"
  "$MATOFONT" --faces "$file" 2>/dev/null | awk -F '\t' -v ps="$psname" '
    function norm(s) { gsub(/-/, "", s); sub(/Regular$/, "", s); return s }
    norm($2) == norm(ps) { print $1; exit }
  '
}

# Iosevka has some 48,800 glyphs (and a 17 MB Type1 file), most of them
# variants and scripts code never shows: keep Latin with its accents,
# spacing and combining marks, Greek, punctuation, super- and subscripts,
# currency, letterlike symbols, arrows, mathematics, technical symbols,
# control pictures, enclosed alphanumerics, box drawing, blocks, shapes,
# dingbats, Powerline symbols and the f-ligatures
IOSEVKA_UNICODE="0-24F,2B0-3FF,2000-218F,2190-23FF,2400-24FF,2500-27BF,27C0-27FF,2900-29FF,2B00-2BFF,E0A0-E0D7,FB00-FB06,FFFD"

# Alegreya kerns Greek and Cyrillic too: 930,000 pairs in the four faces,
# read on every run. Keep Latin with its accents and marks, punctuation,
# super- and subscripts, currency, letterlike symbols, arrows, mathematics,
# shapes and the f-ligatures, with their variants (small caps a.sc, old
# style figures two.tosf have no code point of their own)
ALEGREYA_UNICODE="0-24F,2B0-36F,2000-209F,20A0-20CF,2100-22FF,25A0-25FF,FB00-FB06,FFFD"

# ── Minion Pro ─────────────────────────────────────────────────────────────────
echo ""
echo "── Minion Pro ────────────────────────────────────────────────────────────────"
echo "searching for Minion Pro OTF fonts..."
MINION_KEYS=()  # tracks which groff-names have been found (bash 3.2 compat)

if [[ "$OS" == "Darwin" ]]; then
  MINION_SEARCH_DIRS=(
    "$HOME/Library/Fonts"
    "/Library/Fonts"
    "$HOME/Library/Application Support/Adobe/Fonts"
    "/Library/Application Support/Adobe/Fonts"
    "$HOME/Downloads/Dev-Tools/minion-pro"
  )
else
  MINION_SEARCH_DIRS=(
    "$HOME/.fonts"
    "$HOME/.local/share/fonts"
    "/usr/share/fonts"
    "/usr/local/share/fonts"
  )
fi

_scan_minion() {
  MINION_KEYS=()
  for dir in "${MINION_SEARCH_DIRS[@]}"; do
    [[ -d "$dir" ]] || continue
    local _before=${#MINION_KEYS[@]}
    while IFS= read -r otf; do
      local base
      base=$(basename "$otf" .otf)
      case "$base" in
        MinionPro-Regular)  MINION_MinionR="$otf";  MINION_KEYS+=(MinionR)  ;;
        MinionPro-Bold)     MINION_MinionB="$otf";  MINION_KEYS+=(MinionB)  ;;
        MinionPro-It)       MINION_MinionI="$otf";  MINION_KEYS+=(MinionI)  ;;
        MinionPro-BoldIt)   MINION_MinionBI="$otf"; MINION_KEYS+=(MinionBI) ;;
      esac
    done < <(find "$dir" -name "MinionPro-*.otf" 2>/dev/null)
    [[ ${#MINION_KEYS[@]} -gt $_before ]] && break
  done
}

_scan_minion

if [[ ${#MINION_KEYS[@]} -eq 0 ]]; then
  echo "No Minion Pro OTF files found on this system."
  echo ""
  read -r -p "Download Minion Pro from font.download now? [y/N] " answer || answer=""
  if [[ ! "$answer" =~ ^[Yy]$ ]]; then
    echo "Skipping Minion Pro." 1>&2
  else
    if [[ "$OS" == "Darwin" ]]; then
      INSTALL_FONT_DIR="$HOME/Library/Fonts"
    else
      INSTALL_FONT_DIR="$HOME/.local/share/fonts"
    fi
    mkdir -p "$INSTALL_FONT_DIR"

    ZIP=$(mktemp --suffix=.zip)
    echo "downloading minion-pro.zip..."
    curl -fL --progress-bar "https://font.download/dl/font/minion-pro.zip" -o "$ZIP"
    echo "extracting OTF files to $INSTALL_FONT_DIR..."
    unzip -o -j "$ZIP" "*.otf" -d "$INSTALL_FONT_DIR"
    rm -f "$ZIP"
    [[ "$OS" != "Darwin" ]] && fc-cache -f "$INSTALL_FONT_DIR"

    _scan_minion

    if [[ ${#MINION_KEYS[@]} -eq 0 ]]; then
      echo "Download succeeded but no MinionPro-*.otf files found in the zip." 1>&2
    fi
  fi
fi

if [[ ${#MINION_KEYS[@]} -gt 0 ]]; then
  echo "found ${#MINION_KEYS[@]} variant(s): ${MINION_KEYS[*]}"
  for needed in MinionR MinionI MinionB MinionBI; do
    _v="MINION_${needed}"
    if [[ -z "${!_v}" ]]; then
      echo "warning: $needed not found (mom may fall back to a substitute)"
    fi
  done
  for groff_name in "${MINION_KEYS[@]}"; do
    case "$groff_name" in
      *I|*BI) opts="-i50" ;;
      *)      opts="-i0 -m" ;;
    esac
    _v="MINION_${groff_name}"
    install_font_variant "$groff_name" "${!_v}" "$opts"
  done
  echo "Minion Pro done. Installed: ${MINION_KEYS[*]}"
else
  echo "Minion Pro: skipped (no fonts found or download declined)."
fi

# ── Iosevka Curly Slab ─────────────────────────────────────────────────────────
echo ""
echo "── Iosevka Curly Slab ────────────────────────────────────────────────────────"
echo "searching for IosevkaCurlySlab font files..."
IOSEVKA_KEYS=()  # tracks which groff-names have been found (bash 3.2 compat)

if [[ "$OS" == "Darwin" ]]; then
  IOSEVKA_SEARCH_DIRS=(
    "$HOME/Library/Fonts"
    "/Library/Fonts"
  )
else
  IOSEVKA_SEARCH_DIRS=(
    "$HOME/.fonts"
    "$HOME/.local/share/fonts"
    "/usr/share/fonts"
    "/usr/local/share/fonts"
  )
fi

_scan_iosevka() {
  IOSEVKA_KEYS=()
  for dir in "${IOSEVKA_SEARCH_DIRS[@]}"; do
    [[ -d "$dir" ]] || continue
    local f

    # Prefer individual .ttf files (one face per file, no index needed).
    # Fall back to .ttc collections (faces found with matofont --faces).
    f=$(find "$dir" -name "IosevkaCurlySlab-Regular.ttf" 2>/dev/null | head -1)
    if [[ -n "$f" ]]; then IOSEVKA_IosevkaCurlySlabR="$f"; IOSEVKA_KEYS+=(IosevkaCurlySlabR); fi

    f=$(find "$dir" -name "IosevkaCurlySlab-Italic.ttf" 2>/dev/null | head -1)
    if [[ -n "$f" ]]; then IOSEVKA_IosevkaCurlySlabI="$f"; IOSEVKA_KEYS+=(IosevkaCurlySlabI); fi

    f=$(find "$dir" -name "IosevkaCurlySlab-Bold.ttf" 2>/dev/null | head -1)
    if [[ -n "$f" ]]; then IOSEVKA_IosevkaCurlySlabB="$f"; IOSEVKA_KEYS+=(IosevkaCurlySlabB); fi

    f=$(find "$dir" -name "IosevkaCurlySlab-BoldItalic.ttf" 2>/dev/null | head -1)
    if [[ -n "$f" ]]; then IOSEVKA_IosevkaCurlySlabBI="$f"; IOSEVKA_KEYS+=(IosevkaCurlySlabBI); fi

    if [[ ${#IOSEVKA_KEYS[@]} -gt 0 ]]; then
      break
    fi

    # TTC fallback: extract faces by PostScript name.
    # Handles both split collections (IosevkaCurlySlab-Regular.ttc / -Bold.ttc)
    # and a single combined collection (IosevkaCurlySlab.ttc).
    local reg_ttc bold_ttc combined_ttc idx
    reg_ttc=$(find "$dir" -name "IosevkaCurlySlab-Regular.ttc" 2>/dev/null | head -1)
    bold_ttc=$(find "$dir" -name "IosevkaCurlySlab-Bold.ttc" 2>/dev/null | head -1)
    combined_ttc=$(find "$dir" -name "IosevkaCurlySlab.ttc" 2>/dev/null | head -1)

    # Combined .ttc (e.g. IosevkaCurlySlab.ttc) — all four faces in one file
    if [[ -n "$combined_ttc" ]]; then
      idx=$(_ttc_index_for_psname "$combined_ttc" "IosevkaCurlySlab")
      if [[ -n "$idx" ]]; then IOSEVKA_IosevkaCurlySlabR="${combined_ttc}(${idx})"; IOSEVKA_KEYS+=(IosevkaCurlySlabR); fi
      idx=$(_ttc_index_for_psname "$combined_ttc" "IosevkaCurlySlab-Italic")
      if [[ -n "$idx" ]]; then IOSEVKA_IosevkaCurlySlabI="${combined_ttc}(${idx})"; IOSEVKA_KEYS+=(IosevkaCurlySlabI); fi
      idx=$(_ttc_index_for_psname "$combined_ttc" "IosevkaCurlySlab-Bold")
      if [[ -n "$idx" ]]; then IOSEVKA_IosevkaCurlySlabB="${combined_ttc}(${idx})"; IOSEVKA_KEYS+=(IosevkaCurlySlabB); fi
      idx=$(_ttc_index_for_psname "$combined_ttc" "IosevkaCurlySlab-BoldItalic")
      if [[ -n "$idx" ]]; then IOSEVKA_IosevkaCurlySlabBI="${combined_ttc}(${idx})"; IOSEVKA_KEYS+=(IosevkaCurlySlabBI); fi
    fi

    if [[ -n "$reg_ttc" ]]; then
      idx=$(_ttc_index_for_psname "$reg_ttc" "IosevkaCurlySlab")
      if [[ -n "$idx" ]]; then IOSEVKA_IosevkaCurlySlabR="${reg_ttc}(${idx})"; IOSEVKA_KEYS+=(IosevkaCurlySlabR); fi
      idx=$(_ttc_index_for_psname "$reg_ttc" "IosevkaCurlySlab-Italic")
      if [[ -n "$idx" ]]; then IOSEVKA_IosevkaCurlySlabI="${reg_ttc}(${idx})"; IOSEVKA_KEYS+=(IosevkaCurlySlabI); fi
    fi

    if [[ -n "$bold_ttc" ]]; then
      idx=$(_ttc_index_for_psname "$bold_ttc" "IosevkaCurlySlab-Bold")
      if [[ -n "$idx" ]]; then IOSEVKA_IosevkaCurlySlabB="${bold_ttc}(${idx})"; IOSEVKA_KEYS+=(IosevkaCurlySlabB); fi
      idx=$(_ttc_index_for_psname "$bold_ttc" "IosevkaCurlySlab-BoldItalic")
      if [[ -n "$idx" ]]; then IOSEVKA_IosevkaCurlySlabBI="${bold_ttc}(${idx})"; IOSEVKA_KEYS+=(IosevkaCurlySlabBI); fi
    fi

    if [[ ${#IOSEVKA_KEYS[@]} -gt 0 ]]; then
      break
    fi

    # If a TTC was found but no faces matched, print the actual PostScript names
    # to help diagnose naming mismatches.
    for _ttc in "$combined_ttc" "$reg_ttc" "$bold_ttc"; do
      [[ -z "$_ttc" ]] && continue
      echo "  found TTC but no faces matched: $_ttc"
      echo "  PostScript names in file:"
      "$MATOFONT" --faces "$_ttc" 2>/dev/null | awk -F '\t' '{ print "    " $2 }'
    done
  done
}

_scan_iosevka

if [[ ${#IOSEVKA_KEYS[@]} -gt 0 ]]; then
  echo "found ${#IOSEVKA_KEYS[@]} variant(s): ${IOSEVKA_KEYS[*]}"
  for needed in IosevkaCurlySlabR IosevkaCurlySlabI IosevkaCurlySlabB IosevkaCurlySlabBI; do
    _v="IOSEVKA_${needed}"
    if [[ -z "${!_v}" ]]; then
      echo "warning: $needed not found (mom may fall back to a substitute)"
    fi
  done
  # Monospace font: no italic correction, no lig/kern data for any variant
  for groff_name in "${IOSEVKA_KEYS[@]}"; do
    _v="IOSEVKA_${groff_name}"
    install_font_variant "$groff_name" "${!_v}" "-i0 -m --unicode $IOSEVKA_UNICODE"
  done
  echo "Iosevka Curly Slab done. Installed: ${IOSEVKA_KEYS[*]}"
else
  echo "IosevkaCurlySlab-Regular and IosevkaCurlySlab-Bold font files not found." 1>&2
  echo "Install the package (e.g. sudo pacman -S ttf-iosevka-curly-slab) and re-run." 1>&2
fi

# ── Alegreya ───────────────────────────────────────────────────────────────────
echo ""
echo "── Alegreya ──────────────────────────────────────────────────────────────────"
echo "searching for Alegreya OTF fonts..."
ALEGREYA_KEYS=()  # tracks which groff-names have been found (bash 3.2 compat)

if [[ "$OS" == "Darwin" ]]; then
  ALEGREYA_SEARCH_DIRS=(
    "$HOME/Library/Fonts"
    "/Library/Fonts"
  )
else
  ALEGREYA_SEARCH_DIRS=(
    "$HOME/.fonts"
    "$HOME/.local/share/fonts"
    "/usr/share/fonts"
    "/usr/local/share/fonts"
  )
fi

_scan_alegreya() {
  ALEGREYA_KEYS=()
  for dir in "${ALEGREYA_SEARCH_DIRS[@]}"; do
    [[ -d "$dir" ]] || continue
    local _before=${#ALEGREYA_KEYS[@]}
    while IFS= read -r otf; do
      local base
      base=$(basename "$otf" .otf)
      case "$base" in
        Alegreya-Regular)    ALEGREYA_AlegreyaR="$otf";  ALEGREYA_KEYS+=(AlegreyaR)  ;;
        Alegreya-Bold)       ALEGREYA_AlegreyaB="$otf";  ALEGREYA_KEYS+=(AlegreyaB)  ;;
        Alegreya-Italic)     ALEGREYA_AlegreyaI="$otf";  ALEGREYA_KEYS+=(AlegreyaI)  ;;
        Alegreya-BoldItalic) ALEGREYA_AlegreyaBI="$otf"; ALEGREYA_KEYS+=(AlegreyaBI) ;;
      esac
    done < <(find "$dir" -name "Alegreya-*.otf" 2>/dev/null)
    [[ ${#ALEGREYA_KEYS[@]} -gt $_before ]] && break
  done
}

_scan_alegreya

if [[ ${#ALEGREYA_KEYS[@]} -gt 0 ]]; then
  echo "found ${#ALEGREYA_KEYS[@]} variant(s): ${ALEGREYA_KEYS[*]}"
  for needed in AlegreyaR AlegreyaI AlegreyaB AlegreyaBI; do
    _v="ALEGREYA_${needed}"
    if [[ -z "${!_v}" ]]; then
      echo "warning: $needed not found (mom may fall back to a substitute)"
    fi
  done
  for groff_name in "${ALEGREYA_KEYS[@]}"; do
    case "$groff_name" in
      *I|*BI) opts="-i50" ;;
      *)      opts="-i0" ;;
    esac
    _v="ALEGREYA_${groff_name}"
    install_font_variant "$groff_name" "${!_v}" "$opts --unicode $ALEGREYA_UNICODE --variants"
  done
  echo "Alegreya done. Installed: ${ALEGREYA_KEYS[*]}"
else
  echo "Alegreya: no OTF files found, skipping."
  echo "Install the package (e.g. sudo pacman -S otf-alegreya) and re-run." 1>&2
fi

# ── Grenze Gothisch ────────────────────────────────────────────────────────────
echo ""
echo "── Grenze Gothisch ───────────────────────────────────────────────────────────"
echo "searching for Grenze Gothisch OTF fonts..."
GRENZEGOTHISCH_KEYS=()  # tracks which groff-names have been found (bash 3.2 compat)

if [[ "$OS" == "Darwin" ]]; then
  GRENZEGOTHISCH_SEARCH_DIRS=(
    "$HOME/Library/Fonts"
    "/Library/Fonts"
  )
else
  GRENZEGOTHISCH_SEARCH_DIRS=(
    "$HOME/.fonts"
    "$HOME/.local/share/fonts"
    "/usr/share/fonts"
    "/usr/local/share/fonts"
  )
fi

_scan_grenzegothisch() {
  GRENZEGOTHISCH_KEYS=()
  for dir in "${GRENZEGOTHISCH_SEARCH_DIRS[@]}"; do
    [[ -d "$dir" ]] || continue
    local _before=${#GRENZEGOTHISCH_KEYS[@]}
    # Look for both .otf files and variable-weight .ttf files (e.g. GrenzeGotisch[wght].ttf)
    while IFS= read -r font; do
      [[ -z "$font" ]] && continue
      local base
      base=$(basename "$font")
      # Remove common font file extensions and variable-weight suffixes
      base=${base%.otf}
      base=${base%.ttf}
      base=${base%\[wght\]}
      case "$base" in
        GrenzeGothisch-Regular|GrenzeGotisch-Regular)       GRENZEGOTHISCH_GrenzeGothischR="$font";  GRENZEGOTHISCH_KEYS+=(GrenzeGothischR)  ;;
        GrenzeGothisch-Bold|GrenzeGotisch-Bold)             GRENZEGOTHISCH_GrenzeGothischB="$font";  GRENZEGOTHISCH_KEYS+=(GrenzeGothischB)  ;;
        GrenzeGothisch-Italic|GrenzeGotisch-Italic)         GRENZEGOTHISCH_GrenzeGothischI="$font";  GRENZEGOTHISCH_KEYS+=(GrenzeGothischI)  ;;
        GrenzeGothisch-BoldItalic|GrenzeGotisch-BoldItalic) GRENZEGOTHISCH_GrenzeGothischBI="$font"; GRENZEGOTHISCH_KEYS+=(GrenzeGothischBI) ;;
        GrenzeGotisch|GrenzeGothisch)                       GRENZEGOTHISCH_GrenzeGothischR="$font";  GRENZEGOTHISCH_KEYS+=(GrenzeGothischR)  ;;
      esac
    done < <(find "$dir" \( -name "GrenzeGothisch-*.otf" -o -name "GrenzeGotisch-*.otf" -o -name "GrenzeGotisch*.ttf" -o -name "GrenzeGothisch*.ttf" \) 2>/dev/null)
    [[ ${#GRENZEGOTHISCH_KEYS[@]} -gt $_before ]] && break
  done
}

_scan_grenzegothisch

if [[ ${#GRENZEGOTHISCH_KEYS[@]} -gt 0 ]]; then
  echo "found ${#GRENZEGOTHISCH_KEYS[@]} variant(s): ${GRENZEGOTHISCH_KEYS[*]}"
  for needed in GrenzeGothischR GrenzeGothischI GrenzeGothischB GrenzeGothischBI; do
    _v="GRENZEGOTHISCH_${needed}"
    if [[ -z "${!_v}" ]]; then
      echo "warning: $needed not found (mom may fall back to a substitute)"
    fi
  done
  for groff_name in "${GRENZEGOTHISCH_KEYS[@]}"; do
    case "$groff_name" in
      *I|*BI) opts="-i50" ;;
      *)      opts="-i0" ;;
    esac
    _v="GRENZEGOTHISCH_${groff_name}"
    install_font_variant "$groff_name" "${!_v}" "$opts"
  done
  # Create plain-name alias (GrenzeGothisch → GrenzeGothischR) so that
  # .MN_INIT FONTSTYLE GrenzeGothisch works without the R suffix.
  if [[ -f "$GROFF_FONT_DIR/GrenzeGothischR" ]]; then
    cp "$GROFF_FONT_DIR/GrenzeGothischR" "$GROFF_FONT_DIR/GrenzeGothisch"
    sedi 's/^name GrenzeGothischR/name GrenzeGothisch/' "$GROFF_FONT_DIR/GrenzeGothisch"
    echo "  installed alias GrenzeGothisch -> GrenzeGothischR"
  fi
  # gropdf-zig reads internalname from the descriptor and looks for a PFA by that
  # name.  The internalname is "GrenzeGotisch-Regular" (no h) but the PFA is
  # GrenzeGothischR.pfa, so create a symlink so gropdf-zig can find it.
  if [[ -f "$GROFF_FONT_DIR/GrenzeGothischR.pfa" ]]; then
    ln -sf GrenzeGothischR.pfa "$GROFF_FONT_DIR/GrenzeGotisch-Regular.pfa"
    echo "  installed PFA alias GrenzeGotisch-Regular.pfa -> GrenzeGothischR.pfa"
  fi
  echo "Grenze Gothisch done. Installed: ${GRENZEGOTHISCH_KEYS[*]}"
else
  echo "Grenze Gothisch: no font files found, skipping."
  echo "Install the package (e.g. sudo pacman -S otf-grenze-gotisch) and re-run." 1>&2
fi
