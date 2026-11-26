"""Create a JPG whose EXIF matches the downloaded iPhone 7 Plus DNG.

Used to exercise the "embed same-name JPG as preview and delete it" path on a
real camera DNG.
"""

import sys

from PIL import Image, ImageDraw

out = sys.argv[1]
w, h = 4032, 3024

img = Image.new("RGB", (w, h))
d = ImageDraw.Draw(img)
bar_w = w // 8
colors = [
    (235, 235, 235),
    (235, 235, 16),
    (16, 235, 235),
    (16, 235, 16),
    (235, 16, 235),
    (235, 16, 16),
    (16, 16, 235),
    (24, 24, 24),
]
for i, c in enumerate(colors):
    d.rectangle([i * bar_w, 0, (i + 1) * bar_w, h * 0.62], fill=c)
d.rectangle([0, h * 0.62, w, h], fill=(20, 22, 28))
d.text((80, h * 0.72), "MATCHED JPG / DNG PREVIEW TEST", fill=(255, 255, 255))

exif = Image.Exif()
exif[0x010F] = "Apple"
exif[0x0110] = "iPhone 7 Plus"
exif[0x0112] = 1
ifd = exif.get_ifd(0x8769)
ifd[0x9003] = "2017:01:12 09:31:42"
ifd[0x829A] = (1, 1953)
ifd[0x829D] = (18, 10)
ifd[0x8827] = 20
ifd[0x920A] = (399, 100)
ifd[0xA434] = "iPhone 7 Plus back camera 3.99mm f/1.8"
ifd[0xA433] = "Apple"

img.save(out, "JPEG", quality=90, exif=exif)
print("written", out)
