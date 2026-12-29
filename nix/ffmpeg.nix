# ffmpeg with only the parts the media worker uses. Keep the commit and the flags the same as in
# the Dockerfile, which explains them.
{
  stdenv,
  fetchFromGitHub,
  nasm,
  pkg-config,
  dav1d,
  libvpx,
  libwebp,
  x264,
  zimg,
  zlib,
}:
stdenv.mkDerivation {
  pname = "cyex-tv-ffmpeg";
  version = "9.0.3";
  src = fetchFromGitHub {
    owner = "FFmpeg";
    repo = "FFmpeg";
    rev = "76c070aa057b590b75343e848f8b98b03c496572";
    hash = "sha256-fUMzz2nDZoVQsm7al4Ao7RJVVRXhL/PifyRHvmvwb3A=";
  };

  nativeBuildInputs = [
    nasm
    pkg-config
  ];
  buildInputs = [
    dav1d
    libvpx
    libwebp
    x264
    zimg
    zlib
  ];
  postPatch = "patchShebangs .";
  configurePlatforms = [ ];
  dontAddStaticConfigureFlags = true;
  dontDisableStatic = true;
  configureFlags = [
    "--disable-everything"
    "--disable-autodetect"
    "--disable-network"
    "--disable-doc"
    "--disable-debug"
    "--disable-ffplay"
    "--enable-gpl"
    "--enable-zlib"
    "--enable-libdav1d"
    "--enable-libvpx"
    "--enable-libwebp"
    "--enable-libx264"
    "--enable-libzimg"
    "--enable-protocol=file,pipe"
    "--enable-demuxer=mov,matroska,gif,apng,webp_anim"
    "--enable-demuxer=image_png_pipe,image_jpeg_pipe,image_webp_pipe"
    "--enable-decoder=h264,hevc,vp8,vp9,libdav1d,libvpx_vp8,libvpx_vp9"
    "--enable-decoder=gif,png,apng,mjpeg,webp,webp_anim"
    "--enable-parser=h264,hevc,vp8,vp9,av1,gif,png,mjpeg,webp"
    "--enable-encoder=libx264,libwebp,wrapped_avframe"
    "--enable-muxer=mp4,webp,null"
    "--enable-filter=fps,trim,scale,zscale,tonemap,format,setsar,setparams,premultiply"
    "--enable-filter=select,tile,signalstats,photosensitivity,metadata"
    "--enable-filter=transpose,hflip,vflip,rotate"
  ];
  enableParallelBuilding = true;
}
