# Demo media

`demo-advanced-query.mp4` is the full-quality demo; `demo-advanced-query.gif`
is the autoplaying version shown in the main README (GitHub never autoplays
video). To regenerate both from a new screen recording (`recording.mov`):

```bash
# Web-friendly MP4: 1280 px wide, 30 fps, no audio
ffmpeg -i recording.mov -an -vf "scale=1280:-2,fps=30" -c:v libx264 -preset slow \
  -crf 26 -pix_fmt yuv420p -movflags +faststart demo-advanced-query.mp4

# Autoplaying GIF: 1.5x speed, 10 fps, 960 px, 96-colour palette (~5 MB)
ffmpeg -i demo-advanced-query.mp4 -vf "setpts=PTS/1.5,fps=10,scale=960:-1:flags=lanczos,\
split[a][b];[a]palettegen=max_colors=96:stats_mode=diff[p];\
[b][p]paletteuse=dither=none:diff_mode=rectangle" -loop 0 demo-advanced-query.gif
```

Keep the GIF under 10 MB: GitHub won't render larger images inline.
