#!/usr/bin/env python3
import json
import sys

path = sys.argv[1] if len(sys.argv) > 1 else "runs/m3b-006-live/result.json"
raw = json.load(open(path, encoding="utf-8"))
r = raw["result"] if isinstance(raw, dict) and "result" in raw else raw
print("final_hash", r["final_state_hash"])
print("duration", r["duration_seconds"], "end", r["end_unix_seconds"])
print("decisions", len(r["decision_log"]))
for i, d in enumerate(r["decision_log"]):
    inf = d.get("inference") or {}
    print(
        f"--- decision {i} t={d['sim_unix_seconds']} outcome={d['outcome']} action={d['selected_action']}"
    )
    print("  provider", inf.get("provider_id"), "model", inf.get("model_id"))
    print(
        "  prompts",
        inf.get("prompt_system_version"),
        inf.get("prompt_profile_id"),
        inf.get("prompt_profile_version"),
    )
    print(
        "  validation",
        inf.get("validation_status"),
        "latency_ms",
        inf.get("wall_clock_latency_ms"),
    )
    print("  tokens", inf.get("token_usage"))
    rid = inf.get("request_id") or ""
    print("  request_id", rid[:16] + ("..." if len(rid) > 16 else ""))
    print("  obs_keys", sorted(d["observation"].keys()))
