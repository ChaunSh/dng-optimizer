from PIL import Image, ImageDraw
import math

S = 2048
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))

# --- squircle mask -------------------------------------------------
mask = Image.new("L", (S, S), 0)
md = ImageDraw.Draw(mask)
pad = int(S * 0.04)
md.rounded_rectangle([pad, pad, S - pad, S - pad], radius=int(S * 0.235), fill=255)

# --- diagonal gradient ---------------------------------------------
c1 = (92, 74, 246)    # indigo
c2 = (18, 168, 150)   # teal
c3 = (196, 78, 172)   # magenta hint
grad = Image.new("RGB", (S, S))
px = grad.load()
for y in range(S):
    for x in range(0, S, 4):
        t = (x / S) * 0.55 + (y / S) * 0.45
        if t < 0.55:
            k = t / 0.55
            col = tuple(int(c1[i] + (c2[i] - c1[i]) * k) for i in range(3))
        else:
            k = (t - 0.55) / 0.45
            col = tuple(int(c2[i] + (c3[i] - c2[i]) * k * 0.55) for i in range(3))
        for dx in range(4):
            if x + dx < S:
                px[x + dx, y] = col

# soft radial highlight
glow = Image.new("L", (S, S), 0)
gd = ImageDraw.Draw(glow)
gd.ellipse([-S * 0.15, -S * 0.35, S * 0.75, S * 0.55], fill=70)
glow = glow.filter(ImageFilter.GaussianBlur(180)) if False else glow
white = Image.new("RGB", (S, S), (255, 255, 255))
grad = Image.composite(white, grad, glow.point(lambda v: int(v * 0.9)))

img.paste(grad, (0, 0), mask)

# --- photo glyph ----------------------------------------------------
d = ImageDraw.Draw(img)
cx, cy = S / 2, S / 2
frame = [S * 0.235, S * 0.235, S * 0.765, S * 0.765]
stroke = int(S * 0.042)
d.rounded_rectangle(frame, radius=int(S * 0.105), outline=(255, 255, 255, 255), width=stroke)

# lens
r = S * 0.095
d.ellipse([cx - r, cy - r * 1.28 - S * 0.055, cx + r, cy + r * 0.72 - S * 0.055], fill=(255, 255, 255, 235))

# mountain
pts = [
    (S * 0.285, S * 0.705),
    (S * 0.425, S * 0.545),
    (S * 0.525, S * 0.655),
    (S * 0.60, S * 0.575),
    (S * 0.715, S * 0.705),
]
d.polygon(pts, fill=(255, 255, 255, 245))
d.line(pts, fill=(255, 255, 255, 245), width=stroke, joint="curve")

img = img.resize((1024, 1024), Image.LANCZOS)
img.save("src-tauri/app-icon.png")
print("written")
