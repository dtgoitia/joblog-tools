//! Port of the `tidy_up_joblog` Python script.
//!
//! A job log is a Markdown file made of work days:
//!
//! ```markdown
//! # 2023-09-13
//!
//! - `FOO-1234`: This is a JIRA ticket
//!   - stuff done
//!   <!-- - stuff not done -->
//! ```
//!
//! A commented-out sub-entry is pending work. Tidying up the log moves all
//! pending work into a new work day for today.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::Path;

use chrono::{Local, NaiveDate, Utc};

#[derive(Debug)]
pub enum Error {
    JobLogNotFound(String),
    InvalidFormat(String),
    EntryAddition(String),
    EmptyFile(String),
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::JobLogNotFound(msg)
            | Error::InvalidFormat(msg)
            | Error::EntryAddition(msg)
            | Error::EmptyFile(msg) => f.write_str(msg),
            Error::Io(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Error::Io(err)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

const COMMENT_START: &str = "<!-- ";
const COMMENT_END: &str = " -->";
const INDENTATION: &str = "  ";

/// Tells if a line is commented out or not
///
/// Assumption: there are no newline characters in `line`
fn is_commented(line: &str) -> bool {
    line.starts_with(COMMENT_START) && line.ends_with(COMMENT_END)
}

/// Strip start and end comment marks (Python's `line[5:-4]`).
fn strip_comment_marks(line: &str) -> &str {
    // Both marks are ASCII, so these are char boundaries. For "<!-- -->" the
    // marks overlap and Python yields "", hence the `unwrap_or`.
    line.get(COMMENT_START.len()..line.len() - COMMENT_END.len())
        .unwrap_or("")
}

fn comment_out(content: &str) -> String {
    format!("{COMMENT_START}{content}{COMMENT_END}")
}

/// Port of the regex `# 20[0-9]{2}-[0-1][0-9]-[0-3][0-9]` (full match).
fn is_date_header(line: &str) -> bool {
    let b = line.as_bytes();
    b.len() == 12
        && b.starts_with(b"# 20")
        && b[4].is_ascii_digit()
        && b[5].is_ascii_digit()
        && b[6] == b'-'
        && matches!(b[7], b'0'..=b'1')
        && b[8].is_ascii_digit()
        && b[9] == b'-'
        && matches!(b[10], b'0'..=b'3')
        && b[11].is_ascii_digit()
}

/// Port of the regex `[^\s{2}].*` (full match): "anything that is not
/// indented". The Python character class also excluded `{`, `2` and `}`,
/// which was a bug (see tasks.md).
fn is_not_indented(line: &str) -> bool {
    line.chars().next().is_some_and(|c| !c.is_whitespace())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubEntry {
    pub content: String,
    pub is_commented: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubEntryItem {
    SubEntry(SubEntry),
    EmptyLine,
}

impl SubEntry {
    pub fn from_raw(raw: &str) -> SubEntry {
        let clean = raw.trim_end();
        let is_commented = is_commented(clean);

        let content = if is_commented {
            strip_comment_marks(clean)
        } else {
            clean
        };

        SubEntry {
            content: content.to_string(),
            is_commented,
        }
    }

    pub fn to_str(&self) -> String {
        if self.is_commented {
            comment_out(&self.content)
        } else {
            self.content.clone()
        }
    }
}

pub type EntryContent = String;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub content: EntryContent,
    pub is_commented: bool,
    pub sub_entries: Vec<SubEntryItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryItem {
    Entry(Entry),
    EmptyLine,
}

impl Entry {
    /// Port of `Entry.__add__`.
    pub fn try_add(&self, other: &Entry) -> Result<Entry> {
        if self.content != other.content {
            return Err(Error::EntryAddition(format!(
                "both 'Entry's must have the same `content` value to add them together, but got:\n\
                 {:?}\n+\n{:?}\n",
                self.content, other.content
            )));
        }
        Ok(Entry {
            content: self.content.clone(),
            is_commented: self.is_commented,
            sub_entries: [&self.sub_entries[..], &other.sub_entries[..]].concat(),
        })
    }

    /// `start_line_number` is the line number of `raw[0]` in the file, used
    /// in error messages.
    pub fn from_raw(raw: &[&str], start_line_number: usize) -> Result<Entry> {
        let first_line = raw[0].trim_end_matches(' ');
        let is_commented = is_commented(first_line);

        let content = if is_commented {
            strip_comment_marks(first_line)
        } else {
            first_line
        };

        let mut sub_entries = Vec::new();
        for (i, line) in raw.iter().enumerate().skip(1) {
            let line_number = start_line_number + i;
            if line.is_empty() {
                sub_entries.push(SubEntryItem::EmptyLine);
                continue;
            }

            // assert line must be indented
            let unexpected_indentation = || {
                Error::InvalidFormat(format!(
                    "unexpected indentation at line {line_number}: {line:?}"
                ))
            };
            let unindented_line = line
                .strip_prefix(INDENTATION)
                .ok_or_else(unexpected_indentation)?
                .trim_end();
            if unindented_line != unindented_line.trim() {
                return Err(unexpected_indentation());
            }

            sub_entries.push(SubEntryItem::SubEntry(SubEntry::from_raw(unindented_line)));
        }

        Ok(Entry {
            content: content.to_string(),
            is_commented,
            sub_entries,
        })
    }

    pub fn to_str(&self) -> String {
        let raw = if self.is_commented {
            comment_out(&self.content)
        } else {
            self.content.clone()
        };

        let mut chunks = vec![raw];
        for sub_entry in &self.sub_entries {
            match sub_entry {
                SubEntryItem::EmptyLine => chunks.push(String::new()),
                SubEntryItem::SubEntry(sub_entry) => {
                    chunks.push(format!("{INDENTATION}{}", sub_entry.to_str()))
                }
            }
        }

        chunks.join("\n")
    }

    pub fn tidy_up(&self) -> (Option<Entry>, Option<Entry>) {
        if self.sub_entries.is_empty() {
            return if self.is_commented {
                (None, Some(self.clone()))
            } else {
                (Some(self.clone()), None)
            };
        }

        let mut completed = Vec::new();
        let mut incomplete = Vec::new();
        for sub_entry in &self.sub_entries {
            match sub_entry {
                SubEntryItem::EmptyLine => continue,
                SubEntryItem::SubEntry(s) if s.is_commented => incomplete.push(sub_entry.clone()),
                SubEntryItem::SubEntry(_) => completed.push(sub_entry.clone()),
            }
        }

        let with_sub_entries = |sub_entries: Vec<SubEntryItem>| {
            (!sub_entries.is_empty()).then(|| Entry {
                content: self.content.clone(),
                is_commented: self.is_commented,
                sub_entries,
            })
        };

        (with_sub_entries(completed), with_sub_entries(incomplete))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkDay {
    pub date: NaiveDate,
    pub entry_items: Vec<EntryItem>,
}

impl WorkDay {
    /// `start_line_number` is the line number of `raw[0]` in the file, used
    /// in error messages.
    pub fn from_raw(raw: &[&str], start_line_number: usize) -> Result<WorkDay> {
        let mut day: Option<NaiveDate> = None;
        let mut entries = Vec::new();
        let mut entry_lines: Vec<&str> = Vec::new();
        let mut entry_start_line_number = start_line_number;

        for (i, &line) in raw.iter().enumerate() {
            if is_date_header(line) {
                if i != 0 {
                    return Err(Error::InvalidFormat(
                        "day logs must start with a date".to_string(),
                    ));
                }
                let date = line.trim_start_matches(['#', ' ']);
                day = Some(NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|err| {
                    Error::InvalidFormat(format!(
                        "invalid date at line {start_line_number}: {line:?}: {err}"
                    ))
                })?);
            } else if line.is_empty() {
                if i == 1 {
                    entries.push(EntryItem::EmptyLine);
                } else {
                    entry_lines.push("");
                }
            } else if is_not_indented(line) {
                if !entry_lines.is_empty() {
                    entries.push(EntryItem::Entry(Entry::from_raw(
                        &entry_lines,
                        entry_start_line_number,
                    )?));
                    entry_lines.clear();
                }
                entry_start_line_number = start_line_number + i;
                entry_lines.push(line);
            } else {
                entry_lines.push(line);
            }
        }

        if !entry_lines.is_empty() {
            entries.push(EntryItem::Entry(Entry::from_raw(
                &entry_lines,
                entry_start_line_number,
            )?));
        }

        let date = day.ok_or_else(|| {
            Error::InvalidFormat(format!(
                "day logs must start with a date (line {start_line_number}: {:?})",
                raw.first().copied().unwrap_or_default()
            ))
        })?;

        Ok(WorkDay {
            date,
            entry_items: entries,
        })
    }

    pub fn to_str(&self) -> String {
        let mut chunks = vec![format!("# {}", self.date.format("%Y-%m-%d"))];

        if self.entry_items.is_empty() {
            chunks.push(String::new());
        } else {
            chunks.extend(self.entry_items.iter().map(|entry| match entry {
                EntryItem::EmptyLine => String::new(),
                EntryItem::Entry(entry) => entry.to_str(),
            }));
        }

        chunks.join("\n")
    }

    /// Find out if there is any pending work in this working day. It returns a
    /// tuple where the first item is the job completed in this working day -
    /// if nothing was completed then it returns a `None` -, and the second
    /// item is the work that needs to be completed.
    pub fn tidy_up(&self) -> (Option<WorkDay>, Vec<Entry>) {
        let mut completed_work = Vec::new();
        let mut incompleted_entries = Vec::new();
        for entry in &self.entry_items {
            match entry {
                EntryItem::EmptyLine => completed_work.push(EntryItem::EmptyLine),
                EntryItem::Entry(entry) => {
                    let (completed, incomplete) = entry.tidy_up();
                    completed_work.extend(completed.map(EntryItem::Entry));
                    incompleted_entries.extend(incomplete);
                }
            }
        }

        let has_completed_entries = completed_work
            .iter()
            .any(|item| matches!(item, EntryItem::Entry(_)));
        let completed_day = has_completed_entries.then(|| {
            completed_work.push(EntryItem::EmptyLine);
            WorkDay {
                date: self.date,
                entry_items: completed_work,
            }
        });

        (completed_day, incompleted_entries)
    }

    pub fn is_empty(&self) -> bool {
        !self
            .entry_items
            .iter()
            .any(|item| matches!(item, EntryItem::Entry(_)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobLog {
    pub items: Vec<JobLogItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobLogItem {
    WorkDay(WorkDay),
    EmptyLine,
}

impl JobLog {
    pub fn days(&self) -> impl Iterator<Item = &WorkDay> {
        self.items.iter().filter_map(|item| match item {
            JobLogItem::WorkDay(day) => Some(day),
            JobLogItem::EmptyLine => None,
        })
    }

    pub fn from_raw(raw: &str) -> Result<JobLog> {
        let mut days = Vec::new();
        let mut day_buffer: Vec<&str> = Vec::new();
        let mut day_start_line_number = 1;

        for (line_number, line) in (1..).zip(raw.split('\n')) {
            if is_date_header(line) {
                // new date found, flush buffer!
                if !day_buffer.is_empty() {
                    days.push(JobLogItem::WorkDay(WorkDay::from_raw(
                        &day_buffer,
                        day_start_line_number,
                    )?));
                    day_buffer.clear();
                }
                day_start_line_number = line_number;
            }
            day_buffer.push(line);
        }

        if !day_buffer.is_empty() {
            days.push(JobLogItem::WorkDay(WorkDay::from_raw(
                &day_buffer,
                day_start_line_number,
            )?));
        }

        Ok(JobLog { items: days })
    }

    pub fn to_str(&self) -> String {
        self.items
            .iter()
            .map(|item| match item {
                JobLogItem::EmptyLine => String::new(),
                JobLogItem::WorkDay(day) => day.to_str(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn tidy_up(&self, next_date: NaiveDate) -> Result<JobLog> {
        let mut updated_items = Vec::new();
        let mut incomplete = Vec::new();

        for item in &self.items {
            match item {
                JobLogItem::EmptyLine => {
                    // If the last updated item is an empty line, do not add another one
                    if !matches!(updated_items.last(), Some(JobLogItem::EmptyLine)) {
                        updated_items.push(JobLogItem::EmptyLine);
                    }
                }
                JobLogItem::WorkDay(work_day) => {
                    let (completed, incomplete_entries) = work_day.tidy_up();
                    updated_items.extend(completed.map(JobLogItem::WorkDay));
                    incomplete.extend(incomplete_entries);
                }
            }
        }

        if incomplete.is_empty() {
            return Ok(self.clone());
        }

        // index of the entry in `merged_incomplete`, by entry content
        let mut entry_indexes: HashMap<EntryContent, usize> = HashMap::new();
        let mut merged_incomplete: Vec<Entry> = Vec::new();
        for entry in incomplete {
            match entry_indexes.get(&entry.content) {
                None => {
                    entry_indexes.insert(entry.content.clone(), merged_incomplete.len());
                    merged_incomplete.push(entry);
                }
                Some(&existing_entry_index) => {
                    let existing_entry = &merged_incomplete[existing_entry_index];
                    let merged_entry = existing_entry.try_add(&entry)?;
                    merged_incomplete[existing_entry_index] = merged_entry;
                }
            }
        }

        let mut entry_items: Vec<EntryItem> = merged_incomplete
            .into_iter()
            .flat_map(|entry| [EntryItem::EmptyLine, EntryItem::Entry(entry)])
            .collect();
        entry_items.push(EntryItem::EmptyLine);

        let next_work_day = WorkDay {
            date: next_date,
            entry_items,
        };

        updated_items.push(JobLogItem::WorkDay(next_work_day));
        Ok(JobLog {
            items: updated_items,
        })
    }
}

pub fn parse_job_log(path: &Path) -> Result<JobLog> {
    let raw = fs::read_to_string(path)?;
    if raw.trim().is_empty() {
        return Err(Error::EmptyFile(format!(
            "provided file is empty: {}",
            path.display()
        )));
    }

    JobLog::from_raw(&raw)
}

pub fn update_job_log(path: &Path, job_log: &JobLog) -> Result<()> {
    if !path.exists()
        && let Some(parent) = path.parent()
    {
        fs::create_dir_all(parent)?;
    }

    fs::write(path, job_log.to_str())?;
    Ok(())
}

pub type JobLogWasUpdated = bool;

/// Port of `_tidy_up_log`.
pub fn tidy_up_log_on(log: JobLog, today: NaiveDate) -> Result<(JobLogWasUpdated, JobLog)> {
    let Some(last_date_in_log) = log.days().map(|work_day| work_day.date).max() else {
        return Err(Error::InvalidFormat(
            "job log does not contain any day".to_string(),
        ));
    };

    if today <= last_date_in_log {
        // no need to change anything here
        return Ok((false, log));
    }

    let updated = log.tidy_up(today)?;

    Ok((true, updated))
}

pub fn create_backup(path: &Path) -> Result<()> {
    // e.g. `2023-09-14T08:05:09` (UTC) -> `20230914-080509`
    let t = Utc::now().format("%Y%m%d-%H%M%S");

    let backup = path.with_extension(format!("md-bak-{t}"));
    fs::copy(path, backup)?;
    Ok(())
}

pub fn tidy_up_log(path: &Path) -> Result<()> {
    if !path.exists() {
        return Err(Error::JobLogNotFound(format!(
            "provided job log does not exist: {}",
            path.display()
        )));
    }

    let job_log = parse_job_log(path)?;

    // If today is later than last date in log, move commented out stuff into
    // today's date
    let (was_updated, updated_job_log) = tidy_up_log_on(job_log, Local::now().date_naive())?;
    if !was_updated {
        return Ok(());
    }

    create_backup(path)?;
    update_job_log(path, &updated_job_log)
}

#[cfg(test)]
mod read_and_write_log {
    use super::*;

    #[test]
    fn test_deserialize_and_serialize() {
        let before = [
            "# 2023-09-10",
            "",
            "- stuff done:",
            "  - with a bit here",
            "",
            "# 2023-09-13",
            "",
            "- no jira task:",
            "  - do foo",
            "  <!-- - do bar -->",
            "- @CompanyCorp:",
            "  - blah",
            "- `FOO-1234`: This is a JIRA ticket",
            "  - stuff done",
            "  <!-- - stuff not done -->",
            "  <!-- - more stuff not done -->",
            "",
            "- `FOO-2345`: This is another JIRA ticket",
            "  <!-- - stuff not done from another ticket -->",
            "",
        ]
        .join("\n");

        let log = JobLog::from_raw(&before).unwrap();

        let after = log.to_str();

        assert_eq!(before, after);
    }
}

#[cfg(test)]
mod prepares_next_day {
    use super::*;

    #[test]
    fn test_moves_pending_things_to_next_day() {
        let before = [
            "# 2023-09-10",
            "",
            "- stuff done:",
            "  - with a bit here",
            "",
            "# 2023-09-13",
            "",
            "- no jira task:",
            "  - do foo",
            "  <!-- - do bar -->",
            "- @CompanyCorp:",
            "  - blah",
            "- `FOO-1234`: This is a JIRA ticket",
            "  - stuff done",
            "  <!-- - stuff not done -->",
            "  <!-- - more stuff not done -->",
            "",
            "- `FOO-2345`: This is another JIRA ticket",
            "  <!-- - stuff not done from another ticket -->",
            "",
            // these bellow should be merged under the same one
            "- task a:",
            "  - done a",
            "",
            "- task a:",
            "  <!-- - not done a.1 -->",
            "",
            "- task a:",
            "  <!-- - not done a.2 -->",
            "",
        ]
        .join("\n");

        let expected = [
            "# 2023-09-10",
            "",
            "- stuff done:",
            "  - with a bit here",
            "",
            "# 2023-09-13",
            "",
            "- no jira task:",
            "  - do foo",
            "- @CompanyCorp:",
            "  - blah",
            "- `FOO-1234`: This is a JIRA ticket",
            "  - stuff done",
            "- task a:",
            "  - done a",
            "",
            "# 2023-09-14",
            "",
            "- no jira task:",
            "  <!-- - do bar -->",
            "",
            "- `FOO-1234`: This is a JIRA ticket",
            "  <!-- - stuff not done -->",
            "  <!-- - more stuff not done -->",
            "",
            "- `FOO-2345`: This is another JIRA ticket",
            "  <!-- - stuff not done from another ticket -->",
            "",
            "- task a:",
            "  <!-- - not done a.1 -->",
            "  <!-- - not done a.2 -->",
            "",
        ]
        .join("\n");

        let log_before = JobLog::from_raw(&before).unwrap();
        // The Python test calls `.to_str()` on the `(was_updated, log)` tuple
        // returned by `_tidy_up_log`; unpack it to test the intended behaviour.
        let (_, log_after) = tidy_up_log_on(
            log_before,
            NaiveDate::parse_from_str("2023-09-14", "%Y-%m-%d").unwrap(),
        )
        .unwrap();

        let after = log_after.to_str();

        assert_eq!(after, expected);
    }
}

/// Tests for the places where this port deliberately differs from the Python
/// script (see "Deliberate deviations" in `tasks.md`). Each test notes what the
/// Python script does with the same input.
#[cfg(test)]
mod deviations_from_python {
    use super::*;

    fn entry_contents(day: &WorkDay) -> Vec<&str> {
        day.entry_items
            .iter()
            .filter_map(|item| match item {
                EntryItem::Entry(entry) => Some(entry.content.as_str()),
                EntryItem::EmptyLine => None,
            })
            .collect()
    }

    fn invalid_format_message<T: fmt::Debug>(result: Result<T>) -> String {
        match result {
            Err(Error::InvalidFormat(message)) => message,
            other => panic!("expected Error::InvalidFormat, got {other:?}"),
        }
    }

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    // Point 1: Python's "not indented" regex `[^\s{2}].*` is a character class
    // that also excludes `{`, `2` and `}`.

    /// Python: `InvalidFormat: unexpected indentation at line 4: '2 PRs reviewed'`
    #[test]
    fn top_level_line_starting_with_2_is_an_entry() {
        let raw = "# 2023-09-13\n\n- task:\n  - done\n2 PRs reviewed\n";

        let log = JobLog::from_raw(raw).unwrap();

        let day = log.days().next().unwrap();
        assert_eq!(entry_contents(day), ["- task:", "2 PRs reviewed"]);
        assert_eq!(log.to_str(), raw);
    }

    /// Python: `InvalidFormat: unexpected indentation at line 4: '{ready} for review'`
    #[test]
    fn top_level_lines_starting_with_braces_are_entries() {
        let raw = "# 2023-09-13\n\n- task:\n  - done\n{ready} for review\n}closing\n";

        let log = JobLog::from_raw(raw).unwrap();

        let day = log.days().next().unwrap();
        assert_eq!(
            entry_contents(day),
            ["- task:", "{ready} for review", "}closing"]
        );
        assert_eq!(log.to_str(), raw);
    }

    /// Python: `InvalidFormat: unexpected indentation at line 4: '2 PRs:'` (it is line 5)
    /// (Python only accepts such a line as the first entry of a day.)
    #[test]
    fn entry_starting_with_2_is_tidied_up_like_any_other() {
        let raw = "# 2023-09-13\n\n- task:\n  - done\n2 PRs:\n  - reviewed\n  <!-- - merged -->\n";

        let (_, log) = tidy_up_log_on(JobLog::from_raw(raw).unwrap(), date("2023-09-14")).unwrap();

        assert_eq!(
            log.to_str(),
            "# 2023-09-13\n\n- task:\n  - done\n2 PRs:\n  - reviewed\n\n# 2023-09-14\n\n2 PRs:\n  <!-- - merged -->\n"
        );
    }

    #[test]
    fn line_indented_with_whitespace_is_still_not_an_entry() {
        // A single space is neither an entry nor a valid sub-entry, as in Python.
        let raw = "# 2023-09-13\n\n- task:\n - one space\n";

        let message = invalid_format_message(JobLog::from_raw(raw));

        assert_eq!(
            message,
            "unexpected indentation at line 4: \" - one space\""
        );
    }

    // Point 2: Python reports the wrong line number for indentation errors.

    /// Python: `unexpected indentation at line 13` (the bad line is 10)
    #[test]
    fn reports_line_of_bad_indentation_in_entry_followed_by_another() {
        let raw = [
            "# 2023-09-10",   // 1
            "",               // 2
            "- a:",           // 3
            "  - ok",         // 4
            "",               // 5
            "# 2023-09-13",   // 6
            "",               // 7
            "- b:",           // 8
            "  - ok",         // 9
            "    - too deep", // 10
            "- c:",           // 11
            "  - ok",         // 12
            "",
        ]
        .join("\n");

        let message = invalid_format_message(JobLog::from_raw(&raw));

        assert_eq!(
            message,
            "unexpected indentation at line 10: \"    - too deep\""
        );
    }

    /// Python: `unexpected indentation at line 9` (the bad line is 10)
    #[test]
    fn reports_line_of_bad_indentation_in_last_entry_of_file() {
        let raw = [
            "# 2023-09-10", // 1
            "",             // 2
            "- a:",         // 3
            "  - ok",       // 4
            "",             // 5
            "# 2023-09-13", // 6
            "",             // 7
            "- b:",         // 8
            "  - ok",       // 9
            " - one space", // 10
            "",
        ]
        .join("\n");

        let message = invalid_format_message(JobLog::from_raw(&raw));

        assert_eq!(
            message,
            "unexpected indentation at line 10: \" - one space\""
        );
    }

    /// Python: `unexpected indentation at line 8` (the bad line is 4)
    #[test]
    fn reports_line_of_bad_indentation_in_day_followed_by_another() {
        let raw = [
            "# 2023-09-10",   // 1
            "",               // 2
            "- a:",           // 3
            "    - too deep", // 4
            "",               // 5
            "# 2023-09-13",   // 6
            "",               // 7
            "- b:",           // 8
            "  - ok",         // 9
            "",
        ]
        .join("\n");

        let message = invalid_format_message(JobLog::from_raw(&raw));

        assert_eq!(
            message,
            "unexpected indentation at line 4: \"    - too deep\""
        );
    }

    // Point 3: text before the first date and invalid dates.

    /// Python parses this into a `WorkDay` with `date=None`, then
    /// `_tidy_up_log` crashes with
    /// `TypeError: '>' not supported between instances of 'datetime.date' and 'NoneType'`.
    #[test]
    fn text_before_first_date_is_invalid_format() {
        let raw = "some notes\n# 2023-09-13\n\n- task:\n  <!-- - todo -->\n";

        let message = invalid_format_message(JobLog::from_raw(raw));

        assert!(
            message.starts_with("day logs must start with a date"),
            "{message}"
        );
        assert!(message.contains("line 1"), "{message}");
        assert!(message.contains("some notes"), "{message}");
    }

    /// Python: `ValueError: day 30 must be in range 1..28 for month 2 in year 2023`
    #[test]
    fn invalid_date_is_invalid_format() {
        let raw =
            "# 2023-09-13\n\n- task:\n  - done\n\n# 2023-02-30\n\n- task:\n  <!-- - todo -->\n";

        let message = invalid_format_message(JobLog::from_raw(raw));

        assert!(
            message.starts_with("invalid date at line 6: \"# 2023-02-30\""),
            "{message}"
        );
    }
}
