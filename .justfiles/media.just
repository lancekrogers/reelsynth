# The README's media, made with no window and no sound device.

# Paint the README's pictures and films offscreen into <dir>, then write assets/ and docs/media/
media dir:
    #!/usr/bin/env bash
    set -euo pipefail
    raw="{{dir}}"
    mkdir -p "$raw" assets/steps assets/features assets/learn docs/media
    REELSYNTH_MEDIA_DIR="$raw" cargo test -q -p reel-app --test media -- --ignored
    gif='split[a][b];[a]palettegen=max_colors=96:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle'
    ffmpeg -loglevel error -y -framerate 20 -i "$raw/hero/f%05d.png" -vf "$gif" assets/hero.gif
    ffmpeg -loglevel error -y -framerate 20 -i "$raw/hero/f%05d.png" -i "$raw/hero/sound.wav" \
        -c:v libx264 -pix_fmt yuv420p -crf 24 -c:a aac -b:a 128k -shortest docs/media/hero.mp4
    ffmpeg -loglevel error -y -framerate 30 -i "$raw/song/f%05d.png" -i "$raw/song/sound.wav" \
        -c:v libx264 -pix_fmt yuv420p -crf 26 -c:a aac -b:a 128k -shortest docs/media/first-song.mp4
    cp "$raw"/steps/*.png assets/steps/
    cp "$raw"/features/*.png assets/features/
    cp "$raw"/learn/*.png assets/learn/
    du -ch assets/hero.gif assets/steps assets/features assets/learn docs/media | tail -1

# Film a piece built track by track by touch, into <dir>: frames, captions and tune.wav
media-tune dir:
    mkdir -p "{{dir}}"
    REELSYNTH_MEDIA_DIR="{{dir}}" cargo test --release -q -p reel-app --test media_tune -- --ignored --nocapture
