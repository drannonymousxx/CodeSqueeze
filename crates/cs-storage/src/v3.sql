CREATE TABLE handoffs(
    ordinal INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE CHECK(length(id) BETWEEN 1 AND 48),
    revision TEXT NOT NULL CHECK(length(revision)=32),
    updated INTEGER NOT NULL CHECK(updated>=0),
    payload BLOB NOT NULL CHECK(length(payload) BETWEEN 1 AND 16384)
) STRICT;
CREATE INDEX handoffs_by_age ON handoffs(updated);
