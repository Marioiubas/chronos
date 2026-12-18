//! A rectangular table of text cells with named columns (ADR-0011), ported from Java's `ResultTable`: one row per run,
//! or one row per group in a [`ResultTable::summary`]. Empty cells mean "no value".

use crate::error::{argument, exact, Result};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultTable {
    columns: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl ResultTable {
    pub fn new(columns: Vec<String>, rows: Vec<Vec<String>>) -> Result<ResultTable> {
        let mut distinct = columns.clone();
        distinct.sort();
        distinct.dedup();
        if columns.is_empty() || distinct.len() != columns.len() {
            return argument("Columns must be non-empty and distinct");
        }
        for row in &rows {
            if row.len() != columns.len() {
                return argument(format!(
                    "Every row needs {} cells: [{}]",
                    columns.len(),
                    row.join(", ")
                ));
            }
        }
        Ok(ResultTable { columns, rows })
    }

    pub fn columns(&self) -> &[String] {
        &self.columns
    }

    pub fn rows(&self) -> &[Vec<String>] {
        &self.rows
    }

    /// The values of one column, top to bottom.
    pub fn column(&self, name: &str) -> Result<Vec<String>> {
        let index = self.index_of(name)?;
        Ok(self.rows.iter().map(|row| row[index].clone()).collect())
    }

    /// The rows whose cell in each named column equals the given value, in order, under the same columns.
    pub fn rows_where(&self, cells: &BTreeMap<String, String>) -> Result<ResultTable> {
        let mut wanted = Vec::new();
        for (column, value) in cells {
            wanted.push((self.index_of(column)?, value));
        }
        let rows = self
            .rows
            .iter()
            .filter(|row| wanted.iter().all(|(index, value)| row[*index] == **value))
            .cloned()
            .collect();
        ResultTable::new(self.columns.clone(), rows)
    }

    /// RFC 4180 CSV: a header line, then one line per row, each ending in a newline.
    pub fn to_csv(&self) -> String {
        let mut text = csv_line(&self.columns);
        for row in &self.rows {
            text.push_str(&csv_line(row));
        }
        text
    }

    /// Reads what [`ResultTable::to_csv`] writes: a header row, then rows of the same width, each line ending in `\n`,
    /// cells quoted when they hold a comma, a quote, or a line break. Anything else is refused, so a table read back
    /// is the table written (ADR-0042: charts drawn from committed tables without running the plan again).
    pub fn from_csv(text: &str) -> Result<ResultTable> {
        let mut records: Vec<Vec<String>> = Vec::new();
        let mut record: Vec<String> = Vec::new();
        let mut cell = String::new();
        let mut chars = text.chars().peekable();
        let mut quoted_cell = false;
        while let Some(c) = chars.next() {
            match c {
                '"' if cell.is_empty() && !quoted_cell => {
                    quoted_cell = true;
                    loop {
                        match chars.next() {
                            Some('"') if chars.peek() == Some(&'"') => {
                                chars.next();
                                cell.push('"');
                            }
                            Some('"') => break,
                            Some(other) => cell.push(other),
                            None => return argument("A quoted CSV cell is not closed"),
                        }
                    }
                    if !matches!(chars.peek(), Some(',' | '\n')) {
                        return argument("A quoted CSV cell must end at a comma or a line end");
                    }
                }
                ',' => {
                    record.push(std::mem::take(&mut cell));
                    quoted_cell = false;
                }
                '\n' => {
                    record.push(std::mem::take(&mut cell));
                    quoted_cell = false;
                    records.push(std::mem::take(&mut record));
                }
                '"' | '\r' => {
                    return argument("A quote or a carriage return outside a quoted CSV cell")
                }
                other => cell.push(other),
            }
        }
        if !cell.is_empty() || !record.is_empty() || quoted_cell {
            return argument("A CSV table must end with a line break");
        }
        let mut records = records.into_iter();
        let Some(columns) = records.next() else {
            return argument("A CSV table needs a header row");
        };
        ResultTable::new(columns, records.collect())
    }

    /// One row per distinct combination of `keys`, in order of first appearance, with the group's row count and, for
    /// each metric column, the number of non-empty values and their mean (two decimals), minimum, and maximum.
    pub fn summary(&self, keys: &[String], metrics: &[String]) -> Result<ResultTable> {
        let mut columns: Vec<String> = keys.to_vec();
        columns.push("runs".into());
        for metric in metrics {
            for suffix in ["_n", "_mean", "_min", "_max"] {
                columns.push(format!("{metric}{suffix}"));
            }
        }
        let key_indexes = keys
            .iter()
            .map(|key| self.index_of(key))
            .collect::<Result<Vec<_>>>()?;
        let metric_indexes = metrics
            .iter()
            .map(|metric| self.index_of(metric))
            .collect::<Result<Vec<_>>>()?;
        let mut groups: Vec<Vec<String>> = Vec::new();
        let mut members: Vec<Vec<&Vec<String>>> = Vec::new();
        for row in &self.rows {
            let key: Vec<String> = key_indexes.iter().map(|&i| row[i].clone()).collect();
            let group = match groups.iter().position(|known| *known == key) {
                Some(group) => group,
                None => {
                    groups.push(key);
                    members.push(Vec::new());
                    groups.len() - 1
                }
            };
            members[group].push(row);
        }
        let mut rows = Vec::new();
        for (key, rows_of_group) in groups.into_iter().zip(&members) {
            let mut out = key;
            out.push(rows_of_group.len().to_string());
            for &index in &metric_indexes {
                let cells: Vec<&str> = rows_of_group
                    .iter()
                    .map(|row| row[index].as_str())
                    .collect();
                out.extend(describe(&cells)?);
            }
            rows.push(out);
        }
        ResultTable::new(columns, rows)
    }

    fn index_of(&self, column: &str) -> Result<usize> {
        match self.columns.iter().position(|known| known == column) {
            Some(index) => Ok(index),
            None => argument(format!("Unknown column {column}")),
        }
    }
}

/// The number of non-empty cells and their mean (two decimals), minimum, and maximum; `0` and three empty cells when
/// every cell is empty.
pub fn describe(cells: &[&str]) -> Result<Vec<String>> {
    let mut count: i64 = 0;
    let mut sum: i64 = 0;
    let mut min = i64::MAX;
    let mut max = i64::MIN;
    for cell in cells.iter().filter(|cell| !cell.is_empty()) {
        let Ok(value) = cell.parse::<i64>() else {
            return argument(format!("For input string: \"{cell}\""));
        };
        count += 1;
        sum = exact(sum.checked_add(value))?;
        min = min.min(value);
        max = max.max(value);
    }
    if count == 0 {
        return Ok(vec![
            "0".into(),
            String::new(),
            String::new(),
            String::new(),
        ]);
    }
    Ok(vec![
        count.to_string(),
        two_decimals(sum as f64 / count as f64),
        min.to_string(),
        max.to_string(),
    ])
}

pub use crate::core::two_decimals;

fn csv_line(cells: &[String]) -> String {
    let mut line = String::new();
    for (i, cell) in cells.iter().enumerate() {
        if i > 0 {
            line.push(',');
        }
        if cell.contains([',', '"', '\n', '\r']) {
            line.push('"');
            line.push_str(&cell.replace('"', "\"\""));
            line.push('"');
        } else {
            line.push_str(cell);
        }
    }
    line.push('\n');
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(columns: &[&str], rows: &[&[&str]]) -> Result<ResultTable> {
        ResultTable::new(
            columns.iter().map(|c| c.to_string()).collect(),
            rows.iter()
                .map(|r| r.iter().map(|c| c.to_string()).collect())
                .collect(),
        )
    }

    fn strings(cells: &[&str]) -> Vec<String> {
        cells.iter().map(|c| c.to_string()).collect()
    }

    #[test]
    fn writes_csv_with_quoting_only_where_needed() {
        let t = table(
            &["name", "note"],
            &[
                &["plain", "a,b"],
                &["say \"hi\"", ""],
                &["line", "one\ntwo"],
                &["return", "one\rtwo"],
            ],
        )
        .unwrap();
        assert_eq!(
            "name,note\nplain,\"a,b\"\n\"say \"\"hi\"\"\",\nline,\"one\ntwo\"\nreturn,\"one\rtwo\"\n",
            t.to_csv()
        );
        assert_eq!(
            strings(&["a,b", "", "one\ntwo", "one\rtwo"]),
            t.column("note").unwrap()
        );
    }

    #[test]
    fn summarizes_groups_in_order_of_first_appearance() {
        let runs = table(
            &["scenario", "seed", "ticks", "terms"],
            &[
                &["b", "1", "10", "1"],
                &["a", "1", "", "2"],
                &["b", "2", "13", "3"],
                &["a", "2", "", "4"],
                &["b", "3", "20", "2"],
            ],
        )
        .unwrap();
        let summary = runs
            .summary(&strings(&["scenario"]), &strings(&["ticks", "terms"]))
            .unwrap();
        assert_eq!(
            strings(&[
                "scenario",
                "runs",
                "ticks_n",
                "ticks_mean",
                "ticks_min",
                "ticks_max",
                "terms_n",
                "terms_mean",
                "terms_min",
                "terms_max"
            ]),
            summary.columns()
        );
        assert_eq!(
            vec![
                strings(&["b", "3", "3", "14.33", "10", "20", "3", "2.00", "1", "3"]),
                strings(&["a", "2", "0", "", "", "", "2", "3.00", "2", "4"]),
            ],
            summary.rows()
        );
    }

    #[test]
    fn selects_rows_by_cells_in_order() {
        let t = table(
            &["scenario", "nodes", "loss"],
            &[
                &["a", "3", "0"],
                &["b", "3", "0"],
                &["a", "5", "0"],
                &["a", "3", "100"],
            ],
        )
        .unwrap();
        let select = |pairs: &[(&str, &str)]| {
            t.rows_where(
                &pairs
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            )
        };
        assert_eq!(
            vec![strings(&["a", "3", "0"]), strings(&["a", "3", "100"])],
            select(&[("scenario", "a"), ("nodes", "3")]).unwrap().rows()
        );
        assert_eq!(t.columns(), select(&[("scenario", "a")]).unwrap().columns());
        assert_eq!(
            vec![strings(&["a", "5", "0"])],
            select(&[("nodes", "5"), ("loss", "0")]).unwrap().rows()
        );
        assert_eq!(t.rows(), select(&[]).unwrap().rows());
        assert!(select(&[("scenario", "c")]).unwrap().rows().is_empty());
        assert!(select(&[("seed", "1")]).is_err());
    }

    #[test]
    fn rejects_ragged_tables_and_unknown_columns() {
        assert!(table(&["a", "b"], &[&["1"]]).is_err());
        assert!(table(&["a", "a"], &[]).is_err());
        assert!(table(&[], &[]).is_err());
        let t = table(&["a"], &[&["x"]]).unwrap();
        assert!(t.column("b").is_err());
        assert!(t.summary(&strings(&["a"]), &strings(&["b"])).is_err());
        let error = t.summary(&[], &strings(&["a"])).unwrap_err();
        assert_eq!("For input string: \"x\"", error.to_string());
    }

    /// Java's `%.2f` rounds half up on the shortest decimal digits of a double, so 0.125 and 1.005 round up where a
    /// binary rounding would not.
    #[test]
    fn tables_read_back_from_their_csv() {
        let table = ResultTable::new(
            vec!["scenario".into(), "value".into()],
            vec![
                vec!["a,b".into(), "1".into()],
                vec!["say \"x\"".into(), "".into()],
                vec!["two\nlines".into(), "-2.50".into()],
            ],
        )
        .unwrap();
        assert_eq!(
            ResultTable::from_csv(&table.to_csv()).unwrap().to_csv(),
            table.to_csv()
        );
        assert_eq!(
            ResultTable::from_csv(&table.to_csv()).unwrap().rows(),
            table.rows()
        );
        for bad in [
            "",
            "a,b",
            "a,b\n1\n",
            "a\n\"x\"y\n",
            "a\n\"open\n",
            "a\r\n1\r\n",
            "a\nx\"y\n",
        ] {
            assert!(ResultTable::from_csv(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn two_decimals_rounds_as_java_does() {
        for (value, text) in [
            (0.0, "0.00"),
            (0.125, "0.13"),
            (1.005, "1.01"),
            (2.675, "2.68"),
            (14.333333333333334, "14.33"),
            (2.0, "2.00"),
            (-1.005, "-1.01"),
            (-0.001, "-0.00"),
            (0.995, "1.00"),
            (99.995, "100.00"),
            (1e20, "100000000000000000000.00"),
        ] {
            assert_eq!(text, two_decimals(value), "{value}");
        }
    }

    #[test]
    fn describes_counts_means_and_extremes() {
        assert_eq!(strings(&["0", "", "", ""]), describe(&["", ""]).unwrap());
        assert_eq!(
            strings(&["3", "-1.00", "-5", "3"]),
            describe(&["-5", "", "3", "-1"]).unwrap()
        );
        assert!(describe(&["1.5"]).is_err());
    }
}
