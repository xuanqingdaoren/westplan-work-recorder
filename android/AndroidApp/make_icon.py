"""生成应用图标（一次性脚本，产物已放入 res/mipmap-*）。"""
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent
SIZES = {'mdpi': 48, 'hdpi': 72, 'xhdpi': 96, 'xxhdpi': 144, 'xxxhdpi': 192}


def draw_icon(size: int) -> Image.Image:
    scale = 8
    s = size * scale
    img = Image.new('RGBA', (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    # 圆角蓝色底
    r = int(s * 0.22)
    d.rounded_rectangle([0, 0, s - 1, s - 1], radius=r, fill=(8, 125, 255, 255))

    # 白色记录纸
    mx, my = int(s * 0.24), int(s * 0.20)
    pw, ph = int(s * 0.52), int(s * 0.62)
    d.rounded_rectangle([mx, my, mx + pw, my + ph], radius=int(s * 0.06),
                        fill=(255, 255, 255, 255))

    # 纸上的三条横线
    lx = mx + int(pw * 0.16)
    lw = int(pw * 0.68)
    for i in range(3):
        ly = my + int(ph * (0.22 + i * 0.17))
        d.rounded_rectangle([lx, ly, lx + lw, ly + int(s * 0.035)],
                            radius=int(s * 0.02), fill=(8, 125, 255, 190))

    # 右下角绿色对勾圆徽
    cx, cy, cr = int(s * 0.76), int(s * 0.76), int(s * 0.17)
    d.ellipse([cx - cr, cy - cr, cx + cr, cy + cr], fill=(21, 149, 118, 255),
              outline=(255, 255, 255, 255), width=max(2, int(s * 0.012)))
    w = max(3, int(s * 0.030))
    d.line([(cx - cr * 0.45, cy + cr * 0.02),
            (cx - cr * 0.10, cy + cr * 0.38),
            (cx + cr * 0.50, cy - cr * 0.40)],
           fill=(255, 255, 255, 255), width=w, joint='curve')

    return img.resize((size, size), Image.LANCZOS)


def main():
    for bucket, size in SIZES.items():
        target = ROOT / 'app' / 'res' / f'mipmap-{bucket}'
        target.mkdir(parents=True, exist_ok=True)
        draw_icon(size).save(target / 'ic_launcher.png')
        print('wrote', target / 'ic_launcher.png')


if __name__ == '__main__':
    main()
