#!/bin/sh
# girens-core is what every interface of Girens shares, so it may not need a
# toolkit or anything else that only one desktop has. Fails when one of
# those is among the crates it is built from.
#
#     build-aux/check-core.sh [arguments for cargo tree]
set -eu
only_one_desktop='^(gtk4|gdk4|gsk4|glib|gio|gdk-pixbuf|pango|cairo-rs|graphene-rs|libadwaita|libsecret|gettext-rs|zbus|mpris-server)(-sys)?$'
found=$(cargo tree -p girens-core -e normal,build --prefix none --format '{p}' "$@" \
    | cut -d' ' -f1 | sort -u | grep -E "$only_one_desktop" || true)
if [ -n "$found" ]; then
    echo "girens-core must not depend on:" >&2
    echo "$found" >&2
    exit 1
fi
echo "girens-core needs no toolkit"
