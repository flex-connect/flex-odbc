# Setup engine: schema and DSN parsing (Phase 6, ADR 0005 phase 1a)

Task: `6-setup-schema-dsn`. Branch: `feat/setup-schema-dsn`.

Scope: `sdk/src/setup/schema.rs` and `sdk/src/setup/dsn.rs`, plus the
`pub mod setup;` declaration and the SDK dev dependencies they need. Unit tests
only. No UI, registry, provider, engine, FFI, proto, sample, capture, or
baseline change.

Normative sources, in order: ADR 0005 (`docs/adr/0005-dsn-setup-dialog.md`),
`docs/archive/setup-dialog-plan.md` phase 1, and this spec. Where this spec fixes a
detail the ADR leaves open, this spec is the frozen fixture for the slice.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdsn-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17

The JSON schema is host-internal (ADR 0005 §3); it has no ODBC reference page.
The reference governs the DSN name rules and the connection-string grammar.

## Reference digest

Verbatim from the ConfigDSN page above. Do not paraphrase.

> *lpszAttributes* [Input] A doubly null-terminated list of attributes in the
> form of keyword-value pairs.

> **ConfigDSN** receives connection information from the installer DLL as a
> list of attributes in the form of keyword-value pairs. Each pair is
> terminated with a null byte, and the entire list is terminated with a null
> byte. (That is, two null bytes mark the end of the list.) Spaces are not
> allowed around the equal sign in the keyword-value pair.

> As in **SQLBrowseConnect** and **SQLDriverConnect**, the keywords and their
> values should not contain the **[]{}(),;?\*=!@** characters, and the value of
> the **DSN** keyword cannot consist only of blanks. Because of the registry
> grammar, keywords and data source names cannot contain the backslash (\)
> character.

> **ConfigDSN** should call **SQLValidDSN** to check the length of the data
> source name and to verify that no invalid characters are included in the
> name. If the data source name is longer than SQL\_MAX\_DSN\_LENGTH or
> includes invalid characters, **SQLValidDSN** returns an error and
> **ConfigDSN** returns an error.

Verbatim from the SQLDriverConnect page above. Do not paraphrase.

> A connection string has the following syntax:
>
> *connection-string* ::= *empty-string*[;] | *attribute*[;] | *attribute*; *connection-string*
>
> *empty-string* ::=*attribute* ::= *attribute-keyword*=*attribute-value* | DRIVER=[{]*attribute-value*[}]
>
> *attribute-keyword* ::= DSN | UID | PWD | *driver-defined-attribute-keyword*
>
> *attribute-value* ::= *character-string*
>
> *driver-defined-attribute-keyword* ::= *identifier*
>
> where *character-string* has zero or more characters; *identifier* has one or
> more characters; *attribute-keyword* is not case-sensitive; *attribute-value*
> may be case-sensitive; and the value of the **DSN** keyword does not consist
> solely of blanks.

> Because of connection string and initialization file grammar, keywords and
> attribute values that contain the characters **[]{}(),;?\*=!@** not enclosed
> with braces should be avoided. The value of the **DSN** keyword cannot
> consist only of blanks and should not contain leading blanks. Because of the
> grammar of the system information, keywords and data source names cannot
> contain the backslash (\) character.

> A DSN or connection string value enclosed with braces ({}) containing any of
> the characters **[]{}(),;?\*=!@** is passed intact to the driver.

> If any keywords are repeated in the connection string, the driver uses the
> value associated with the first occurrence of the keyword.

> | IM010 | Data source name too long | (DM) The attribute value for the DSN keyword was longer than SQL\_MAX\_DSN\_LENGTH characters. |

The `}}` escaping used inside a braced value is the ODBC convention fixed by
ADR 0005 §6; these pages do not restate it.

## API surface (frozen)

Both modules are plain `pub` items under `crate::setup`; `sdk/src/setup/mod.rs`
declares `pub mod dsn;` and `pub mod schema;`. `sdk/src/lib.rs` adds
`pub mod setup;`. Both modules compile on the existing 64-bit Windows target
only; they contain no OS-specific code.

### `crate::setup::schema`

```rust
pub const MAX_SCHEMA_BYTES: usize = 1024 * 1024;

pub struct Schema { pub version: u32, pub groups: Vec<Group> }
pub struct Group { pub name: String, pub properties: Vec<Property> }
pub enum PropertyType { String, Int, Bool, Path, Password, Enum }
pub enum PropertyValue { String(String), Int(i64), Bool(bool) }
pub struct Property {
    pub key: String,
    pub label: String,
    pub kind: PropertyType,
    pub required: bool,
    pub default: Option<PropertyValue>,
    pub choices: Vec<String>,
    pub secret: bool,
    pub help: Option<String>,
    pub min: Option<i64>,
    pub max: Option<i64>,
}

impl Schema {
    pub fn parse(text: &str) -> Result<Self, SchemaError>;
    pub fn parse_bytes(input: &[u8]) -> Result<Self, SchemaError>;
    pub fn property(&self, key: &str) -> Option<&Property>; // ASCII case-insensitive
}
impl Property {
    pub fn is_secret(&self) -> bool;   // `secret` or `type == password`
    pub fn accepts(&self, value: &PropertyValue) -> bool;
}
pub struct SchemaError { /* thiserror; Display names the offending location */ }
```

`parse_bytes` rejects more than `MAX_SCHEMA_BYTES` before decoding. `parse`
delegates to the same validation after the size check on `text.len()`.
`SchemaError` implements `std::error::Error` and its message names the
offending top-level field, group (name or index), and property key where one
applies. Exact variant names are the coder's choice; the reject cases below are
not.

### `crate::setup::dsn`

```rust
pub const MAX_DSN_LENGTH: usize = 32; // SQL_MAX_DSN_LENGTH, characters

pub fn validate_dsn_name(name: &str) -> Result<(), DsnError>;

pub struct ConnectionString { /* ordered, first-occurrence, case-insensitive keys */ }
impl ConnectionString {
    pub fn parse(text: &str) -> Result<Self, DsnError>;
    pub fn parse_bytes(input: &[u8], length: SQLSMALLINT) -> Result<Self, DsnError>;
    pub fn get(&self, key: &str) -> Option<&str>;      // ASCII case-insensitive
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)>; // insertion order
    pub fn is_empty(&self) -> bool;
    pub fn dsn_name(&self) -> Option<&str>;            // get("DSN")
    pub fn merge(&self, explicit: &Self) -> Self;
    pub fn to_connection_string(&self) -> String;
}
pub fn quote_value(value: &str) -> String;
pub struct DsnError { /* thiserror */ }
```

`SQLSMALLINT` and `SQL_NTS` come from `crate::odbc`; do not redefine them.

## Schema JSON (version 1)

The exact document shape, matching the provider request example in
`docs/archive/setup-dialog-plan.md`:

```json
{
  "version": 1,
  "groups": [
    {
      "name": "Connection",
      "properties": [
        {
          "key": "Server",
          "label": "Server",
          "type": "string",
          "required": true,
          "default": "localhost",
          "help": "Host name or address"
        },
        {
          "key": "Port",
          "label": "Port",
          "type": "int",
          "required": false,
          "default": 1433,
          "min": 1,
          "max": 65535
        },
        {
          "key": "Encrypt",
          "label": "Encrypt",
          "type": "bool",
          "default": true
        },
        {
          "key": "Authentication",
          "label": "Authentication",
          "type": "enum",
          "choices": ["sql", "windows"],
          "default": "sql"
        },
        {
          "key": "PWD",
          "label": "Password",
          "type": "password",
          "required": false,
          "help": "Never persisted"
        }
      ]
    }
  ]
}
```

ADR 0005 §3 lists `group` among the property fields; in the wire shape the
property's group is its enclosing `groups[]` entry. A property-level `group`
member is not part of v1 and is rejected as an unknown field.

### Accepted members

| Level | Member | Rule |
| --- | --- | --- |
| document | `version` | required integer, exactly `1` |
| document | `groups` | required array; may be empty |
| group | `name` | required string, non-empty after no trimming, unique case-insensitively |
| group | `properties` | required array; may be empty |
| property | `key` | required, non-empty, no `=`, `;`, `{`, `}`; unique case-insensitively across the whole schema |
| property | `label` | required, non-empty |
| property | `type` | required, one of `string`, `int`, `bool`, `path`, `password`, `enum` |
| property | `required` | optional bool, default `false` |
| property | `default` | optional; JSON string for `string`/`path`/`password`/`enum`, JSON integer for `int`, JSON bool for `bool` |
| property | `choices` | optional; required and non-empty for `enum`, each a non-empty unique string, and the default must be one of them; rejected for every other type |
| property | `secret` | optional bool, default `false`; rejected for `int`/`bool`; effective secret is `secret` or `type == password` |
| property | `help` | optional string, empty allowed |
| property | `min`, `max` | optional integers, `int` only, `min <= max` when both are present; rejected for every other type |

### Reject cases (all are errors, never defaults)

- Input over `MAX_SCHEMA_BYTES`.
- Malformed JSON; the error carries the parser's line/column.
- A JSON member repeated inside one object (serde `deny_unknown_fields` plus
  derived duplicate-field rejection is sufficient for these typed structs).
- An unknown member at any level.
- `version` missing, not an integer, or not `1` (an unsupported-version error
  names the value found).
- `groups` missing or not an array; a group without `name`/`properties`.
- A group name empty or repeated case-insensitively.
- A property missing `key`/`label`/`type`; an empty `key`/`label`; a key with
  `=`, `;`, `{`, or `}`; a key repeated case-insensitively (for example
  `Server` and `server`).
- An unknown `type` string; a `default` whose JSON type does not match the
  property type; an `enum` default outside `choices`.
- `choices` on a non-`enum`; an `enum` without non-empty `choices`; an empty or
  repeated choice.
- `secret: true` on `int`/`bool`; `min`/`max` on a non-`int`; `min > max`.
- A `null` for a member that is present (use omission, not `null`; the example
  above is illustrative — `"min": null` is rejected).

## DSN name validation

`validate_dsn_name` accepts a name when all of these hold:

- non-empty;
- not composed solely of blanks (spaces/tabs);
- does not start with a blank (space/tab);
- contains no backslash `\`;
- at most `MAX_DSN_LENGTH` = 32 characters, counted in `char`s, not bytes.

Interior blanks and other characters are accepted. The caller applies the rule
to the `DSN` value; the connection-string parser itself accepts any value.
Errors are typed and name the failed rule.

## Connection-string grammar

`ConnectionString::parse` implements the SQLDriverConnect grammar with the ADR
0005 §6 additions:

- Attributes are separated by `;`. Leading, consecutive, and trailing
  semicolons, and whitespace-only segments, are ignored. Empty input and
  semicolon-only input parse to an empty `ConnectionString`.
- Each attribute is `key=value`. A non-empty segment without `=` is an error.
- Blanks (space and tab) around the key, around `=`, and around an unbraced
  value are trimmed. Blanks inside a braced value are literal.
- Keys are ASCII case-insensitive for lookup and duplicate detection; the key
  spelling of the first occurrence is preserved. Values are case-sensitive.
- A key is rejected if it is empty or contains `{` or `}`. (`=`, `;` cannot
  occur: `=` ends the key and `;` ends the attribute.)
- An empty value (`key=`) is valid.
- A value is braced when the first non-blank character after `=` is `{`.
  - The value ends at the first `}` not part of a `}}` pair.
  - `}}` decodes to one literal `}`; a single `{` inside is literal; braces do
    not nest.
  - An unterminated braced value is an error.
  - After the closing `}`, only blanks may appear before `;` or end of input;
    anything else is an error.
- An unbraced value runs to `;` or end, is trimmed, and is rejected if it
  contains `{` or `}` (those characters require braces).
- A repeated key is not an error: the first occurrence's value is kept and
  later occurrences are ignored (reference and ADR §6).
- A `DRIVER={...}` value follows the same braced rules; no keyword gets special
  treatment in this slice.

### `parse_bytes` and `SQL_NTS`

- `length == SQL_NTS`: use the bytes before the first NUL, or all bytes when no
  NUL is present.
- `length >= 0`: use exactly that many bytes; if `length` exceeds `input.len()`,
  return a length-range error.
- Any other negative length: invalid-length error (the HY090 rule the FFI layer
  maps later).
- Decode the selected bytes as UTF-8; invalid UTF-8 is an encoding error. The
  FFI layer will pass already-decoded text; this entry exists so the SQL_NTS
  rule lives with the parser and is unit-tested.

### Merge and normalize

- `merge(&self, explicit)` returns a new `ConnectionString` where each
  explicit entry (first occurrence) replaces the `self` value for the same
  case-insensitive key in place, keeping the `self` key spelling and position;
  keys absent from `self` are appended in explicit order. This implements ADR
  §6 "explicit values win" against registry values.
- `to_connection_string` renders every entry in order as `key=value;`
  (including the trailing semicolon; empty map renders `""`). `value` goes
  through `quote_value`: wrap in `{}` when it contains `;`, `{`, `}`, or `=`,
  or has leading/trailing whitespace; inside braces, double every `}`. This is
  the same rule as `sdk/src/odbc/ffi/strings.rs::quote_value`; this slice does
  not edit that file. Round-trip is required:
  `ConnectionString::parse(&cs.to_connection_string()) == cs`.

## Required unit tests

All tests are `#[cfg(test)]` in the two modules. Run
`cargo test -q -p flex-odbc --lib -- --test-threads=1`. There is no capture,
no `REQUIRED_SCENARIOS` entry, and no spec replay column for this task.

Schema:

- valid full document (the example above), including the lookup of a property
  by key in a different ASCII case;
- every reject case in "Reject cases", one test each or a table test naming
  the case; the unsupported-version and duplicate-key errors name the value;
- `is_secret` true for `password` and for `secret: true` on a string;
- `accepts` true/false for each `PropertyValue` variant against each type,
  including the enum membership rule.

DSN name:

- valid short name; valid 32-character name; 33 characters rejected;
- 32 multi-byte characters accepted (character count, not byte count);
- empty, blank-only, leading blank, and backslash rejected; interior blank
  accepted.

Parser:

- empty and semicolon-only input; one pair; trailing semicolon; leading and
  consecutive semicolons; blank-only segment ignored;
- case-insensitive key lookup with the original spelling preserved in `iter`;
  case-sensitive value;
- blanks around key, `=`, value, and before `;` trimmed; blanks inside braces
  kept;
- braced value containing `;`, `=`, `{`, spaces, and `}}`; literal `{` inside
  braces;
- errors: missing `=`, empty key, `{`/`}` in a key, unterminated brace, text
  after the closing brace, unbraced `{` or `}` in a value;
- duplicate key: first occurrence wins, including when the later spelling has
  different case; `iter` order is first occurrence;
- `parse_bytes`: `SQL_NTS` with and without a NUL, explicit shorter length,
  length beyond the input, another negative length, invalid UTF-8;
- `merge`: override in place, append new keys, explicit empty value overrides,
  case-insensitive matching, order;
- `quote_value`/`to_connection_string`: each brace trigger, `}` doubling,
  empty value, trailing semicolon, and parse/normalize round-trip.

## Out of scope for this slice

Registry read/write, `[ODBC Data Sources]` bookkeeping, `ODBCINST.INI`
resolution, `SetupSchema` path discovery, provider spawn/contract, the mode
matrix, the FFI length/error mapping, dialog rendering, and persisting values.
Those are tasks `6-setup-odbcini-config`, `6-setup-provider`,
`6-setup-engine-core`, and later phases. No `proto/`, mock, sample, capture,
baseline, or driver-behavior change.

## Deferred

- Unifying the two quoting implementations: this slice adds
  `setup::dsn::quote_value`; a later phase may make
  `odbc::ffi::strings::quote_value` delegate to it. Not this PR, to avoid a
  shared-file edit in a lane-parallel queue.
- String-length bounds in the schema (`min_length`/`max_length`): v1 bounds are
  integer `min`/`max` only; add when a captured UI need exists.
