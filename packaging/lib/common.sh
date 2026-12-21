# shellcheck shell=sh
# Sourced by package.sh: error exit, path forms and JSON strings.

die() {
    echo "package.sh: $*" >&2
    exit 1
}

# Git Bash: a Windows path (C:\...) becomes /c/..., the form the shell tools here understand.
posix() {
    if command -v cygpath >/dev/null 2>&1; then
        cygpath -u "$1"
    else
        printf '%s\n' "$1"
    fi
}

# cargo-packager is a native program: on Windows it takes C:/..., not Git Bash's /c/...
native() {
    if command -v cygpath >/dev/null 2>&1; then
        cygpath -m "$1"
    else
        printf '%s\n' "$1"
    fi
}

# json <text>: the text as a JSON string, quotes included.
json() {
    printf '"%s"' "$(printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g')"
}
