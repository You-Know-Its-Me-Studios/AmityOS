#!/bin/bash
# Build a signed AmityOS release (docs/decisions/0009-signed-ab-updates.md): the disk image
# to start and install from, and the parts of the update to that version. Runs as root
# inside WSL, like tooling/image_build.sh:
#
#   AMITY_UPDATE_URL=https://... tooling/image_release.sh VERSION
#
#   VERSION              the version to build, e.g. 0.2.0 (dots and digits)
#   AMITY_UPDATE_URL     where the parts of updates are published (the folder that holds
#                        SHA256SUMS); written into the image's update definitions
#   AMITY_RELEASE_KEYS   the key set (default .deps/keys/dev, made by tooling/release_keys.sh)
#   AMITY_UPDATE_ALLOW_HTTP=1   lets a test build take an http:// update address
#   AMITY_RELEASE_PROFILE=devel a test build with the development profile (a root shell on
#                        the serial console for the VM harness): never ship one
#   AMITY_RELEASE_TYPE   stable (default), lts, development or experimental: os-release's
#                        RELEASE_TYPE, which Settings > About shows after the version
#
# Results, in image/out/release/VERSION/ (git-ignored, on F:):
#   amityos_VERSION.raw                          the disk image (write it to a USB stick)
#   amityos_VERSION.efi                          the signed unified kernel image
#   amityos_VERSION.usr-x86-64.UUID.raw          the /usr partition (EROFS)
#   amityos_VERSION.usr-x86-64-verity.UUID.raw   its verity hash tree
#   amityos_VERSION.usr-x86-64-verity-sig.UUID.raw  its verity signature
#   SHA256SUMS, SHA256SUMS.gpg                   the list of the above, signed with the release key
# Publishing a version is copying all but the disk image into the update folder, next to
# the earlier versions, and replacing SHA256SUMS and SHA256SUMS.gpg there with a list of
# every published part (tooling does not publish yet).
#
# Not run yet.
set -euo pipefail
. "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/work_env.sh"

main() {
    local version=${1:-}
    case $version in
        ''|*[!0-9.]*|.*|*.|*..*) echo "usage: AMITY_UPDATE_URL=... $0 VERSION (e.g. 0.2.0)"; exit 2 ;;
    esac
    local url=${AMITY_UPDATE_URL:-}
    case $url in
        https://*/) ;;
        # A test build only (AMITY_UPDATE_ALLOW_HTTP=1): the VM's host serves the updates. The
        # list's signature is checked either way.
        http://*/) [ "${AMITY_UPDATE_ALLOW_HTTP:-}" = 1 ] || { echo "AMITY_UPDATE_URL must be https:// (AMITY_UPDATE_ALLOW_HTTP=1 for a test build)"; exit 2; } ;;
        *) echo "AMITY_UPDATE_URL must be an https:// address ending in / (the update folder)"; exit 2 ;;
    esac
    local release_type=${AMITY_RELEASE_TYPE:-stable}
    case $release_type in
        stable|lts|development|experimental) ;;
        *) echo "AMITY_RELEASE_TYPE is one of stable, lts, development, experimental"; exit 2 ;;
    esac
    local keys=${AMITY_RELEASE_KEYS:-$ROOT/.deps/keys/dev}
    for part in signing.key signing.crt release-pubring.pgp gnupg; do
        [ -e "$keys/$part" ] || { echo "no $part in $keys (tooling/release_keys.sh makes a set)"; exit 1; }
    done
    local out="$ROOT/image/out/release/$version"
    # mkosi refuses a key whose file others could read; files on F: (DrvFS) look as if
    # anyone could. The keys are copied to a private folder of the work file system.
    local private="$WORK/release-keys"

    require_root_on_f
    mount_work

    local tools; tools="$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")"
    # No image with a dependency whose licence the rules forbid (docs/licensing.md).
    bash "$tools/dev.sh" metadata
    python3 -B "$tools/licenses.py" "$ROOT/.cache/tmp/cargo-metadata.json" --check
    bash "$tools/dev.sh" cargo build --release --locked -p amity-comp -p amity-shell -p amity-settings -p amity-editor -p amity-terminal -p amity-monitor -p amity-chat -p amity-files -p amity-store -p amity-setup -p amity-code -p amity-tasks -p amityd-service -p amity-browser -p amity-install -p amity-spaces -p amity-auth -p amity-boot
    bash "$tools/dev.sh" stage

    sync_config "$ROOT/image" "$WORK/src"

    # What only a release has: the update definitions with the update address, and the
    # public release key sysupdate checks the list of an update against. (mkosi itself
    # puts the verity certificate in /usr/lib/verity.d, named after its file: signing.crt.)
    local stage="$WORK/release-stage"
    rm -rf "$stage"
    mkdir -p "$stage/usr/lib/sysupdate.d" "$stage/usr/lib/systemd"
    local transfer
    for transfer in "$ROOT"/image/release/sysupdate.d/*.transfer.in; do
        sed "s|@UPDATE_URL@|$url|g" "$transfer" > "$stage/usr/lib/sysupdate.d/$(basename "$transfer" .in)"
    done
    install -m 644 "$keys/release-pubring.pgp" "$stage/usr/lib/systemd/import-pubring.pgp"
    chown -R root:root "$stage"

    rm -rf "$private"
    install -d -m 700 "$private"
    install -m 600 "$keys/signing.key" "$private/signing.key"
    install -m 644 "$keys/signing.crt" "$private/signing.crt"
    trap 'rm -rf "$private"' EXIT
    rm -rf "$WORK/release-out"
    cd "$WORK/src/release"
    local -a profile=()
    if [ "${AMITY_RELEASE_PROFILE:-}" = devel ]; then
        profile=(--profile devel)
        echo "TEST BUILD with the development profile: a root shell on the serial console. Never ship it."
    fi
    run_mkosi "${profile[@]}" \
        --image-version "$version" \
        --environment "AMITY_RELEASE_TYPE=$release_type" \
        --output-directory "$WORK/release-out" \
        --workspace-directory "$WORK/workspace" \
        --cache-directory "$WORK/cache/release-incremental" \
        --package-cache-dir "$WORK/cache/packages" \
        --extra-tree "$WORK/image-stage" \
        --extra-tree "$stage" \
        --secure-boot-key "$private/signing.key" \
        --secure-boot-certificate "$private/signing.crt" \
        --verity-key "$private/signing.key" \
        --verity-certificate "$private/signing.crt" \
        --sign-expected-pcr-key "$private/signing.key" \
        --sign-expected-pcr-certificate "$private/signing.crt" \
        --force build

    mkdir -p "$out"
    rm -f "$out"/*
    local built="$WORK/release-out/amityos_$version"
    [ -f "$built.raw" ] && [ -f "$built.efi" ] || { echo "mkosi did not write the image and its UKI"; ls -la "$WORK/release-out"; exit 1; }
    cp "$built.raw" "$built.efi" "$out/"
    local found=0 part
    for part in "$built".usr-x86-64*.raw; do
        [ -f "$part" ] || continue
        cp "$part" "$out/"
        found=$((found + 1))
    done
    [ "$found" = 3 ] || { echo "expected 3 /usr parts, found $found"; ls -la "$WORK/release-out"; exit 1; }
    (cd "$out" && sha256sum -- *.efi *.usr-*.raw > SHA256SUMS)
    gpg --homedir "$keys/gnupg" --batch --yes --pinentry-mode loopback --passphrase '' \
        --detach-sign --output "$out/SHA256SUMS.gpg" "$out/SHA256SUMS"
    gpg --homedir "$keys/gnupg" --batch --verify "$out/SHA256SUMS.gpg" "$out/SHA256SUMS" 2>/dev/null ||
        { echo "the list's signature does not verify"; exit 1; }
    echo "RELEASE BUILT: image/out/release/$version"
    (cd "$out" && ls -la)
}
main "$@"; exit
