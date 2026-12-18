#!/bin/sh
# Installs the piq command on macOS and Linux:
#
#   curl -fsSL https://raw.githubusercontent.com/djgrant/piq/main/install.sh | sh
#
# PIQ_VERSION      The version to install, such as 1.0.0. Default: the latest
# PIQ_INSTALL_DIR  Where to put the command. Default: ~/.local/bin
set -eu

fail() {
  echo "piq: $1" >&2
  exit 1
}

# In a function, so that a download that stops half way does not run
main() {
  case $(uname -s) in
    Darwin) os=darwin ;;
    Linux) os=linux ;;
    *) fail "there is no build for $(uname -s). On Windows, use install.ps1" ;;
  esac
  case $(uname -m) in
    arm64 | aarch64) cpu=arm64 ;;
    x86_64 | amd64) cpu=x64 ;;
    *) fail "there is no build for $(uname -m)" ;;
  esac
  # A shell in Rosetta reports an Intel processor
  if [ "$os-$cpu" = darwin-x64 ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ]; then
    cpu=arm64
  fi
  if [ "$os" = linux ] && ls /lib/ld-musl-* >/dev/null 2>&1; then
    fail "there is no build for Linux systems that use musl, such as Alpine"
  fi

  releases=https://github.com/djgrant/piq/releases
  if [ -n "${PIQ_VERSION:-}" ]; then
    url=$releases/download/v${PIQ_VERSION#v}
  else
    url=$releases/latest/download
  fi
  # For tests
  url=${PIQ_DOWNLOAD_URL:-$url}
  dir=${PIQ_INSTALL_DIR:-$HOME/.local/bin}
  archive=piq-$os-$cpu.tar.gz

  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  curl -fsSL "$url/$archive" -o "$tmp/$archive" || fail "cannot download $url/$archive"
  curl -fsSL "$url/checksums.txt" -o "$tmp/checksums.txt" || fail "cannot download the checksums"

  expected=$(awk -v name="$archive" '$2 == name { print $1 }' "$tmp/checksums.txt")
  if command -v sha256sum >/dev/null; then
    actual=$(sha256sum "$tmp/$archive")
  else
    actual=$(shasum -a 256 "$tmp/$archive")
  fi
  [ -n "$expected" ] && [ "${actual%% *}" = "$expected" ] || fail "the download is damaged: its checksum is wrong"

  tar -xzf "$tmp/$archive" -C "$tmp"
  mkdir -p "$dir"
  # Renamed into place, as overwriting a running program can break it
  mv "$tmp/piq" "$dir/.piq.$$"
  mv -f "$dir/.piq.$$" "$dir/piq"
  echo "Installed piq $("$dir/piq" --version) to $dir/piq"
  case :$PATH: in
    *:"$dir":*) ;;
    *) echo "Add $dir to your PATH to run it as piq" ;;
  esac
}

main
