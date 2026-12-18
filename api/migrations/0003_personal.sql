-- An identity is the verified issuer subject, never a user supplied address.
CREATE TABLE personal_accounts (subject TEXT PRIMARY KEY NOT NULL, created INTEGER NOT NULL);
CREATE TABLE personal_sessions (
 digest TEXT PRIMARY KEY REFERENCES cloud_sessions(digest) ON DELETE CASCADE,
 subject TEXT NOT NULL
);
CREATE TABLE personal_records (
 subject TEXT NOT NULL,
 kind TEXT NOT NULL CHECK(kind IN ('list','task','calendar','event','layer','note')),
 parent TEXT NOT NULL,
 id TEXT NOT NULL,
 rev INTEGER NOT NULL,
 body TEXT NOT NULL CHECK(json_valid(body)),
 PRIMARY KEY(subject,kind,parent,id)
);
CREATE TABLE personal_commits (
 subject TEXT NOT NULL, rev INTEGER NOT NULL, request TEXT NOT NULL,
 stamp INTEGER NOT NULL, PRIMARY KEY(subject,rev), UNIQUE(subject,request)
);
