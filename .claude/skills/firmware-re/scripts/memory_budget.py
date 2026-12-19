#!/usr/bin/env python3
"""Compute explicit independent allocation-pool budgets from JSON. Exit 1 if over budget."""
import argparse
import json
from pathlib import Path

def integer(value, field, minimum=0):
    if type(value) is not int or value < minimum:
        raise ValueError(f"{field} must be integer >= {minimum}")
    return value

def named(obj, field):
    if not isinstance(obj, dict):
        raise ValueError(f"{field} must be an object")
    n = obj.get("name")
    if not isinstance(n, str) or not n.strip():
        raise ValueError(f"{field}.name must be nonempty text")
    return n

def strict_fields(obj, required, optional, label):
    unknown = set(obj) - required - optional
    missing = required - set(obj)
    if unknown or missing:
        raise ValueError(f"{label}: unexpected {sorted(unknown)}, missing {sorted(missing)}")

def calculate(spec):
    if not isinstance(spec, dict):
        raise ValueError("input must be a JSON object")
    strict_fields(spec, {"pools"}, set(), "root")
    pools = spec["pools"]
    if not isinstance(pools, list) or not pools:
        raise ValueError("pools must be a nonempty list")
    result, seen = [], set()
    for pool in pools:
        name = named(pool, "pool")
        strict_fields(pool, {"name","capacity","items"}, {"reserve"}, name)
        if name in seen:
            raise ValueError(f"duplicate pool {name}")
        seen.add(name)
        capacity = integer(pool["capacity"], f"{name}.capacity")
        reserve = integer(pool.get("reserve", 0), f"{name}.reserve")
        items = pool["items"]
        if not isinstance(items, list):
            raise ValueError(f"{name}.items must be a list")
        used, rows, item_names = 0, [], set()
        for item in items:
            label = named(item, "item")
            strict_fields(item, {"name","bytes"}, {"count","align"}, label)
            if label in item_names:
                raise ValueError(f"duplicate item {name}/{label}")
            item_names.add(label)
            raw = integer(item["bytes"], f"{label}.bytes")
            count = integer(item.get("count", 1), f"{label}.count")
            align = integer(item.get("align", 1), f"{label}.align", 1)
            if align & (align-1):
                raise ValueError(f"{label}.align must be a power of two")
            rounded = (raw+align-1)//align*align
            charge = rounded*count
            used += charge
            rows.append({"name": label, "bytes_each": raw, "align": align, "count": count,
                         "charged_bytes": charge, "padding_bytes": (rounded-raw)*count})
        free = capacity-used-reserve
        result.append({"name": name, "capacity_bytes": capacity, "reserve_bytes": reserve,
                       "allocation_bytes": used, "total_charged_bytes": used+reserve,
                       "remaining_bytes": free, "fits": free>=0, "items": rows})
    return {"fits": all(p["fits"] for p in result), "pools": result,
            "note": "Independent, simultaneous pools; per-item stride rounding only, not actual linker placement or lifetime analysis."}

def reject_duplicate_keys(pairs):
    result = {}
    for k, v in pairs:
        if k in result:
            raise ValueError(f"duplicate JSON key {k}")
        result[k] = v
    return result

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("budget", type=Path)
    args = p.parse_args()
    try:
        with args.budget.open(encoding="utf-8") as f:
            budget = json.load(f, object_pairs_hook=reject_duplicate_keys)
        r = calculate(budget)
        print(json.dumps(r, indent=2))
        raise SystemExit(0 if r["fits"] else 1)
    except (OSError, ValueError) as e:
        p.exit(2, f"{e}\n")

if __name__ == "__main__":
    main()
