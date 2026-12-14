"""Export the beta workspaces to a local, verified SQLite snapshot. No session tokens."""
import argparse
import json
import os
from pathlib import Path
import sqlite3
import urllib.request

MIGRATION = Path(__file__).parent / "migrations/0002_workspace.sql"


def cloud():
    root = "https://api.cloudflare.com/client/v4/accounts"

    def request(path, body=None):
        headers = {"Authorization": "Bearer " + os.environ["CLOUDFLARE_API_TOKEN"],
                   "Content-Type": "application/json"}
        data = None if body is None else json.dumps(body).encode()
        with urllib.request.urlopen(urllib.request.Request(root + path, data, headers), timeout=30) as resp:
            obj = json.load(resp)
            if not obj["success"]:
                raise RuntimeError("Cloudflare rejected the backup request")
            return obj["result"]

    account, = request("")
    prefix = "/" + account["id"] + "/d1/database"
    db, = [v for v in request(prefix) if v["name"] == "sputnik-tasks-beta"]
    print("Beta DB size", db.get("file_size"), "bytes, free plan limit 500 MB")
    url = prefix + "/" + db["uuid"] + "/query"

    def query(sql, *args):
        return request(url, {"sql": sql, "params": list(args)})[0]["results"]

    # Every document contains its own membership. Reconstruct the ACL from the exact version read.
    for row in query("SELECT id FROM workspaces ORDER BY id"):
        item, = query("SELECT body FROM workspaces WHERE id=?", row["id"])
        yield json.loads(item["body"])


def restore_local(docs, path):
    with open(path, "xb"):
        pass
    os.chmod(path, 0o600)
    db = sqlite3.connect(path)
    try:
        db.execute("PRAGMA foreign_keys=ON")
        db.executescript(MIGRATION.read_text(encoding="utf-8"))
        with db:
            for doc in docs:
                owner, = [m for m, role in doc["people"].items() if role == "owner"]
                db.execute("INSERT INTO workspaces VALUES(?,?,?,?)",
                           (doc["id"], owner, doc["rev"], json.dumps(doc, ensure_ascii=False)))
                db.executemany("INSERT INTO workspace_access VALUES(?,?)",
                               [(m, doc["id"]) for m in doc["people"]])
    finally:
        db.close()


def verify(path):
    db = sqlite3.connect(Path(path).resolve().as_uri() + "?mode=ro", uri=True)
    try:
        if db.execute("PRAGMA integrity_check").fetchall() != [("ok",)] or db.execute("PRAGMA foreign_key_check").fetchall():
            raise ValueError("Invalid SQLite file")
        count = 0
        for key, owner, rev, data in db.execute("SELECT id,owner,rev,body FROM workspaces"):
            doc = json.loads(data)
            members = {m for m, in db.execute("SELECT email FROM workspace_access WHERE workspace=?", (key,))}
            if doc["id"] != key or doc["rev"] != rev or set(doc["people"]) != members or doc["people"][owner] != "owner":
                raise ValueError("Invalid workspace or permissions")
            lists = {v["id"] for v in doc["lists"]}
            for task in doc["tasks"]:
                if task["source"] not in task["places"] or not set(task["places"]).issubset(lists):
                    raise ValueError("Invalid task placement")
            count += 1
        return count
    finally:
        db.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path", type=Path)
    parser.add_argument("--verify-only", action="store_true")
    args = parser.parse_args()
    if not args.verify_only:
        if Path(__file__).resolve().parents[1] in args.path.resolve().parents:
            parser.error("Choose a private file outside the repository")
        restore_local(cloud(), args.path)
    print("Verified workspaces", verify(args.path))
