import sqlite3
import tempfile
import unittest
from pathlib import Path
from backup import restore_local, verify


class Backup(unittest.TestCase):
    def test_roundtrip(self):
        doc = {"id":"p","rev":2,"people":{"a":"owner","b":"viewer"},
               "lists":[{"id":"l"}],"tasks":[{"source":"l","places":{"l":1}}]}
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder) / "test.sqlite"
            restore_local([doc], file)
            self.assertEqual(verify(file), 1)
            with self.assertRaises(FileExistsError):
                restore_local([], file)
            db = sqlite3.connect(file)
            with db:
                db.execute("DELETE FROM workspace_access WHERE email='b'")
            db.close()
            with self.assertRaises(ValueError):
                verify(file)


if __name__ == "__main__":
    unittest.main()
