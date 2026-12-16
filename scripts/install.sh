#!/bin/sh
# Install a downloaded archive after checking its published SHA-256.
set -eu

die() { printf '%s\n' "ContextSqueeze install: $*" >&2; exit 1; }

[ "$#" -ge 2 ] && [ "$#" -le 4 ] ||
    die 'usage: sh install.sh ARCHIVE SHA256 [ABSOLUTE_BIN_DIRECTORY] [--replace]'
archive=$1
expected=$2
destination=${3:-"$HOME/.local/bin"}
replace=${4:-}
case $replace in ''|--replace) ;; *) die 'expected --replace';; esac
case $destination in /*) ;; *) die 'bin directory must be absolute';; esac
case $expected in *[!a-f0-9]*) die 'expected a lowercase SHA-256';; esac
[ "${#expected}" -eq 64 ] || die 'expected a 64-digit SHA-256'
case "$(uname -s):$(uname -m)" in
    Linux:x86_64) target=x86_64-unknown-linux-gnu ;;
    Darwin:arm64) target=aarch64-apple-darwin ;;
    *) die 'no archive for this operating system and architecture' ;;
esac
case ${archive##*/} in "contextsqueeze-"*-"$target.tar.gz") ;; *)
    die "expected the $target archive";;
esac
case $archive in /*) ;; *) archive="$PWD/$archive";; esac
[ -f "$archive" ] || die 'archive does not exist'
[ ! -L "$destination" ] || die 'bin directory is a symbolic link'
umask 077
mkdir -p "$destination" || die 'cannot create bin directory'
destination=$(cd -P "$destination" && pwd -P) || die 'cannot resolve bin directory'
lock="$destination/.contextsqueeze-install.lock"
mkdir "$lock" || die 'another installation is active or a lock needs inspection'
trap 'rm -f "$lock/candidate" "$lock/download"; rmdir "$lock" || true' EXIT
trap 'exit 1' HUP INT TERM
binary="$destination/contextsqueeze"
[ ! -L "$binary" ] && [ ! -d "$binary" ] || die 'installation path is occupied by a link or directory'
if [ -e "$binary" ] && [ "$replace" != --replace ]; then
    die 'an executable already exists here; supply --replace to upgrade'
fi
cp "$archive" "$lock/download" || die 'cannot stage archive'
if [ "$target" = aarch64-apple-darwin ]; then
    digest=$(shasum -a 256 "$lock/download") || die 'cannot calculate checksum'
else
    digest=$(sha256sum "$lock/download") || die 'cannot calculate checksum'
fi
[ "${digest%% *}" = "$expected" ] || die 'archive checksum mismatch'
entries=$(tar -tzf "$lock/download") || die 'archive is unreadable'
case $entries in
    "THIRD-PARTY-NOTICES.txt
contextsqueeze"|"LICENSE
THIRD-PARTY-NOTICES.txt
contextsqueeze") ;;
    *) die 'unexpected archive contents' ;;
esac
tar -xOzf "$lock/download" contextsqueeze > "$lock/candidate" || die 'cannot extract executable'
[ -s "$lock/candidate" ] || die 'archive has no executable bytes'
chmod 755 "$lock/candidate" || die 'cannot set executable permissions'
if [ "$replace" = --replace ]; then
    [ ! -L "$binary" ] && [ ! -d "$binary" ] || die 'installation path changed'
    mv -f "$lock/candidate" "$binary" || die 'cannot replace executable'
else
    ln "$lock/candidate" "$binary" || die 'cannot publish executable without replacing a file'
fi
printf 'Installed %s\n' "$binary"
