#!/usr/bin/env python3
"""Helper: extract decision_log from a result.json for Rust replay tests (optional)."""
import json
import sys

if __name__ == "__main__":
    path = sys.argv[1]
    out = sys.argv[2] if len(sys.argv) > 2 else "decision_log.json"
    data = json.load(open(path, encoding="utf-8"))
    json.dump(data["decision_log"], open(out, "w", encoding="utf-8"), indent=2)
    print(f"wrote {len(data['decision_log'])} decisions to {out}")
