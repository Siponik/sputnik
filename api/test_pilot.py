import json
import sqlite3
import subprocess
import tempfile
import unittest
from pathlib import Path

from pilot import extract, rehearse, report, rollback


def fixture():
    cache = {"lists": [{"id": name, "title": name} for name in ("board", "art", "home")],
             "tasks": {"board": [{"id": "launch", "title": "Локация", "due": "2026-12-16"},
                                 {"id": "check", "title": "Баланс", "parent": "launch"}],
                       "art": [{"id": "mine", "title": "Шахта", "notes": "Проверка UV"}],
                       "home": [{"id": "private", "title": "Личное"}]}}
    layer = {"spheres": {"game": {"name": "Игра"}},
             "lists": {"board": {"sphere": "game", "view": "kanban"},
                       "art": {"sphere": "game", "view": "pipe"},
                       "home": {"sphere": "family", "view": "list"}},
             "tasks": {"launch": {"group": ["mine"], "repeat": {"every": "week"},
                                  "remind": [{"kind": "lead", "min": 15}]},
                       "mine": {"status": "uv", "stageLog": [{"at": 1000, "stage": "uv"}],
                                "attachments": [{"id": "file1"}], "who": "art@example.invalid",
                                "placements": {"board": {"pin": True, "status": "review"}}}}}
    return extract(cache, layer, "game")


class Pilot(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name) / "copy.sqlite"
        self.owner = "owner@example.invalid"
        self.data = fixture()
        self.doc = rehearse(self.data, self.owner, self.path)

    def test_roundtrip(self):
        self.assertNotIn("private", json.dumps(self.doc))
        self.assertEqual(self.doc, rehearse(self.data, self.owner, self.path))
        self.assertEqual(self.data, rollback(self.doc))
        launch, check, mine = self.doc["tasks"]
        self.assertEqual(check["parent"], launch["id"])
        self.assertEqual(launch["group"], [mine["id"]])
        self.assertEqual(len(mine["places"]), 2)
        self.assertEqual(mine["assignee"], "art@example.invalid")

    def test_reverse_model_edits(self):
        # Run the same command handler that the D1 worker uses.
        js = """
        import {apply} from './model.mjs';
        import {readFileSync} from 'node:fs';
        let doc=JSON.parse(readFileSync(0,'utf8'));
        const actor=Object.keys(doc.people)[0];
        for(const a of [{type:'rename',task:doc.tasks[0].id,title:'Шахта 2'},
                        {type:'done',task:doc.tasks[1].id},
                        {type:'task',task:crypto.randomUUID(),title:'Тележка',list:doc.lists[1].id}])
            doc=apply(doc,a,actor,1234567);
        console.log(JSON.stringify(doc));
        """
        changed = json.loads(subprocess.check_output(
            ["node", "--input-type=module", "-e", js], cwd=Path(__file__).parent,
            input=json.dumps(self.doc).encode()))
        with sqlite3.connect(self.path) as db:
            db.execute("UPDATE workspaces SET body=?,rev=?", (json.dumps(changed), changed["rev"]))
        db.close()
        restored = rollback(rehearse(self.data, self.owner, self.path))
        self.assertEqual(restored["tasks"]["board"][0]["title"], "Шахта 2")
        self.assertEqual(restored["tasks"]["board"][1]["status"], "completed")
        self.assertEqual(restored["tasks"]["art"][-1]["title"], "Тележка")
        self.assertEqual(restored["taskMeta"]["mine"], self.data["taskMeta"]["mine"])
        self.assertEqual(report(self.data, restored)["differences"], {"tasks":"changed", "taskMeta":"changed"})
        self.assertEqual(self.data, fixture())

    def test_conflicts(self):
        self.data["name"] = "Другой снимок"
        with self.assertRaises(ValueError):
            rehearse(self.data, self.owner, self.path)
        self.doc["tasks"][0]["steps"] = [{"title": "New"}]
        with self.assertRaisesRegex(ValueError, "steps"):
            rollback(self.doc)


if __name__ == "__main__":
    unittest.main()
