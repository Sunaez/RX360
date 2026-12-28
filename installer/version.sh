#!/bin/sh
# The version of what is being built by .github/workflows/build.yml.
#   installer/version.sh next       prints the version a push to main is released as
#   installer/version.sh set 1.2.3  writes a version into Cargo.toml and Cargo.lock
# A push gets the number after the newest release tag. To skip ahead, say to 0.9.0, put that in Cargo.toml.
set -eu
cd "$(dirname "$0")/.."
numbered='^v[0-9]+\.[0-9]+\.[0-9]+$'
case ${1-} in
next)
    # The same run started again keeps its number.
    here=$(git tag --points-at HEAD | grep -E "$numbered" | sort -V | tail -n 1)
    if [ -n "$here" ]; then
        echo "${here#v}"
        exit
    fi
    mine=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
    last=$(git tag -l | grep -E "$numbered" | sort -V | tail -n 1)
    last=${last#v}
    if [ -z "$last" ] || { [ "$mine" != "$last" ] && [ "$(printf '%s\n%s\n' "$mine" "$last" | sort -V | tail -n 1)" = "$mine" ]; }; then
        echo "$mine"
    else
        echo "${last%.*}.$((${last##*.} + 1))"
    fi
    ;;
set)
    sed -i "0,/^version = .*/s//version = \"$2\"/" Cargo.toml
    sed -i "/^name = \"rx360\"\$/{n;s/.*/version = \"$2\"/}" Cargo.lock
    ;;
*)
    echo "usage: $0 next | set VERSION" >&2
    exit 1
    ;;
esac
