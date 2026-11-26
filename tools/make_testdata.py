"""Generate synthetic DNG/JPG fixtures for DNG Optimizer tests.

The TIFF layout mirrors real DNGs closely enough for this tool:
  IFD0  -> thumbnail (or the preview itself)
  SubIFD 0 -> preview (JPEG or uncompressed RGB)
  SubIFD 1 -> raw (CFA), plus DefaultCropSize and an ExifIFD
"""

import io
import os
import struct
import sys

from PIL import Image, ImageDraw

TYPE_SIZE = {1: 1, 2: 1, 3: 2, 4: 4, 5: 8}


def align2(v):
    return (v + 1) & ~1


class Entry:
    def __init__(self, tag, typ, values):
        self.tag = tag
        self.typ = typ
        self.values = values

    def count(self):
        if self.typ == 2:
            return len(self.values) + 1
        return len(self.values)

    def raw(self, e):
        if self.typ == 2:
            return self.values.encode("ascii") + b"\0"
        if self.typ == 1:
            return bytes(self.values)
        if self.typ == 3:
            return b"".join(struct.pack(e + "H", v) for v in self.values)
        if self.typ == 4:
            return b"".join(struct.pack(e + "I", v) for v in self.values)
        if self.typ == 5:
            return b"".join(struct.pack(e + "II", n, d) for n, d in self.values)
        raise ValueError(self.typ)


def layout(ifds):
    pos = 8
    for ifd in ifds:
        ifd["offset"] = pos
        n = len(ifd["entries"])
        esize = 2 + n * 12 + 4
        ifd["values_start"] = pos + esize
        ext = 0
        for ent in ifd["entries"]:
            b = ent.raw(ifd["endian"])
            if len(b) > 4:
                ext += align2(len(b))
        ifd["data_start"] = align2(ifd["values_start"] + ext)
        ifd["end"] = align2(ifd["data_start"] + len(ifd["data"]))
        pos = ifd["end"]
    return pos


def emit(path, ifds):
    total = ifds[-1]["end"]
    buf = bytearray(total)
    e = ifds[0]["endian"]
    buf[0:2] = b"II" if e == "<" else b"MM"
    struct.pack_into(e + "H", buf, 2, 42)
    struct.pack_into(e + "I", buf, 4, ifds[0]["offset"])
    for ifd in ifds:
        e = ifd["endian"]
        off = ifd["offset"]
        entries = sorted(ifd["entries"], key=lambda x: x.tag)
        struct.pack_into(e + "H", buf, off, len(entries))
        vpos = ifd["values_start"]
        for i, ent in enumerate(entries):
            ep = off + 2 + i * 12
            b = ent.raw(e)
            struct.pack_into(e + "H", buf, ep, ent.tag)
            struct.pack_into(e + "H", buf, ep + 2, ent.typ)
            struct.pack_into(e + "I", buf, ep + 4, ent.count())
            if len(b) <= 4:
                buf[ep + 8 : ep + 8 + len(b)] = b
            else:
                struct.pack_into(e + "I", buf, ep + 8, vpos)
                buf[vpos : vpos + len(b)] = b
                vpos = align2(vpos + len(b))
        struct.pack_into(e + "I", buf, off + 2 + len(entries) * 12, 0)
        if ifd["data"]:
            buf[ifd["data_start"] : ifd["data_start"] + len(ifd["data"])] = ifd["data"]
    with open(path, "wb") as f:
        f.write(buf)
    return total


def scene(w, h, seed=0):
    img = Image.new("RGB", (w, h))
    d = ImageDraw.Draw(img)
    top = (28, 44, 92)
    bottom = (232, 176, 110)
    for y in range(h):
        t = y / max(1, h - 1)
        col = tuple(int(top[i] + (bottom[i] - top[i]) * t) for i in range(3))
        d.line([(0, y), (w, y)], fill=col)
    d.ellipse(
        [w * 0.62, h * 0.12, w * 0.62 + h * 0.22, h * 0.12 + h * 0.22],
        fill=(255, 236, 196),
    )
    d.polygon(
        [(0, h * 0.78), (w * 0.32, h * 0.48), (w * 0.55, h * 0.72), (w * 0.74, h * 0.55), (w, h * 0.8), (w, h), (0, h)],
        fill=(26, 62, 54),
    )
    d.polygon(
        [(0, h * 0.9), (w * 0.4, h * 0.72), (w * 0.7, h * 0.88), (w, h * 0.78), (w, h), (0, h)],
        fill=(12, 34, 30),
    )
    d.text((12, h - 20), f"FIXTURE {seed}", fill=(255, 255, 255))
    return img


def jpeg_bytes(w, h, seed=0, quality=88):
    bio = io.BytesIO()
    scene(w, h, seed).save(bio, "JPEG", quality=quality)
    return bio.getvalue()


def image_entries(w, h, data_offset, data_len, jpeg=True, orientation=1):
    if jpeg:
        return [
            Entry(254, 4, [1]),
            Entry(256, 4, [w]),
            Entry(257, 4, [h]),
            Entry(258, 3, [8, 8, 8]),
            Entry(259, 3, [7]),
            Entry(262, 3, [6]),
            Entry(273, 4, [data_offset]),
            Entry(274, 3, [orientation]),
            Entry(277, 3, [3]),
            Entry(278, 4, [h]),
            Entry(279, 4, [data_len]),
            Entry(284, 3, [1]),
            Entry(282, 5, [(72, 1)]),
            Entry(283, 5, [(72, 1)]),
            Entry(296, 3, [2]),
            Entry(529, 5, [(299, 1000), (587, 1000), (114, 1000)]),
            Entry(530, 3, [2, 2]),
            Entry(531, 3, [1]),
            Entry(532, 5, [(0, 255)] * 6),
        ]
    return [
        Entry(254, 4, [1]),
        Entry(256, 4, [w]),
        Entry(257, 4, [h]),
        Entry(258, 3, [8, 8, 8]),
        Entry(259, 3, [1]),
        Entry(262, 3, [2]),
        Entry(273, 4, [data_offset]),
        Entry(277, 3, [3]),
        Entry(278, 4, [h]),
        Entry(279, 4, [data_len]),
        Entry(284, 3, [1]),
        Entry(282, 5, [(72, 1)]),
        Entry(283, 5, [(72, 1)]),
        Entry(296, 3, [2]),
    ]


def raw_entries(w, h, data_offset, data_len):
    return [
        Entry(254, 4, [0]),
        Entry(256, 4, [w]),
        Entry(257, 4, [h]),
        Entry(258, 3, [16]),
        Entry(259, 3, [1]),
        Entry(262, 3, [32803]),
        Entry(273, 4, [data_offset]),
        Entry(277, 3, [1]),
        Entry(278, 4, [h]),
        Entry(279, 4, [data_len]),
        Entry(284, 3, [1]),
        Entry(50719, 4, [w, h]),
        Entry(50718, 5, [(1, 1), (1, 1)]),
    ]


def exif_entries(make, model, when, shutter, aperture, iso, focal, lens):
    return [
        Entry(0x010F, 2, make),
        Entry(0x0110, 2, model),
        Entry(0x0112, 3, [1]),
    ], [
        Entry(0x9003, 2, when),
        Entry(0x829A, 5, [shutter]),
        Entry(0x829D, 5, [aperture]),
        Entry(0x8827, 3, [iso]),
        Entry(0x920A, 5, [focal]),
        Entry(0xA434, 2, lens),
    ]


def build_dng(
    path,
    raw_size=(1200, 900),
    preview_size=(400, 300),
    preview_kind="jpeg",
    include_preview=True,
    ifd0_is_preview=False,
    thumbnail_size=(80, 60),
    exif=None,
    endian="<",
    orientation=1,
):
    ifds = []
    ifd0 = {"entries": [], "data": b"", "endian": endian}
    exif_ifd = {"entries": [], "data": b"", "endian": endian}
    preview_ifd = None
    raw_ifd = {"entries": [], "data": b"\0" * 64, "endian": endian}

    if exif:
        make, model, when, shutter, aperture, iso, focal, lens = exif
        ifd_entries, exif_entries_list = exif_entries(
            make, model, when, shutter, aperture, iso, focal, lens
        )
        ifd0["entries"].extend(ifd_entries)
        exif_ifd["entries"].extend(exif_entries_list)

    ifd0["entries"].append(Entry(0xC612, 1, [1, 4, 0, 0]))

    if include_preview:
        preview_ifd = {"entries": [], "data": b"", "endian": endian}
        if preview_kind == "jpeg":
            preview_ifd["data"] = jpeg_bytes(preview_size[0], preview_size[1], seed=1)
            preview_ifd["entries"] = image_entries(
                preview_size[0], preview_size[1], 0, len(preview_ifd["data"]), jpeg=True, orientation=1
            )
        else:
            w, h = preview_size
            raw = bytearray()
            img = scene(w, h, seed=2)
            for y in range(h):
                for x in range(w):
                    raw.extend(img.getpixel((x, y)))
            preview_ifd["data"] = bytes(raw)
            preview_ifd["entries"] = image_entries(
                w, h, 0, len(raw), jpeg=False, orientation=1
            )

    raw_ifd["entries"] = raw_entries(raw_size[0], raw_size[1], 0, len(raw_ifd["data"]))

    # IFD order: 0 = IFD0, 1 = ExifIFD, 2 = raw, 3 = preview
    ifds = [ifd0, exif_ifd, raw_ifd]
    if preview_ifd is not None and not ifd0_is_preview:
        ifds.append(preview_ifd)

    if ifd0_is_preview and preview_ifd is not None:
        # IFD0 carries the preview image; SubIFDs holds only the raw image.
        ifd0["entries"].extend(preview_ifd["entries"])
        ifd0["data"] = preview_ifd["data"]
    else:
        # Real DNGs keep a small thumbnail in IFD0.
        thumb = jpeg_bytes(thumbnail_size[0], thumbnail_size[1], seed=9)
        ifd0["data"] = thumb
        ifd0["entries"].extend(
            image_entries(thumbnail_size[0], thumbnail_size[1], 0, len(thumb), jpeg=True, orientation=orientation)
        )

    layout(ifds)

    # pointer fixups
    exif_index = 1
    ifd0["entries"].append(Entry(0x8769, 4, [ifds[exif_index]["offset"]]))
    if ifd0_is_preview:
        sub_indices = [2]
    else:
        sub_indices = [3, 2] if preview_ifd is not None else [2]
    ifd0["entries"].append(
        Entry(0x014A, 4, [ifds[i]["offset"] for i in sub_indices])
    )

    # StripOffsets: point into each IFD's data area
    for ifd in ifds:
        for ent in ifd["entries"]:
            if ent.tag == 273:
                ent.values = [ifd["data_start"]]

    # Re-run layout: entering a pointer array may push values but sizes are stable.
    layout(ifds)
    for ifd in ifds:
        for ent in ifd["entries"]:
            if ent.tag == 273:
                ent.values = [ifd["data_start"]]
            if ent.tag == 0x8769:
                ent.values = [ifds[exif_index]["offset"]]
            if ent.tag == 0x014A:
                ent.values = [ifds[i]["offset"] for i in sub_indices]
            if ent.tag == 279:
                pass
    size = emit(path, ifds)
    return size


EXIF_MAIN = (
    "TestMake",
    "TestCam X1",
    "2026:05:03 09:14:22",
    (1, 125),
    (178, 100),
    64,
    (68, 10),
    "TestLens 6.8mm f/1.78",
)


def write_jpg(path, w, h, exif, seed=5, exposure_override=None):
    img = scene(w, h, seed)
    e = Image.Exif()
    e[0x010F] = exif[0]
    e[0x0110] = exif[1]
    e[0x0112] = 1
    ifd = e.get_ifd(0x8769)
    ifd[0x9003] = exif[2]
    ifd[0x829A] = exposure_override or exif[3]
    ifd[0x829D] = exif[4]
    ifd[0x8827] = exif[5]
    ifd[0x920A] = exif[6]
    ifd[0xA434] = exif[7]
    img.save(path, "JPEG", quality=90, exif=e)


def main(outdir):
    os.makedirs(outdir, exist_ok=True)
    sizes = []
    sizes.append(("pair_match", build_dng(os.path.join(outdir, "pair_match.DNG"), exif=EXIF_MAIN)))
    write_jpg(os.path.join(outdir, "pair_match.JPG"), 1200, 900, EXIF_MAIN)
    sizes.append(("pair_small", build_dng(os.path.join(outdir, "pair_small.DNG"), exif=EXIF_MAIN)))
    write_jpg(os.path.join(outdir, "pair_small.JPG"), 600, 450, EXIF_MAIN)
    sizes.append(
        ("pair_mismatch", build_dng(os.path.join(outdir, "pair_mismatch.DNG"), exif=EXIF_MAIN))
    )
    write_jpg(os.path.join(outdir, "pair_mismatch.JPG"), 1200, 900, EXIF_MAIN, exposure_override=(1, 250))
    sizes.append(("nojpg", build_dng(os.path.join(outdir, "nojpg.DNG"), exif=EXIF_MAIN)))
    sizes.append(
        (
            "fullpreview",
            build_dng(
                os.path.join(outdir, "fullpreview.DNG"),
                preview_size=(1200, 900),
                exif=EXIF_MAIN,
            ),
        )
    )
    write_jpg(os.path.join(outdir, "fullpreview.JPG"), 1200, 900, EXIF_MAIN)
    sizes.append(
        (
            "nopreview",
            build_dng(os.path.join(outdir, "nopreview.DNG"), include_preview=False, exif=EXIF_MAIN),
        )
    )
    sizes.append(
        (
            "ifd0preview",
            build_dng(
                os.path.join(outdir, "ifd0preview.DNG"),
                ifd0_is_preview=True,
                exif=EXIF_MAIN,
                endian=">",
            ),
        )
    )
    sizes.append(
        (
            "uncompressed",
            build_dng(
                os.path.join(outdir, "uncompressed.DNG"),
                preview_kind="rgb",
                exif=EXIF_MAIN,
            ),
        )
    )
    for name, size in sizes:
        print(f"{name}: {size} bytes")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "testdata")
