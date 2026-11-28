#!/usr/bin/env bash
# Own (owner request 2026-11-20, BUGS #118): sample backdrop files made only from ffmpeg's own generators (no footage,
# nothing of anyone else's): a looping 720p H.264 MP4, a looping GIF and a still JPEG, to try the backdrop picker's
# "Arquivo…" with. They are not shipped with the app (its templates are drawn by it).
# tools/backdrop-clips.sh <out folder>. Needs ffmpeg on PATH.
set -e
OUT="${1:?out folder}"
mkdir -p "$OUT"
# Glow: slow gradients in the logo's colours, played forward then backward, so the loop has no seam (8 s, ~0.3 MB).
ffmpeg -v error -y -f lavfi -i "gradients=s=1280x720:r=30:d=4:speed=0.012:nb_colors=3:c0=0x0a84ff:c1=0x8109ca:c2=0x130013:seed=7" \
  -filter_complex "[0]split[a][b];[b]reverse[r];[a][r]concat=n=2:v=1" -c:v libx264 -pix_fmt yuv420p -crf 30 -an "$OUT/glow.mp4"
# Cells: Conway's life on a small plum board (6 s at 12 frames a second).
ffmpeg -v error -y -t 6 -f lavfi -i "life=s=320x180:r=12:ratio=0.08:mold=25:life_color=#f83abd:death_color=#130013:mold_color=#340121:seed=3" \
  -filter_complex "[0]split[a][b];[a]palettegen=max_colors=32[p];[b][p]paletteuse" -loop 0 "$OUT/cells.gif"
# Still: a radial gradient.
ffmpeg -v error -y -f lavfi -i "gradients=s=1600x900:type=radial:nb_colors=3:c0=0x2bb3a3:c1=0x0f1720:c2=0x766cc4:seed=11" -frames:v 1 "$OUT/still.jpg"
ls -l "$OUT"
