#!/bin/sh
# Gateway pairing is off. The bridge does not read or send a pairing token,
# and this script must not write one. The release deletes any leftover file.
echo "gateway pairing is off; no token is issued" >&2
exit 0
