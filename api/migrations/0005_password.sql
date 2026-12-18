-- Personal database only. Local accounts never claim an email address.
CREATE TABLE password_accounts (
  username TEXT PRIMARY KEY NOT NULL,
  subject TEXT NOT NULL UNIQUE,
  salt TEXT NOT NULL,
  verifier TEXT NOT NULL
);
CREATE TABLE login_attempts (
  bucket TEXT PRIMARY KEY NOT NULL,
  until_ms INTEGER NOT NULL,
  attempts INTEGER NOT NULL
);
CREATE INDEX attempts_expiry ON login_attempts(until_ms);
