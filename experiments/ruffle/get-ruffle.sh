#!/bin/sh
# Puts Ruffle with our changes into private/ruffle, where the experiment looks for it. With `unchanged` as an argument it
# is left as it is, which shows what the changes are good for.
set -e
commit=895b360e8c99da5d37d2021acc2bf8afb9ef8215
here=$(cd "$(dirname "$0")" && pwd)
folder=$here/../../private/ruffle
if [ ! -d "$folder/.git" ]; then
    mkdir -p "$folder"
    git -C "$folder" init --quiet
    git -C "$folder" remote add origin https://github.com/ruffle-rs/ruffle
fi
if ! git -C "$folder" cat-file -e "$commit^{commit}" 2>/dev/null; then
    git -C "$folder" fetch --quiet --depth 1 origin "$commit"
fi
git -C "$folder" -c advice.detachedHead=false checkout --quiet --force "$commit"
git -C "$folder" clean --quiet --force
if [ "$1" != unchanged ]; then
    for patch in "$here/ruffle.patch" "$here"/patches/*.patch; do
        git -C "$folder" apply "$patch"
    done
fi
