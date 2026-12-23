# SQLite fixtures

Database files written by sqlite3 3.54.0 — Homebrew's, except for the last pair, whose log had to be
copied out of a session still holding it, which was macOS's own build — rather than by Verilume's
reader, so that the tests read what another implementation produced. Each passes
`PRAGMA integrity_check`. They are used by the reader's unit tests (`src/sqlite.rs`, `mod tests`),
by the command test (`src/headless.rs`, `sqlite_browse`) and by the GUI self-test's
`SQLite browse:` step (`src/self_test.rs`).

| Fixture | What it is |
|---|---|
| `sales.sqlite` | 64 pages of 512 bytes with 12 reserved, UTF-8, 32 KB. `sales` (root 2) holds 402 rows over 42 leaf pages reached through an interior root page: row n has `city` 撒马尔罕, `Bukhara,Five`, Khiva, Tashkent in turn, `qty` n but NULL every 7th row, `price` n × 0.25, `note` the blob X'000102', and `tag` "plain" but `said "hi"` newline `again` every 13th row, so a value carries a comma, a double quote and a line break at once. Row 401's `tag` is the 445-character lorem ipsum passage: its record is 463 bytes against a spill threshold of 465, so it is the longest value that still fits on a page, and its cell ends at that page's last usable byte. `kv` is WITHOUT ROWID (root 63, an index b-tree), `sales_city` is an index whose root page 47 is an interior index page (type 2), `big_sales` is a view and `sales_after_delete` a trigger, both with root page 0. The `CREATE TABLE` of `quarterly_regional_sales_summary_backup` is 517 characters, so its row in `sqlite_master` spills onto overflow page 45 and only reassembles by following the chain. |
| `vacuum.sqlite` | 14 pages of 512 bytes, UTF-8, and in auto-vacuum mode, which is what puts a pointer map on page 2 and shifts every later page's meaning. `book` (root 3, an interior page) holds 285 rows: `title` "Book n" and `pages` 7n, so the pages column sums to 285285. |
| `utf16.sqlite` | 2 pages of 1024 bytes, UTF-16le. `greet` holds three rows: Naomie, `Bonjour à tous`, `你好，世界`. A text serial type counts bytes, not characters, so this file is where the encoding is checked rather than assumed. |
| `wal.sqlite` and `wal.sqlite-wal` | A database behind its own write-ahead log, which is the state a live database is copied into: the file is a single page whose header names no encoding and no schema format, because the page 1 it was made with was never written again, and the log's 7 frames hold the real page 1, the table, the index and all three rows. `wal.sqlite` alone is an empty database to `sqlite3`; with its log it is `readings` with `bishkek` at 25. The last frame of the log belongs to no transaction that finished: its size-of-database field is zero, so `sqlite3` finds no `Bishkek` row in the pair and one in the same log whose frame names a size of 3. That one field of one frame is the whole difference between the row that is there and the row that is not, so it is in the fixture and in the tests. |

The content comes from this SQL, run in a fresh file; the committed `sales.sqlite` and
`vacuum.sqlite` hold more pages and different page numbers, because they were built over a longer
history of inserts, an index added afterwards, and a rebuild, and that layout is part of what the
tests read. Nothing hashes these files: the tests ask SQLite's own questions of them.

```sql
-- sales.sqlite
PRAGMA page_size=512;
CREATE TABLE sales(city TEXT NOT NULL, qty INTEGER, price REAL, note BLOB, tag TEXT);
-- 402 rows: city cycles through the four names, qty is NULL every 7th row, price is n/4,
-- note is the 3-byte blob, tag holds a comma, two quotes and a newline every 13th row.
UPDATE sales SET tag = <the 445-character lorem ipsum passage> WHERE rowid = 401;
CREATE TABLE quarterly_regional_sales_summary_backup(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  region_name_0 VARCHAR(64) NOT NULL DEFAULT 'unset',
  ... eight of those, which is what makes the statement 517 characters long ...
  note TEXT
);
INSERT INTO quarterly_regional_sales_summary_backup DEFAULT VALUES;
CREATE INDEX sales_city ON sales(city);
CREATE TABLE kv(k TEXT PRIMARY KEY, v INTEGER) WITHOUT ROWID;
INSERT INTO kv VALUES ('alpha', 1), ('beta', 2);
CREATE VIEW big_sales AS SELECT city, qty FROM sales WHERE qty > 10;
CREATE TRIGGER sales_after_delete AFTER DELETE ON sales BEGIN SELECT 1; END;

-- vacuum.sqlite, with auto_vacuum set before the first table so that page 2 is a pointer map
PRAGMA auto_vacuum=FULL;
PRAGMA page_size=512;
CREATE TABLE book(title TEXT, pages INTEGER);
INSERT INTO book VALUES ('Book 1', 7), ... ('Book 285', 1995);

-- utf16.sqlite, which the SQL below writes byte for byte
PRAGMA page_size=1024;
PRAGMA encoding='UTF-16le';
CREATE TABLE greet(who TEXT, n INTEGER);
INSERT INTO greet VALUES ('Naomie', 3), ('Bonjour à tous', 4), ('你好，世界', 5);

-- wal.sqlite and wal.sqlite-wal, which need more than SQL, and is below
PRAGMA page_size=1024;
PRAGMA journal_mode=WAL;
CREATE TABLE readings(station TEXT NOT NULL, deg REAL, taken TEXT);
INSERT INTO readings VALUES('bishkek',21.5,'2026-06-01'),('tallas',28.0,'2026-06-01'),
  ('naryn',18.25,'2026-06-01');
UPDATE readings SET deg=25.0 WHERE station='bishkek';
CREATE INDEX ix_deg ON readings(deg);
```

## The write-ahead log fixture

The pair is not a file that `sqlite3` can be asked to leave behind, because opening a database hands
its log back into it: the two copies have to be taken while the session that wrote them still holds
the database, and the frame of a transaction that never finished has to be appended afterwards by
hand. So, with the SQL above run in a session that stays open: copy `db.sqlite` out as `wal.sqlite`
and `db.sqlite-wal` out as `wal.sqlite-wal`, which is a file of one page and a log of six frames —
the schema, then the table and its index, with the UPDATE's page among them.

The seventh frame is then written by hand: a page of the size the header names, holding the log's
newest page 2 with `bishkek` changed to `Bishkek`. Its page number is 2 and its size-of-database
field is 0, which is how a frame no transaction finished is marked; its two salts are the header's;
and its checksum pair is the sixth frame's pair continued over the first eight bytes of its own
header and then over the page. That is what makes it a frame a walk accepts and still not a row
anyone may read: asked for `WHERE station = 'Bishkek'`, `sqlite3` answers `0` for these bytes, and
the same log whose tail frame names a size of 3, with its checksum written again to match, answers
`1`. That one field of one frame is the whole difference between a row that is there and one that is
not, and is what the reader's tests are held to.
