# `tidy-up` end-to-end fixtures

Each directory is one case for `tests/tidy_up.rs`. The test copies `before.md` to a temporary directory, runs `joblog-tools tidy-up` on it, and checks the result:

| Files in the case directory     | Expected outcome                                                                        |
| ------------------------------- | --------------------------------------------------------------------------------------- |
| `before.md` + `expected.md`     | exit 0; the log is rewritten to `expected.md`; exactly one backup, identical to `before.md` |
| `before.md` + `expected_stderr.txt` | exit 1; stderr is exactly `expected_stderr.txt`; the log is untouched; no backup     |
| `before.md` only                | exit 0; the log is untouched; no backup                                                 |

Placeholders, filled in by the test:

- `{{today}}` (in any file): today's local date as `YYYY-MM-DD`. The CLI always tidies up into today.
- `{{path}}` (in `expected_stderr.txt`): the absolute path of the log being tidied up.

`moves_pending_work_to_today` is the Python `PreparesNextDay` test's `before`/`expected` data, run end to end. The `fails_on_bad_indentation_*`, `fails_on_text_before_first_date`, `fails_on_invalid_date`, `fails_on_one_space_indentation` and `entries_starting_with_2` cases cover the deliberate deviations from the Python script listed in `tasks.md`.
