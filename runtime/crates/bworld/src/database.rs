//! The built-in `/database` and `/database/query` (BYOND's sqlite): the `Database` instruction (0x12b), stack
//! `[src, mode, args...]`. The modes are the ones BYOND's own procs of the two types pass (read from the compiled `.dmb`):
//!
//! | mode | proc | arguments |
//! |---|---|---|
//! | 0 | `/database/Open(filename)` (and `New(filename)`) | filename |
//! | 1 | `/database/Close()` | |
//! | 2 | `Error()` | |
//! | 3 | `ErrorMsg()` | |
//! | 4 | `/database/query/Clear()` | |
//! | 5 | `/database/query/Add(text, item...)` (and `New(...)`) | the text, or `args` when there is more than one |
//! | 8 | `/database/query/Execute(database)` | the database object |
//! | 9 | `NextRow()` | |
//! | 10 | `/database/query/Close()` | |
//! | 11 | `Reset()` | |
//! | 12 | `RowsAffected()` | |
//! | 16 | `Columns(column)` | null, or a 0-based index |
//! | 17 | `GetColumn(column)` | a 0-based index |
//! | 18 | `GetRowData()` | |
//!
//! A query's `?` placeholders are bound to the items `Add()` was given, in order (BYOND writes them into the text, quoted;
//! the result of a statement is the same). `Execute()` runs every statement of the text and keeps the rows of the last one;
//! `NextRow()` walks them. Errors are kept on the object (`Error()`, `ErrorMsg()`); no error reads 0 and null.
//! Host corpus `database_*` (`host_match7.dm`), tests `sqlite_tests_insert`, `sqlite_tests_cooldown`.

use rusqlite::types::ValueRef;
use rustydream_bvm::{DmList, ObjId, Value};

use crate::world::World;

/// What a `/database` or `/database/query` object holds besides its DM variables.
#[derive(Default)]
pub struct DbObj {
    /// An open database (`/database`).
    pub conn: Option<rusqlite::Connection>,
    /// The query text and its items (`/database/query`).
    pub sql: String,
    pub params: Vec<Value>,
    /// The result of the last `Execute()`: column names, rows, the row `NextRow()` reached (None: before the first).
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
    pub cursor: Option<usize>,
    pub affected: f32,
    /// The last error: sqlite's code and message (0 and None when the last operation succeeded).
    pub error: i32,
    pub error_msg: Option<String>,
}

fn text_of(v: &Value) -> String {
    match v {
        Value::Str(s) => String::from_utf8_lossy(s).into_owned(),
        Value::Num(n) => rustydream_bvm::format_number(*n),
        _ => String::new(),
    }
}

fn sql_error(e: &rusqlite::Error) -> (i32, String) {
    match e {
        rusqlite::Error::SqliteFailure(f, msg) => (f.extended_code, msg.clone().unwrap_or_else(|| f.to_string())),
        other => (1, other.to_string()),
    }
}

impl World {
    /// `Database(src, mode, args...)`.
    pub(crate) fn database_op(&mut self, args: &[Value]) -> Result<Value, String> {
        let Some(Value::Obj(src)) = args.first() else { return Err("Database: the source is not a database object".into()) };
        let src = *src;
        let mode = args.get(1).and_then(Value::as_num).ok_or("Database: no mode")? as i32;
        let rest = &args[2.min(args.len())..];
        let key = src.0;
        match mode {
            0 => {
                let path = rest.first().map(text_of).unwrap_or_default();
                if path.is_empty() {
                    return Ok(Value::Num(0.0));
                }
                if let Some(dir) = std::path::Path::new(&path).parent().filter(|d| !d.as_os_str().is_empty()) {
                    let _ = std::fs::create_dir_all(dir);
                }
                let opened = rusqlite::Connection::open(&path);
                let d = self.databases.entry(key).or_default();
                match opened {
                    Ok(c) => {
                        d.conn = Some(c);
                        d.error = 0;
                        d.error_msg = None;
                        Ok(Value::Num(1.0))
                    }
                    Err(e) => {
                        (d.error, d.error_msg) = { let (c, m) = sql_error(&e); (c, Some(m)) };
                        Ok(Value::Num(0.0))
                    }
                }
            }
            1 | 10 => {
                if let Some(d) = self.databases.get_mut(&key) {
                    d.conn = None;
                    d.rows.clear();
                    d.columns.clear();
                    d.cursor = None;
                }
                Ok(Value::Null)
            }
            2 => Ok(Value::Num(self.databases.get(&key).map_or(0.0, |d| d.error as f32))),
            // No error reads as an empty text (host corpus `database_rows`: `isnull(ErrorMsg())` is 0 after a success).
            3 => Ok(Value::text(self.databases.get(&key).and_then(|d| d.error_msg.as_deref()).unwrap_or(""))),
            4 => {
                let d = self.databases.entry(key).or_default();
                d.sql.clear();
                d.params.clear();
                Ok(Value::Null)
            }
            5 => {
                // One text, or `args` (a list: the text and its items).
                let items: Vec<Value> = match rest.first() {
                    Some(Value::List(l)) => self.lists.get(*l).map(|x| x.items.clone()).unwrap_or_default(),
                    Some(v) => vec![v.clone()],
                    None => Vec::new(),
                };
                let d = self.databases.entry(key).or_default();
                if let Some((text, params)) = items.split_first() {
                    d.sql.push_str(&text_of(text));
                    d.params.extend(params.iter().cloned());
                }
                Ok(Value::Null)
            }
            8 => {
                let db = match rest.first() {
                    Some(Value::Obj(o)) => *o,
                    _ => {
                        let d = self.databases.entry(key).or_default();
                        d.error = 1;
                        d.error_msg = Some("no database".into());
                        return Ok(Value::Num(0.0));
                    }
                };
                let (sql, params) = {
                    let d = self.databases.entry(key).or_default();
                    (d.sql.clone(), d.params.clone())
                };
                let result = match self.databases.get(&db.0).and_then(|x| x.conn.as_ref()) {
                    Some(conn) => run_sql(conn, &sql, &params),
                    None => Err((1, "database is not open".to_string())),
                };
                let d = self.databases.entry(key).or_default();
                d.cursor = None;
                match result {
                    Ok((columns, rows, affected)) => {
                        d.columns = columns;
                        d.rows = rows;
                        d.affected = affected;
                        d.error = 0;
                        d.error_msg = None;
                        Ok(Value::Num(1.0))
                    }
                    Err((code, msg)) => {
                        d.columns.clear();
                        d.rows.clear();
                        d.error = code;
                        d.error_msg = Some(msg);
                        Ok(Value::Num(0.0))
                    }
                }
            }
            // Past the last row NextRow() answers 0 once and starts over: the next call reads the first row again (host corpus
            // `database_rows`).
            9 => {
                let d = self.databases.entry(key).or_default();
                let next = d.cursor.map_or(0, |c| c + 1);
                if next < d.rows.len() {
                    d.cursor = Some(next);
                    Ok(Value::Num(1.0))
                } else {
                    d.cursor = None;
                    Ok(Value::Num(0.0))
                }
            }
            11 => {
                if let Some(d) = self.databases.get_mut(&key) {
                    d.cursor = None;
                }
                Ok(Value::Null)
            }
            12 => Ok(Value::Num(self.databases.get(&key).map_or(0.0, |d| d.affected))),
            16 => {
                let cols: Vec<String> = self.databases.get(&key).map(|d| d.columns.clone()).unwrap_or_default();
                match rest.first() {
                    Some(Value::Num(i)) => Ok(cols.get(*i as usize).map_or(Value::Null, |c| Value::text(c))),
                    _ => {
                        let items = cols.iter().map(|c| Value::text(c)).collect();
                        Ok(Value::List(self.lists.alloc_items(items)))
                    }
                }
            }
            17 => {
                let i = rest.first().and_then(Value::as_num).unwrap_or(-1.0);
                Ok(self.current_row(key).and_then(|r| if i >= 0.0 { r.get(i as usize).cloned() } else { None }).unwrap_or(Value::Null))
            }
            18 => {
                let Some(row) = self.current_row(key) else { return Ok(Value::Null) };
                let cols: Vec<String> = self.databases.get(&key).map(|d| d.columns.clone()).unwrap_or_default();
                let mut list = DmList::default();
                for (c, v) in cols.iter().zip(row) {
                    list.push_assoc(Value::text(c), v);
                }
                Ok(Value::List(self.lists.alloc(list)))
            }
            other => {
                self.gap(format!("Database mode {other} is not implemented"));
                Err(format!("Database: mode {other} is not implemented"))
            }
        }
    }

    fn current_row(&self, key: u32) -> Option<Vec<Value>> {
        let d = self.databases.get(&key)?;
        d.rows.get(d.cursor?).cloned()
    }

    /// A freed `/database` or `/database/query` object lets its connection and rows go (its id is reused).
    pub(crate) fn database_forget(&mut self, obj: ObjId) {
        self.databases.remove(&obj.0);
    }
}

type Rows = (Vec<String>, Vec<Vec<Value>>, f32);

/// Runs every statement of `sql`, binding the `?` placeholders to `params` in order; the rows and columns of the last one.
fn run_sql(conn: &rusqlite::Connection, sql: &str, params: &[Value]) -> Result<Rows, (i32, String)> {
    let mut rest = sql.trim();
    let mut next_param = 0usize;
    let mut out: Rows = (Vec::new(), Vec::new(), 0.0);
    while !rest.is_empty() {
        // `prepare` compiles the first statement; its tail is the rest of the text.
        let (stmt_sql, tail) = split_statement(rest);
        rest = tail.trim();
        if stmt_sql.trim().is_empty() {
            continue;
        }
        let mut stmt = conn.prepare(stmt_sql).map_err(|e| sql_error(&e))?;
        let n = stmt.parameter_count();
        for i in 0..n {
            let v = params.get(next_param + i).cloned().unwrap_or(Value::Null);
            let r = match v {
                Value::Num(x) if x.fract() == 0.0 && x.abs() < 16_777_216.0 => stmt.raw_bind_parameter(i + 1, x as i64),
                Value::Num(x) => stmt.raw_bind_parameter(i + 1, f64::from(x)),
                Value::Str(s) => stmt.raw_bind_parameter(i + 1, String::from_utf8_lossy(&s).into_owned()),
                _ => stmt.raw_bind_parameter(i + 1, rusqlite::types::Null),
            };
            r.map_err(|e| sql_error(&e))?;
        }
        next_param += n;
        let columns: Vec<String> = stmt.column_names().iter().map(|c| c.to_string()).collect();
        let ncol = columns.len();
        let mut rows = Vec::new();
        {
            let mut q = stmt.raw_query();
            while let Some(row) = q.next().map_err(|e| sql_error(&e))? {
                let mut vals = Vec::with_capacity(ncol);
                for i in 0..ncol {
                    vals.push(match row.get_ref(i).map_err(|e| sql_error(&e))? {
                        ValueRef::Null => Value::Null,
                        ValueRef::Integer(x) => Value::Num(x as f32),
                        ValueRef::Real(x) => Value::Num(x as f32),
                        ValueRef::Text(t) => Value::bytes(t),
                        ValueRef::Blob(b) => Value::bytes(b),
                    });
                }
                rows.push(vals);
            }
        }
        out = (columns, rows, conn.changes() as f32);
    }
    Ok(out)
}

/// The first statement of `sql` (up to and including the first `;` outside quotes) and the rest.
fn split_statement(sql: &str) -> (&str, &str) {
    let b = sql.as_bytes();
    let mut quote: Option<u8> = None;
    for (i, &c) in b.iter().enumerate() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == b'\'' || c == b'"' || c == b'`' => quote = Some(c),
            None if c == b';' => return (&sql[..=i], &sql[i + 1..]),
            None => {}
        }
    }
    (sql, "")
}
