//! Bound input parameters for the CSV sample.
//!
//! The sample has no real parameter binding: it renders each `SQLBindParameter`
//! value as a SQL literal and substitutes the `?` markers before query dispatch
//! (ADR 0004). The mock sidecar uses the same convention, so the two stay
//! interchangeable in the conformance tiers.

use flex_odbc_proto::{
    Cell, DecimalValue, OperationResponse, OutputParameter, Parameter, TimestampValue, Value, value,
};

/// A rejected substitution with the SQLSTATE the sidecar reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParameterError {
    pub sql_state: &'static str,
    pub message: String,
}

impl ParameterError {
    fn new(sql_state: &'static str, message: impl Into<String>) -> Self {
        Self {
            sql_state,
            message: message.into(),
        }
    }
}

/// Byte offsets of `?` markers outside SQL literals, quoted or bracketed
/// identifiers, and `--`/`/* */` comments. This mirrors the host's
/// `SQLNumParams` scan so a quoted or commented `?` is not a parameter.
pub fn marker_positions(query: &str) -> Vec<usize> {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        Plain,
        Single,
        Double,
        Bracket,
        LineComment,
        BlockComment,
    }

    let bytes = query.as_bytes();
    let mut state = State::Plain;
    let mut positions = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        match state {
            State::Plain => match byte {
                b'\'' => state = State::Single,
                b'"' => state = State::Double,
                b'[' => state = State::Bracket,
                b'-' if bytes.get(index + 1) == Some(&b'-') => {
                    state = State::LineComment;
                    index += 1;
                }
                b'/' if bytes.get(index + 1) == Some(&b'*') => {
                    state = State::BlockComment;
                    index += 1;
                }
                b'?' => positions.push(index),
                _ => {}
            },
            State::Single => {
                if byte == b'\'' {
                    if bytes.get(index + 1) == Some(&b'\'') {
                        index += 1;
                    } else {
                        state = State::Plain;
                    }
                }
            }
            State::Double => {
                if byte == b'"' {
                    if bytes.get(index + 1) == Some(&b'"') {
                        index += 1;
                    } else {
                        state = State::Plain;
                    }
                }
            }
            State::Bracket => {
                if byte == b']' {
                    state = State::Plain;
                }
            }
            State::LineComment => {
                if byte == b'\n' {
                    state = State::Plain;
                }
            }
            State::BlockComment => {
                if byte == b'*' && bytes.get(index + 1) == Some(&b'/') {
                    state = State::Plain;
                    index += 1;
                }
            }
        }
        index += 1;
    }
    positions
}

/// Replace each `?` marker with the corresponding parameter's SQL literal.
///
/// Markers are consumed in parameter-number order; every marker must have a
/// binding and the numbers must be contiguous from 1, otherwise the request is
/// `07002` (COUNT field incorrect).
pub fn substitute_parameters(
    query: &str,
    parameters: &[Parameter],
) -> Result<String, ParameterError> {
    // Only input-capable parameters supply a value or take part in the marker
    // count; an output-only binding carries no input value (ADR 0004).
    let input_parameters: Vec<&Parameter> = parameters
        .iter()
        .filter(|parameter| is_input_capable(parameter))
        .collect();
    let markers = marker_positions(query);
    if markers.len() != input_parameters.len() {
        return Err(ParameterError::new(
            "07002",
            format!(
                "wrong number of parameters: {} markers, {} bound",
                markers.len(),
                input_parameters.len()
            ),
        ));
    }

    let mut substituted = String::with_capacity(query.len());
    let mut start = 0usize;
    for (next, position) in markers.iter().enumerate() {
        let parameter = input_parameters[next];
        if parameter.number != (next + 1) as u32 {
            return Err(ParameterError::new(
                "07002",
                format!(
                    "parameter {} is out of order; expected {}",
                    parameter.number,
                    next + 1
                ),
            ));
        }
        substituted.push_str(&query[start..*position]);
        substituted.push_str(&parameter_literal(parameter)?);
        start = position + 1;
    }
    substituted.push_str(&query[start..]);
    Ok(substituted)
}

fn parameter_literal(parameter: &Parameter) -> Result<String, ParameterError> {
    let Some(cell) = parameter.value.as_ref() else {
        return Err(ParameterError::new("HY000", "a parameter has no value"));
    };
    if cell.null {
        return Ok("NULL".to_owned());
    }
    let Some(value) = cell.value.as_ref() else {
        return Err(ParameterError::new(
            "HY000",
            "a non-NULL parameter has no value",
        ));
    };
    match value.kind.as_ref() {
        Some(value::Kind::Integer(integer)) => Ok(integer.to_string()),
        Some(value::Kind::DecimalValue(decimal)) => Ok(decimal_literal(decimal)),
        Some(value::Kind::DoubleValue(double)) => Ok(double.to_string()),
        Some(value::Kind::Bit(bit)) => Ok(if *bit { "1" } else { "0" }.to_owned()),
        Some(value::Kind::Text(text)) => Ok(format!("'{}'", text.replace('\'', "''"))),
        Some(value::Kind::Timestamp(timestamp)) => {
            let fraction = if timestamp.nanosecond == 0 {
                String::new()
            } else {
                format!(".{:09}", timestamp.nanosecond)
            };
            Ok(format!(
                "'{:04}-{:02}-{:02} {:02}:{:02}:{:02}{fraction}'",
                timestamp.year,
                timestamp.month,
                timestamp.day,
                timestamp.hour,
                timestamp.minute,
                timestamp.second
            ))
        }
        Some(value::Kind::Binary(_)) => Err(ParameterError::new(
            "HYC00",
            "binary parameter literals are not modeled",
        )),
        None => Err(ParameterError::new(
            "HY000",
            "a non-NULL parameter has no value kind",
        )),
    }
}

fn decimal_literal(decimal: &DecimalValue) -> String {
    let scale = usize::try_from(decimal.scale).unwrap_or(0);
    let sign = if decimal.unscaled < 0 { "-" } else { "" };
    let digits = decimal.unscaled.unsigned_abs().to_string();
    if scale == 0 {
        return format!("{sign}{digits}");
    }
    let digits = if digits.len() <= scale {
        format!("{}{}", "0".repeat(scale + 1 - digits.len()), digits)
    } else {
        digits
    };
    let split = digits.len() - scale;
    format!("{sign}{}.{}", &digits[..split], &digits[split..])
}

/// Whether a bound parameter supplies an input value.
fn is_input_capable(parameter: &Parameter) -> bool {
    matches!(parameter.input_output_type, 0 | 2)
}

/// Whether a bound parameter can return an output value.
fn is_output_capable(parameter: &Parameter) -> bool {
    matches!(parameter.input_output_type, 2 | 4)
}

/// The deterministic output records the sample returns for one execution: one
/// `OutputParameter` per output-capable binding, in ascending number order.
/// The `OUTPUT_NULL` token makes every record a NULL cell; a type the sample
/// does not model is omitted. This mirrors the mock sidecar so the samples and
/// the mock stay interchangeable in the conformance tiers.
pub fn output_parameters(query: &str, parameters: &[Parameter]) -> Vec<OutputParameter> {
    let null = query.contains("OUTPUT_NULL");
    let mut capable: Vec<&Parameter> = parameters
        .iter()
        .filter(|parameter| is_output_capable(parameter))
        .collect();
    capable.sort_by_key(|parameter| parameter.number);

    let mut outputs = Vec::with_capacity(capable.len());
    for parameter in capable {
        let cell = if null {
            Cell {
                null: true,
                value: None,
            }
        } else {
            let Some(cell) = output_cell(parameter.sql_type, parameter.number) else {
                continue;
            };
            cell
        };
        outputs.push(OutputParameter {
            number: parameter.number,
            value: Some(cell),
        });
    }
    outputs
}

/// One deterministic typed output value for an SQL type.
fn output_cell(sql_type: i32, number: u32) -> Option<Cell> {
    Some(match sql_type {
        1 | 12 | -1 | -8 | -9 | -10 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Text(format!("output-{number}"))),
            }),
        },
        -6 | 5 | 4 | -5 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Integer(i64::from(40 + number))),
            }),
        },
        -7 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Bit(true)),
            }),
        },
        6..=8 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::DoubleValue(2.5)),
            }),
        },
        2 | 3 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::DecimalValue(DecimalValue {
                    unscaled: 125,
                    scale: 1,
                })),
            }),
        },
        11 | 93 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Timestamp(TimestampValue {
                    year: 2024,
                    month: 1,
                    day: 2,
                    hour: 3,
                    minute: 4,
                    second: 5,
                    nanosecond: 0,
                })),
            }),
        },
        -4..=-2 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Binary(vec![0x01, 0x02])),
            }),
        },
        _ => return None,
    })
}

/// Attach the sample's output records to a successful execute reply.
pub fn attach_output_parameters(
    mut reply: OperationResponse,
    query: &str,
    parameters: &[Parameter],
) -> OperationResponse {
    if reply.success {
        let records = output_parameters(query, parameters);
        if !records.is_empty() {
            reply.output_parameters = records;
        }
    }
    reply
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::{Cell, DecimalValue, Parameter, TimestampValue, Value, value};

    use super::{ParameterError, output_parameters, substitute_parameters};

    fn integer_parameter(number: u32, integer: i64) -> Parameter {
        Parameter {
            number,
            sql_type: 4,
            value: Some(Cell {
                null: false,
                value: Some(Value {
                    kind: Some(value::Kind::Integer(integer)),
                }),
            }),
            input_output_type: 0,
        }
    }

    fn text_parameter(number: u32, text: &str) -> Parameter {
        Parameter {
            number,
            sql_type: 12,
            value: Some(Cell {
                null: false,
                value: Some(Value {
                    kind: Some(value::Kind::Text(text.to_owned())),
                }),
            }),
            input_output_type: 0,
        }
    }

    #[test]
    fn substitutes_markers_in_order() {
        let parameters = [integer_parameter(1, 3), text_parameter(2, "O'Brien")];
        let query = substitute_parameters("select * from t where id = ? and name = ?", &parameters)
            .expect("substitute");
        assert_eq!(query, "select * from t where id = 3 and name = 'O''Brien'");
    }

    #[test]
    fn a_null_cell_becomes_the_null_literal() {
        let parameters = [Parameter {
            number: 1,
            sql_type: 4,
            value: Some(Cell {
                null: true,
                value: None,
            }),
            input_output_type: 0,
        }];
        let query = substitute_parameters("select ?", &parameters).expect("substitute");
        assert_eq!(query, "select NULL");
    }

    #[test]
    fn decimal_and_timestamp_values_render_as_literals() {
        let parameters = [
            Parameter {
                number: 1,
                sql_type: 3,
                value: Some(Cell {
                    null: false,
                    value: Some(Value {
                        kind: Some(value::Kind::DecimalValue(DecimalValue {
                            unscaled: -12_300,
                            scale: 2,
                        })),
                    }),
                }),
                input_output_type: 0,
            },
            Parameter {
                number: 2,
                sql_type: 93,
                value: Some(Cell {
                    null: false,
                    value: Some(Value {
                        kind: Some(value::Kind::Timestamp(TimestampValue {
                            year: 2024,
                            month: 2,
                            day: 29,
                            hour: 10,
                            minute: 30,
                            second: 5,
                            nanosecond: 0,
                        })),
                    }),
                }),
                input_output_type: 0,
            },
        ];
        let query = substitute_parameters("select ?, ?", &parameters).expect("substitute");
        assert_eq!(query, "select -123.00, '2024-02-29 10:30:05'");
    }

    #[test]
    fn a_count_or_number_mismatch_is_07002() {
        let parameters = [integer_parameter(1, 1)];
        let error = substitute_parameters("select ?, ?", &parameters).expect_err("count");
        assert_eq!(error.sql_state, "07002");

        let error =
            substitute_parameters("select ?", &[integer_parameter(2, 1)]).expect_err("number");
        assert_eq!(
            error,
            ParameterError::new("07002", "parameter 2 is out of order; expected 1")
        );
    }

    fn output_parameter(number: u32, sql_type: i32, input_output_type: i32) -> Parameter {
        Parameter {
            number,
            sql_type,
            value: None,
            input_output_type,
        }
    }

    #[test]
    fn output_records_are_ordered_and_deterministic() {
        let parameters = [
            output_parameter(2, 12, 4),
            integer_parameter(1, 3),
            output_parameter(3, 4, 2),
        ];
        let outputs = output_parameters("select ?, ?", &parameters);
        assert_eq!(outputs.len(), 2);
        assert_eq!(outputs[0].number, 2);
        assert_eq!(
            outputs[0]
                .value
                .as_ref()
                .expect("value")
                .value
                .as_ref()
                .expect("kind")
                .kind,
            Some(value::Kind::Text("output-2".to_owned()))
        );
        assert_eq!(outputs[1].number, 3);
        assert_eq!(
            outputs[1]
                .value
                .as_ref()
                .expect("value")
                .value
                .as_ref()
                .expect("kind")
                .kind,
            Some(value::Kind::Integer(43))
        );
    }

    #[test]
    fn output_only_bindings_do_not_take_part_in_substitution() {
        let parameters = [integer_parameter(1, 3), output_parameter(2, 12, 4)];
        let query = substitute_parameters("select ?", &parameters).expect("substitute");
        assert_eq!(query, "select 3");
    }

    #[test]
    fn output_null_makes_every_output_a_null_cell_and_unknown_types_are_omitted() {
        let parameters = [output_parameter(1, 12, 4), output_parameter(2, 99, 4)];
        let outputs = output_parameters("select 1 -- OUTPUT_NULL", &parameters);
        assert_eq!(outputs.len(), 2);
        assert!(outputs.iter().all(|output| {
            output
                .value
                .as_ref()
                .is_some_and(|cell| cell.null && cell.value.is_none())
        }));

        let outputs = output_parameters("select 1", &parameters);
        assert_eq!(outputs.len(), 1);
        assert_eq!(outputs[0].number, 1);
    }

    #[test]
    fn quoted_and_commented_markers_are_literals() {
        let parameters = [integer_parameter(1, 3)];
        let query = substitute_parameters(
            "select ?, '?', \"?\", [?], 1 -- ?\n, /* ? */ 2",
            &parameters,
        )
        .expect("substitute");
        assert_eq!(query, "select 3, '?', \"?\", [?], 1 -- ?\n, /* ? */ 2");
    }
}
