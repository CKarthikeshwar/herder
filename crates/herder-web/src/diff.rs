//! What a file-editing tool call changes, as lines added and removed: from Claude's Edit,
//! MultiEdit and Write calls, and from a patch (Codex's apply_patch, or a unified diff).

use serde_json::Value;

/// A line of a diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// Unchanged, shown for context.
    Same(String),
    Added(String),
    Removed(String),
    /// A gap between the parts of a file a patch touches.
    Gap,
}

/// One file's change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDiff {
    pub path: String,
    pub lines: Vec<Line>,
}

impl FileDiff {
    /// Lines added and removed.
    pub fn counts(&self) -> (usize, usize) {
        self.lines.iter().fold((0, 0), |(a, r), line| match line {
            Line::Added(_) => (a + 1, r),
            Line::Removed(_) => (a, r + 1),
            _ => (a, r),
        })
    }
}

/// Lines added and removed across `files`.
pub fn totals(files: &[FileDiff]) -> (usize, usize) {
    files.iter().map(FileDiff::counts).fold((0, 0), |(a, r), (x, y)| (a + x, r + y))
}

/// What the tool call `name` with `input` changes, when it edits files.
pub fn changes(name: &str, input: &Value) -> Option<Vec<FileDiff>> {
    let text = |key: &str| input.get(key).and_then(Value::as_str);
    let path = text("file_path").or_else(|| text("path")).unwrap_or("").to_owned();
    match name {
        "Edit" | "str_replace" => Some(vec![FileDiff {
            path,
            lines: diff_lines(text("old_string")?, text("new_string")?),
        }]),
        "MultiEdit" => {
            let mut lines = Vec::new();
            for (i, edit) in input.get("edits")?.as_array()?.iter().enumerate() {
                if i > 0 {
                    lines.push(Line::Gap);
                }
                let old = edit.get("old_string")?.as_str()?;
                let new = edit.get("new_string")?.as_str()?;
                lines.extend(diff_lines(old, new));
            }
            Some(vec![FileDiff { path, lines }])
        }
        "Write" | "create" => Some(vec![FileDiff {
            path,
            lines: text("content")?.lines().map(|l| Line::Added(l.to_owned())).collect(),
        }]),
        _ => {
            // A patch, under whatever key or as the input itself.
            let patch = input
                .as_str()
                .or_else(|| text("input"))
                .or_else(|| text("patch"))
                .or_else(|| text("diff"))
                .or_else(|| {
                    input
                        .get("command")
                        .and_then(Value::as_array)
                        .and_then(|c| c.iter().filter_map(Value::as_str).find(|s| s.contains("*** Begin Patch")))
                })?;
            let files = parse_patch(patch);
            (!files.is_empty()).then_some(files)
        }
    }
}

/// The lines of `old` turned into `new`: the longest run they share kept, the rest removed and
/// added. A change too large to compare line by line is shown as all removed, then all added.
pub fn diff_lines(old: &str, new: &str) -> Vec<Line> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    if a.len() * b.len() > 4_000_000 {
        return a
            .iter()
            .map(|l| Line::Removed((*l).to_owned()))
            .chain(b.iter().map(|l| Line::Added((*l).to_owned())))
            .collect();
    }
    // lcs[i][j]: the longest common run of a[i..] and b[j..].
    let mut lcs = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            out.push(Line::Same(a[i].to_owned()));
            i += 1;
            j += 1;
        } else if j < b.len() && (i == a.len() || lcs[i][j + 1] >= lcs[i + 1][j]) {
            out.push(Line::Added(b[j].to_owned()));
            j += 1;
        } else {
            out.push(Line::Removed(a[i].to_owned()));
            i += 1;
        }
    }
    out
}

/// The files of a patch: Codex's `*** Update File:` form, or a unified diff's `+++ b/` form.
pub fn parse_patch(patch: &str) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = Vec::new();
    for raw in patch.lines() {
        let header = raw
            .strip_prefix("*** Update File: ")
            .or_else(|| raw.strip_prefix("*** Add File: "))
            .or_else(|| raw.strip_prefix("*** Delete File: "))
            .or_else(|| raw.strip_prefix("+++ b/"))
            .or_else(|| raw.strip_prefix("+++ ").filter(|p| *p != "/dev/null"));
        if let Some(path) = header {
            files.push(FileDiff { path: path.trim().to_owned(), lines: Vec::new() });
            continue;
        }
        if raw.starts_with("*** ") || raw.starts_with("--- ") || raw.starts_with("diff --git") || raw.starts_with("index ") {
            continue;
        }
        let Some(file) = files.last_mut() else { continue };
        if raw.starts_with("@@") {
            if !file.lines.is_empty() {
                file.lines.push(Line::Gap);
            }
        } else if let Some(line) = raw.strip_prefix('+') {
            file.lines.push(Line::Added(line.to_owned()));
        } else if let Some(line) = raw.strip_prefix('-') {
            file.lines.push(Line::Removed(line.to_owned()));
        } else if let Some(line) = raw.strip_prefix(' ') {
            file.lines.push(Line::Same(line.to_owned()));
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_edit_keeps_what_it_shares_and_marks_the_rest() {
        let lines = diff_lines("a\nb\nc", "a\nB\nc");
        assert_eq!(
            lines,
            vec![
                Line::Same("a".into()),
                Line::Added("B".into()),
                Line::Removed("b".into()),
                Line::Same("c".into())
            ]
        );
    }

    #[test]
    fn claude_edits_and_writes_are_diffs() {
        let edit = changes("Edit", &json!({"file_path": "x.rs", "old_string": "a", "new_string": "b"})).unwrap();
        assert_eq!(edit[0].path, "x.rs");
        assert_eq!(edit[0].counts(), (1, 1));
        let write = changes("Write", &json!({"file_path": "y.rs", "content": "1\n2"})).unwrap();
        assert_eq!(write[0].counts(), (2, 0));
        let multi = changes(
            "MultiEdit",
            &json!({"file_path": "z", "edits": [{"old_string": "a", "new_string": "b"}, {"old_string": "c", "new_string": "d"}]}),
        )
        .unwrap();
        assert_eq!(multi[0].counts(), (2, 2));
        assert!(changes("Bash", &json!({"command": "ls"})).is_none());
    }

    #[test]
    fn a_codex_patch_is_a_diff_per_file() {
        let patch = "*** Begin Patch\n*** Update File: src/a.ts\n@@\n-old\n+new\n same\n*** Add File: b.md\n+hi\n*** End Patch";
        let files = changes("apply_patch", &json!({"input": patch})).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, "src/a.ts");
        assert_eq!(files[0].counts(), (1, 1));
        assert_eq!(files[1].counts(), (1, 0));
        assert_eq!(totals(&files), (2, 1));
    }

    #[test]
    fn a_unified_diff_is_read_too() {
        let files = parse_patch("--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n");
        assert_eq!(files[0].path, "x");
        assert_eq!(files[0].counts(), (1, 1));
    }
}
