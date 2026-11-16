#!/usr/bin/env python3
"""Render the YazNot films (Turkish and English) with Pillow and ffmpeg.

The films are silent, 1920x1080, 30 fps and 37 seconds long. Each scene shows
the same real interface screenshots used by the landing page. Run:

    python scripts/promo/render_film.py            # both languages
    python scripts/promo/render_film.py --stills   # preview PNG frames

Requires Pillow, numpy and imageio-ffmpeg (for the bundled H.264 encoder).
"""

import argparse
import math
import os
import subprocess
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))
SITE = os.path.join(ROOT, 'vercel')
OUT = os.path.join(ROOT, 'vercel')

W, H = 1920, 1080
FPS = 30
DURATION = 37.0

BG = (11, 11, 12)
TEXT = (242, 237, 229)
TEXT_2 = (207, 197, 184)
MUTED = (164, 154, 141)
MUTED_2 = (127, 118, 106)
ACCENT = (223, 103, 51)
ACCENT_2 = (240, 138, 85)
TEXT_ACCENT = (236, 128, 76)
LINE = (40, 37, 33)
LINE_2 = (58, 53, 46)
PANEL = (20, 20, 22)
PANEL_2 = (15, 15, 17)

FONTS = 'C:/Windows/Fonts/'
GEORGIA = FONTS + 'georgia.ttf'
GEORGIA_ITALIC = FONTS + 'georgiai.ttf'
SANS = FONTS + 'segoeui.ttf'
SANS_SEMI = FONTS + 'segoeuisl.ttf'
SANS_BOLD = FONTS + 'segoeuib.ttf'
MONO = FONTS + 'consola.ttf'
MONO_BOLD = FONTS + 'consolab.ttf'

LEFT = 140
COL = 700
BRAND_X = 1780


_FONT_CACHE = {}


def font(path, size):
    key = (path, size)
    if key not in _FONT_CACHE:
        _FONT_CACHE[key] = ImageFont.truetype(path, size)
    return _FONT_CACHE[key]


def text_w(draw, s, f):
    box = draw.textbbox((0, 0), s, font=f)
    return box[2] - box[0]


def fit(draw, s, path, size, max_w, minimum=40):
    """Largest font size <= size whose line fits max_w."""
    while size > minimum:
        f = font(path, size)
        if text_w(draw, s, f) <= max_w:
            return f
        size -= 2
    return font(path, minimum)


def draw_spaced(draw, xy, s, f, fill, spacing=6):
    x, y = xy
    for ch in s:
        draw.text((x, y), ch, font=f, fill=fill)
        x += text_w(draw, ch, f) + spacing


def wrap(draw, s, f, max_w):
    words = s.split(' ')
    lines, cur = [], ''
    for word in words:
        probe = (cur + ' ' + word).strip()
        if text_w(draw, probe, f) <= max_w or not cur:
            cur = probe
        else:
            lines.append(cur)
            cur = word
    if cur:
        lines.append(cur)
    return lines


def draw_paragraph(draw, s, x, y, size, leading, fill, max_w):
    f = font(SANS, size)
    for line in wrap(draw, s, f, max_w):
        draw.text((x, y), line, font=f, fill=fill)
        y += leading
    return y


def bg_layer():
    canvas = Image.new('RGB', (W, H), BG)
    glow = Image.new('RGB', (W, H), BG)
    gd = ImageDraw.Draw(glow)
    gd.ellipse([(W // 2 - 900, 40), (W // 2 + 900, H + 60)], fill=(24, 22, 20))
    glow = glow.filter(ImageFilter.GaussianBlur(170))
    return Image.blend(canvas, glow, 0.5)


BG_IMG = bg_layer()


_LOGO_CACHE = {}


def logo(size):
    if size not in _LOGO_CACHE:
        mark = Image.open(os.path.join(SITE, 'logo-mark.png')).convert('RGBA')
        mark.thumbnail((size, size), Image.LANCZOS)
        _LOGO_CACHE[size] = mark
    return _LOGO_CACHE[size]


def rounded_mask(size, radius):
    mask = Image.new('L', size, 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, size[0] - 1, size[1] - 1], radius=radius, fill=255)
    return mask


def shadow(canvas, box, radius, blur=34, alpha=190):
    layer = Image.new('RGBA', (W, H), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    d.rounded_rectangle(box, radius=radius, fill=(0, 0, 0, alpha))
    layer = layer.filter(ImageFilter.GaussianBlur(blur))
    return Image.alpha_composite(canvas.convert('RGBA'), layer).convert('RGB')


def screenshot_window(canvas, path, x, y, width, radius=16):
    shot = Image.open(path).convert('RGB')
    height = int(shot.height * width / shot.width)
    shot = shot.resize((width, height), Image.LANCZOS)
    canvas = shadow(canvas, [x - 12, y + 22, x + width + 12, y + height + 34], radius + 6)
    mask = rounded_mask((width, height), radius)
    canvas.paste(shot, (x, y), mask)
    ImageDraw.Draw(canvas).rounded_rectangle(
        [x, y, x + width - 1, y + height - 1], radius=radius, outline=LINE_2, width=2)
    return canvas


def draw_brand(canvas):
    mark = logo(44)
    x = BRAND_X - 372
    canvas.paste(mark, (x, 62), mark)
    d = ImageDraw.Draw(canvas)
    d.text((x + 58, 66), 'YazNot', font=font(SANS_SEMI, 30), fill=TEXT)
    d.text((x + 58 + 112, 75), '/ 1.0', font=font(MONO, 19), fill=MUTED_2)
    return canvas


def draw_label(draw, num, label, y=296):
    d = draw
    d.text((LEFT, y), num, font=font(MONO_BOLD, 22), fill=ACCENT_2)
    draw_spaced(d, (LEFT + 74, y), label, font(MONO, 22), MUTED_2, spacing=5)


def draw_big(draw, lines, y, size, max_w=COL, styles=None):
    styles = styles or [(GEORGIA, TEXT)] * len(lines)
    while size > 40:
        widths = [text_w(draw, line, font(styles[i][0], size)) for i, line in enumerate(lines)]
        if max(widths) <= max_w:
            break
        size -= 2
    for i, line in enumerate(lines):
        path, color = styles[i]
        f = font(path, size)
        draw.text((LEFT, y), line, font=f, fill=color)
        y += int(size * 1.02)
    return y


def speech_panel(canvas, cfg):
    d = ImageDraw.Draw(canvas)
    box = [900, 246, 1780, 848]
    canvas = shadow(canvas, [box[0] - 10, box[1] + 18, box[2] + 10, box[3] + 30], 24)
    d = ImageDraw.Draw(canvas)
    d.rounded_rectangle(box, radius=20, fill=PANEL, outline=LINE_2, width=2)

    d.rounded_rectangle([944, 292, 958, 306], radius=7, fill=ACCENT)
    d.text((972, 289), cfg['record'], font=font(MONO, 17), fill=TEXT_2)

    d.text((944, 632), cfg['transcript_label'], font=font(MONO, 15), fill=MUTED_2)
    d.rounded_rectangle([940, 668, 1740, 792], radius=12, fill=PANEL_2, outline=LINE, width=1)

    d.text((944, 806), cfg['model'], font=font(MONO, 15), fill=MUTED_2)
    return canvas


def waveform(canvas, t, cfg):
    d = ImageDraw.Draw(canvas)
    n = 60
    x0, x1 = 944, 1736
    step = (x1 - x0) / n
    for i in range(n):
        edge = math.sin(math.pi * (i + 0.5) / n) ** 0.55
        wobble = 0.55 + 0.45 * math.sin(t * 2.3 + i * 0.37)
        height = 14 + abs(math.sin(t * 3.4 + i * 0.52)) * 118 * edge * wobble
        cx = x0 + step * (i + 0.5)
        d.rounded_rectangle(
            [cx - 4, 520 - height / 2, cx + 4, 520 + height / 2],
            radius=4, fill=ACCENT)

    d.text((1660, 289), cfg['clock'].format(sec=max(0, int(t - cfg['start']))),
           font=font(MONO, 17), fill=MUTED_2)


def draw_transcript(canvas, t, cfg):
    d = ImageDraw.Draw(canvas)
    f = font(SANS, 26)
    lines = cfg['transcript_lines']
    total = sum(len(line) for line in lines)
    progress = min(1.0, max(0.0, (t - cfg['type_start']) / cfg['type_dur']))
    remaining = int(total * progress)
    y = 690
    for line in lines:
        if remaining <= 0:
            break
        shown = line[:remaining]
        remaining -= len(line)
        d.text((964, y), shown, font=f, fill=TEXT_2)
        y += 40


def closing(canvas, cfg):
    d = ImageDraw.Draw(canvas)
    mark = logo(88)
    canvas.paste(mark, ((W - mark.width) // 2, 300), mark)
    d = ImageDraw.Draw(canvas)
    f = font(GEORGIA, 92)
    name = 'YazNot'
    d.text(((W - text_w(d, name, f)) / 2, 408), name, font=f, fill=TEXT)
    f2 = font(GEORGIA_ITALIC, 46)
    line = cfg['closing']
    d.text(((W - text_w(d, line, f2)) / 2, 556), line, font=f2, fill=TEXT_ACCENT)
    meta_f = font(MONO, 19)
    d.text(((W - text_w(d, cfg['meta'], meta_f)) / 2, 690), cfg['meta'], font=meta_f, fill=MUTED_2)
    return canvas


def title_scene(cfg):
    canvas = BG_IMG.copy()
    d = ImageDraw.Draw(canvas)
    draw_label(d, cfg['label_num'], cfg['label'])
    y = draw_big(d, cfg['big'], 380, 96,
                 styles=[(GEORGIA, TEXT), (GEORGIA_ITALIC, TEXT_ACCENT)])
    y += 26
    draw_paragraph(d, cfg['sub'], LEFT, y, 30, 46, MUTED, 640)

    mark = logo(320)
    dim = mark.copy()
    alpha = dim.split()[3].point(lambda a: int(a * 0.15))
    dim.putalpha(alpha)
    canvas.paste(dim, (1390, 372), dim)
    return canvas


def write_scene(cfg, shot):
    canvas = BG_IMG.copy()
    d = ImageDraw.Draw(canvas)
    draw_label(d, cfg['label_num'], cfg['label'])
    y = draw_big(d, cfg['big'], 380, 84)
    y += 30
    draw_paragraph(d, cfg['sub'], LEFT, y, 30, 46, MUTED, 640)
    return screenshot_window(canvas, shot, 900, 246, 840)


def speak_scene(cfg, speech):
    canvas = BG_IMG.copy()
    d = ImageDraw.Draw(canvas)
    draw_label(d, cfg['label_num'], cfg['label'])
    y = draw_big(d, cfg['big'], 380, 84)
    y += 30
    draw_paragraph(d, cfg['sub'], LEFT, y, 30, 46, MUTED, 640)
    return speech_panel(canvas, speech)


def keep_scene(cfg, shot):
    canvas = BG_IMG.copy()
    d = ImageDraw.Draw(canvas)
    draw_label(d, cfg['label_num'], cfg['label'])
    y = draw_big(d, cfg['big'], 380, 84)
    y += 30
    draw_paragraph(d, cfg['sub'], LEFT, y, 30, 46, MUTED, 640)

    width = 700
    canvas = screenshot_window(canvas, shot, 1040, 250, width)

    phone_w, phone_h = 200, 420
    phone_x, phone_y = 820, 256
    canvas = shadow(canvas, [phone_x - 10, phone_y + 16, phone_x + phone_w + 10, phone_y + phone_h + 26], 26)
    d = ImageDraw.Draw(canvas)
    d.rounded_rectangle([phone_x, phone_y, phone_x + phone_w, phone_y + phone_h],
                        radius=30, fill=PANEL, outline=LINE_2, width=2)
    d.rounded_rectangle([phone_x + 78, phone_y + 14, phone_x + phone_w - 78, phone_y + 20],
                        radius=3, fill=(48, 44, 39))
    mark = logo(36)
    canvas.paste(mark, (phone_x + (phone_w - mark.width) // 2, phone_y + 46), mark)
    for i in range(5):
        by = phone_y + 118 + i * 30
        d.rounded_rectangle([phone_x + 34, by, phone_x + phone_w - 34 - (i % 3) * 26, by + 9],
                            radius=4, fill=(49, 46, 42))
    d.rounded_rectangle([phone_x + 34, phone_y + phone_h - 46, phone_x + 42, phone_y + phone_h - 38],
                        radius=4, fill=(86, 176, 116))
    return canvas


def film(lang):
    if lang == 'tr':
        shot = os.path.join(SITE, 'app-shot-tr.png')
        copy = {
            'scene1': {
                'label_num': '01', 'label': 'YAZNOT',
                'big': ['Yaz. Konuş.', 'Kaybolmasın.'],
                'sub': 'Windows ve web için not defteri. Notun önce cihazda; bağlantı gelince eşitlenir.',
            },
            'scene2': {
                'label_num': '02', 'label': 'YAZ',
                'big': ['Bölümler, gruplar', 've zengin metin.'],
                'sub': 'Her değişiklik kendiliğinden kaydedilir. Odak modu, okuma görünümü ve Ctrl+K araması.',
            },
            'scene3': {
                'label_num': '03', 'label': 'KONUŞ',
                'big': ['Sesin cihazında', 'yazıya dönüşür.'],
                'sub': 'Türkçe ve İngilizce. Kayıt sunucuya gitmez; model bir kez indirilir (56 MB).',
            },
            'scene4': {
                'label_num': '04', 'label': 'SAKLA',
                'big': ['Aynı defter,', 'her cihazda.'],
                'sub': "Windows'ta başla, telefonda devam et. Bağlantı gelince eşitlenir; masaüstünde her gün yedek alınır.",
            },
            'scene5': {'closing': 'Notlar senin.', 'meta': '4,5 MB  ·  WINDOWS + WEB  ·  YAZNOT.VERCEL.APP'},
            'speech': {
                'record': 'KAYIT',
                'clock': '00:{sec:02d}',
                'transcript_label': 'YAZIYA ÇEVRİLEN METİN',
                'model': 'DUYU-SMALL · CİHAZDA · 56 MB',
                'transcript': 'Yarın saat üçte dişçiyi aramayı hatırlat, akşam için alışveriş listesi yapmayı da unutma.',
                'start': 13.5, 'type_start': 15.0, 'type_dur': 3.9,
            },
        }
    else:
        shot = os.path.join(SITE, 'app-shot.png')
        copy = {
            'scene1': {
                'label_num': '01', 'label': 'YAZNOT',
                'big': ['Write. Speak.', 'Nothing lost.'],
                'sub': 'A notebook for Windows and the web. Your note is saved on the device and syncs when the connection returns.',
            },
            'scene2': {
                'label_num': '02', 'label': 'WRITE',
                'big': ['Sections, groups', 'and rich text.'],
                'sub': 'Every change is saved as you type. Focus mode, a reading view and Ctrl+K search.',
            },
            'scene3': {
                'label_num': '03', 'label': 'SPEAK',
                'big': ['Your voice becomes', 'text on the device.'],
                'sub': 'Turkish and English. Audio never leaves the device; the 56 MB model downloads once.',
            },
            'scene4': {
                'label_num': '04', 'label': 'KEEP',
                'big': ['One notebook,', 'on every device.'],
                'sub': 'Start on Windows, continue on your phone. Notes sync when the connection returns, and desktop backups run daily.',
            },
            'scene5': {'closing': 'Your notes are yours.', 'meta': '4.5 MB  ·  WINDOWS + WEB  ·  YAZNOT.VERCEL.APP'},
            'speech': {
                'record': 'RECORDING',
                'clock': '00:{sec:02d}',
                'transcript_label': 'TRANSCRIBED TEXT',
                'model': 'DUYU-SMALL · ON DEVICE · 56 MB',
                "transcript": "Remind me to call the dentist at three tomorrow, and don't forget the shopping list for tonight.",
                'start': 13.5, 'type_start': 15.0, 'type_dur': 3.9,
            },
        }

    speech = copy['speech']
    probe = ImageDraw.Draw(Image.new('RGB', (10, 10)))
    speech['transcript_lines'] = wrap(probe, speech['transcript'], font(SANS, 26), 740)

    scenes = [
        (0.0, 6.0, lambda: title_scene(copy['scene1'])),
        (6.0, 13.5, lambda: write_scene(copy['scene2'], shot)),
        (13.5, 22.0, lambda: speak_scene(copy['scene3'], copy['speech'])),
        (22.0, 30.0, lambda: keep_scene(copy['scene4'], shot)),
        (30.0, 37.0, lambda: closing(BG_IMG.copy(), copy['scene5'])),
    ]
    return scenes, speech, copy


def compose(scene_img, alpha, t, dynamic=None, speech=None, cfg=None):
    frame = scene_img.copy()
    if dynamic == 'speech':
        waveform(frame, t, cfg)
        draw_transcript(frame, t, cfg)
    if alpha < 1:
        frame = Image.blend(Image.new('RGB', (W, H), (0, 0, 0)), frame, alpha)
    draw_brand(frame)
    d = ImageDraw.Draw(frame)
    y = 1022
    d.rectangle([LEFT, y, BRAND_X, y + 3], fill=(38, 35, 32))
    d.rectangle([LEFT, y, LEFT + int((BRAND_X - LEFT) * (t / DURATION)), y + 3], fill=ACCENT)
    return frame


def render(lang, out_path, stills=False):
    scenes, speech, copy = film(lang)
    built = []
    for i, (start, end, build) in enumerate(scenes):
        img = build()
        built.append((start, end, img, 'speech' if i == 2 else None))

    if stills:
        for when in (2.0, 9.0, 17.5, 26.0, 33.0):
            for start, end, img, dyn in built:
                if start <= when < end:
                    frame = compose(img, 1.0, when, dyn, speech, speech)
                    path = os.path.join(OUT, '..', 'preview-%s-%04.1f.png' % (lang, when))
                    frame.save(os.path.abspath(path))
                    print('still', path)
                    break
        return

    import imageio_ffmpeg
    exe = imageio_ffmpeg.get_ffmpeg_exe()
    cmd = [
        exe, '-y', '-hide_banner', '-loglevel', 'error',
        '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-s', '%dx%d' % (W, H), '-r', str(FPS), '-i', '-',
        '-an', '-c:v', 'libx264', '-preset', 'medium', '-crf', '21',
        '-pix_fmt', 'yuv420p', '-profile:v', 'high', '-level', '4.0',
        '-movflags', '+faststart', out_path,
    ]
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE)
    total = int(DURATION * FPS)
    try:
        for index in range(total):
            t = index / FPS
            for start, end, img, dyn in built:
                if start - 0.0001 <= t < end:
                    alpha = min(1.0, (t - start) / 0.45, (end - t) / 0.45)
                    frame = compose(img, alpha, t, dyn, speech, speech)
                    proc.stdin.write(frame.tobytes())
                    break
            if index % 150 == 0:
                print('  %s %3d%%' % (lang, int(index * 100 / total)))
    finally:
        proc.stdin.close()
        proc.wait()
    print('  %s done: %s (%.1f MB)' % (lang, os.path.basename(out_path),
                                       os.path.getsize(out_path) / 1e6))


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--stills', action='store_true')
    parser.add_argument('--lang', choices=['tr', 'en'])
    args = parser.parse_args()

    langs = [args.lang] if args.lang else ['tr', 'en']
    if args.stills:
        for lang in langs:
            render(lang, None, stills=True)
    else:
        for lang in langs:
            name = 'tanitim.mp4' if lang == 'tr' else 'tanitim-en.mp4'
            render(lang, os.path.join(OUT, name))
