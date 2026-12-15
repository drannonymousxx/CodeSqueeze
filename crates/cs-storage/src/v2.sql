ALTER TABLE files ADD COLUMN analysis TEXT;
CREATE TABLE facts(
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    start_byte INTEGER NOT NULL,
    end_byte INTEGER NOT NULL,
    PRIMARY KEY(file_id,start_byte,end_byte,kind,name)
) STRICT, WITHOUT ROWID;
CREATE INDEX facts_by_name ON facts(name,kind);
