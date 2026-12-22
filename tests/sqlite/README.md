# SQLite fixtures

Database files written by sqlite3 3.54.0 (Homebrew) rather than by BigText's own reader, so that
the tests read what another implementation produced. Each passes `PRAGMA integrity_check`. They
are used by the reader's unit tests (`src/sqlite.rs`, `mod tests`), by the command test
(`src/headless.rs`, `sqlite_browse`) and by the GUI self-test's `SQLite browse:` step
(`src/self_test.rs`).

| Fixture | What it is |
|---|---|
| `sales.sqlite` | 64 pages of 512 bytes with 12 reserved, UTF-8, 32 KB. `sales` (root 2) holds 402 rows over 42 leaf pages reached through an interior root page: row n has `city` 撒马尔罕, `Bukhara,Five`, Khiva, Tashkent in turn, `qty` n but NULL every 7th row, `price` n × 0.25, `note` the blob X'000102', and `tag` "plain" but `said "hi"` newline `again` every 13th row, so a value carries a comma, a double quote and a line break at once. Row 401's `tag` is the 445-character lorem ipsum passage: its record is 463 bytes against a spill threshold of 465, so it is the longest value that still fits on a page, and its cell ends at that page's last usable byte. `kv` is WITHOUT ROWID (root 63, an index b-tree), `sales_city` is an index whose root page 47 is an interior index page (type 2), `big_sales` is a view and `sales_after_delete` a trigger, both with root page 0. The `CREATE TABLE` of `quarterly_regional_sales_summary_backup` is 517 characters, so its row in `sqlite_master` spills onto overflow page 45 and only reassembles by following the chain. |
| `vacuum.sqlite` | 14 pages of 512 bytes, UTF-8, and in auto-vacuum mode, which is what puts a pointer map on page 2 and shifts every later page's meaning. `book` (root 3, an interior page) holds 285 rows: `title` "Book n" and `pages` 7n, so the pages column sums to 285285. |
| `utf16.sqlite` | 2 pages of 1024 bytes, UTF-16le. `greet` holds three rows: Naomie, `Bonjour à tous`, `你好，世界`. A text serial type counts bytes, not characters, so this file is where the encoding is checked rather than assumed. |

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
```
