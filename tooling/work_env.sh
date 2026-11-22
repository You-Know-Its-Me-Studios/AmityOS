#!/bin/bash
# Shared by image_build.sh and dev.sh. Sourced, not executed. Runs as root in WSL.
# Provides the Linux work filesystem (a loop-mounted ext4 file on F:) and a
# wrapper that runs the pinned mkosi with working name resolution.

ROOT=/mnt/f/AmityOS
MKOSI="$ROOT/.deps/mkosi-v27.1"
STORE="$ROOT/.cache/image-build"
WORK=/run/amityos-image
WORK_GIB=80

require_root_on_f() {
    [ "$(id -u)" = 0 ] || { echo "This script must run as root inside WSL (wsl -u root)"; exit 1; }
    [ -x "$MKOSI/bin/mkosi" ] || { echo "Pinned mkosi is missing: $MKOSI (see dependencies.lock.json)"; exit 1; }
    case "$(findmnt -n -o FSTYPE --target "$ROOT")" in 9p|drvfs) ;; *) echo "Expected $ROOT on the Windows F: drive"; exit 1 ;; esac
}

# The loop device the work file is attached to, if it is attached at all.
#
# WSL ends an idle instance of a distribution and starts a new one for the next command,
# and the old instance can still be shutting down then, with the file system mounted. A
# plain `mount -o loop` in the new instance attaches the file to a second loop device:
# two mounts that know nothing of each other, and a damaged file system (seen on
# 2026-11-21: block bitmaps that no longer matched, an unreadable library in the Cargo
# target directory). One loop device may be mounted any number of times; so the one that
# is there is used. The old instance's attachment shows the file under another mount of
# F: (another device number, and a path without /mnt/f), which is why `mount` itself does
# not recognise it, and why it is found here by the file's inode and the end of its path.

# work_loops INODE: the loop devices of a `losetup -l -n -O NAME,BACK-INO,BACK-FILE`
# listing (on standard input) whose file is at the work file's place, one a line:
# "DEVICE same" where it is the work file (its inode), "DEVICE other" where it is another
# file there (the work file was replaced while the old one was still attached).
work_loops() {
    awk -v inode="$1" -v tail="${STORE#/mnt/f}/work.ext4" '
        length($3) >= length(tail) && substr($3, length($3) - length(tail) + 1) == tail {
            print $1, ($2 == inode ? "same" : "other")
        }'
}

# first_loop KIND: the first device of that kind in a `work_loops` listing (on standard
# input).
first_loop() {
    awk -v kind="$1" '!found && $2 == kind { print $1; found = 1 }'
}

# The loop device the work file is attached to, if it is attached.
work_loop_device() {
    local inode
    inode=$(stat -c %i "$STORE/work.ext4" 2>/dev/null) || return 0
    { losetup -l -n -O NAME,BACK-INO,BACK-FILE 2>/dev/null || true; } | work_loops "$inode" | first_loop same
}

# A Linux root filesystem cannot be assembled on DrvFS, and Cargo's target
# directory is far faster on ext4, so both live in one ext4 file stored on F:.
mount_work() {
    mkdir -p "$STORE" "$WORK"
    # One mount at a time: two commands started together must not both attach the file.
    # (The lock is this instance's; an instance that is going away starts no command.)
    exec 9>"/run/amityos-image.lock"
    flock -w 300 9 || { echo "Another command has been mounting the work filesystem for five minutes"; exit 1; }
    if ! mountpoint -q "$WORK"; then
        if [ ! -f "$STORE/work.ext4" ]; then
            truncate -s "${WORK_GIB}G" "$STORE/work.ext4"
            mkfs.ext4 -q -F -m 0 -E lazy_itable_init=1,lazy_journal_init=1,nodiscard "$STORE/work.ext4"
        fi
        # The device of an instance that is going away can be detached while it is being
        # mounted here; then there is none, and the file is attached anew.
        local inode listing device other attempt problem=
        inode=$(stat -c %i "$STORE/work.ext4")
        for attempt in 1 2 3 4 5 6 7 8 9 10; do
            listing=$({ losetup -l -n -O NAME,BACK-INO,BACK-FILE 2>/dev/null || true; } | work_loops "$inode")
            device=$(printf '%s\n' "$listing" | first_loop same)
            other=$(printf '%s\n' "$listing" | first_loop other)
            if [ -n "$device" ]; then
                problem=$(mount -o noatime "$device" "$WORK" 2>&1) && break
            elif [ -n "$other" ]; then
                # Not known to be the same file: attaching the work file beside it could be
                # the second attachment that this is here to prevent.
                echo "A loop device ($other) has another file attached at the work file's place"
                echo "($STORE/work.ext4 was replaced while the old one was in use, or is seen with another inode)."
                echo "Not mounting. Detach it (losetup -d $other) or shut WSL down (wsl --shutdown), then try again."
                exit 1
            else
                problem=$(mount -o loop,noatime "$STORE/work.ext4" "$WORK" 2>&1) && break
            fi
            sleep 3
        done
        mountpoint -q "$WORK" || { echo "The work filesystem could not be mounted: $STORE/work.ext4${problem:+ ($problem)}"; exit 1; }
    fi
    flock -u 9
    exec 9>&-
    mkdir -p "$WORK"/{out,workspace,cache/incremental,cache/packages,tmp,home}
}

# sync_config SOURCE_DIR DEST_DIR: copy an mkosi configuration onto the work
# filesystem with normal permissions (DrvFS shows every file as 0777 and owned
# by the WSL user), keeping mkosi's tools tree in DEST_DIR.
sync_config() {
    local source=$1 dest=$2 stage="$WORK/config-stage"
    rm -rf "$stage"
    mkdir -p "$stage" "$dest"
    (cd "$source" && tar --exclude=./out --exclude=./README.md -cf - .) | tar -C "$stage" --no-same-owner --no-same-permissions -xf -
    find "$stage" -type d -exec chmod 755 {} +
    find "$stage" -type f -exec chmod 644 {} +
    while IFS= read -r -d '' file; do
        if [ "$(head -c 2 "$file")" = '#!' ]; then chmod 755 "$file"; fi
    done < <(find "$stage" -type f -print0)
    chown -R root:root "$stage"
    find "$dest" -mindepth 1 -maxdepth 1 ! -name 'mkosi.tools*' -exec rm -rf {} +
    cp -a "$stage/." "$dest/"
    rm -rf "$stage"
}

# run_mkosi ARGS...: run mkosi in the current directory. WSL's /etc/resolv.conf
# is a symlink into /mnt/wsl, which does not exist in mkosi's sandbox, so name
# resolution fails there. mkosi therefore runs in a private mount namespace
# where /etc is an overlay (upper layer on the work filesystem) and resolv.conf
# is a regular file. The WSL system itself is not changed.
run_mkosi() {
    rm -rf "$WORK/etc-upper" "$WORK/etc-work"
    mkdir -p "$WORK/etc-upper" "$WORK/etc-work"
    local resolv
    resolv=$(readlink -f /etc/resolv.conf)
    [ -s "$resolv" ] || { echo "No usable resolver configuration at $resolv"; exit 1; }
    HOME="$WORK/home" XDG_CACHE_HOME="$WORK/cache" TMPDIR="$WORK/tmp" PYTHONDONTWRITEBYTECODE=1 \
    MKOSI="$MKOSI" WORK="$WORK" RESOLV="$resolv" \
    unshare --mount --propagation private bash -euo pipefail -c '
        mount -t overlay overlay -o "lowerdir=/etc,upperdir=$WORK/etc-upper,workdir=$WORK/etc-work" /etc
        rm -f /etc/resolv.conf
        cat "$RESOLV" > /etc/resolv.conf
        exec "$MKOSI/bin/mkosi" "$@"
    ' mkosi "$@"
}
