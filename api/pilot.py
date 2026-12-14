"""Offline rehearsal only. Never opens a live profile for writing or contacts D1."""
import argparse
import hashlib
import json
import sqlite3
import uuid
from copy import deepcopy
from pathlib import Path

from backup import restore_local, verify


def encode(obj):
    return json.dumps(obj, sort_keys=True, ensure_ascii=False, separators=(",", ":"), allow_nan=False)


def extract(cache, layer, sphere):
    """Select one sphere. Deliberately omit credentials, calendars, notes and global settings."""
    name = layer["spheres"][sphere]["name"]
    lists, tasks, lists_meta, tasks_meta = [], {}, {}, {}
    for item in cache["lists"]:
        lid = item["id"]
        meta = layer["lists"].get(lid, {})
        if meta.get("sphere") != sphere or meta.get("gone"):
            continue
        if lid in tasks or lid not in cache["tasks"]:
            raise ValueError("Duplicate or uncached list")
        lists.append(item)
        lists_meta[lid] = meta
        tasks[lid] = cache["tasks"][lid]
        for task in tasks[lid]:
            key = task["id"]
            if key.startswith("tmp-") or key in tasks_meta:
                raise ValueError("Pending or duplicate task")
            tasks_meta[key] = layer["tasks"].get(key, {})
    if not lists:
        raise ValueError("No lists in selected sphere")
    for rows in tasks.values():
        for t in rows:
            meta = tasks_meta[t["id"]]
            if t.get("parent") and t["parent"] not in {x["id"] for x in rows}:
                raise ValueError("Missing parent")
            for field in ("group", "needs"):
                if not set(meta.get(field) or []) <= tasks_meta.keys():
                    raise ValueError("Reference outside sphere")
            if not set(meta.get("placements") or {}) <= lists_meta.keys():
                raise ValueError("Placement outside sphere")
    return {"sphere": sphere, "name": name, "lists": lists, "tasks": tasks,
            "listMeta": lists_meta, "taskMeta": tasks_meta}


def convert(snapshot, owner):
    namespace = uuid.uuid5(uuid.NAMESPACE_URL, encode([owner, snapshot["sphere"]]))
    def uid(kind, key):
        return str(uuid.uuid5(namespace, encode([kind, key])))
    lists, tasks = [], []
    for row in snapshot["lists"]:
        lid = row["id"]
        meta = snapshot["listMeta"][lid]
        kind = {"kanban": "board", "pipe": "pipeline", "stickers": "stickers", "list": "list"}.get(meta.get("view"))
        if not kind:
            raise ValueError("Export resolved list views before import")
        lists.append(dict(id=uid("list", lid), title=row["title"], kind=kind, legacy=lid))
        for t in snapshot["tasks"][lid]:
            key = t["id"]
            m = snapshot["taskMeta"][key]
            places = {uid("list", k): 0 for k, v in (m.get("placements") or {}).items() if v.get("pin") is True}
            places[uid("list", lid)] = 0
            task = dict(id=uid("task", key), legacy=key, source=uid("list", lid),
                        places=places, title=t["title"], done=t.get("status") == "completed",
                        steps=[], history=[], due=t.get("due"), assignee=m.get("who"),
                        parent=uid("task", t["parent"]) if t.get("parent") else None)
            for field in ("group", "needs"):
                task[field] = [uid("task", ref) for ref in m.get(field) or []]
            tasks.append(task)
    doc = dict(id=str(namespace), title=snapshot["name"], people={owner: "owner"},
               lists=lists, tasks=tasks, templates=[], rev=1,
               pilot={"digest": hashlib.sha256(encode(snapshot).encode()).hexdigest(), "original": snapshot})
    if len(encode(doc).encode()) >= 1500000:
        raise ValueError("Over pilot size limit")
    return doc


def load(path):
    if verify(path) != 1:
        raise ValueError("Expected one rehearsal workspace")
    db = sqlite3.connect(Path(path).resolve().as_uri() + "?mode=ro", uri=True)
    try:
        doc = json.loads(db.execute("SELECT body FROM workspaces").fetchone()[0])
    finally:
        db.close()
    pilot = doc["pilot"]
    if hashlib.sha256(encode(pilot["original"]).encode()).hexdigest() != pilot["digest"]:
        raise ValueError("Damaged baseline")
    return doc


def rehearse(snapshot, owner, path):
    doc = convert(snapshot, owner)
    if Path(path).exists():
        current = load(path)
        if current["id"] != doc["id"] or current["pilot"]["digest"] != doc["pilot"]["digest"]:
            raise ValueError("Source changed. Choose a new destination")
        return current
    restore_local([doc], path)
    return load(path)


def rollback(doc):
    """Rebuild a new local copy. Reject unhandled changes instead of silently losing them."""
    result = deepcopy(doc["pilot"]["original"])
    owner, = [k for k, v in doc["people"].items() if v == "owner"]
    base = convert(result, owner)
    for field in set(doc) | set(base):
        if field not in ("rev", "tasks", "pilot") and doc.get(field) != base.get(field):
            raise ValueError("Review workspace change: " + field)
    old = {t["id"]: t for t in base["tasks"]}
    native = {t["id"]: t for rows in result["tasks"].values() for t in rows}
    lids = {l["id"]: l["legacy"] for l in base["lists"]}
    seen = set()
    for task in doc["tasks"]:
        key = task["id"]
        if key in seen:
            raise ValueError("Duplicate task")
        seen.add(key)
        if key not in old:
            lid = lids[task["source"]]
            legacy = "pilot-" + key
            if legacy in native:
                raise ValueError("ID collision")
            old[key] = dict(id=key, title="", done=False, steps=[], history=[],
                            source=task["source"], places={task["source"]: 0})
            result["taskMeta"][legacy] = {}
            native[legacy] = dict(id=legacy, status="needsAction")
            result["tasks"][lid].append(native[legacy])
        else:
            legacy = old[key]["legacy"]
        original = old[key]
        for field in set(original) | set(task):
            if field not in ("title", "done", "due") and task.get(field) != original.get(field):
                raise ValueError("Review task change: " + field)
        target = native[legacy]
        for field in ("title", "due"):
            if task.get(field) != original.get(field):
                target[field] = task.get(field)
        if task["done"] != original["done"]:
            target["status"] = "completed" if task["done"] else "needsAction"
            target.pop("completed", None)
    if seen != old.keys():
        raise ValueError("Review deleted tasks")
    return result


def report(before, after):
    changes = {}
    for field in before:
        if before[field] != after[field]:
            changes[field] = "changed"
    m = before["taskMeta"]
    return dict(lists=len(before["lists"]), tasks=len(m), differences=changes,
                subtaskCount=sum(bool(t.get("parent")) for rows in before["tasks"].values() for t in rows),
                preservedInSnapshot={f: sum(bool(t.get(f)) for t in m.values())
                                     for f in ("stageLog", "repeat", "remind", "attachments", "folder")},
                mode="offline-only")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for key in ("cache", "layer", "sphere", "owner", "database"):
        p.add_argument(key)
    p.add_argument("--export", type=Path)
    args = p.parse_args()
    source = extract(*(json.loads(Path(x).read_text(encoding="utf-8-sig"))
                       for x in (args.cache, args.layer)), args.sphere)
    restored = rollback(rehearse(source, args.owner, args.database))
    print(encode(report(source, restored)))
    if args.export:
        with args.export.open("x", encoding="utf-8") as out:
            args.export.chmod(0o600)
            out.write(encode(restored))
