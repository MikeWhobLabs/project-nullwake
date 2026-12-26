"""Gate 0 Optical & TIFF Signal Audit for CASE-003-ROSWELL-RAMEY.

Pure Python 3.12 stdlib + Pillow (PIL). Reads all acquired TIFFs in
cases/CASE-003-ROSWELL-RAMEY/acquired/raw/, emits:
  - cases/CASE-003-ROSWELL-RAMEY/acquired/gate0_tiff_audit.json
  - cases/CASE-003-ROSWELL-RAMEY/acquired/audit_previews/*.png
"""
from __future__ import annotations

import json
import math
import re
from pathlib import Path
from typing import Any

from PIL import Image, ImageOps, TiffTags

Image.MAX_IMAGE_PIXELS = None

ROOT = Path(__file__).resolve().parents[1]
ACQ = ROOT / "cases" / "CASE-003-ROSWELL-RAMEY" / "acquired"
RAW = ACQ / "raw"
PREVIEWS = ACQ / "audit_previews"

SERIES_PATTERN = re.compile(
    r"^(?:(?P<side>[LR]) Scanpro (?P<sb>\d+)B 800 dpi 2x|All-(?P<ab>\d+)B 1000 dpi)\.tif$"
)

INTERESTING_TAGS = {
    254: "NewSubfileType",
    256: "ImageWidth",
    257: "ImageLength",
    258: "BitsPerSample",
    259: "Compression",
    262: "PhotometricInterpretation",
    270: "ImageDescription",
    271: "Make",
    272: "Model",
    274: "Orientation",
    277: "SamplesPerPixel",
    282: "XResolution",
    283: "YResolution",
    296: "ResolutionUnit",
    305: "Software",
    306: "DateTime",
    315: "Artist",
    339: "SampleFormat",
    700: "XMP",
    33432: "Copyright",
    34377: "Photoshop",
    34675: "ICCProfile",
    37724: "PhotoshopImageSourceData",
}

PRESENCE_ONLY_TAGS = {700, 34377, 34675, 37724}


def classify_file(name: str) -> tuple[str, int]:
    m = SERIES_PATTERN.match(name)
    if not m:
        return ("unknown", -1)
    if m.group("side"):
        return (m.group("side"), int(m.group("sb")))
    return ("All", int(m.group("ab")))


def check_tiff_magic(path: Path) -> str:
    with path.open("rb") as f:
        magic = f.read(4)
    if magic == b"II*\x00":
        return "TIFF_LE"
    if magic == b"MM\x00*":
        return "TIFF_BE"
    if magic == b"II+\x00":
        return "BIGTIFF_LE"
    if magic == b"MM\x00+":
        return "BIGTIFF_BE"
    return f"NON_TIFF:{magic!r}"


def json_safe(val: Any) -> Any:
    if isinstance(val, (int, float, bool)) or val is None:
        return val
    if isinstance(val, str):
        return val[:500]
    if isinstance(val, bytes):
        return f"<bytes len={len(val)}>"
    if isinstance(val, (tuple, list)):
        return [json_safe(x) for x in val[:16]]
    # PIL IFDRational
    try:
        return float(val)
    except Exception:
        return str(val)[:200]


def to_gray_u8(img: Image.Image) -> Image.Image:
    """Convert any TIFF mode (L, RGB, RGBA, I;16, F, etc.) cleanly to 8-bit L for previews/basic checks."""
    if img.mode == "L":
        return img.copy()
    if img.mode in ("I;16", "I;16L", "I;16B", "I"):
        # Downscale 16-bit to 8-bit linearly by full 16-bit range (0..65535)
        return img.point(lambda p: p >> 8).convert("L")
    if img.mode in ("RGB", "RGBA", "CMYK", "YCbCr"):
        return img.convert("L")
    return img.convert("L")


def extract_tags(img: Image.Image) -> dict[str, Any]:
    tags_out: dict[str, Any] = {}
    raw_tags = getattr(img, "tag_v2", {}) or {}
    for code, name in INTERESTING_TAGS.items():
        if code in raw_tags:
            if code in PRESENCE_ONLY_TAGS:
                val = raw_tags[code]
                length = len(val) if hasattr(val, "__len__") else None
                tags_out[name] = {"present": True, "length": length}
            else:
                tags_out[name] = json_safe(raw_tags[code])
    all_tag_codes = sorted(int(k) for k in raw_tags.keys())
    tags_out["_all_tag_codes"] = all_tag_codes
    tags_out["_all_tag_names"] = {
        str(k): TiffTags.lookup(k).name for k in all_tag_codes
    }
    return tags_out


def percentiles_from_hist(hist: list[int], total: int, max_val: int) -> dict[str, float]:
    targets = [("p01", 0.01), ("p05", 0.05), ("p50", 0.50), ("p95", 0.95), ("p99", 0.99)]
    out: dict[str, float] = {}
    cum = 0
    ti = 0
    n_bins = len(hist)
    scale = max_val / (n_bins - 1) if n_bins > 1 else 1.0
    for i, c in enumerate(hist):
        cum += c
        while ti < len(targets) and cum >= targets[ti][1] * total:
            out[targets[ti][0]] = round(i * scale, 2)
            ti += 1
        if ti >= len(targets):
            break
    while ti < len(targets):
        out[targets[ti][0]] = float(max_val)
        ti += 1
    return out


def compute_pixel_stats(img: Image.Image) -> dict[str, Any]:
    mode = img.mode
    if mode in ("I;16", "I;16L", "I;16B"):
        data = list(img.getdata())
        total = len(data)
        max_possible = 65535
        mn = min(data)
        mx = max(data)
        mean = sum(data) / total
        var = sum((x - mean) ** 2 for x in data) / total
        std = math.sqrt(var)
        n_zero = sum(1 for x in data if x == 0)
        n_max = sum(1 for x in data if x == max_possible)
        # 256-bin histogram for percentiles
        hist = [0] * 256
        for x in data:
            hist[min(255, x >> 8)] += 1
        pcts = percentiles_from_hist(hist, total, max_possible)
        return {
            "bit_range": [0, max_possible],
            "min": mn,
            "max": mx,
            "mean": round(mean, 2),
            "std": round(std, 2),
            "pct_exact_zero": round(100.0 * n_zero / total, 4),
            "pct_exact_max": round(100.0 * n_max / total, 4),
            "percentiles": pcts,
        }

    gray = to_gray_u8(img)
    hist = gray.histogram()
    total = gray.width * gray.height
    max_possible = 255
    mn = next((i for i, c in enumerate(hist) if c > 0), 0)
    mx = next((i for i in range(255, -1, -1) if hist[i] > 0), 255)
    mean = sum(i * c for i, c in enumerate(hist)) / total
    var = sum(((i - mean) ** 2) * c for i, c in enumerate(hist)) / total
    std = math.sqrt(var)
    n_zero = hist[0]
    n_max = hist[255]
    pcts = percentiles_from_hist(hist, total, max_possible)
    return {
        "bit_range": [0, max_possible],
        "min": mn,
        "max": mx,
        "mean": round(mean, 2),
        "std": round(std, 2),
        "pct_exact_zero": round(100.0 * n_zero / total, 4),
        "pct_exact_max": round(100.0 * n_max / total, 4),
        "percentiles": pcts,
        "note": None if mode == "L" else f"stats computed after converting {mode} -> L",
    }


def extract_crop_floats(img: Image.Image, box: tuple[int, int, int, int]) -> tuple[list[float], int, int]:
    crop = img.crop(box)
    w, h = crop.size
    if crop.mode in ("I;16", "I;16L", "I;16B"):
        vals = [float(p) / 65535.0 for p in crop.getdata()]
    else:
        g = to_gray_u8(crop)
        vals = [float(p) / 255.0 for p in g.getdata()]
    return vals, w, h


def crop_stats(vals: list[float], w: int, h: int) -> dict[str, float]:
    n = len(vals)
    mean = sum(vals) / n
    var = sum((v - mean) ** 2 for v in vals) / n
    std = math.sqrt(var)
    # High-frequency gradient energy: mean(|I(x+1,y)-I(x,y)| + |I(x,y+1)-I(x,y)|)
    gsum = 0.0
    gcount = 0
    for y in range(h - 1):
        row = y * w
        nrow = (y + 1) * w
        for x in range(w - 1):
            v = vals[row + x]
            gsum += abs(vals[row + x + 1] - v) + abs(vals[nrow + x] - v)
            gcount += 1
    mean_grad = gsum / gcount if gcount else 0.0
    norm_grad = mean_grad / std if std > 1e-9 else 0.0
    return {
        "mean": round(mean, 5),
        "std": round(std, 5),
        "mean_abs_gradient": round(mean_grad, 5),
        "normalized_hf_ratio": round(norm_grad, 4),
    }


def z_normalize(vals: list[float]) -> list[float]:
    n = len(vals)
    mean = sum(vals) / n
    var = sum((v - mean) ** 2 for v in vals) / n
    std = math.sqrt(var)
    if std < 1e-9:
        return [0.0] * n
    inv = 1.0 / std
    return [(v - mean) * inv for v in vals]


def best_shift_mad(
    a: list[float], b: list[float], w: int, h: int, max_shift: int = 3
) -> dict[str, Any]:
    az = z_normalize(a)
    bz = z_normalize(b)
    # Evaluate inner region [max_shift .. w-max_shift) x [max_shift .. h-max_shift)
    x0, x1 = max_shift, w - max_shift
    y0, y1 = max_shift, h - max_shift
    count = (x1 - x0) * (y1 - y0)

    scores: dict[tuple[int, int], float] = {}
    for dy in range(-max_shift, max_shift + 1):
        for dx in range(-max_shift, max_shift + 1):
            s = 0.0
            for y in range(y0, y1):
                ra = y * w
                rb = (y + dy) * w + dx
                for x in range(x0, x1):
                    s += abs(az[ra + x] - bz[rb + x])
            scores[(dx, dy)] = s / count

    best_xy = min(scores, key=lambda k: scores[k])
    mad_zero = scores[(0, 0)]
    mad_best = scores[best_xy]

    # Pearson correlation at (0,0) and best shift
    def corr_at(dx: int, dy: int) -> float:
        num = 0.0
        for y in range(y0, y1):
            ra = y * w
            rb = (y + dy) * w + dx
            for x in range(x0, x1):
                num += az[ra + x] * bz[rb + x]
        return num / count

    return {
        "best_dx": best_xy[0],
        "best_dy": best_xy[1],
        "mad_at_0_0": round(mad_zero, 5),
        "mad_at_best": round(mad_best, 5),
        "corr_at_0_0": round(corr_at(0, 0), 5),
        "corr_at_best": round(corr_at(*best_xy), 5),
    }


def save_overview(gray: Image.Image, out_path: Path, max_w: int = 1600) -> None:
    if gray.width > max_w:
        nh = int(round(gray.height * (max_w / gray.width)))
        im = gray.resize((max_w, nh), Image.Resampling.LANCZOS)
    else:
        im = gray.copy()
    im.save(out_path, optimize=True)


def save_center_crops(img: Image.Image, stem: str, cw: int = 800, ch: int = 500) -> dict[str, Any]:
    gray = to_gray_u8(img)
    w, h = gray.size
    cw = min(cw, w)
    ch = min(ch, h)
    x0 = (w - cw) // 2
    y0 = (h - ch) // 2
    box = (x0, y0, x0 + cw, y0 + ch)
    raw_crop = gray.crop(box)
    raw_path = PREVIEWS / f"{stem}_crop_raw.png"
    raw_crop.save(raw_path, optimize=True)

    # Mild linear contrast stretch (p1..p99) via Pillow autocontrast cutoff=1
    stretched = ImageOps.autocontrast(raw_crop, cutoff=1)
    str_path = PREVIEWS / f"{stem}_crop_stretch_p1_p99.png"
    stretched.save(str_path, optimize=True)

    return {
        "box": list(box),
        "raw_png": str(raw_path.relative_to(ROOT)),
        "stretched_png": str(str_path.relative_to(ROOT)),
    }


def main() -> None:
    PREVIEWS.mkdir(parents=True, exist_ok=True)
    tifs = sorted(RAW.glob("*.tif"))
    if not tifs:
        raise SystemExit(f"No .tif files found in {RAW}")

    files_report: list[dict[str, Any]] = []
    by_series: dict[str, list[tuple[int, Path, dict[str, Any]]]] = {
        "All": [],
        "L": [],
        "R": [],
    }

    overview_targets = {
        "All-55B 1000 dpi.tif": "overview_All_55B.png",
        "All-75B 1000 dpi.tif": "overview_All_75B.png",
        "All-95B 1000 dpi.tif": "overview_All_95B.png",
        "L Scanpro 70B 800 dpi 2x.tif": "overview_L_70B.png",
        "R Scanpro 70B 800 dpi 2x.tif": "overview_R_70B.png",
    }
    crop_targets = {
        "All-75B 1000 dpi.tif": "All_75B",
        "L Scanpro 70B 800 dpi 2x.tif": "L_70B",
        "R Scanpro 70B 800 dpi 2x.tif": "R_70B",
    }
    generated_previews: dict[str, Any] = {"overviews": [], "crops": {}}

    for path in tifs:
        series, step = classify_file(path.name)
        magic = check_tiff_magic(path)
        entry: dict[str, Any] = {
            "filename": path.name,
            "series": series,
            "brightness_step": step,
            "bytes": path.stat().st_size,
            "magic": magic,
        }
        with Image.open(path) as img:
            entry["width"] = img.width
            entry["height"] = img.height
            entry["mode"] = img.mode
            entry["n_frames"] = getattr(img, "n_frames", 1)
            entry["tags"] = extract_tags(img)
            entry["pixel_stats"] = compute_pixel_stats(img)

            # Central 256x256 crop stats
            cw = min(256, img.width)
            ch = min(256, img.height)
            cx0 = (img.width - cw) // 2
            cy0 = (img.height - ch) // 2
            cvals, ccw, cch = extract_crop_floats(img, (cx0, cy0, cx0 + cw, cy0 + ch))
            entry["center_256_stats"] = crop_stats(cvals, ccw, cch)

            if path.name in overview_targets:
                ov_path = PREVIEWS / overview_targets[path.name]
                save_overview(to_gray_u8(img), ov_path)
                generated_previews["overviews"].append(str(ov_path.relative_to(ROOT)))

            if path.name in crop_targets:
                generated_previews["crops"][crop_targets[path.name]] = save_center_crops(
                    img, crop_targets[path.name]
                )

        files_report.append(entry)
        if series in by_series:
            by_series[series].append((step, path, entry))

    series_analysis: dict[str, Any] = {}
    for series, items in by_series.items():
        if not items:
            continue
        items.sort(key=lambda t: t[0])
        dims = sorted({(e["width"], e["height"], e["mode"]) for _, _, e in items})
        uniform_dims = len(dims) == 1
        info: dict[str, Any] = {
            "count": len(items),
            "steps": [s for s, _, _ in items],
            "unique_dims_and_mode": [list(d) for d in dims],
            "uniform_dims_and_mode": uniform_dims,
            "mean_curve": [
                {
                    "step": s,
                    "mean": e["pixel_stats"]["mean"],
                    "std": e["pixel_stats"]["std"],
                    "p01": e["pixel_stats"]["percentiles"]["p01"],
                    "p50": e["pixel_stats"]["percentiles"]["p50"],
                    "p99": e["pixel_stats"]["percentiles"]["p99"],
                    "center_norm_hf_ratio": e["center_256_stats"]["normalized_hf_ratio"],
                }
                for s, _, e in items
            ],
        }

        if uniform_dims and len(items) >= 2:
            w, h, _ = dims[0]
            cw, ch = min(256, w), min(256, h)
            x0, y0 = (w - cw) // 2, (h - ch) // 2
            box = (x0, y0, x0 + cw, y0 + ch)
            low_step, low_path, _ = items[0]
            mid_idx = len(items) // 2
            mid_step, mid_path, _ = items[mid_idx]
            hi_step, hi_path, _ = items[-1]

            with Image.open(low_path) as im_l:
                low_v, _, _ = extract_crop_floats(im_l, box)
            with Image.open(mid_path) as im_m:
                mid_v, _, _ = extract_crop_floats(im_m, box)
            with Image.open(hi_path) as im_h:
                hi_v, _, _ = extract_crop_floats(im_h, box)

            info["registration_checks"] = {
                "crop_box": list(box),
                f"{low_step}B_vs_{mid_step}B": best_shift_mad(low_v, mid_v, cw, ch, max_shift=3),
                f"{low_step}B_vs_{hi_step}B": best_shift_mad(low_v, hi_v, cw, ch, max_shift=3),
                f"{mid_step}B_vs_{hi_step}B": best_shift_mad(mid_v, hi_v, cw, ch, max_shift=3),
            }

            # Check monotonic mean shift across brightness steps
            means = [e["pixel_stats"]["mean"] for _, _, e in items]
            diffs = [round(means[i + 1] - means[i], 3) for i in range(len(means) - 1)]
            info["mean_step_deltas"] = diffs
            info["strictly_increasing_mean"] = all(d > 0 for d in diffs)
            info["strictly_decreasing_mean"] = all(d < 0 for d in diffs)

            # Check whether all files in series are pixel-identical (sanity check)
            info["distinct_means_count"] = len(set(means))

        series_analysis[series] = info

    report = {
        "schema": "nullwake.gate0_tiff_audit.v1",
        "file_count": len(files_report),
        "total_bytes": sum(e["bytes"] for e in files_report),
        "previews": generated_previews,
        "series_analysis": series_analysis,
        "files": files_report,
    }
    out_json = ACQ / "gate0_tiff_audit.json"
    out_json.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"Wrote {out_json} ({len(files_report)} files, {report['total_bytes']:,} bytes)")
    for s, info in series_analysis.items():
        print(
            f"  Series {s}: n={info['count']}, dims={info['unique_dims_and_mode']}, "
            f"mono_inc={info.get('strictly_increasing_mean')}, "
            f"mono_dec={info.get('strictly_decreasing_mean')}"
        )


if __name__ == "__main__":
    main()
