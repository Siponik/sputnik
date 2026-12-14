import sqlite3
import unittest
from pathlib import Path

ROOT = Path(__file__).parent


class Tasks(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(':memory:')
        self.addCleanup(self.db.close)
        self.db.execute('PRAGMA foreign_keys=ON')
        self.db.executescript((ROOT / 'migrations/0001_tasks.sql').read_text())
        self.db.executescript("""
            INSERT INTO projects VALUES ('game','Game'),('other','Other');
            INSERT INTO members VALUES ('game','artist','owner'),('game','dev','editor'),
                ('other','guest','editor');
            INSERT INTO lists VALUES ('game','board','Main','board'),
                ('game','art','Assets','pipeline'),('other','private','Private','board');
            INSERT INTO tasks(project_id,id,source_list,title) VALUES ('game','mine','board','Mine');
            INSERT INTO steps VALUES ('game','mine',1,'Model','art','artist',NULL),
                ('game','mine',2,'Import','code','dev',NULL);
        """)

    def finish(self, step, user, revision):
        return self.db.execute((ROOT / 'finish-step.sql').read_text(),
                               ('game','mine',step,user,revision,100+step)).fetchall()

    def test_handoff(self):
        self.assertEqual(self.finish(2,'dev',1), [])
        self.assertEqual(self.finish(1,'dev',1), [])
        self.assertEqual(self.finish(1,'artist',1), [(1,)])
        self.assertEqual(self.finish(1,'artist',1), [])
        self.assertEqual(self.db.execute('SELECT assignee FROM active_steps').fetchall(), [('dev',)])
        self.assertEqual(self.db.execute('SELECT completed_at FROM tasks').fetchone(), (None,))
        self.assertEqual(self.finish(2,'dev',1), [])
        self.assertEqual(self.finish(2,'dev',2), [(2,)])
        self.assertEqual(self.db.execute('SELECT completed_at FROM tasks').fetchone(), (102,))
        self.assertEqual(self.db.execute('SELECT actor FROM handoffs ORDER BY revision').fetchall(),
                         [('artist',), ('dev',)])

    def test_viewer(self):
        self.db.execute("UPDATE members SET role='viewer' WHERE user_id='artist'")
        self.assertEqual(self.finish(1,'artist',1), [])

    def test_isolation(self):
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute("UPDATE steps SET assignee='guest'")
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute("INSERT INTO placements VALUES ('game','private','mine','todo',1)")

    def test_detach(self):
        self.db.execute("INSERT INTO placements VALUES ('game','art','mine','todo',1)")
        self.db.execute("DELETE FROM placements")
        self.assertEqual(self.db.execute('SELECT count(*) FROM tasks').fetchone(), (1,))


if __name__ == '__main__':
    unittest.main()
