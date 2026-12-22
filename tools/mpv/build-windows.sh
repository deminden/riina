#!/usr/bin/env bash
set -Eeuo pipefail

# Build from a fixed recipe revision and record exact source references for the
# binary. Source remains available from the pinned public repositories.
readonly BUILDER_REVISION='b2856ee6deed6957380b32465f359e67f67fafd8'
readonly BUILD_IMAGE='ghcr.io/shinchiro/archlinux@sha256:eb6fa66bafe02c19ce52a3464342130b1210176ac6aff49265d9aef1772994eb'
readonly MPV_REVISION='b0841e8c4d156b8403dc1876c4cbd9011eb583f3' # mpv 0.42.0
readonly FFMPEG_REVISION='ec9f725bd4cca8df985ee93288e91cff09b330d5'
# This libvpl revision includes the MinGW string fix required by the builder.
readonly LIBVPL_REVISION='ec718e8ede859f16d29c3cdeba3a3025031bc83d'
readonly FONTCONFIG_REVISION='9564f0d1d00c46dc32bbbe4abcd6d71200786173'
readonly OPENSSL_REVISION='d8bf6cdd4849925c30e4f1911c7acb49cb34b702'
readonly CURL_REVISION='01346829096c61b372692f6dc43ffa778c6caccd' # curl 8.22.0
readonly REPO_ROOT="$PWD"
readonly WORK_ROOT="${RUNNER_TEMP:-$PWD}/riina-native-build"
readonly BUILDER="$WORK_ROOT/mpv-winbuild-cmake"
readonly BUILD_GIT_CONFIG="$WORK_ROOT/gitconfig"
readonly SOURCE_INDEX_ROOT="$WORK_ROOT/source-index"

print_build_failure() {
  local status="$1"
  local command="$2"
  trap - ERR
  local diagnostics="$REPO_ROOT/native-build-failure.log"
  {
    echo "Native engine build failed with exit code $status while running: $command"
    echo "Recent dependency build logs:"
    if [[ -d "$BUILDER/build_x86_64/packages" ]]; then
      find "$BUILDER/build_x86_64/packages" -type f \
        \( -name '*-configure-err.log' -o -name '*-configure-out.log' \
           -o -name '*-build-err.log' -o -name '*-build-out.log' \) -size +0c \
        -printf '%T@ %p\0' \
        | sort -z -nr | head -z -n 24 | cut -z -d' ' -f2- \
        | while IFS= read -r -d '' log; do
            echo "--- $log ---"
            tail -n 100 "$log"
          done
    fi
  } > "$diagnostics" 2>&1 || true
  cat "$diagnostics" >&2
  exit "$status"
}
trap 'print_build_failure "$?" "$BASH_COMMAND"' ERR

test "${RIINA_BUILD_IMAGE:-$BUILD_IMAGE}" = "$BUILD_IMAGE"

# ExternalProject applies dependency patches in multiple Ninja phases. Git am
# needs an identity each time it creates the patch commit, including during mpv.
run_ninja() {
  GIT_COMMITTER_NAME='Riina native build' \
    GIT_COMMITTER_EMAIL='native-build@riina.invalid' \
    ninja "$@"
}

rm -f "$REPO_ROOT/native-build-failure.log"
rm -rf "$WORK_ROOT" "$SOURCE_INDEX_ROOT"
mkdir -p "$WORK_ROOT"
# Git am runs inside nested ExternalProject subprocesses. Persist this identity
# only for this CI build so those processes do not depend on runner user settings.
git config --file "$BUILD_GIT_CONFIG" user.name 'Riina native build'
git config --file "$BUILD_GIT_CONFIG" user.email 'native-build@riina.invalid'
export GIT_CONFIG_GLOBAL="$BUILD_GIT_CONFIG"
git clone --filter=blob:none https://github.com/shinchiro/mpv-winbuild-cmake.git "$BUILDER"
git -C "$BUILDER" checkout --detach "$BUILDER_REVISION"
git -C "$BUILDER" apply "$PWD/tools/mpv/remove-x264.patch"
git -C "$BUILDER" apply "$PWD/tools/mpv/pin-curl.patch"
git -C "$BUILDER" apply "$PWD/tools/mpv/native-bootstrap.patch"

cd "$BUILDER"
cmake \
  -DTARGET_ARCH=x86_64-w64-mingw32 \
  -DCOMPILER_TOOLCHAIN=clang \
  -DCMAKE_INSTALL_PREFIX="$BUILDER/clang_root" \
  -DMINGW_INSTALL_PREFIX="$BUILDER/build_x86_64/x86_64-w64-mingw32" \
  -DSINGLE_SOURCE_LOCATION="$BUILDER/src_packages" \
  -DRUSTUP_LOCATION="$BUILDER/clang_root/install_rustup" \
  -DRIINA_MPV_REVISION="$MPV_REVISION" \
  -DRIINA_FFMPEG_REVISION="$FFMPEG_REVISION" \
  -DRIINA_LIBVPL_REVISION="$LIBVPL_REVISION" \
  -DRIINA_FONTCONFIG_REVISION="$FONTCONFIG_REVISION" \
  -DENABLE_CCACHE=ON \
  -DCLANG_PACKAGES_LTO=ON \
  -G Ninja --fresh -B build_x86_64 -S .
run_ninja -C build_x86_64 download
run_ninja -C build_x86_64 update
mpv_source="$BUILDER/src_packages/mpv"
test "$(git -C "$mpv_source" remote get-url origin)" = 'https://github.com/mpv-player/mpv.git'
test "$(git -C "$mpv_source" rev-parse HEAD)" = "$MPV_REVISION"

# Both dependencies are used by mpv but omitted from upstream's download/update
# aggregate. The bootstrap patch fetches them before source capture. Require a
# real curl checkout: otherwise Git searches upward and uses the builder's origin.
test -d "$BUILDER/src_packages/curl/.git"
test -d "$BUILDER/src_packages/libsixel/.git"
test "$(git -C "$BUILDER/src_packages/curl" remote get-url origin)" = 'https://github.com/curl/curl.git'
test "$(git -C "$BUILDER/src_packages/curl" rev-parse HEAD)" = "$CURL_REVISION"
test "$(git -C "$BUILDER/src_packages/ffmpeg" rev-parse HEAD)" = "$FFMPEG_REVISION"
test "$(git -C "$BUILDER/src_packages/libvpl" rev-parse HEAD)" = "$LIBVPL_REVISION"
test "$(git -C "$BUILDER/src_packages/fontconfig" rev-parse HEAD)" = "$FONTCONFIG_REVISION"

# Fetch toolchain sources before restoring a captured source set. Otherwise the
# rebuild would compile a fresh toolchain before checking its locked revisions.
run_ninja -C build_x86_64 llvm-download mingw-w64-download cppwinrt-download

if [[ -n "${RIINA_NATIVE_SOURCE_ROOT:-}" ]]; then
  # Rebuilds can restore the captured repositories after CMake's fetch phase,
  # then check every locked revision and file before compiling the engine.
  rm -rf "$BUILDER/src_packages"
  mkdir -p "$BUILDER/src_packages"
  cp -a "$RIINA_NATIVE_SOURCE_ROOT/." "$BUILDER/src_packages/"
  while IFS=$'\t' read -r record first second third; do
    case "$record" in
      source_revision)
        # The archive records the original revision but omits redundant Git
        # history. Recreate a local snapshot repo so pinned patch steps work.
        repository="$BUILDER/$first"
        test -d "$repository"
        if [[ "$first" == 'src_packages/curl' ]]; then test "$third" = "$CURL_REVISION"; fi
        if [[ "$first" == 'src_packages/openssl' ]]; then test "$third" = "$OPENSSL_REVISION"; fi
        if [[ "$first" == 'src_packages/mpv' ]]; then test "$third" = "$MPV_REVISION"; fi
        if [[ "$first" == 'src_packages/ffmpeg' ]]; then test "$third" = "$FFMPEG_REVISION"; fi
        if [[ "$first" == 'src_packages/libvpl' ]]; then test "$third" = "$LIBVPL_REVISION"; fi
        if [[ "$first" == 'src_packages/fontconfig' ]]; then test "$third" = "$FONTCONFIG_REVISION"; fi
        git init -q "$repository"
        git -C "$repository" config user.name 'Riina source snapshot'
        git -C "$repository" config user.email 'source-snapshot@riina.invalid'
        git -C "$repository" add --all --force
        git -C "$repository" commit --allow-empty -q -m "Captured source snapshot $third"
        ;;
      source_sha256)
        test "$(sha256sum "$BUILDER/$first" | cut -d' ' -f1)" = "$second"
        ;;
      source_symlink)
        test -L "$BUILDER/$first"
        test "$(readlink "$BUILDER/$first")" = "$second"
        ;;
    esac
  done < "$RIINA_NATIVE_SOURCE_ROOT/../SOURCE-MANIFEST.tsv"
fi


# The mpv target does not bootstrap the selected cross-toolchain. The pinned
# builder documents these as explicit build targets; in particular, skipping
# llvm leaves the clang wrapper pointing at a nonexistent clang executable.
run_ninja -C build_x86_64 llvm
run_ninja -C build_x86_64 rustup
run_ninja -C build_x86_64 llvm-clang

# The GPLv3 package depends on OpenSSL 3's Apache-2.0 terms. Verify both the
# source revision pinned by the builder recipe and the license shipped with it.
openssl_source="$BUILDER/src_packages/openssl"
if [[ -n "${RIINA_NATIVE_SOURCE_ROOT:-}" ]]; then
  captured_openssl_revision="$(awk -F '\t' '$1 == "source_revision" && $2 == "src_packages/openssl" { print $4 }' \
    "$RIINA_NATIVE_SOURCE_ROOT/../SOURCE-MANIFEST.tsv")"
  test "$captured_openssl_revision" = "$OPENSSL_REVISION"
else
  test "$(git -C "$openssl_source" rev-parse HEAD)" = "$OPENSSL_REVISION"
fi
grep -q 'Apache License' "$openssl_source/LICENSE.txt"

# x264 is not part of the release engine or its corresponding source set.
rm -rf "$BUILDER/src_packages/x264"


# subrandr is Rust too: fetch its locked external crates before collecting its
# native license inventory and recording their source hashes.
subrandr_source="$BUILDER/src_packages/subrandr"
if [[ -z "${RIINA_NATIVE_SOURCE_ROOT:-}" ]]; then
  (cd "$subrandr_source"
    "$BUILDER/build_x86_64/exec" LD_PRELOAD= cargo vendor --locked riina-vendor > "$WORK_ROOT/subrandr-vendor.toml")
  cat "$WORK_ROOT/subrandr-vendor.toml" >> "$subrandr_source/.cargo/config.toml"
fi
test -s "$subrandr_source/Cargo.lock"
test -d "$subrandr_source/riina-vendor"

# The manifest is made after upstream's update step and before the build. It
# records the precise source states and hashes retrievable from public origins.
mkdir -p "$SOURCE_INDEX_ROOT/THIRD_PARTY_LICENSES"
"$BUILDER/build_x86_64/exec" LD_PRELOAD= python "$REPO_ROOT/scripts/package-rust-licenses.py" \
  --manifest-path "$subrandr_source/Cargo.toml" --package subrandr \
  --target x86_64-pc-windows-gnullvm \
  --output "$SOURCE_INDEX_ROOT/THIRD_PARTY_LICENSES/NATIVE_RUST"
{
  printf 'builder_revision\t%s\n' "$BUILDER_REVISION"
  printf 'curl_revision\t%s\n' "$CURL_REVISION"
  printf 'native_rust_toolchain\t%s\n' 'nightly-2026-10-10'
  printf 'x264_policy\tFFmpeg libx264 encoder disabled; built-in H.264 decoder retained\n'
  printf 'builder_patch_sha256\t%s\n' "$(sha256sum "$REPO_ROOT/tools/mpv/remove-x264.patch" | cut -d' ' -f1)"
  printf 'curl_patch_sha256\t%s\n' "$(sha256sum "$REPO_ROOT/tools/mpv/pin-curl.patch" | cut -d' ' -f1)"
  printf 'bootstrap_patch_sha256\t%s\n' "$(sha256sum "$REPO_ROOT/tools/mpv/native-bootstrap.patch" | cut -d' ' -f1)"
  printf 'field_order_patch_sha256\t%s\n' "$(sha256sum "$REPO_ROOT/tools/mpv/matroska-field-order.patch" | cut -d' ' -f1)"
  printf 'build_script_sha256\t%s\n' "$(sha256sum "$REPO_ROOT/tools/mpv/build-windows.sh" | cut -d' ' -f1)"
  printf 'container_image\t%s\n' "$BUILD_IMAGE"
  if [[ -n "${RIINA_NATIVE_SOURCE_ROOT:-}" ]]; then
    awk -F '\t' '$1 == "source_revision"' "$RIINA_NATIVE_SOURCE_ROOT/../SOURCE-MANIFEST.tsv"
  else
    while IFS= read -r -d '' gitdir; do
      repo="${gitdir%/.git}"
      rel="${repo#"$BUILDER/"}"
      printf 'source_revision\t%s\t%s\t%s\n' "$rel" "$(git -C "$repo" remote get-url origin 2>/dev/null || true)" "$(git -C "$repo" rev-parse HEAD)"
    done < <(find "$BUILDER/src_packages" -mindepth 2 -type d -name .git -print0 | sort -z)
  fi
  while IFS= read -r -d '' source; do
    relative="${source#"$BUILDER/src_packages/"}"
    case "$relative" in *$'\t'*|*$'\n'*) echo "Source path contains an unsupported tab or newline: $relative" >&2; exit 1;; esac
    printf 'source_sha256\tsrc_packages/%s\t%s\n' "$relative" "$(sha256sum "$source" | cut -d' ' -f1)"
  done < <(find "$BUILDER/src_packages" -type f ! -path '*/.git/*' -print0 | sort -z)
  while IFS= read -r -d '' source; do
    relative="${source#"$BUILDER/src_packages/"}"
    target="$(readlink "$source")"
    case "$relative$target" in *$'\t'*|*$'\n'*) echo "Source symlink contains an unsupported tab or newline: $relative" >&2; exit 1;; esac
    printf 'source_symlink\tsrc_packages/%s\t%s\n' "$relative" "$target"
  done < <(find "$BUILDER/src_packages" -type l ! -path '*/.git/*' -print0 | sort -z)
} > "$SOURCE_INDEX_ROOT/SOURCE-MANIFEST.tsv"

# Keep only the native notices with the runtime. Complete code is available at
# the immutable upstream revisions recorded in SOURCE-MANIFEST.tsv.
while IFS= read -r -d '' license_file; do
  relative="${license_file#"$BUILDER/src_packages/"}"
  destination="$SOURCE_INDEX_ROOT/THIRD_PARTY_LICENSES/$relative"
  mkdir -p "$(dirname "$destination")"
  cp "$license_file" "$destination"
done < <(find "$BUILDER/src_packages" -type f \
  \( -iname 'LICENSE*' -o -iname 'LICENCE*' -o -iname 'COPYING*' -o -iname 'NOTICE*' \) \
  ! -path '*/.git/*' -print0 | sort -z)

# Build the embedded engine and collect its development DLL output directly.
# Keep the source index on upstream bytes so the tagged patch can be replayed.
git -C "$mpv_source" apply "$REPO_ROOT/tools/mpv/matroska-field-order.patch"
run_ninja -C build_x86_64 mpv
# mpv's CLI and development outputs are separate. Riina embeds the DLL; the
# CLI packager adds unrelated SDK binaries and never supplies libmpv itself.
mapfile -t runtime_dirs < <(find "$BUILDER/build_x86_64" -mindepth 1 -maxdepth 1 -type d -name 'mpv-dev-x86_64-*' -print)
test "${#runtime_dirs[@]}" -eq 1
runtime_dir="${runtime_dirs[0]}"
test -s "$runtime_dir/libmpv-2.dll"
mkdir -p "$GITHUB_WORKSPACE/native-runtime"
python "$REPO_ROOT/scripts/check-windows-runtime.py" \
  --engine "$runtime_dir/libmpv-2.dll" \
  --search "$BUILDER/build_x86_64/x86_64-w64-mingw32/bin" \
  --package "$GITHUB_WORKSPACE/native-runtime"
cp "$SOURCE_INDEX_ROOT/SOURCE-MANIFEST.tsv" "$GITHUB_WORKSPACE/native-runtime/"
mkdir -p "$GITHUB_WORKSPACE/native-runtime/THIRD_PARTY_LICENSES"
cp -a "$SOURCE_INDEX_ROOT/THIRD_PARTY_LICENSES/." "$GITHUB_WORKSPACE/native-runtime/THIRD_PARTY_LICENSES/"
{
  printf 'path\tsha256\n'
  while IFS= read -r -d '' runtime_file; do
    printf '%s\t%s\n' "${runtime_file#"$GITHUB_WORKSPACE/native-runtime/"}" "$(sha256sum "$runtime_file" | cut -d' ' -f1)"
  done < <(find "$GITHUB_WORKSPACE/native-runtime" -type f ! -name 'RUNTIME-MANIFEST.tsv' -print0 | sort -z)
} > "$GITHUB_WORKSPACE/native-runtime/RUNTIME-MANIFEST.tsv"
