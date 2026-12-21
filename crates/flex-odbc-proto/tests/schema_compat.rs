//! Protobuf schema-compatibility guard (phase 10, Part 4).
//!
//! Compiles `proto/` at the merge base and at HEAD with the vendored `protoc`
//! and compares the two `FileDescriptorSet`s field by field. CI runs this with
//! `PROTO_COMPAT_BASE=origin/main`; a local `cargo test -p flex-odbc-proto`
//! without the variable prints a skip note and passes.
//!
//! A change fails when it removes a message, a field number, or an enum value;
//! renames a field at the same number; renumbers a field or enum value; changes
//! a field's type, label, or `oneof` membership; or reuses a number the base
//! reserved. Adding a message, field, enum value, reserved range, or file
//! passes.

// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use prost::Message as _;
use prost_types::{
    DescriptorProto, EnumDescriptorProto, FieldDescriptorProto, FileDescriptorProto,
    FileDescriptorSet,
};

const BASE_ENV: &str = "PROTO_COMPAT_BASE";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn proto_dir() -> PathBuf {
    repo_root().join("proto")
}

/// A fresh temporary directory for one descriptor run.
fn temp_dir(label: &str) -> PathBuf {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "flex-odbc-proto-compat-{}-{label}-{unique}",
        std::process::id()
    ));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).expect("temporary directory");
    dir
}

/// The `proto/*.proto` files in `dir`, sorted by name.
fn proto_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .expect("read proto directory")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "proto")
        })
        .collect();
    files.sort();
    files
}

/// Compile every proto file in `dir` into one `FileDescriptorSet`.
fn compile(dir: &Path) -> FileDescriptorSet {
    let output_dir = temp_dir("compile");
    let descriptor = output_dir.join("descriptor.bin");
    let protoc = protoc_bin_vendored::protoc_bin_path().expect("vendored protoc");
    let mut command = Command::new(protoc);
    command
        .current_dir(dir)
        .arg(format!("--descriptor_set_out={}", descriptor.display()))
        .arg("--include_imports")
        .arg("-I.");
    for file in proto_files(dir) {
        command.arg(file.file_name().expect("proto file name"));
    }
    let status = command.status().expect("run protoc");
    assert!(status.success(), "protoc failed for {}", dir.display());
    let bytes = fs::read(&descriptor).expect("read descriptor set");
    drop(fs::remove_dir_all(&output_dir));
    FileDescriptorSet::decode(bytes.as_slice()).expect("decode descriptor set")
}

/// `git merge-base HEAD <base>`, or a panic naming the unresolved ref.
fn merge_base(base: &str) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo_root())
        .args(["merge-base", "HEAD", base])
        .output()
        .expect("run git merge-base");
    assert!(
        output.status.success(),
        "cannot resolve {BASE_ENV}={base}: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// Materialize the base revision's proto files into a fresh directory. A file
/// that did not exist at the base is a new file and is skipped.
fn materialize_base(merge_base: &str) -> PathBuf {
    let dir = temp_dir("base");
    for file in proto_files(&proto_dir()) {
        let name = file.file_name().expect("proto file name");
        let relative = format!("proto/{}", name.to_string_lossy());
        let output = Command::new("git")
            .arg("-C")
            .arg(repo_root())
            .args(["show", &format!("{merge_base}:{relative}")])
            .output()
            .expect("run git show");
        if output.status.success() {
            fs::write(dir.join(name), &output.stdout).expect("write base proto");
        }
    }
    dir
}

/// Fully-qualified message name -> descriptor, including nested messages.
fn message_map(set: &FileDescriptorSet) -> BTreeMap<String, &DescriptorProto> {
    let mut map = BTreeMap::new();
    for file in &set.file {
        let package = file.package.as_deref().unwrap_or("");
        for message in &file.message_type {
            collect_messages(package, message, &mut map);
        }
    }
    map
}

fn collect_messages<'a>(
    prefix: &str,
    message: &'a DescriptorProto,
    map: &mut BTreeMap<String, &'a DescriptorProto>,
) {
    let name = format!("{prefix}.{}", message.name.as_deref().unwrap_or(""));
    for nested in &message.nested_type {
        collect_messages(&name, nested, map);
    }
    map.insert(name, message);
}

/// Fully-qualified enum name -> descriptor, including nested enums.
fn enum_map(set: &FileDescriptorSet) -> BTreeMap<String, &EnumDescriptorProto> {
    let mut map = BTreeMap::new();
    for file in &set.file {
        let package = file.package.as_deref().unwrap_or("");
        for enumeration in &file.enum_type {
            let name = format!("{package}.{}", enumeration.name.as_deref().unwrap_or(""));
            map.insert(name, enumeration);
        }
        for message in &file.message_type {
            collect_enums(package, message, &mut map);
        }
    }
    map
}

fn collect_enums<'a>(
    prefix: &str,
    message: &'a DescriptorProto,
    map: &mut BTreeMap<String, &'a EnumDescriptorProto>,
) {
    let name = format!("{prefix}.{}", message.name.as_deref().unwrap_or(""));
    for enumeration in &message.enum_type {
        let enum_name = format!("{name}.{}", enumeration.name.as_deref().unwrap_or(""));
        map.insert(enum_name, enumeration);
    }
    for nested in &message.nested_type {
        collect_enums(&name, nested, map);
    }
}

fn field_number(field: &FieldDescriptorProto) -> i32 {
    field.number.unwrap_or(0)
}

fn field_name(field: &FieldDescriptorProto) -> &str {
    field.name.as_deref().unwrap_or("")
}

/// Compare a base descriptor set with HEAD's, returning the first
/// incompatibility.
fn compare(base: &FileDescriptorSet, head: &FileDescriptorSet) -> Result<(), String> {
    let base_messages = message_map(base);
    let head_messages = message_map(head);
    let base_enums = enum_map(base);
    let head_enums = enum_map(head);

    for (name, base_message) in &base_messages {
        let Some(head_message) = head_messages.get(name) else {
            return Err(format!("message {name} was removed"));
        };
        let head_by_number: BTreeMap<i32, &FieldDescriptorProto> = head_message
            .field
            .iter()
            .map(|field| (field_number(field), field))
            .collect();
        let head_by_name: BTreeMap<&str, &FieldDescriptorProto> = head_message
            .field
            .iter()
            .map(|field| (field_name(field), field))
            .collect();

        for base_field in &base_message.field {
            let number = field_number(base_field);
            let Some(head_field) = head_by_number.get(&number) else {
                if let Some(moved) = head_by_name.get(field_name(base_field)) {
                    return Err(format!(
                        "message {name}: field {} was renumbered from {number} to {}",
                        field_name(base_field),
                        field_number(moved)
                    ));
                }
                return Err(format!(
                    "message {name}: field {number} ({}) was removed",
                    field_name(base_field)
                ));
            };
            if field_name(head_field) != field_name(base_field) {
                return Err(format!(
                    "message {name}: field {number} was renamed from {} to {}",
                    field_name(base_field),
                    field_name(head_field)
                ));
            }
            if head_field.r#type != base_field.r#type
                || head_field.type_name != base_field.type_name
            {
                return Err(format!(
                    "message {name}: field {number} ({}) changed type",
                    field_name(base_field)
                ));
            }
            if head_field.label != base_field.label {
                return Err(format!(
                    "message {name}: field {number} ({}) changed label",
                    field_name(base_field)
                ));
            }
            if head_field.oneof_index != base_field.oneof_index {
                return Err(format!(
                    "message {name}: field {number} ({}) moved into or out of a oneof",
                    field_name(base_field)
                ));
            }
        }

        for base_field in &base_message.field {
            if let Some(head_field) = head_by_name.get(field_name(base_field))
                && field_number(head_field) != field_number(base_field)
            {
                return Err(format!(
                    "message {name}: field {} was renumbered from {} to {}",
                    field_name(base_field),
                    field_number(base_field),
                    field_number(head_field)
                ));
            }
        }

        let base_numbers: Vec<i32> = base_message.field.iter().map(field_number).collect();
        for head_field in &head_message.field {
            let number = field_number(head_field);
            if base_numbers.contains(&number) {
                continue;
            }
            if base_message.reserved_range.iter().any(|range| {
                let start = range.start.unwrap_or(0);
                let end = range.end.unwrap_or(0);
                number >= start && number < end
            }) {
                return Err(format!(
                    "message {name}: new field {number} ({}) reuses a reserved number",
                    field_name(head_field)
                ));
            }
        }
    }

    for (name, base_enum) in &base_enums {
        let Some(head_enum) = head_enums.get(name) else {
            return Err(format!("enum {name} was removed"));
        };
        for base_value in &base_enum.value {
            let base_name = base_value.name.as_deref().unwrap_or("");
            let Some(head_value) = head_enum
                .value
                .iter()
                .find(|value| value.name.as_deref() == Some(base_name))
            else {
                return Err(format!("enum {name}: value {base_name} was removed"));
            };
            if head_value.number != base_value.number {
                return Err(format!(
                    "enum {name}: value {base_name} was renumbered from {:?} to {:?}",
                    base_value.number, head_value.number
                ));
            }
        }
    }

    Ok(())
}

#[test]
fn the_checked_in_proto_matches_the_configured_merge_base() {
    let Ok(base) = std::env::var(BASE_ENV) else {
        println!("skipping the proto schema guard: {BASE_ENV} is not set");
        return;
    };
    let merge_base = merge_base(&base);
    let base_dir = materialize_base(&merge_base);
    let base_set = compile(&base_dir);
    let head_set = compile(&proto_dir());
    drop(fs::remove_dir_all(&base_dir));

    compare(&base_set, &head_set).unwrap_or_else(|error| {
        panic!("proto schema is incompatible with {base} ({merge_base}): {error}")
    });
}

#[cfg(test)]
mod fixtures {
    use prost_types::{
        EnumValueDescriptorProto,
        field_descriptor_proto::{Label, Type},
    };

    use super::*;

    fn descriptor_set(
        messages: Vec<DescriptorProto>,
        enums: Vec<EnumDescriptorProto>,
    ) -> FileDescriptorSet {
        FileDescriptorSet {
            file: vec![FileDescriptorProto {
                name: Some("test.proto".to_owned()),
                package: Some("test".to_owned()),
                message_type: messages,
                enum_type: enums,
                ..Default::default()
            }],
        }
    }

    fn message(name: &str, fields: Vec<FieldDescriptorProto>) -> DescriptorProto {
        DescriptorProto {
            name: Some(name.to_owned()),
            field: fields,
            ..Default::default()
        }
    }

    fn field(name: &str, number: i32, kind: Type, label: Label) -> FieldDescriptorProto {
        FieldDescriptorProto {
            name: Some(name.to_owned()),
            number: Some(number),
            r#type: Some(kind as i32),
            label: Some(label as i32),
            ..Default::default()
        }
    }

    fn optional(name: &str, number: i32, kind: Type) -> FieldDescriptorProto {
        field(name, number, kind, Label::Optional)
    }

    fn base() -> FileDescriptorSet {
        descriptor_set(
            vec![message(
                "Record",
                vec![
                    optional("first", 1, Type::String),
                    field("second", 2, Type::Int32, Label::Repeated),
                ],
            )],
            vec![EnumDescriptorProto {
                name: Some("Kind".to_owned()),
                value: vec![
                    EnumValueDescriptorProto {
                        name: Some("KIND_UNSPECIFIED".to_owned()),
                        number: Some(0),
                        ..Default::default()
                    },
                    EnumValueDescriptorProto {
                        name: Some("KIND_ONE".to_owned()),
                        number: Some(1),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
        )
    }

    #[test]
    fn additive_changes_pass() {
        let head = descriptor_set(
            vec![
                message(
                    "Record",
                    vec![
                        optional("first", 1, Type::String),
                        field("second", 2, Type::Int32, Label::Repeated),
                        optional("third", 3, Type::Bool),
                    ],
                ),
                message("Added", vec![optional("value", 1, Type::String)]),
            ],
            vec![EnumDescriptorProto {
                name: Some("Kind".to_owned()),
                value: vec![
                    EnumValueDescriptorProto {
                        name: Some("KIND_UNSPECIFIED".to_owned()),
                        number: Some(0),
                        ..Default::default()
                    },
                    EnumValueDescriptorProto {
                        name: Some("KIND_ONE".to_owned()),
                        number: Some(1),
                        ..Default::default()
                    },
                    EnumValueDescriptorProto {
                        name: Some("KIND_TWO".to_owned()),
                        number: Some(2),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
        );
        assert_eq!(compare(&base(), &head), Ok(()));
    }

    #[test]
    fn adding_the_column_detail_message_and_field_passes() {
        let base = descriptor_set(
            vec![message(
                "Column",
                vec![
                    optional("name", 1, Type::String),
                    optional("nullability", 6, Type::Int32),
                ],
            )],
            Vec::new(),
        );
        let mut detail_field = field("detail", 7, Type::Message, Label::Optional);
        detail_field.type_name = Some(".test.ColumnDetail".to_owned());
        let head = descriptor_set(
            vec![
                message(
                    "Column",
                    vec![
                        optional("name", 1, Type::String),
                        optional("nullability", 6, Type::Int32),
                        detail_field,
                    ],
                ),
                message(
                    "ColumnDetail",
                    vec![
                        optional("type_name", 1, Type::String),
                        optional("updatable", 7, Type::Int32),
                        optional("num_prec_radix", 13, Type::Int32),
                    ],
                ),
            ],
            Vec::new(),
        );
        assert_eq!(compare(&base, &head), Ok(()));
    }

    #[test]
    fn a_removed_message_fails() {
        let head = descriptor_set(Vec::new(), Vec::new());
        let error = compare(&base(), &head).expect_err("removed message");
        assert!(error.contains("message test.Record was removed"), "{error}");
    }

    #[test]
    fn a_removed_field_fails() {
        let head = descriptor_set(
            vec![message("Record", vec![optional("first", 1, Type::String)])],
            base().file[0].enum_type.clone(),
        );
        let error = compare(&base(), &head).expect_err("removed field");
        assert!(error.contains("field 2 (second) was removed"), "{error}");
    }

    #[test]
    fn a_renamed_field_fails() {
        let head = descriptor_set(
            vec![message(
                "Record",
                vec![
                    optional("renamed", 1, Type::String),
                    field("second", 2, Type::Int32, Label::Repeated),
                ],
            )],
            base().file[0].enum_type.clone(),
        );
        let error = compare(&base(), &head).expect_err("renamed field");
        assert!(
            error.contains("field 1 was renamed from first to renamed"),
            "{error}"
        );
    }

    #[test]
    fn a_renumbered_field_fails() {
        let head = descriptor_set(
            vec![message(
                "Record",
                vec![
                    optional("first", 5, Type::String),
                    field("second", 2, Type::Int32, Label::Repeated),
                ],
            )],
            base().file[0].enum_type.clone(),
        );
        let error = compare(&base(), &head).expect_err("renumbered field");
        assert!(
            error.contains("field first was renumbered from 1 to 5"),
            "{error}"
        );
    }

    #[test]
    fn a_retyped_field_fails() {
        let head = descriptor_set(
            vec![message(
                "Record",
                vec![
                    optional("first", 1, Type::Bytes),
                    field("second", 2, Type::Int32, Label::Repeated),
                ],
            )],
            base().file[0].enum_type.clone(),
        );
        let error = compare(&base(), &head).expect_err("retyped field");
        assert!(error.contains("field 1 (first) changed type"), "{error}");
    }

    #[test]
    fn a_label_change_fails() {
        let head = descriptor_set(
            vec![message(
                "Record",
                vec![
                    optional("first", 1, Type::String),
                    optional("second", 2, Type::Int32),
                ],
            )],
            base().file[0].enum_type.clone(),
        );
        let error = compare(&base(), &head).expect_err("label change");
        assert!(error.contains("field 2 (second) changed label"), "{error}");
    }

    #[test]
    fn a_oneof_move_fails() {
        let mut moved = optional("first", 1, Type::String);
        moved.oneof_index = Some(0);
        let head = descriptor_set(
            vec![message(
                "Record",
                vec![moved, field("second", 2, Type::Int32, Label::Repeated)],
            )],
            base().file[0].enum_type.clone(),
        );
        let error = compare(&base(), &head).expect_err("oneof move");
        assert!(error.contains("moved into or out of a oneof"), "{error}");
    }

    #[test]
    fn a_reused_reserved_number_fails() {
        let mut reserved = base();
        reserved.file[0].message_type[0].reserved_range =
            vec![prost_types::descriptor_proto::ReservedRange {
                start: Some(10),
                end: Some(12),
            }];
        let head = descriptor_set(
            vec![message(
                "Record",
                vec![
                    optional("first", 1, Type::String),
                    field("second", 2, Type::Int32, Label::Repeated),
                    optional("reused", 10, Type::String),
                ],
            )],
            reserved.file[0].enum_type.clone(),
        );
        let error = compare(&reserved, &head).expect_err("reserved reuse");
        assert!(error.contains("reuses a reserved number"), "{error}");
    }

    #[test]
    fn a_removed_enum_value_fails() {
        let head = descriptor_set(
            vec![message(
                "Record",
                vec![
                    optional("first", 1, Type::String),
                    field("second", 2, Type::Int32, Label::Repeated),
                ],
            )],
            vec![EnumDescriptorProto {
                name: Some("Kind".to_owned()),
                value: vec![EnumValueDescriptorProto {
                    name: Some("KIND_UNSPECIFIED".to_owned()),
                    number: Some(0),
                    ..Default::default()
                }],
                ..Default::default()
            }],
        );
        let error = compare(&base(), &head).expect_err("removed enum value");
        assert!(error.contains("value KIND_ONE was removed"), "{error}");
    }

    #[test]
    fn a_renumbered_enum_value_fails() {
        let head = descriptor_set(
            vec![message(
                "Record",
                vec![
                    optional("first", 1, Type::String),
                    field("second", 2, Type::Int32, Label::Repeated),
                ],
            )],
            vec![EnumDescriptorProto {
                name: Some("Kind".to_owned()),
                value: vec![
                    EnumValueDescriptorProto {
                        name: Some("KIND_UNSPECIFIED".to_owned()),
                        number: Some(0),
                        ..Default::default()
                    },
                    EnumValueDescriptorProto {
                        name: Some("KIND_ONE".to_owned()),
                        number: Some(7),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
        );
        let error = compare(&base(), &head).expect_err("renumbered enum value");
        assert!(error.contains("value KIND_ONE was renumbered"), "{error}");
    }
}
