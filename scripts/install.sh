#!/bin/sh
# Install lxask from a release: the program, the model, the encoder and the docs index.
#
#   sh install.sh                 # download the release (gh, or a token for a private repo)
#   sh install.sh --explain-only  # just the program and documentation for --explain
#   sh install.sh --program-only  # just the program, to ask another machine's lxask (LXASK_SERVER)
#   sh install.sh --full          # everything, also over an --explain-only or --program-only install
#   sh install.sh --from DIR      # offline: the release files already copied into DIR
#   sh install.sh --serve | --no-serve   # answer the "keep lxask loaded?" question
#   sh install.sh --skip-memory-check   # install with under 1.3 GB of memory anyway
#   sh install.sh --program FILE  # a program you built (cargo build), not the release's
#
# lxask is one program (Linux on x86_64 or ARM64, glibc 2.28 or newer: Debian 10, Ubuntu
# 18.10, RHEL 8 and later); nothing else is installed. Releases have no macOS program:
# on a Mac, build it and pass --program; the model and the rest come from the release.
# Downloading uses gh when it is
# logged in, else curl or wget (a private repository needs gh, or GH_TOKEN with python3).
#
# Puts the model, its adapters (restrict-* and precision-*, if the release has them),
# the encoder, the docs index and their licences (NOTICE) in $LXASK_HOME (default
# ~/.local/share/lxask)
# and `lxask` in ~/.local/bin. It asks whether to keep lxask loaded between questions
# (recommended; default yes) and records the answer in $LXASK_HOME/settings.
set -eu

# LINU_*: the same settings as named up to 0.8, when lxask was called linu
REPO=${LXASK_REPO:-${LINU_REPO:-arxhr007/lxask}}
TAG=${LXASK_TAG:-${LINU_TAG:-v1.6.2}}  # release_files.sh checks this is the version released
DATA=${LXASK_HOME:-${LINU_HOME:-${XDG_DATA_HOME:-$HOME/.local/share}/lxask}}
BIN=${LXASK_BIN:-${LINU_BIN:-$HOME/.local/bin}}
FROM=""
LOCAL=""  # --program: a program built here, used instead of the release's
TEST=1
SERVE=""  # auto or off: from --serve / --no-serve, else asked
MEMCHECK=1
PROFILE=""  # full unless chosen, or a server is configured (below)

while [ $# -gt 0 ]; do
    case $1 in
        --explain-only) PROFILE=explain-only; shift ;;
        --program-only) PROFILE=program-only; shift ;;
        --full) PROFILE=full; shift ;;
        --from) FROM=$2; shift 2 ;;
        --tag) TAG=$2; shift 2 ;;
        --program) LOCAL=$2; shift 2 ;;
        --no-test) TEST=0; shift ;;
        --skip-memory-check) MEMCHECK=0; shift ;;
        --serve) SERVE=auto; shift ;;
        --no-serve) SERVE=off; shift ;;
        -h|--help) sed -n '2,21p' "$0"; exit 0 ;;
        *) echo "install.sh: unknown argument $1" >&2; exit 2 ;;
    esac
done

# Another machine's server (LXASK_SERVER, or `server =` in the settings) answers everything:
# only the program is needed here, not the model and the index. --full installs all the same.
SETTINGS="$DATA/settings"
REMOTE=${LXASK_SERVER:-${LINU_SERVER:-}}
if [ -z "$REMOTE" ] && [ -f "$SETTINGS" ]; then
    REMOTE=$(sed -n 's/#.*//; s/^[[:space:]]*server[[:space:]]*=[[:space:]]*//p' "$SETTINGS" | sed 's/[[:space:]]*$//' | tail -n 1)
fi
if [ -z "$PROFILE" ]; then
    PROFILE=full
    [ -z "$REMOTE" ] || PROFILE=program-only
    # An address of this machine is a tunnel to another one, or the server itself, which
    # does need its files: with a model here, it is taken for the server.
    case $REMOTE in
        localhost:*|127.*|"[::1]":*) if [ -e "$DATA/model.gguf" ]; then PROFILE=full; fi ;;
    esac
fi

cat <<'EOF'
 _               _
| |             | |
| |_  ____ _ ___| | __
| \ \/ / _` / __| |/ /
| |>  < (_| \__ \   <
|_/_/\_\__,_|___/_|\_\
EOF
# The release being installed, flush with the right edge of the art.
printf '%22s\n\n' "$TAG"

say() { printf '%s\n' "lxask install: $*"; }
die() { printf '%s\n' "lxask install: $*" >&2; exit 1; }

# sha256sum is coreutils; macOS has shasum instead, which takes the same file and flags.
if command -v sha256sum >/dev/null 2>&1; then
    sha256() { sha256sum "$@"; }
elif command -v shasum >/dev/null 2>&1; then
    sha256() { shasum -a 256 "$@"; }
else
    die "sha256sum not found (coreutils)"
fi
# Two files with the same contents. cmp is in diffutils, which minimal systems lack.
same() {
    [ -f "$1" ] && [ -f "$2" ] || return 1
    if command -v cmp >/dev/null 2>&1; then
        cmp -s "$1" "$2"
    else
        [ "$(sha256 < "$1")" = "$(sha256 < "$2")" ]
    fi
}
# timeout is coreutils too; without it the old server is stopped without a time limit.
with_timeout() {  # with_timeout SECONDS COMMAND...
    if command -v timeout >/dev/null 2>&1; then
        timeout "$@"
    else
        shift
        "$@"
    fi
}

if [ -n "$LOCAL" ]; then
    [ -f "$LOCAL" ] || die "--program $LOCAL: no such file"
    "$LOCAL" --version >/dev/null 2>&1 || die "--program $LOCAL does not run here"
fi

# Which build of the program this machine runs.
case $(uname -s)/$(uname -m) in
    Darwin/*)
        # No release has a macOS program: it is built here, before 1.1 GB is downloaded.
        [ -n "$LOCAL" ] || die "releases have no macOS program; build it and pass it with --program:
    cargo build --release --manifest-path rust/Cargo.toml -p lxask
    sh scripts/install.sh --program rust/target/release/lxask"
        PROGRAM=lxask-macos-$(uname -m) ;;
    Linux/x86_64|Linux/amd64)
        if grep -qw avx2 /proc/cpuinfo && grep -qw fma /proc/cpuinfo; then
            PROGRAM=lxask-x86_64-v3
        elif grep -qw sse4_2 /proc/cpuinfo; then
            PROGRAM=lxask-x86_64
        else
            die "this CPU lacks SSE4.2; lxask needs an x86_64 CPU from 2009 or later"
        fi ;;
    Linux/aarch64|Linux/arm64)
        # Dot product and half-precision arithmetic (ARMv8.2: Raspberry Pi 5, Graviton, Apple,
        # most ARM servers) make reading the prompt much faster than the plain ARMv8 build
        if grep -qw asimddp /proc/cpuinfo 2>/dev/null && grep -qw asimdhp /proc/cpuinfo 2>/dev/null; then
            PROGRAM=lxask-aarch64-dotprod
            # a directory of release files from before that build existed
            if [ -n "$FROM" ] && [ ! -f "$FROM/$PROGRAM" ] && [ -f "$FROM/lxask-aarch64" ]; then
                PROGRAM=lxask-aarch64
            fi
        else
            PROGRAM=lxask-aarch64
        fi ;;
    Linux/arm*) die "this is a 32-bit ARM system ($(uname -m)); lxask needs a 64-bit one (on a Raspberry Pi 4 or 5: Raspberry Pi OS (64-bit))" ;;
    *) die "lxask runs on Linux x86_64 and aarch64 and on macOS; this is $(uname -s) $(uname -m)" ;;
esac
# A 32-bit system on a 64-bit kernel (32-bit Raspberry Pi OS on a Pi 4 or 5 is one)
# reports aarch64 above, but cannot run a 64-bit program
if [ "$(getconf LONG_BIT 2>/dev/null)" = 32 ]; then
    die "this is a 32-bit system on a 64-bit kernel; lxask needs a 64-bit one (on a Raspberry Pi: Raspberry Pi OS (64-bit))"
fi
# The model takes about 1.3 GB of memory while it answers: a board with 1 GB cannot hold
# it, and swap is far too slow to make up the difference. A container's limit counts.
MEM_KB=$(sed -n 's/^MemTotal: *\([0-9]*\) kB$/\1/p' /proc/meminfo 2>/dev/null || true)
for limit in /sys/fs/cgroup/memory.max /sys/fs/cgroup/memory/memory.limit_in_bytes; do
    bytes=$(cat "$limit" 2>/dev/null || true)
    case $bytes in
        ''|*[!0-9]*) ;;
        *) if [ -n "$MEM_KB" ] && [ $((bytes / 1024)) -lt "$MEM_KB" ]; then MEM_KB=$((bytes / 1024)); fi ;;
    esac
done
if [ "$PROFILE" = full ] && [ "$MEMCHECK" = 1 ] && [ -n "$MEM_KB" ] && [ "$MEM_KB" -lt 1310720 ]; then
    die "this machine has $((MEM_KB / 1024)) MB of memory; lxask needs about 1.3 GB free while it answers (a Raspberry Pi needs 2 GB or more). --skip-memory-check installs anyway"
fi
# The release's Linux programs need glibc; a program built here was built for this libc.
if [ "$(uname -s)" = Linux ] && [ -z "$LOCAL" ]; then
    if ldd --version 2>&1 | grep -qi musl; then
        die "this system uses musl libc (Alpine?); lxask's builds need glibc"
    fi
    GLIBC=$(getconf GNU_LIBC_VERSION 2>/dev/null | cut -d' ' -f2)
    case $GLIBC in
        "") ;;
        2.2[0-7]|2.2[0-7].*|2.1[0-9]*) die "glibc $GLIBC is too old; lxask needs 2.28 or newer" ;;
    esac
fi

OPTIONAL="LICENSE NOTICE"  # releases before 0.8.1 have none

# Installed as linu (0.8 and earlier): its files move here once, links included.
OLD=${XDG_DATA_HOME:-$HOME/.local/share}/linu
if [ -z "${LXASK_HOME:-${LINU_HOME:-}}" ] && [ ! -e "$DATA" ] && [ -d "$OLD" ] && [ ! -L "$OLD" ]; then
    say "moving $OLD to $DATA (linu is now called lxask)"
    mv "$OLD" "$DATA"
    for link in "$DATA"/*.gguf "$DATA"/*.previous; do
        [ -L "$link" ] || continue
        target=$(readlink "$link")
        case $target in "$OLD"/*) ln -sfn "$DATA${target#"$OLD"}" "$link" ;; esac
    done
fi
mkdir -p "$DATA"
[ "$PROFILE" = program-only ] || mkdir -p "$DATA/models"
STAGE=$(mktemp -d "$DATA/.download.XXXXXX")
trap 'rm -rf "$STAGE"' EXIT
trap 'exit 130' INT TERM  # through the EXIT trap; a bare cleanup trap would carry on

http_get() {  # http_get URL OUT
    # 1.1 GB over a board's wireless does die mid-download; -C - picks up where the
    # last attempt stopped instead of starting the file over (the release's storage
    # answers range requests). The checksum pass still guards what arrives. A server that
    # does not answer, or a transfer that stands still for a minute, is a failed attempt too.
    if command -v curl >/dev/null 2>&1; then
        try=1
        until curl -fL -C - --connect-timeout 20 --speed-limit 1024 --speed-time 60 -o "$2" "$1"; do
            try=$((try + 1))
            [ $try -le 5 ] || return 1
            say "  download interrupted; resuming (attempt $try of 5)"
            sleep 5
        done
    elif command -v wget >/dev/null 2>&1; then
        wget -q -c --tries=5 --timeout=60 -O "$2" "$1"
    else
        return 1
    fi
}

# Where the release's files come from: a copy (--from), gh, the API with a token, or a URL.
if [ -n "$FROM" ]; then
    METHOD=copy
elif command -v gh >/dev/null 2>&1 && gh auth status >/dev/null 2>&1; then
    METHOD=gh
elif [ -n "${GH_TOKEN:-${GITHUB_TOKEN:-}}" ] && command -v python3 >/dev/null 2>&1; then
    METHOD=api
else
    METHOD=url
fi

fetch() {  # fetch NAME...: these files of the release into $STAGE
    [ $# -gt 0 ] || return 0
    case $METHOD in
    copy)
        for name in "$@"; do
            [ -f "$FROM/$name" ] || die "$FROM lacks $name"
            cp "$FROM/$name" "$STAGE/$name"
        done ;;
    gh)
        for name in "$@"; do set -- "$@" -p "$name"; shift; done
        gh release download "$TAG" -R "$REPO" -D "$STAGE" "$@" --clobber || die "download failed" ;;
    api)
        # A private repository: assets come from the API, by id. Python reads the token
        # from the environment, so it never sits on a command line other users can see.
        python3 - "$REPO" "$TAG" "$STAGE" "$@" <<'EOF' || die "download failed"
import json, os, sys, time, urllib.error, urllib.request

repo, tag, stage, *wanted = sys.argv[1:]
token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None  # the asset's storage URL is fetched without the token


def get(url, out=None, accept=None, auth=True):
    headers = {"User-Agent": "lxask-install"}
    if auth:
        headers["Authorization"] = "Bearer " + token
    if accept:
        headers["Accept"] = accept
    opener = urllib.request.build_opener(NoRedirect) if auth else urllib.request.build_opener()
    for attempt in range(4):
        try:
            with opener.open(urllib.request.Request(url, headers=headers), timeout=60) as response:
                if out is None:
                    return response.read()
                total, done, shown = int(response.headers.get("Content-Length") or 0), 0, time.time()
                with open(out, "wb") as file:
                    while chunk := response.read(1 << 20):
                        file.write(chunk)
                        done += len(chunk)
                        if total > 50 << 20 and time.time() - shown > 10:
                            print(f"    {done >> 20} of {total >> 20} MB", flush=True)
                            shown = time.time()
                # a connection that closes early ends the reads without an error
                if total and done != total:
                    raise OSError(f"got {done} of {total} bytes")
                return None
        except urllib.error.HTTPError as error:
            if error.code in (301, 302, 303, 307, 308) and error.headers.get("Location"):
                return get(error.headers["Location"], out, auth=False)
            if error.code in (401, 403, 404):
                sys.exit(f"lxask install: {url}: {error}")
            failure = error
        except OSError as error:
            failure = error
        print(f"    retrying after: {failure}", flush=True)
        time.sleep(5 * (attempt + 1))
    sys.exit(f"lxask install: {url}: {failure}")


release = json.loads(get(f"https://api.github.com/repos/{repo}/releases/tags/{tag}"))
for asset in release["assets"]:
    name = asset["name"]
    if name == os.path.basename(name) and name in wanted:
        print(f"  {name}", flush=True)
        get(f"https://api.github.com/repos/{repo}/releases/assets/{asset['id']}", os.path.join(stage, name),
            accept="application/octet-stream")
EOF
        ;;
    url)
        base="https://github.com/$REPO/releases/download/$TAG"
        for name in "$@"; do
            [ "$name" = SHA256SUMS ] || say "  $name"
            http_get "$base/$name" "$STAGE/$name" \
                || die "cannot download $base/$name (needs curl or wget; a private repository needs gh or GH_TOKEN)"
        done ;;
    esac
}

# SHA256SUMS first: it names the release's files, and says which installed ones are the same.
if [ "$METHOD" = copy ]; then
    [ -f "$FROM/SHA256SUMS" ] || die "$FROM has no SHA256SUMS: is it a copy of the release files?"
    say "copying the release files from $FROM"
else
    say "downloading the list of $REPO $TAG's files"
fi
fetch SHA256SUMS
[ -f "$STAGE/SHA256SUMS" ] || die "the release has no SHA256SUMS"
listed_sum() {  # listed_sum NAME: its checksum in SHA256SUMS ("*NAME" is binary mode)
    awk -v name="$1" 'NF == 2 && length($1) == 64 && $1 !~ /[^[:xdigit:]]/ {
        file = $2; sub(/^\*/, "", file); if (file == name) { print tolower($1); exit }
    }' "$STAGE/SHA256SUMS"
}
listed() {  # listed PATTERN: the first file in SHA256SUMS whose name matches
    awk '{ file = $2; sub(/^\*/, "", file); print file }' "$STAGE/SHA256SUMS" | grep -x -E "$1" | head -n 1
}
MODEL=$(listed 'lxask-[[:alnum:]_.+-]+\.gguf')
RESTRICT=$(listed 'restrict-[[:alnum:]_.+-]+\.gguf')
PRECISION=$(listed 'precision-[[:alnum:]_.+-]+\.gguf')
ASSETS="docs.sqlite"
INDEX_FILES="docs.sqlite"
if [ "$PROFILE" = program-only ]; then
    ASSETS=""
    INDEX_FILES=""
fi
if [ "$PROFILE" = full ]; then
    [ -n "$MODEL" ] || die "SHA256SUMS does not list a lxask-*.gguf model"
    ASSETS="$ASSETS embed.gguf $MODEL $RESTRICT $PRECISION"
    INDEX_FILES="$INDEX_FILES embed.gguf"
fi
EXTRA="$(listed LICENSE) $(listed NOTICE)"  # releases before 0.8.1 have neither

# An upgrade often keeps the model (940 MB) and changes only the program and the index.
# An installed file whose checksum is the release's is the same file: kept where it is,
# not downloaded again.
installed_path() {
    case $1 in
        embed.gguf|docs.sqlite) printf '%s\n' "$DATA/$1" ;;
        *) printf '%s\n' "$DATA/models/$1" ;;
    esac
}
unchanged() {  # unchanged NAME: the installed copy is the release's file
    file=$(installed_path "$1")
    want=$(listed_sum "$1")
    [ -f "$file" ] && [ -n "$want" ] && [ "$(sha256 < "$file" | cut -d' ' -f1)" = "$want" ]
}
KEPT=""
NEED=""
if [ -n "$ASSETS" ] && { [ -n "$MODEL" ] && [ -f "$(installed_path "$MODEL")" ] || [ -f "$DATA/docs.sqlite" ]; }; then
    say "checking which installed files are unchanged"
fi
for name in $ASSETS; do
    if unchanged "$name"; then KEPT="$KEPT $name"; else NEED="$NEED $name"; fi
done
KEPT=${KEPT# }
kept() { case " $KEPT " in *" $1 "*) return 0 ;; esac; return 1; }
present() { [ -f "$STAGE/$1" ] || kept "$1"; }
[ -n "$KEPT" ] && say "unchanged, kept as installed: $KEPT"
if [ -n "$LOCAL" ]; then
    NEED="$NEED $EXTRA"  # the program is $LOCAL
else
    NEED="$PROGRAM $NEED $EXTRA"
fi
if [ "$METHOD" != copy ]; then
    if [ "$PROFILE" = program-only ]; then
        say "downloading only the program (about 10 MB)${REMOTE:+: $REMOTE answers the questions}"
    elif [ "$PROFILE" = explain-only ]; then
        say "downloading the program and documentation (about 84 MB)"
    elif [ -n "$MODEL" ] && kept "$MODEL"; then
        say "downloading the rest of $REPO $TAG"
    else
        if [ "$METHOD" = gh ]; then via=" with gh"; else via=""; fi
        say "downloading $REPO $TAG$via (about 1.1 GB)"
    fi
fi
# Verify exactly the files being installed. --ignore-missing on the full manifest
# would accept a required file with no checksum if some other file matched.
# shellcheck disable=SC2086  # selected release basenames contain no whitespace or globs
set -- $NEED
for name do
    sum=$(listed_sum "$name")
    [ -n "$sum" ] || die "SHA256SUMS has no checksum for $name"
    printf '%s  %s\n' "$sum" "$name"
done > "$STAGE/required.sums"
fetch "$@"
say "checking checksums"
if [ "$#" -gt 0 ]; then
    (cd "$STAGE" && sha256 -c required.sums >/dev/null) || die "checksum mismatch: the download is damaged or incomplete"
fi

if [ -n "$LOCAL" ]; then
    # Built here, so the release's SHA256SUMS cannot list it; copied in after the check.
    cp "$LOCAL" "$STAGE/$PROGRAM"
fi
chmod 755 "$STAGE/$PROGRAM"
"$STAGE/$PROGRAM" --version >/dev/null 2>&1 || die "$PROGRAM does not run here (glibc 2.28 or newer needed)"

# The previous files stay beside the new ones as *.previous, for going back.
for name in $INDEX_FILES; do
    kept "$name" && continue  # already in place
    if [ -f "$DATA/$name" ] && [ ! -L "$DATA/$name" ] && ! same "$DATA/$name" "$STAGE/$name"; then
        mv "$DATA/$name" "$DATA/$name.previous"
    fi
    mv "$STAGE/$name" "$DATA/$name"
done
if [ "$PROFILE" = full ]; then
    if ! kept "$MODEL"; then
        if [ "$DATA/model.gguf" -ef "$DATA/models/$MODEL" ]; then
            # A release can change the contents without renaming the model. A backup
            # symlink to that filename would point at the new weights after the move.
            ln -L "$DATA/model.gguf" "$STAGE/model.previous" 2>/dev/null || cp "$DATA/model.gguf" "$STAGE/model.previous"
            mv -f "$STAGE/model.previous" "$DATA/model.gguf.previous"
        fi
        mv "$STAGE/$MODEL" "$DATA/models/$MODEL"
    fi
    legacy="$DATA/models/linu-${MODEL#lxask-}"
    if [ -L "$DATA/model.gguf" ] && [ ! -L "$DATA/models" ] && [ ! -L "$legacy" ] &&
        [ "$DATA/model.gguf" -ef "$legacy" ] && same "$legacy" "$DATA/models/$MODEL"; then
        # Only deduplicate the installer's legacy filename, never a user's symlink target.
        rm -f "$legacy"
    elif [ -f "$DATA/model.gguf" ] && ! [ "$DATA/model.gguf" -ef "$DATA/models/$MODEL" ]; then
        mv -f "$DATA/model.gguf" "$DATA/model.gguf.previous"
    fi
    ln -sfn "$DATA/models/$MODEL" "$DATA/model.gguf"
    # The adapters are made for this model: ones from an older release would not fit it.
    for kind in restrict precision; do
        if [ $kind = restrict ]; then name=$RESTRICT; else name=$PRECISION; fi
        if [ -n "$name" ] && present "$name"; then
            kept "$name" || mv "$STAGE/$name" "$DATA/models/$name"
            ln -sfn "$DATA/models/$name" "$DATA/$kind.gguf"
        elif [ -L "$DATA/$kind.gguf" ]; then
            rm -f "$DATA/$kind.gguf"
        fi
    done
fi
for name in $OPTIONAL; do
    if [ -f "$STAGE/$name" ]; then mv "$STAGE/$name" "$DATA/$name"; fi
done

mkdir -p "$BIN"
if [ -e "$BIN/lxask" ] || [ -L "$BIN/lxask" ]; then
    mv -f "$BIN/lxask" "$DATA/lxask.previous"  # an older lxask
fi
mv "$STAGE/$PROGRAM" "$BIN/lxask"
if [ "$PROFILE" != program-only ]; then  # it says which files are here, and those stay as they were
    printf '%s\n' "$PROFILE" > "$STAGE/install-profile"
    mv "$STAGE/install-profile" "$DATA/install-profile"
fi
say "installed lxask ($PROFILE); the command is $BIN/lxask"
# A server the old lxask started holds the old model and answers no newer program:
# stopped, so the next question starts one of this version (any version obeys a stop).
LXASK_HOME="$DATA" with_timeout 30 "$BIN/lxask" --stop 2>&1 | grep -q 'server stopped' \
    && say "stopped the lxask server the old version had running"
if [ -e "$BIN/linu" ] && [ ! -L "$BIN/linu" ]; then
    mv -f "$BIN/linu" "$DATA/linu.previous"
    ln -s lxask "$BIN/linu"
    say "linu is now called lxask; the linu command still works (a link to lxask)"
fi
if [ -d "$DATA/venv" ]; then
    say "the Python environment of linu 0.5 and earlier is no longer used: rm -r $DATA/venv"
fi
case ":$PATH:" in
    *":$BIN:"*) ;;
    *)
        # ~/.profile is the conventional file (login shells of bash and sh read it;
        # a zsh user who wants it there knows to source it). Many distributions
        # already list ~/.local/bin there. Without a terminal to ask in, the line
        # is only printed, as before.
        if grep -qF "$BIN" "$HOME/.profile" 2>/dev/null; then
            say "$BIN is already in ~/.profile, so new shells will find lxask (this one needs it once: export PATH=\"$BIN:\$PATH\")"
        elif (: </dev/tty) 2>/dev/null; then
            printf '%s\n%s' \
                "$BIN is not on your PATH, so a new shell would not find the lxask command." \
                "Add it to ~/.profile for you? [Y/n] " >/dev/tty
            reply=""
            read -r reply </dev/tty || reply=""
            case $reply in
                [nN]*) say "add it with: echo 'export PATH=\"$BIN:\$PATH\"' >> ~/.profile" ;;
                *)  if printf '\n# lxask\nexport PATH="%s:$PATH"\n' "$BIN" >> "$HOME/.profile"; then
                        say "added to ~/.profile, so new shells will find lxask (this one needs it once: export PATH=\"$BIN:\$PATH\")"
                    else
                        say "could not write ~/.profile; add $BIN to PATH yourself"
                    fi ;;
            esac
        else
            say "add $BIN to PATH, e.g. echo 'export PATH=\"$BIN:\$PATH\"' >> ~/.profile"
        fi ;;
esac

if [ "$PROFILE" = program-only ]; then
    if [ -n "$REMOTE" ]; then
        say "questions go to the lxask server at $REMOTE, which must run the same version ($TAG)"
    else
        say "now name the server to ask: LXASK_SERVER=host:7871 and LXASK_TOKEN, or \`server =\` and \`token =\` in $SETTINGS"
    fi
    if [ -e "$DATA/model.gguf" ] || [ -e "$DATA/docs.sqlite" ]; then
        say "the model and index in $DATA were left as they are; sh install.sh --full upgrades them too"
    else
        say "to answer on this machine instead: sh install.sh --full"
    fi
    exit 0
fi

# Faster answers: with serve = auto, the first question starts lxask in the background
# and later ones ask it (about 2 s instead of 7); it stops itself after 30 idle minutes.
if [ "$PROFILE" = explain-only ]; then
    if [ "$TEST" = 1 ]; then
        LXASK_SERVER= LXASK_HOME="$DATA" "$BIN/lxask" --explain "du -sh ." || die "could not explain with the installed index"
    fi
    say 'try: lxask --explain "du -sh ."; add generation with sh install.sh --full'
    exit 0
fi
if [ -z "$SERVE" ] && grep -q '^[[:space:]]*serve[[:space:]]*=' "$SETTINGS" 2>/dev/null; then
    SERVE=keep  # asked on an earlier install
fi
if [ -z "$SERVE" ]; then
    SERVE=auto
    if (: </dev/tty) 2>/dev/null; then
        printf '%s\n%s\n%s' \
            "Keep lxask loaded between questions, for answers in about 2 s instead of 7?" \
            "It starts on your first question, holds about 1.4 GB of memory while loaded" \
            "and stops itself after 30 minutes without a question. Recommended. [Y/n] " >/dev/tty
        reply=""
        read -r reply </dev/tty || reply=""
        case $reply in [nN]*) SERVE=off ;; esac
    fi
fi
if [ "$SERVE" != keep ]; then
    {
        [ -f "$SETTINGS" ] || printf '# lxask settings, written by install.sh\n'
        grep -v '^[[:space:]]*serve[[:space:]]*=' "$SETTINGS" 2>/dev/null || true
        printf 'serve = %s\n' "$SERVE"
    } > "$SETTINGS.new"
    mv "$SETTINGS.new" "$SETTINGS"
fi
case $(sed -n 's/^[[:space:]]*serve[[:space:]]*=[[:space:]]*//p' "$SETTINGS" | tail -n 1) in
    auto) say "lxask stays loaded between questions (to change: serve = off in $SETTINGS)" ;;
    *) say "lxask loads for each question (for faster answers: serve = auto in $SETTINGS)" ;;
esac

if [ "$TEST" = 1 ]; then
    say "trying it once:"
    # its notes on stderr only matter when it fails
    LXASK_HOME="$DATA" LXASK_SERVE=off "$BIN/lxask" --no-explain "find files bigger than 1GB in my home folder" 2>"$STAGE/try.err" \
        || { cat "$STAGE/try.err" >&2; die "lxask did not run; see the output above"; }
fi
