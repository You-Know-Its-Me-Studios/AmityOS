#!/bin/bash
# Make a set of AmityOS release keys (docs/decisions/0009-signed-ab-updates.md). Runs in
# WSL from the repository (AmityOS.ps1 or `wsl -d Ubuntu-24.04 -- bash tooling/release_keys.sh`):
#
#   tooling/release_keys.sh [NAME]      (default NAME: dev)
#
# Writes to .deps/keys/NAME/ (inside F:\AmityOS, never committed: .deps is git-ignored):
#   signing.key, signing.crt   signs systemd-boot and every unified kernel image for UEFI
#                              Secure Boot, the expected TPM2 PCR values, and the verity
#                              root hash of each /usr. One certificate for all three: once
#                              it is enrolled in a computer's Secure Boot database, the
#                              kernel also trusts it for /usr's verity signature.
#   gnupg/                     an OpenPGP home with the release key, which signs the list
#                              of an update's parts (SHA256SUMS.gpg)
#   release-pubring.pgp        the release key's public part, for the image
#                              (/usr/lib/systemd/import-pubring.pgp)
#
# Development keys protect nothing: anyone with this repository's machine can use them.
# Production keys are made on the machine that keeps them (a hardware token or a signing
# service) and the build is given their paths (AMITY_RELEASE_KEYS); they never come here.
#
# The script refuses to overwrite keys and never prints a secret.
set -euo pipefail

main() {
    local name=${1:-dev}
    case $name in *[!a-z0-9-]*|'') echo "a key set's name has small letters, digits and -"; return 1 ;; esac
    local root; root=$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/.." && pwd)
    case $root in /mnt/f/AmityOS*) ;; *) echo "run this from F:\\AmityOS (found $root)"; return 1 ;; esac
    local dir=$root/.deps/keys/$name
    if [ -e "$dir" ]; then
        echo "keys '$name' exist already in .deps/keys/$name: not overwritten"
        return 1
    fi
    command -v openssl >/dev/null && command -v gpg >/dev/null || { echo "needs openssl and gpg"; return 1; }
    umask 077
    mkdir -p "$dir/gnupg"
    chmod 700 "$dir" "$dir/gnupg"

    local label="AmityOS ($name)"
    [ "$name" = dev ] && label="AmityOS development"
    # RSA 2048 for the signing certificate: what UEFI firmware accepts everywhere.
    openssl req -new -x509 -newkey rsa:2048 -sha256 -nodes -days 3650 \
        -subj "/CN=$label signing/O=AmityOS" \
        -keyout "$dir/signing.key" -out "$dir/signing.crt" 2>/dev/null
    chmod 600 "$dir/signing.key"
    chmod 644 "$dir/signing.crt"

    # The release key: Ed25519, for signing only, without a passphrase for a development
    # set (a production key is kept by its token instead).
    gpg --homedir "$dir/gnupg" --batch --pinentry-mode loopback --passphrase '' \
        --quick-generate-key "$label release <releases@amityos.invalid>" ed25519 sign 5y 2>/dev/null
    gpg --homedir "$dir/gnupg" --export > "$dir/release-pubring.pgp"
    chmod 644 "$dir/release-pubring.pgp"

    echo "KEYS MADE: .deps/keys/$name"
    echo "  signing certificate: $(openssl x509 -in "$dir/signing.crt" -noout -subject | sed 's/^subject=//')"
    echo "  fingerprint (SHA-256): $(openssl x509 -in "$dir/signing.crt" -noout -fingerprint -sha256 | cut -d= -f2)"
    echo "  release key: $(gpg --homedir "$dir/gnupg" --list-keys --with-colons 2>/dev/null | awk -F: '/^fpr:/ {print $10; exit}')"
}
main "$@"
