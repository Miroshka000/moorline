# shellcheck shell=sh
# Sourced by package.sh: the app version, in the form each package system takes.

# app_version <workspace root>: the version of moorline-app, e.g. 0.1.0-beta.1.
app_version() {
    found=$(cargo pkgid --manifest-path "$1/Cargo.toml" -p moorline-app | sed 's/.*[#@]//')
    case "$found" in
        [0-9]*.[0-9]*.[0-9]*) printf '%s\n' "$found" ;;
        *) die "cannot read the version of moorline-app (got '$found')" ;;
    esac
}

# package_version <version> <format>: the version as the package's own field.
package_version() {
    core=${1%%[-+]*}
    pre=${1#"$core"}
    pre=${pre%%+*}
    pre=${pre#-}
    case "$2" in
        # dpkg sorts ~ before anything, so 0.1.0~beta.1 comes before 0.1.0; a - would start a revision.
        deb) printf '%s\n' "$core${pre:+~$(printf '%s' "$pre" | tr '-' '.')}" ;;
        # Windows Installer takes numbers only. cargo-packager makes a numeric pre-release the fourth
        # field (0.1.0-1 -> 0.1.0.1), which Windows ignores when it compares versions: any 0.1.0
        # build replaces any other, and the file name keeps the full version.
        msi)
            revision=${pre##*[!0-9]}
            printf '%s\n' "$core${revision:+-$revision}"
            ;;
        *) printf '%s\n' "$1" ;;
    esac
}
