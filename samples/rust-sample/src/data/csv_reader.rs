use std::path::Path;

use super::CsvRow;

/// Reads simple comma-separated files: blank and `#` lines are skipped, the
/// first content line is the header, and every data line must have the
/// expected field count.
pub struct CsvReader;

impl CsvReader {
    pub(crate) fn read(
        dir: &Path,
        file: &str,
        expected_header: &[&str],
    ) -> Result<Vec<CsvRow>, String> {
        let path = dir.join(file);
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;

        let mut rows = Vec::new();
        let mut header_seen = false;

        for (index, line) in text.lines().enumerate() {
            let line_number = index + 1;
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<String> = line
                .split(',')
                .map(|field| field.trim().to_owned())
                .collect();

            if !header_seen {
                let names: Vec<&str> = fields.iter().map(String::as_str).collect();
                if names.as_slice() != expected_header {
                    return Err(format!(
                        "{}:{}: unexpected header {names:?}; expected {expected_header:?}",
                        path.display(),
                        line_number
                    ));
                }
                header_seen = true;
                continue;
            }
            if fields.len() != expected_header.len() {
                return Err(format!(
                    "{}:{}: expected {} fields, got {}",
                    path.display(),
                    line_number,
                    expected_header.len(),
                    fields.len()
                ));
            }
            rows.push(CsvRow {
                line: line_number,
                fields,
            });
        }

        if !header_seen {
            return Err(format!("{}: missing header", path.display()));
        }
        Ok(rows)
    }
}
