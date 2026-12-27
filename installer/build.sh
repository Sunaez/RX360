#!/bin/sh
# Builds RX360.msi from a finished rx360.exe, on Linux, with wixl and msitools:
#   installer/build.sh path/to/rx360.exe path/to/RX360.msi
# A third word is the version, if it is not to be the one in Cargo.toml.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
exe=$1
msi=$2
version=${3:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)}

wixl -a x64 --extdir "$root/installer" --ext ui -D Version="$version" -D Root="$root" -D Exe="$exe" -o "$msi" "$root/installer/rx360.wxs" "$root/installer/dialogs.wxs"

# RX360 writes its own entry on the list of startup apps, and only when that is turned on there. The
# installer must never write it, but takes it away when RX360 is uninstalled, though not when it is updated.
msibuild "$msi" -q "DELETE FROM InstallExecuteSequence WHERE Action = 'WriteRegistryValues'"
msibuild "$msi" -q "UPDATE InstallExecuteSequence SET Condition = 'NOT UPGRADINGPRODUCTCODE' WHERE Action = 'RemoveRegistryValues'"

# If an update does not work out, the older version is put back.
msibuild "$msi" -q "UPDATE InstallExecuteSequence SET Sequence = 1501 WHERE Action = 'RemoveExistingProducts'"

if msiinfo export "$msi" InstallExecuteSequence | grep -q WriteRegistryValues; then
    echo "The installer would change what starts with Windows" >&2
    exit 1
fi
