//! Splits a sqlpackage SQLCMD deploy script into executable batches.

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Batch {
    pub sql: String,
    /// e.g. "View [dbo].[RemoteCustomers]", taken from the preceding `Creating ...` PRINT.
    pub object: Option<String>,
}

pub fn split(script: &str) -> Vec<Batch> {
    let script = script.strip_prefix('\u{feff}').unwrap_or(script);
    let mut vars: HashMap<String, String> = HashMap::new();
    let mut out = Vec::new();
    let mut pending: Option<String> = None;
    let mut buf: Vec<String> = Vec::new();
    let mut open = Open::Nothing;

    for line in script.split_inclusive('\n') {
        let t = line.trim();
        // Inside a comment or quotes, a command or GO is just text.
        if open == Open::Nothing {
            // Only the SQLCMD commands sqlpackage emits; any other `:` line is SQL (e.g. inside a comment).
            if let Some(rest) = strip_ci(t, ":setvar ") {
                let rest = rest.trim();
                let (name, val) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                let val = val.trim();
                let val = val.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(val);
                vars.insert(name.to_string(), val.to_string());
                continue;
            }
            if strip_ci(t, ":on error").is_some() {
                continue;
            }
            if is_go(t) {
                flush(&mut buf, &mut pending, &mut out);
                continue;
            }
        }
        open = open.after(line);
        let mut l = line.to_string();
        for (k, v) in &vars {
            l = l.replace(&format!("$({k})"), v);
        }
        buf.push(l);
    }
    flush(&mut buf, &mut pending, &mut out);
    out
}

/// What is still open at the end of a line.
#[derive(Clone, Copy, PartialEq)]
enum Open {
    Nothing,
    /// Block comments nest in T-SQL; this is the depth.
    Comment(u32),
    /// A string or quoted name, by its closing character.
    Quote(char),
}

impl Open {
    fn after(mut self, line: &str) -> Open {
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            let next = chars.peek().copied();
            let (now, pair) = match (self, c, next) {
                (Open::Nothing, '-', Some('-')) => return self,
                (Open::Nothing, '/', Some('*')) => (Open::Comment(1), true),
                (Open::Nothing, '\'' | '"', _) => (Open::Quote(c), false),
                (Open::Nothing, '[', _) => (Open::Quote(']'), false),
                (Open::Comment(n), '/', Some('*')) => (Open::Comment(n + 1), true),
                (Open::Comment(1), '*', Some('/')) => (Open::Nothing, true),
                (Open::Comment(n), '*', Some('/')) => (Open::Comment(n - 1), true),
                // A doubled closing character is an escaped one.
                (Open::Quote(q), _, _) if c == q => if next == Some(q) { (self, true) } else { (Open::Nothing, false) },
                _ => (self, false),
            };
            self = now;
            if pair {
                chars.next();
            }
        }
        self
    }
}

fn strip_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    s.get(..prefix.len()).filter(|p| p.eq_ignore_ascii_case(prefix)).map(|_| &s[prefix.len()..])
}

fn is_go(t: &str) -> bool {
    strip_ci(t, "go").is_some_and(|r| {
        let r = r.trim();
        r.is_empty() || (t.as_bytes()[2].is_ascii_whitespace() && r.bytes().all(|b| b.is_ascii_digit()))
    })
}

fn flush(buf: &mut Vec<String>, pending: &mut Option<String>, out: &mut Vec<Batch>) {
    let sql = buf.concat().trim().to_string();
    buf.clear();
    if sql.is_empty() {
        return;
    }
    // shortcut: a PRINT batch is a single line; multi-statement PRINT batches are kept.
    if strip_ci(&sql, "PRINT").is_some() && !sql.contains('\n') {
        *pending = creating_object(&sql);
        return;
    }
    // The name covers every batch up to the next PRINT: sqlpackage puts SET batches between the PRINT and the CREATE.
    out.push(Batch { sql, object: pending.clone() });
}

/// `PRINT N'Creating <Type> <name>...';` -> `<Type> <name>`
fn creating_object(print: &str) -> Option<String> {
    let rest = &print[print.find("'Creating ")? + "'Creating ".len()..];
    let end = rest.rfind("...'")?;
    Some(rest[..end].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("testdata/deploy_sample.sql");

    #[test]
    fn split_substitutes_variables() {
        let b = split(SAMPLE);
        assert!(b.iter().all(|b| !b.sql.contains("$(")));
        assert!(b.iter().any(|b| b.sql.contains("USE [Local]")));
    }

    #[test]
    fn split_strips_bom() {
        let b = split(&format!("\u{feff}{SAMPLE}"));
        assert!(b.iter().all(|b| !b.sql.contains("$(") && !b.sql.contains('\u{feff}')));
    }

    #[test]
    fn split_names_objects() {
        let b = split(SAMPLE);
        let t = b.iter().find(|b| b.sql.contains("CREATE TABLE")).unwrap();
        assert_eq!(t.object.as_deref(), Some("Table [dbo].[Customer]"));
        let v = b.iter().find(|b| b.sql.contains("CREATE VIEW")).unwrap();
        assert_eq!(v.object.as_deref(), Some("View [dbo].[RemoteCustomers]"));
        assert!(b.iter().all(|b| !b.sql.starts_with("PRINT N'Creating")));
        assert!(b.iter().all(|b| !b.sql.contains("Update complete")));
    }

    #[test]
    fn split_names_create_after_set_batches() {
        let b = split("PRINT N'Creating View [dbo].[V]...';\nGO\nSET ANSI_NULLS ON;\nGO\nCREATE VIEW dbo.V AS SELECT 1 x;\nGO\nPRINT N'Update complete.';\nGO\nSELECT 2;\n");
        let v = b.iter().find(|b| b.sql.starts_with("CREATE VIEW")).unwrap();
        assert_eq!(v.object.as_deref(), Some("View [dbo].[V]"));
        assert_eq!(b.last().unwrap().object, None);
    }

    #[test]
    fn split_keeps_colon_lines_that_are_not_sqlcmd_commands() {
        let b = split(":setvar X \"v\"\n:On Error exit\nCREATE PROCEDURE dbo.P AS\n/*\n:keep me\n*/\nSELECT '$(X)';\nGO\n");
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].sql, "CREATE PROCEDURE dbo.P AS\n/*\n:keep me\n*/\nSELECT 'v';");
    }

    #[test]
    fn split_keeps_line_endings_inside_a_batch() {
        let b = split(":setvar X \"v\"\r\nSELECT 'a\r\nb\nc';\r\nGO\r\nSELECT 2;\r\n");
        assert_eq!(b.iter().map(|b| b.sql.as_str()).collect::<Vec<_>>(), ["SELECT 'a\r\nb\nc';", "SELECT 2;"]);
    }

    #[test]
    fn split_ignores_go_inside_comments_and_quotes() {
        for one in ["/* a\nGO\n*/ SELECT 1", "/* /* a */\nGO\n*/ SELECT 1", "SELECT 'it''s\nGO\n'", "SELECT 1 AS [a]]'b\nGO\n]", "/*\n:setvar X 1\n*/ SELECT 1"] {
            let sql: Vec<_> = split(&format!("{one}\nGO\nSELECT 2")).into_iter().map(|b| b.sql).collect();
            assert_eq!(sql, [one, "SELECT 2"]);
        }
    }

    #[test]
    fn split_is_not_fooled_by_comment_marks_that_open_nothing() {
        for one in ["SELECT '/*'", "-- it's /* here", "SELECT 1 AS [/*'], 2 AS \"/*'\"", "SELECT 1 /* it's */"] {
            let sql: Vec<_> = split(&format!("{one}\nGO\nSELECT 2")).into_iter().map(|b| b.sql).collect();
            assert_eq!(sql, [one, "SELECT 2"]);
        }
    }

    #[test]
    fn split_handles_go_variants() {
        let sql: Vec<_> = split("A\n  go  \nB\nGO 2\nSELECT 'GO'\nC GO\n")
            .into_iter()
            .map(|b| b.sql)
            .collect();
        assert_eq!(sql, ["A", "B", "SELECT 'GO'\nC GO"]);
    }
}
