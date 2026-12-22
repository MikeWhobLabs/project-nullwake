#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 MikeWhob Labs LLC
"""Deterministically reconstruct the M8C/M8E-A Pliny Book 20 Latin control excerpt.

No Pliny text is bundled in this script. Supply either an already-downloaded TEI XML
file via --xml-file (offline) or opt in to fetching the pinned immutable PerseusDL
revision via --fetch.
"""

from __future__ import annotations

import argparse
import hashlib
import pathlib
import re
import sys
import urllib.request
import xml.etree.ElementTree as ET

PERSEUS_COMMIT = "669d3657637ee44fb0aed2c37dd0f95c2b062193"
PERSEUS_URL = (
    "https://raw.githubusercontent.com/PerseusDL/canonical-latinLit/"
    f"{PERSEUS_COMMIT}/data/phi0978/phi001/phi0978.phi001.perseus-lat2.xml"
)
EXPECTED_XML_SHA256 = "113b3df1fa7efe9fbb337fac01aec07cee474ca533386c1b6f3332fd34251c37"
EXPECTED_OUT_SHA256 = "8b77da9b09fca7e645ad74ec65fbd674c35dc996d2ca37b63f4310dc7ff61884"
EXPECTED_OUT_BYTES = 23704
TARGET_WORDS = 3500
WORDS_PER_LINE = 12
DEFAULT_OUT = "cases/CASE-002-VOYNICH/research_corpus/controls/pliny_nh20_latin_excerpt.txt"
ROMAN_NUMERAL_RE = re.compile(r"^[ivxlcdm]+$")


def extract_text_without_notes(elem: ET.Element) -> str:
    tag = elem.tag.split("}")[-1]
    if tag == "note":
        return " " + (elem.tail or "")
    parts = [elem.text or ""]
    for child in elem:
        parts.append(extract_text_without_notes(child))
    parts.append(elem.tail or "")
    return " ".join(parts)


def reconstruct_excerpt(xml_bytes: bytes) -> bytes:
    xml_sha = hashlib.sha256(xml_bytes).hexdigest()
    if xml_sha != EXPECTED_XML_SHA256:
        raise ValueError(
            f"Upstream XML SHA-256 mismatch: expected={EXPECTED_XML_SHA256}, actual={xml_sha}"
        )

    root = ET.fromstring(xml_bytes)
    book20 = None
    for div in root.iter():
        if (
            div.tag.endswith("div")
            and div.attrib.get("type") == "textpart"
            and div.attrib.get("subtype") == "book"
            and div.attrib.get("n") == "20"
        ):
            book20 = div
            break
    if book20 is None:
        raise ValueError("TEI XML does not contain Book 20 <div type='textpart' subtype='book' n='20'>")

    raw_text = extract_text_without_notes(book20)
    tokens: list[str] = []
    for raw_tok in re.split(r"\s+", raw_text.strip()):
        norm = re.sub(r"[^a-z]", "", raw_tok.lower().replace("j", "i").replace("v", "u"))
        if not norm or ROMAN_NUMERAL_RE.match(norm):
            continue
        tokens.append(norm)
        if len(tokens) == TARGET_WORDS:
            break

    if len(tokens) != TARGET_WORDS:
        raise ValueError(f"Expected {TARGET_WORDS} normalized tokens, found {len(tokens)}")

    lines = [
        " ".join(tokens[i : i + WORDS_PER_LINE])
        for i in range(0, len(tokens), WORDS_PER_LINE)
    ]
    out_bytes = ("\n".join(lines) + "\n").encode("utf-8")
    out_sha = hashlib.sha256(out_bytes).hexdigest()
    if len(out_bytes) != EXPECTED_OUT_BYTES or out_sha != EXPECTED_OUT_SHA256:
        raise ValueError(
            f"Output verification failed: bytes={len(out_bytes)} (expected {EXPECTED_OUT_BYTES}), "
            f"sha256={out_sha} (expected {EXPECTED_OUT_SHA256})"
        )
    return out_bytes


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Reconstruct Pliny Naturalis Historia Book 20 Latin control excerpt (M8C/M8E-A)."
    )
    src = parser.add_mutually_exclusive_group(required=True)
    src.add_argument("--xml-file", type=pathlib.Path, help="Path to local PerseusDL TEI XML file.")
    src.add_argument(
        "--fetch",
        action="store_true",
        help=f"Download pinned TEI XML from PerseusDL commit {PERSEUS_COMMIT}.",
    )
    parser.add_argument(
        "--out",
        type=pathlib.Path,
        default=pathlib.Path(DEFAULT_OUT),
        help=f"Output plaintext path (default: {DEFAULT_OUT}).",
    )
    parser.add_argument(
        "--overwrite",
        action="store_true",
        help="Allow overwriting an existing output file.",
    )
    args = parser.parse_args()

    if args.out.exists() and not args.overwrite:
        print(
            f"error: refusing to overwrite existing file '{args.out}' without --overwrite",
            file=sys.stderr,
        )
        return 1

    try:
        if args.fetch:
            req = urllib.request.Request(PERSEUS_URL, headers={"User-Agent": "nullwake-pliny-reconstruct/0.1"})
            with urllib.request.urlopen(req, timeout=60) as resp:
                xml_bytes = resp.read()
        else:
            xml_bytes = args.xml_file.read_bytes()

        out_bytes = reconstruct_excerpt(xml_bytes)
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_bytes(out_bytes)
    except Exception as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1

    line_count = out_bytes.count(b"\n")
    print(
        f"OK  bytes={len(out_bytes)} lines={line_count} words={TARGET_WORDS} "
        f"sha256={EXPECTED_OUT_SHA256} out={args.out}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
