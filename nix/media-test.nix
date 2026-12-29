# Converts one short file of each kind with the media worker and its own ffmpeg, inside its
# sandbox, like apps/media-worker/tests/image.sh does with the Docker image.
{
  runCommand,
  ffmpeg-full,
  services,
  ffmpeg,
}:
runCommand "cyex-tv-media-test"
  {
    nativeBuildInputs = [ ffmpeg-full ];
    env = {
      CYEX_TV_FFMPEG = "${ffmpeg}/bin/ffmpeg";
      CYEX_TV_FFPROBE = "${ffmpeg}/bin/ffprobe";
    };
  }
  ''
    moving="testsrc2=s=1280x720:r=10:d=1"
    try() {
      local name=$1 ext=$2 expect=$3
      shift 3
      mkdir $name
      ffmpeg -v error -nostdin -y "$@" $name/made.$ext
      mv $name/made.$ext $name/input
      ${services}/bin/cyex-tv-media-worker convert $name
      test -s $name/$expect
      echo "$name: ok"
    }
    try h264 mp4 720.mp4 -f lavfi -i "$moving" -f lavfi -i sine=d=1 -c:v libx264 -pix_fmt yuv420p -c:a aac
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
    touch $out
  ''
