# -*- coding: utf-8 -*-
"""牛角 Oxhorn 图标：透明背景 + Obsidian 紫渐变牛角。"""
import math
from PIL import Image, ImageDraw, ImageFilter

S = 1024
SS = 3
N = S * SS


def bezier(p0, p1, p2, p3, steps=220):
    pts = []
    for i in range(steps + 1):
        t = i / steps
        mt = 1 - t
        x = mt**3 * p0[0] + 3 * mt**2 * t * p1[0] + 3 * mt * t**2 * p2[0] + t**3 * p3[0]
        y = mt**3 * p0[1] + 3 * mt**2 * t * p1[1] + 3 * mt * t**2 * p2[1] + t**3 * p3[1]
        pts.append((x, y))
    return pts


def vertical_gradient(size, top, bottom):
    w, h = size
    base = Image.new('RGB', (1, h))
    px = base.load()
    for y in range(h):
        t = y / (h - 1)
        px[0, y] = tuple(int(top[i] + (bottom[i] - top[i]) * t) for i in range(3))
    return base.resize((w, h))


def disc_mask(points, radii):
    m = Image.new('L', (N, N), 0)
    d = ImageDraw.Draw(m)
    for (x, y), r in zip(points, radii):
        d.ellipse([(x - r) * SS, (y - r) * SS, (x + r) * SS, (y + r) * SS], fill=255)
    return m


canvas = Image.new('RGBA', (N, N), (0, 0, 0, 0))

# 弯牛角：中心线 + 由粗到细的半径（占满画布，无底色）
center = bezier((300, 742), (620, 838), (836, 566), (712, 176), steps=220)
radii = []
for i in range(len(center)):
    t = i / (len(center) - 1)
    radii.append(122 * (1 - t) ** 0.72 + 8)

horn_mask = disc_mask(center, radii)

# Obsidian 紫渐变
violet = vertical_gradient((N, N), (196, 181, 253), (76, 29, 149)).convert('RGBA')

# 宝石切面：沿角身分出上亮面 / 中间面 / 下暗面
def offset_poly(i_start, i_end, off_a, off_b):
    pts_a, pts_b = [], []
    for i in range(i_start, i_end):
        x, y = center[i]
        r = radii[i]
        x2, y2 = center[min(i + 4, len(center) - 1)]
        dx, dy = x2 - x, y2 - y
        ln = math.hypot(dx, dy) or 1
        nx, ny = -dy / ln, dx / ln
        pts_a.append((x + nx * r * off_a, y + ny * r * off_a))
        pts_b.append((x + nx * r * off_b, y + ny * r * off_b))
    return pts_a + pts_b[::-1]


def facet(i_start, i_end, off_a, off_b, color):
    layer = Image.new('RGBA', (N, N), (0, 0, 0, 0))
    poly = [(px * SS, py * SS) for px, py in offset_poly(i_start, i_end, off_a, off_b)]
    ImageDraw.Draw(layer).polygon(poly, fill=color)
    layer.putalpha(Image.composite(layer.getchannel('A'), Image.new('L', (N, N), 0), horn_mask))
    return layer


n = len(center)
horn = violet
horn = Image.alpha_composite(horn, facet(0, n, 0.28, 1.0, (58, 20, 118, 120)))
horn = Image.alpha_composite(horn, facet(0, n, -0.62, -0.05, (214, 200, 255, 120)))
horn = Image.alpha_composite(horn, facet(0, n, -0.05, 0.28, (150, 120, 236, 60)))

# 上缘亮边
light = Image.new('RGBA', (N, N), (0, 0, 0, 0))
ld = ImageDraw.Draw(light)
for i in range(0, len(center) - 4):
    x, y = center[i]
    r = radii[i]
    x2, y2 = center[i + 4]
    dx, dy = x2 - x, y2 - y
    ln = math.hypot(dx, dy) or 1
    nx, ny = -dy / ln, dx / ln
    off = -r * 0.46
    hr = max(2.0, r * 0.14)
    ld.ellipse(
        [(x + nx * off - hr) * SS, (y + ny * off - hr) * SS, (x + nx * off + hr) * SS, (y + ny * off + hr) * SS],
        fill=(237, 233, 254, 170),
    )
light = light.filter(ImageFilter.GaussianBlur(int(4 * SS)))
light.putalpha(Image.composite(light.getchannel('A'), Image.new('L', (N, N), 0), horn_mask))
horn = Image.alpha_composite(horn, light)

canvas.paste(horn, (0, 0), horn_mask)

out = canvas.resize((S, S), Image.LANCZOS)
out.save(r'C:\temp\oxhorn-1024.png')

# 预览：浅色与深色两种底
prev = Image.new('RGB', (S * 2 + 60, S + 40), (255, 255, 255))
prev.paste(Image.new('RGB', (S + 20, S + 40), (247, 245, 240)), (0, 0))
prev.paste(Image.new('RGB', (S + 20, S + 40), (30, 30, 36)), (S + 40, 0))
prev.paste(out, (10, 20), out)
prev.paste(out, (S + 50, 20), out)
prev.resize((760, 390), Image.LANCZOS).save(r'C:\temp\oxhorn-preview.png')

# 小尺寸预览
sizes = [16, 24, 32, 48, 64, 128]
sheet = Image.new('RGB', (760, 250), (255, 255, 255))
x = 12
for s_ in sizes:
    ic = out.resize((s_, s_), Image.LANCZOS)
    sheet.paste(ic, (x, 16), ic)
    sheet.paste(ic, (x, 160), ic)
    x += s_ + 12
dark = Image.new('RGB', (760, 78), (30, 30, 36))
sheet.paste(dark, (0, 140))
sheet.save(r'C:\temp\oxhorn-small.png')
print('rendered')
