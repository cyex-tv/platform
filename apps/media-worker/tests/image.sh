#!/usr/bin/env bash
# Converts one short file of each kind with a built media worker image, locked down as in
# production. The image's ffmpeg has only the parts the worker needs, so this is what notices a
# missing one. Needs docker, and an ordinary ffmpeg to make the files.
#   apps/media-worker/tests/image.sh cyex-tv-media-worker:ci
set -euo pipefail
image=$1
work=$(mktemp -d)
moving="testsrc2=s=1280x720:r=10:d=1"

# try NAME EXTENSION EXPECTED-FILE FFMPEG-ARGS..
try() {
    local name=$1 file="$work/$1/made.$2" expect=$3 out
    shift 3
    mkdir "$work/$name"
    chmod 777 "$work/$name"
    ffmpeg -v error -nostdin -y "$@" "$file"
    mv "$file" "$work/$name/input"
    out=$(docker run --rm --network none --read-only --cap-drop ALL \
        --security-opt no-new-privileges -v "$work/$name:/job" "$image" convert /job 2>&1) \
        || { echo "$name failed: $out"; exit 1; }
    [ -s "$work/$name/$expect" ] || { echo "$name has no $expect: $out"; exit 1; }
    echo "$name: ok"
}

try h264 mp4 720.mp4 -f lavfi -i "$moving" -f lavfi -i sine=d=1 -c:v libx264 -pix_fmt yuv420p -c:a aac
try turned mov 720.mp4 -f lavfi -i testsrc2=s=720x1280:r=10:d=1 -c:v libx264 -pix_fmt yuv420p
try hevc-hdr mp4 720.mp4 -f lavfi -i "$moving" -c:v libx265 -pix_fmt yuv420p10le -tag:v hvc1 \
    -x265-params log-level=error -color_trc smpte2084 -color_primaries bt2020 -colorspace bt2020nc
try av1 mp4 720.mp4 -f lavfi -i "$moving" -c:v libaom-av1 -cpu-used 8 -pix_fmt yuv420p
try vp8 webm 720.mp4 -f lavfi -i "$moving" -c:v libvpx
try vp9-alpha webm 720.mp4 -f lavfi -i "$moving,format=yuva420p" -c:v libvpx-vp9
try gif gif 720.mp4 -f lavfi -i "$moving"
try apng png 720.mp4 -f lavfi -i "$moving" -c:v apng -f apng
try webp-moving webp 720.mp4 -f lavfi -i "$moving" -c:v libwebp_anim
try png png poster.webp -f lavfi -i "$moving" -frames:v 1
try jpeg jpg poster.webp -f lavfi -i "$moving" -frames:v 1
try webp webp poster.webp -f lavfi -i "$moving" -frames:v 1
