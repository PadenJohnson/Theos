#!/bin/bash
# Films and streams of a few thousand bytes, for `bravotest media` and for the questions
# `bravotest questions` picks: a question has the whole file written into it (docs/development.md,
# "asked deeper"). Made with FFmpeg, every way it packs them that Theos reads; they're kept
# here as they came out, so that every computer asks the same. Run again only for more.
cd "$(dirname "$0")" || exit 1
film() { # name, then FFmpeg's arguments after the inputs (SECS and RATE: others than these)
    local name=$1; shift
    ffmpeg -hide_banner -loglevel error -y -f lavfi -i "testsrc2=size=32x32:rate=${RATE:-5}:d=${SECS:-1.2}" \
        -f lavfi -i "sine=frequency=440:sample_rate=${HZ:-8000}:duration=${SECS:-1.2}" -fflags +bitexact -flags:v +bitexact -flags:a +bitexact -map_metadata -1 "$@" "$name" || echo "make.sh: FFmpeg wouldn't write $name" >&2
}
h264="-c:v libx264 -preset ultrafast -qp 45 -g 3 -bsf:v filter_units=remove_types=6"
# (x264 with pictures that are shown in another order than they come in.)
late="-c:v libx264 -preset veryfast -qp 45 -g 6 -bf 2 -b_strategy 0 -bsf:v filter_units=remove_types=6"
mpeg2="-c:v mpeg2video -q:v 31 -g 3"
aac="-c:a aac -b:a 8k -ac 1"; mp2="-c:a mp2 -b:a 8k -ac 1 -ar 16000"
film plain.mp4 $h264 $aac
film late.mp4 $late $aac -movflags +faststart
film pieces.mp4 $h264 $aac -movflags frag_keyframe+empty_moov+default_base_moof
SECS=0.6 film mpeg4.mov -c:v mpeg4 -q:v 31 -g 2 -c:a pcm_mulaw -ar 8000
film phone.3gp -c:v mpeg4 -q:v 31 -g 3 $aac
film song.m4a -vn $aac
film plain.mkv $late $aac
film live.mkv $h264 -c:a libmp3lame -b:a 8k -ar 8000 -live 1
film plain.webm -c:v libvpx-vp9 -b:v 4k -g 3 -c:a libopus -b:a 6k
film flac.mka -vn -c:a flac -frame_size 1152
film plain.avi -c:v mpeg4 -q:v 31 -g 3 -c:a libmp3lame -b:a 8k -ar 8000
SECS=0.6 film plain-sound.avi $h264 -c:a pcm_u8 -ar 8000
HZ=16000 film plain.ts $mpeg2 $mp2 -f mpegts
film h264.ts $late -c:a aac -b:a 8k -ac 1 -f mpegts
film silent.ts $mpeg2 -an -f mpegts
HZ=48000 film blu-ray.m2ts $h264 -c:a ac3 -b:a 32k -ac 1 -f mpegts -mpegts_m2ts_mode 1
HZ=16000 film sound.ts -vn $mp2 -f mpegts
HZ=16000 film plain.mpg $mpeg2 $mp2 -f vob
HZ=44100 film mpeg1.mpg -c:v mpeg1video -r 25 -q:v 31 -g 3 -c:a mp2 -b:a 32k -ac 1 -t 0.3 -f mpeg
HZ=48000 film dvd.vob $mpeg2 -c:a ac3 -b:a 32k -ac 1 -f dvd
film h264.mpg $h264 -an -f vob
film short.ogv -c:v libtheora -q:v 0 -g 3 -an
ls -l | awk '{print $5, $9}'
