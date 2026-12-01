from PIL import Image, ImageDraw, ImageFont
import os

size = 512
img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
d = ImageDraw.Draw(img)

# 圆角方形底 + 竖向渐变
radius = int(size * 0.22)
grad = Image.new("RGBA", (size, size))
gd = ImageDraw.Draw(grad)
top = (95, 140, 255)
bottom = (36, 68, 214)
for y in range(size):
    t = y / (size - 1)
    c = tuple(int(top[i] + (bottom[i] - top[i]) * t) for i in range(3)) + (255,)
    gd.line([(0, y), (size, y)], fill=c)

mask = Image.new("L", (size, size), 0)
md = ImageDraw.Draw(mask)
md.rounded_rectangle([0, 0, size - 1, size - 1], radius=radius, fill=255)
img.paste(grad, (0, 0), mask)

# 高光
hl = Image.new("RGBA", (size, size), (0, 0, 0, 0))
hd = ImageDraw.Draw(hl)
hd.ellipse([-size * 0.25, -size * 0.65, size * 0.95, size * 0.35], fill=(255, 255, 255, 26))
img = Image.alpha_composite(img, hl)

# WB 文字
font = None
for p in [r"C:\Windows\Fonts\arialbd.ttf", r"C:\Windows\Fonts\segoeuib.ttf", r"C:\Windows\Fonts\msyhbd.ttc"]:
    if os.path.exists(p):
        try:
            font = ImageFont.truetype(p, int(size * 0.40))
            break
        except Exception:
            pass
if font is None:
    font = ImageFont.load_default()

text = "WB"
bbox = d.textbbox((0, 0), text, font=font)
tw, th = bbox[2] - bbox[0], bbox[3] - bbox[1]
d = ImageDraw.Draw(img)
pos = ((size - tw) / 2 - bbox[0], (size - th) / 2 - bbox[1])
d.text(pos, text, font=font, fill=(255, 255, 255, 255))

out_dir = os.path.dirname(os.path.abspath(__file__))
icons = os.path.join(out_dir, "icons")
os.makedirs(icons, exist_ok=True)
img.save(os.path.join(icons, "icon.png"))
img.resize((256, 256), Image.LANCZOS).save(os.path.join(icons, "128x128@2x.png"))
img.resize((128, 128), Image.LANCZOS).save(os.path.join(icons, "128x128.png"))
img.resize((32, 32), Image.LANCZOS).save(os.path.join(icons, "32x32.png"))
img.save(os.path.join(icons, "icon.ico"), sizes=[(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("icons written to", icons)
