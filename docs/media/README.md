# Media

Source assets for the public landing page. `npm run build:vercel` copies them
into the deployable `vercel/` folder.

| File | Description |
|---|---|
| `YazNot-Tanitim.mp4` | 37-second Turkish silent film, 1920×1080, H.264 |
| `YazNot-Tanitim-Kapak.png` | Turkish poster used by the site player |
| `YazNot-Tanitim-EN.mp4` | 37-second English silent film, same scenes and timing |
| `YazNot-Tanitim-EN-Kapak.png` | English poster |

Both films use the same scenes, layout and timing; only the language changes.
They are intentionally silent; all narration is on-screen text. The writing and
syncing scenes show the real interface with a demo account
(`ornek@example.com`) and no personal data. The speech scene is a motion
graphic (waveform and a transcribed line), not a screen capture.

## Regenerating

```bash
python scripts/promo/render_film.py            # both languages
python scripts/promo/render_film.py --stills   # preview PNG frames
```

The script needs Python 3.9+, Pillow, numpy and imageio-ffmpeg, which supplies
the H.264 encoder:

```bash
pip install pillow numpy imageio-ffmpeg
```

It reads the screenshots in `vercel/` and writes the films there. The type is
set in the Windows system fonts (Georgia, Segoe UI, Consolas), so run it on
Windows. Copy the result into `docs/media/` to keep the source assets in step.

The Duyu-small credit is kept in [ACKNOWLEDGEMENTS.md](../../ACKNOWLEDGEMENTS.md)
and in the app's licence notices. It is not repeated as a footer on the landing
page.
