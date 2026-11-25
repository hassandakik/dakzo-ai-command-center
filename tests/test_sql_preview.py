"""Exercises the preview SQL workflow, not the Rust binary or IPC."""
import sqlite3, tempfile, unittest, hashlib, pathlib, uuid
M=pathlib.Path(__file__).resolve().parents[1]/'src-tauri/migrations/0001_foundation.sql'
H=lambda x:hashlib.sha256(x.encode()).hexdigest()
P='synthetic-preview'; B='IMPLEMENTATION_AND_CONTAINMENT_GATES_OPEN'; F='fixture-v1:alpha.txt,beta.txt,gamma.txt'; T='2026-11-25T00:00:00Z'
class Tests(unittest.TestCase):
 def setUp(self):
  self.temp=tempfile.TemporaryDirectory();self.path=pathlib.Path(self.temp.name)/'test.sqlite';self.c=sqlite3.connect(self.path);self.c.executescript(M.read_text());self.c.execute('INSERT INTO schema_migrations VALUES(1,?,?,?)',('0001_foundation',T,H(M.read_text())));self.c.execute('INSERT INTO projects VALUES(?,?,?,?,?,?,?)',(P,'Synthetic preview','synthetic://fixed-fixture',None,'SYNTHETIC','ACTIVE',1));self.c.execute('INSERT INTO policies VALUES(?,?,?,?,?,NULL)',(P,1,H(B),'preview-only',T));self.c.execute('INSERT INTO objectives VALUES(?,?,?)',(P,'preview','Synthetic file count'));self.c.execute('INSERT INTO plans VALUES(?,?,?,?,?)',(P,'preview','preview',1,H(F)));self.c.commit()
 def tearDown(self):self.c.close();self.temp.cleanup()
 def submit(self,key):
  old=self.c.execute('SELECT task_id FROM task_submissions WHERE project_id=? AND actor=? AND idempotency_key=?',(P,'preview-ui',key)).fetchone()
  if old:return old[0]
  id=str(uuid.uuid4());
  with self.c:
   self.c.execute("INSERT INTO tasks(project_id,id,plan_id,plan_revision,kind,state,created_utc,updated_utc,max_attempts,max_runtime_ms) VALUES(?,?,'preview',1,'SYNTHETIC_FILE_COUNT','CREATED',?,?,1,1000)",(P,id,T,T));self.c.execute("UPDATE tasks SET state='PLANNING',state_version=1 WHERE project_id=? AND id=? AND state='CREATED'",(P,id));self.c.execute("UPDATE tasks SET state='BLOCKED',state_version=2,blocker_code=? WHERE project_id=? AND id=? AND state='PLANNING'",(B,P,id));self.c.execute("INSERT INTO task_submissions VALUES(?,'preview-ui',?,?,?)",(P,key,H(F),id))
  return id
 def test_blocked(self):
  self.submit('k');self.assertEqual(self.c.execute('SELECT state,state_version,blocker_code FROM tasks').fetchone(),('BLOCKED',2,B));self.assertEqual(self.c.execute('SELECT stop_latched FROM supervisor_state').fetchone(),(1,));self.assertEqual(self.c.execute('SELECT count(*) FROM operations').fetchone(),(0,))
 def test_idempotency(self):
  self.assertEqual(self.submit('k'),self.submit('k'));self.assertEqual(self.c.execute('SELECT count(*) FROM tasks').fetchone(),(1,))
 def test_restart(self):
  id=self.submit('k');self.c.close();self.c=sqlite3.connect(self.path);self.assertEqual(self.c.execute('SELECT id,state FROM tasks').fetchone(),(id,'BLOCKED'));self.assertEqual(self.c.execute('PRAGMA integrity_check').fetchone(),('ok',))
 def test_completion_denied(self):
  self.submit('k');
  with self.assertRaises(sqlite3.IntegrityError):self.c.execute("UPDATE tasks SET state='COMPLETED'")
 def test_real_project_denied(self):
  with self.assertRaises(sqlite3.IntegrityError):self.c.execute("INSERT INTO projects VALUES('real','Real','real',NULL,'REAL','ACTIVE',1)")
if __name__=='__main__':unittest.main(verbosity=2)
