use super::*;
use crate::setup_engine::engine::{DialogPlan, Mode};
use crate::setup_engine::enumerate::{EnumerateOutcome, EnumerateScope};
use crate::setup_engine::provider;

const SCHEMA: &str = r#"{
  "version": 1,
  "groups": [
    {
      "name": "Connection",
      "properties": [
        {"key": "Server", "label": "Server", "type": "string", "required": true},
        {"key": "Port", "label": "Port", "type": "int", "default": 1433, "min": 1, "max": 65535},
        {"key": "Encrypt", "label": "Encrypt", "type": "bool", "default": true},
        {"key": "Authentication", "label": "Authentication", "type": "enum", "choices": ["sql", "windows"], "default": "sql"},
        {"key": "ApiKey", "label": "API key", "type": "string", "secret": true},
        {"key": "PWD", "label": "Password", "type": "password"}
      ]
    },
    {
      "name": "Advanced",
      "properties": [
        {"key": "Timeout", "label": "Timeout", "type": "int", "default": 30},
        {"key": "Note", "label": "Note", "type": "string", "help": "Any note"}
      ]
    }
  ]
}"#;

pub(super) fn schema() -> schema::Schema {
    schema::Schema::parse(SCHEMA).expect("schema")
}

pub(super) fn plan(mode: Mode, dsn: Option<&str>) -> DialogPlan {
    let schema = schema();
    let values = BTreeMap::new();
    let mut policy = mode.policy();
    if matches!(mode, Mode::Add | Mode::ConnectPrompt) && dsn.is_some_and(|name| !name.is_empty()) {
        policy.name_field = NameField::ReadOnly;
    }
    DialogPlan {
        mode,
        policy,
        driver: "Sample Driver".to_owned(),
        dsn: dsn.map(str::to_owned),
        scope: provider::SetupScope::User,
        schema,
        values,
        secret_keys: vec!["ApiKey".to_owned(), "PWD".to_owned()],
        required_only: false,
        editable_keys: Vec::new(),
    }
}

pub(super) fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

fn model_with(mode: Mode, dsn: Option<&str>, pairs: &[(&str, &str)]) -> DialogModel {
    let mut plan = plan(mode, dsn);
    plan.values = values(pairs);
    DialogModel::new(&plan)
}

const NEGATIVE_RANGE_SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Offset", "label": "Offset", "type": "int", "min": -100, "max": 100}
    ]
  }]
}"#;

const NEGATIVE_MIN_SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Offset", "label": "Offset", "type": "int", "min": -10, "max": 10}
    ]
  }]
}"#;

fn model_for_schema(schema_json: &str, pairs: &[(&str, &str)]) -> DialogModel {
    let mut plan = plan(Mode::Add, Some("Sales"));
    plan.schema = schema::Schema::parse(schema_json).expect("schema");
    plan.values = values(pairs);
    DialogModel::new(&plan)
}

#[test]
fn tabs_follow_schema_group_and_property_order() {
    let model = model_with(Mode::Add, Some("Sales"), &[]);
    let tabs = model.tabs();

    assert_eq!(
        tabs.iter().map(|tab| tab.name.as_str()).collect::<Vec<_>>(),
        vec!["Connection", "Advanced"]
    );
    assert_eq!(
        tabs[0]
            .fields
            .iter()
            .map(|field| field.key.as_str())
            .collect::<Vec<_>>(),
        vec![
            "Server",
            "Port",
            "Encrypt",
            "Authentication",
            "ApiKey",
            "PWD"
        ]
    );
    assert_eq!(
        tabs[1]
            .fields
            .iter()
            .map(|field| field.key.as_str())
            .collect::<Vec<_>>(),
        vec!["Timeout", "Note"]
    );
}

#[test]
fn fields_mirror_types_secrets_and_choices() {
    let model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    let fields = &model.tabs()[0].fields;

    assert_eq!(fields[0].kind, schema::PropertyType::String);
    assert_eq!(fields[0].text, "db");
    assert_eq!(fields[1].kind, schema::PropertyType::Int);
    assert_eq!(fields[1].text, "");
    assert!(!fields[2].checked);
    assert!(fields[3].choices == vec!["sql", "windows"]);
    assert!(fields[4].secret);
    assert!(fields[5].secret);
    assert!(!fields[0].secret);

    let typed: schema::Schema = schema::Schema::parse(
        r#"{
          "version": 1,
          "groups": [{
            "name": "G",
            "properties": [
              {"key": "Trace", "label": "Trace", "type": "path"},
              {"key": "PWD", "label": "PWD", "type": "string"},
              {"key": "Token", "label": "Token", "type": "string", "secret": true}
            ]
          }]
        }"#,
    )
    .expect("typed schema");
    let mut typed_plan = plan(Mode::Add, Some("Sales"));
    typed_plan.schema = typed;
    typed_plan.values = BTreeMap::new();
    let typed_model = DialogModel::new(&typed_plan);
    let typed_fields = &typed_model.tabs()[0].fields;
    assert_eq!(typed_fields[0].kind, schema::PropertyType::Path);
    assert!(typed_fields[1].secret, "PWD is secret as a plain string");
    assert!(typed_fields[2].secret);
}

#[test]
fn required_labels_help_and_pwd_secrecy() {
    let mut plan = plan(Mode::Add, Some("Sales"));
    plan.values = values(&[("Server", "db")]);
    let model = DialogModel::new(&plan);
    let tabs = model.tabs();

    assert_eq!(tabs[0].fields[0].label, "Server:");
    assert_eq!(tabs[0].fields[1].label, "Port:");
    assert_eq!(tabs[1].fields[1].help.as_deref(), Some("Any note"));
    assert!(tabs[0].fields[5].secret);
}

#[test]
fn prefill_marks_a_true_bool_checked() {
    let model = model_with(
        Mode::Add,
        Some("Sales"),
        &[("Server", "db"), ("Encrypt", "True")],
    );
    assert!(model.tabs()[0].fields[2].checked);
}

#[test]
fn name_field_and_terminal_label_follow_the_mode() {
    for (mode, editable, label) in [
        (Mode::Add, false, "Save"),
        (Mode::Configure, false, "Save"),
        (Mode::Remove, false, "Remove"),
        (Mode::ConnectPrompt, false, "Connect"),
    ] {
        let model = model_with(mode, Some("Sales"), &[]);
        assert_eq!(model.name_editable(), editable, "{mode:?}");
        assert_eq!(model.terminal_label(), label, "{mode:?}");
        assert_eq!(model.dsn(), "Sales", "{mode:?}");
    }

    for dsn in [None, Some("")] {
        let add = model_with(Mode::Add, dsn, &[]);
        assert!(
            add.name_editable(),
            "an add without a supplied name is editable"
        );
    }

    let prompt = model_with(Mode::ConnectPrompt, None, &[]);
    assert_eq!(prompt.dsn(), "");
}

#[test]
fn a_supplied_add_name_is_read_only_and_stays_pinned() {
    let mut model = model_with(Mode::Add, Some("Supplied"), &[("Server", "db")]);
    assert!(!model.name_editable());
    model.set_dsn("Renamed");
    assert_eq!(model.dsn(), "Supplied");
    let Some(DialogOutcome::Submit { dsn, .. }) = model.try_submit() else {
        panic!("expected Submit");
    };
    assert_eq!(dsn.as_deref(), Some("Supplied"));

    let mut editable = model_with(Mode::Add, None, &[("Server", "db")]);
    assert!(editable.name_editable());
    editable.set_dsn("Dialog Named");
    assert_eq!(editable.dsn(), "Dialog Named");
}

#[test]
fn connect_prompt_shows_a_supplied_name_read_only() {
    let mut supplied = model_with(Mode::ConnectPrompt, Some("Sales"), &[("Server", "db")]);
    assert!(supplied.name_present());
    assert!(!supplied.name_editable());
    supplied.set_dsn("Renamed");
    assert_eq!(supplied.dsn(), "Sales");
    let Some(DialogOutcome::Submit { dsn, .. }) = supplied.try_submit() else {
        panic!("expected Submit");
    };
    assert_eq!(dsn.as_deref(), Some("Sales"));

    let mut absent = model_with(Mode::ConnectPrompt, None, &[("Server", "db")]);
    assert!(!absent.name_present());
    assert!(!absent.name_editable());
    let Some(DialogOutcome::Submit { dsn, .. }) = absent.try_submit() else {
        panic!("expected Submit");
    };
    assert_eq!(dsn, None);
}

#[test]
fn editing_updates_declared_values_case_insensitively() {
    let mut model = model_with(Mode::Add, None, &[("Server", "db")]);

    model.set_text("server", "other");
    model.set_checked("ENCRYPT", true);
    model.set_choice("authentication", "windows");
    model.set_dsn("Renamed");
    model.set_text("Bogus", "ignored");
    model.set_checked("Bogus", true);
    model.set_choice("Bogus", "ignored");

    let fields = &model.tabs()[0].fields;
    assert_eq!(fields[0].text, "other");
    assert!(fields[2].checked);
    assert_eq!(fields[3].text, "windows");
    assert_eq!(model.dsn(), "Renamed");
    assert!(
        model.tabs()[0]
            .fields
            .iter()
            .all(|field| field.key != "Bogus")
    );

    model.set_checked("Encrypt", false);
    assert!(
        !model.tabs()[0].fields[2].checked,
        "set_checked writes false"
    );
}

#[test]
fn submit_returns_the_edited_values_and_dsn() {
    let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);

    let outcome = model.try_submit().expect("complete");
    assert_eq!(
        outcome,
        DialogOutcome::Submit {
            dsn: Some("Sales".to_owned()),
            values: values(&[("Server", "db")]),
        }
    );
    assert!(model.problems().is_empty());

    let mut cleared = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    cleared.set_text("Port", "");
    let outcome = cleared.try_submit().expect("complete");
    let DialogOutcome::Submit {
        values: submitted, ..
    } = outcome
    else {
        panic!("expected Submit");
    };
    assert_eq!(submitted.get("Port").map(String::as_str), Some(""));
    assert_eq!(submitted.get("Timeout"), None, "untouched stays absent");

    let mut prompt = model_with(Mode::ConnectPrompt, None, &[("Server", "db")]);
    assert_eq!(
        prompt.try_submit().expect("complete"),
        DialogOutcome::Submit {
            dsn: None,
            values: values(&[("Server", "db")]),
        }
    );
}

#[test]
fn submit_reports_a_missing_required_field_without_mutation() {
    let mut model = model_with(Mode::Add, Some("Sales"), &[]);

    assert!(model.try_submit().is_none());
    assert_eq!(model.problems().len(), 1);
    assert_eq!(model.problems()[0].key, "Server");
    assert_eq!(model.problems()[0].kind, ProblemKind::MissingRequired);
    assert!(model.tabs()[0].fields[0].text.is_empty());
}

#[test]
fn submit_reports_invalid_values_in_validation_order() {
    let model = model_with(
        Mode::Add,
        Some("Sales"),
        &[
            ("Server", "db"),
            ("Port", "abc"),
            ("Encrypt", "maybe"),
            ("Authentication", "other"),
        ],
    );
    let mut model = model;
    assert!(model.try_submit().is_none());
    let kinds: Vec<_> = model
        .problems()
        .iter()
        .map(|problem| (problem.key.as_str(), problem.kind))
        .collect();
    assert_eq!(
        kinds,
        vec![
            ("Port", ProblemKind::InvalidType),
            ("Encrypt", ProblemKind::InvalidType),
            ("Authentication", ProblemKind::NotAChoice),
        ]
    );

    let mut out_of_bounds = model_with(
        Mode::Add,
        Some("Sales"),
        &[("Server", "db"), ("Port", "70000")],
    );
    assert!(out_of_bounds.try_submit().is_none());
    assert_eq!(out_of_bounds.problems()[0].kind, ProblemKind::OutOfBounds);
}

#[test]
fn validate_accepts_in_range_negative_int() {
    let schema = schema::Schema::parse(NEGATIVE_RANGE_SCHEMA).expect("schema");
    assert!(
        engine::validate_values(&schema, &values(&[("Offset", "-5")])).is_empty(),
        "an in-range negative is valid"
    );

    let mut model = model_for_schema(NEGATIVE_RANGE_SCHEMA, &[("Offset", "-5")]);
    let Some(DialogOutcome::Submit {
        values: submitted, ..
    }) = model.try_submit()
    else {
        panic!("an in-range negative submits");
    };
    assert_eq!(submitted.get("Offset").map(String::as_str), Some("-5"));
    assert!(model.problems().is_empty());
}

#[test]
fn validate_rejects_pasted_non_digit_int_as_invalid_type() {
    let schema = schema::Schema::parse(NEGATIVE_RANGE_SCHEMA).expect("schema");
    let problems = engine::validate_values(&schema, &values(&[("Offset", "12x")]));
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].kind, ProblemKind::InvalidType);

    let mut model = model_for_schema(NEGATIVE_RANGE_SCHEMA, &[("Offset", "12x")]);
    // `try_submit` returning `None` is the dialog's only gate to the write
    // path, so the pasted value never reaches `persistable_values` or
    // `write_dsn`.
    assert!(model.try_submit().is_none());
    assert_eq!(model.problems()[0].kind, ProblemKind::InvalidType);
}

#[test]
fn validate_rejects_negative_below_min_as_out_of_bounds() {
    let schema = schema::Schema::parse(NEGATIVE_MIN_SCHEMA).expect("schema");
    let problems = engine::validate_values(&schema, &values(&[("Offset", "-11")]));
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].kind, ProblemKind::OutOfBounds);

    let mut model = model_for_schema(NEGATIVE_MIN_SCHEMA, &[("Offset", "-11")]);
    // No outcome means the engine's persistence branch is never reached.
    assert!(model.try_submit().is_none());
    assert_eq!(model.problems()[0].kind, ProblemKind::OutOfBounds);
}

#[test]
fn add_validates_an_editable_name_field() {
    let mut blank = model_with(Mode::Add, None, &[("Server", "db")]);
    assert!(blank.try_submit().is_none());
    assert_eq!(blank.problems()[0].key, "DSN");
    assert_eq!(blank.problems()[0].kind, ProblemKind::MissingRequired);

    let mut invalid = model_with(Mode::Add, None, &[("Server", "db")]);
    invalid.set_dsn("Sales;Prod");
    assert!(invalid.try_submit().is_none());
    assert_eq!(invalid.problems()[0].key, "DSN");
    assert_eq!(invalid.problems()[0].kind, ProblemKind::InvalidType);
}

#[test]
fn cancel_is_always_available() {
    let model = model_with(Mode::Add, Some("Sales"), &[]);
    assert_eq!(model.cancel(), DialogOutcome::Cancel);
}

#[test]
fn scroll_clamps_to_the_content_and_resets_on_tab_change() {
    let mut model = model_with(Mode::Add, Some("Sales"), &[]);

    model.set_scroll_offset(10, 0, 100);
    assert_eq!(model.scroll_offset(), 0, "zero content");

    model.set_scroll_offset(10, 50, 100);
    assert_eq!(model.scroll_offset(), 0, "content shorter than the page");

    model.set_scroll_offset(10, 300, 100);
    assert_eq!(model.scroll_offset(), 10);
    model.set_scroll_offset(500, 300, 100);
    assert_eq!(model.scroll_offset(), 200, "clamped to content - page");

    model.scroll_by(-50, 300, 100);
    assert_eq!(model.scroll_offset(), 150, "negative delta");
    model.scroll_by(500, 300, 100);
    assert_eq!(model.scroll_offset(), 200, "overshoot");

    model.set_scroll_offset(10, 300, -5);
    assert_eq!(model.scroll_offset(), 10, "negative page acts as zero");

    model.scroll_by(10, 300, 100);
    model.select_tab(1);
    assert_eq!(model.active_tab(), 1);
    assert_eq!(model.scroll_offset(), 0, "a tab change resets the scroll");
}

#[test]
fn layout_uses_padding_row_and_content_heights() {
    let mut model = model_with(Mode::Add, Some("Sales"), &[]);
    let (rows, content) = model.layout();

    assert_eq!(rows[0], ("Server".to_owned(), PADDING, ROW_HEIGHT));
    assert_eq!(
        rows[1],
        ("Port".to_owned(), PADDING + ROW_HEIGHT, ROW_HEIGHT)
    );
    assert_eq!(
        rows[2],
        ("Encrypt".to_owned(), PADDING + 2 * ROW_HEIGHT, ROW_HEIGHT)
    );
    assert_eq!(
        rows[3],
        (
            "Authentication".to_owned(),
            PADDING + 3 * ROW_HEIGHT,
            ROW_HEIGHT
        )
    );
    assert_eq!(
        rows[4],
        ("ApiKey".to_owned(), PADDING + 4 * ROW_HEIGHT, ROW_HEIGHT)
    );
    assert_eq!(
        rows[5],
        ("PWD".to_owned(), PADDING + 5 * ROW_HEIGHT, ROW_HEIGHT)
    );
    assert_eq!(content, PADDING + 6 * ROW_HEIGHT + PADDING);

    model.select_tab(1);
    let (rows, content) = model.layout();
    assert_eq!(rows[0], ("Timeout".to_owned(), PADDING, ROW_HEIGHT));
    assert_eq!(
        rows[1],
        ("Note".to_owned(), PADDING + ROW_HEIGHT, ROW_HEIGHT)
    );
    assert_eq!(content, PADDING + ROW_HEIGHT + ROW_HEIGHT + PADDING);
}

#[test]
fn an_enum_value_outside_choices_still_fails_validation() {
    let mut model = model_with(
        Mode::Add,
        Some("Sales"),
        &[("Server", "db"), ("Authentication", "other")],
    );
    assert!(model.try_submit().is_none());
    assert_eq!(model.problems()[0].key, "Authentication");
    assert_eq!(model.problems()[0].kind, ProblemKind::NotAChoice);
}

#[test]
fn a_new_model_is_idle_and_never_calls_a_tester() {
    let model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    let tester = ScriptedConnectionTester::new([TestOutcome::Success]);

    assert_eq!(model.test_status(), &TestStatus::Idle);
    assert!(tester.observed().is_empty());
}

#[test]
fn the_test_button_is_visible_for_every_dialog_mode_but_remove() {
    for (mode, visible) in [
        (Mode::Add, true),
        (Mode::Configure, true),
        (Mode::ConnectPrompt, true),
        (Mode::Remove, false),
    ] {
        let model = model_with(mode, Some("Sales"), &[]);
        assert_eq!(model.test_visible(), visible, "{mode:?}");
    }
}

#[test]
fn a_valid_click_calls_the_tester_once_and_succeeds() {
    let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    let mut tester = ScriptedConnectionTester::new([TestOutcome::Success]);

    assert_eq!(model.test_connection(&mut tester), &TestStatus::Success);
    assert_eq!(tester.observed().len(), 1);
    assert_eq!(model.test_status(), &TestStatus::Success);
    assert!(model.problems().is_empty());
}

#[test]
fn invalid_values_store_the_submit_problems_and_never_call_the_tester() {
    let invalid = &[
        ("Port", "abc"),
        ("Encrypt", "maybe"),
        ("Authentication", "other"),
    ];
    let mut tested = model_with(Mode::Add, Some("Sales"), invalid);
    let mut submitted = model_with(Mode::Add, Some("Sales"), invalid);
    let mut tester = ScriptedConnectionTester::new([TestOutcome::Success]);

    assert_eq!(tested.test_connection(&mut tester), &TestStatus::Invalid);
    assert!(tester.observed().is_empty());

    assert!(submitted.try_submit().is_none());
    assert_eq!(tested.problems(), submitted.problems());
}

#[test]
fn add_validates_the_dsn_name_before_testing() {
    for name in ["  ", "Sales;Prod"] {
        let mut model = model_with(Mode::Add, None, &[("Server", "db")]);
        model.set_dsn(name);
        let mut tester = ScriptedConnectionTester::new([TestOutcome::Success]);

        assert_eq!(
            model.test_connection(&mut tester),
            &TestStatus::Invalid,
            "{name:?}"
        );
        assert_eq!(model.problems()[0].key, "DSN");
        assert!(tester.observed().is_empty(), "{name:?}");
    }
}

#[test]
fn the_current_values_and_secrets_reach_the_tester_unchanged() {
    let mut model = model_with(Mode::Add, None, &[("Server", "db")]);
    model.set_text("Port", "1433");
    model.set_checked("Encrypt", true);
    model.set_choice("Authentication", "windows");
    model.set_text("ApiKey", "key-1");
    model.set_text("PWD", "hunter2");
    model.set_dsn("Renamed");
    let mut tester = ScriptedConnectionTester::new([TestOutcome::Success]);

    assert_eq!(model.test_connection(&mut tester), &TestStatus::Success);
    let request = &tester.observed()[0];
    assert_eq!(request.mode, Mode::Add);
    assert_eq!(request.driver, "Sample Driver");
    assert_eq!(request.dsn.as_deref(), Some("Renamed"));
    assert_eq!(request.values.get("Port").map(String::as_str), Some("1433"));
    assert_eq!(
        request.values.get("Encrypt").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        request.values.get("Authentication").map(String::as_str),
        Some("windows")
    );
    assert_eq!(
        request.values.get("ApiKey").map(String::as_str),
        Some("key-1")
    );
    assert_eq!(
        request.values.get("PWD").map(String::as_str),
        Some("hunter2")
    );
    assert_eq!(request.secret_keys, vec!["ApiKey", "PWD"]);
}

#[test]
fn a_failed_outcome_stays_inline_and_never_echoes_a_secret() {
    let mut model = model_with(
        Mode::Add,
        Some("Sales"),
        &[("Server", "db"), ("PWD", "hunter2")],
    );
    let mut tester = ScriptedConnectionTester::new([TestOutcome::Failed {
        sql_state: Some("08001".to_owned()),
        message: "mock connection failure".to_owned(),
    }]);

    let status = model.test_connection(&mut tester).clone();
    assert_eq!(
        status,
        TestStatus::Failed {
            sql_state: Some("08001".to_owned()),
            message: "mock connection failure".to_owned(),
        }
    );
    assert_eq!(model.test_status(), &status);
    assert!(model.problems().is_empty());

    let text = model.test_status_text();
    assert!(text.contains("08001"), "{text}");
    assert!(text.contains("mock connection failure"), "{text}");
    assert!(!text.contains("hunter2"), "{text}");
}

#[test]
fn every_click_runs_again_and_replaces_the_status() {
    let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    let mut tester = ScriptedConnectionTester::new([
        TestOutcome::Success,
        TestOutcome::Failed {
            sql_state: None,
            message: "second try".to_owned(),
        },
    ]);

    assert_eq!(model.test_connection(&mut tester), &TestStatus::Success);
    assert_eq!(
        model.test_connection(&mut tester),
        &TestStatus::Failed {
            sql_state: None,
            message: "second try".to_owned(),
        }
    );
    assert_eq!(tester.observed().len(), 2);
}

#[test]
fn a_spawn_failure_is_an_inline_failure_not_a_panic() {
    let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    let mut tester = ScriptedConnectionTester::new([TestOutcome::Failed {
        sql_state: None,
        message: "Cannot spawn the sidecar: the system cannot find the file".to_owned(),
    }]);

    let status = model.test_connection(&mut tester).clone();
    assert_eq!(
        status,
        TestStatus::Failed {
            sql_state: None,
            message: "Cannot spawn the sidecar: the system cannot find the file".to_owned(),
        }
    );
    assert!(
        model
            .test_status_text()
            .contains("Cannot spawn the sidecar")
    );
}

#[test]
fn success_text_is_non_empty_and_never_echoes_a_secret() {
    let mut model = model_with(
        Mode::Add,
        Some("Sales"),
        &[("Server", "db"), ("PWD", "hunter2")],
    );
    let mut tester = ScriptedConnectionTester::new([TestOutcome::Success]);

    model.test_connection(&mut tester);
    let text = model.test_status_text();
    assert!(!text.is_empty());
    assert!(!text.contains("hunter2"), "{text}");
}

#[test]
fn the_win32_dialog_uses_the_tester_injected_at_construction() {
    use std::cell::RefCell;
    use std::rc::Rc;

    struct SharedTester(Rc<RefCell<ScriptedConnectionTester>>);

    impl ConnectionTester for SharedTester {
        fn test(&mut self, request: &TestRequest) -> TestOutcome {
            self.0.borrow_mut().test(request)
        }
    }

    let scripted = Rc::new(RefCell::new(ScriptedConnectionTester::new([
        TestOutcome::Success,
    ])));
    let mut dialog = Win32Dialog::new(
        0,
        Box::new(SharedTester(scripted.clone())),
        Box::new(ScriptedEnumerator::new([EnumerateOutcome::Unsupported])),
    );
    let mut model = model_with(
        Mode::Add,
        Some("Sales"),
        &[("Server", "db"), ("PWD", "hunter2")],
    );

    assert_eq!(dialog.test_model(&mut model), TestStatus::Success);
    let observed = scripted.borrow();
    assert_eq!(observed.observed().len(), 1);
    assert_eq!(
        observed.observed()[0].values.get("Server"),
        Some(&"db".to_owned())
    );
    assert_eq!(
        observed.observed()[0].values.get("PWD"),
        Some(&"hunter2".to_owned())
    );
}

fn field_of(kind: schema::PropertyType, secret: bool) -> DialogField {
    DialogField {
        key: "K".to_owned(),
        label: "L".to_owned(),
        kind,
        required: false,
        disabled: false,
        secret,
        choices: Vec::new(),
        help: None,
        text: String::new(),
        checked: false,
    }
}

#[test]
fn control_kinds_follow_the_mapping_table() {
    use schema::PropertyType;

    assert_eq!(
        control_kind(&field_of(PropertyType::String, false)),
        ControlKind::Text
    );
    assert_eq!(
        control_kind(&field_of(PropertyType::Path, false)),
        ControlKind::Text
    );
    assert_eq!(
        control_kind(&field_of(PropertyType::Int, false)),
        ControlKind::Number
    );
    assert_eq!(
        control_kind(&field_of(PropertyType::Bool, false)),
        ControlKind::Checkbox
    );
    assert_eq!(
        control_kind(&field_of(PropertyType::Password, false)),
        ControlKind::Password,
        "a password type is always masked"
    );
    assert_eq!(
        control_kind(&field_of(PropertyType::Enum, false)),
        ControlKind::Dropdown
    );
}

#[test]
fn secret_enum_never_reaches_control_kind() {
    let typed = schema::Schema::parse(
        r#"{
          "version": 1,
          "groups": [{
            "name": "G",
            "properties": [
              {"key": "Auth", "label": "Auth", "type": "enum",
               "choices": ["sql", "windows"]}
            ]
          }]
        }"#,
    )
    .expect("a non-secret enum is schema-valid");
    let mut typed_plan = plan(Mode::Add, Some("Sales"));
    typed_plan.schema = typed;
    let model = DialogModel::new(&typed_plan);
    let tabs = model.tabs();
    assert_eq!(control_kind(&tabs[0].fields[0]), ControlKind::Dropdown);
}

#[test]
fn int_edit_style_allows_a_leading_minus() {
    use schema::PropertyType;

    // `ES_NUMBER` from winuser.h; the selector must not emit it because it
    // blocks a typed leading minus.
    const ES_NUMBER: u32 = 0x2000;

    assert_eq!(
        control_kind(&field_of(PropertyType::Int, false)),
        ControlKind::Number
    );
    let number = control_style(control_kind(&field_of(PropertyType::Int, false)));
    assert_eq!(number, WS_BORDER | ES_AUTOHSCROLL);
    assert_eq!(number & ES_NUMBER, 0, "a typed leading minus is allowed");

    let text = control_style(ControlKind::Text);
    assert_eq!(text, WS_BORDER | ES_AUTOHSCROLL);
    assert_eq!(text & ES_NUMBER, 0);
    assert_eq!(text & ES_PASSWORD, 0);

    let password = control_style(ControlKind::Password);
    assert_ne!(password & ES_PASSWORD, 0, "a secret stays masked");
    assert_eq!(password & ES_NUMBER, 0);
}

#[test]
fn secret_masks_text_but_never_overrides_bool_enum_or_int() {
    use schema::PropertyType;

    assert_eq!(
        control_kind(&field_of(PropertyType::String, true)),
        ControlKind::Password
    );
    assert_eq!(
        control_kind(&field_of(PropertyType::Path, true)),
        ControlKind::Password
    );
    assert_eq!(
        control_kind(&field_of(PropertyType::Bool, true)),
        ControlKind::Checkbox
    );
    assert_eq!(
        control_kind(&field_of(PropertyType::Int, true)),
        ControlKind::Number
    );
    assert_eq!(
        control_kind(&field_of(PropertyType::Enum, true)),
        ControlKind::Dropdown,
        "the enum branch precedes secret"
    );
}

#[test]
fn pwd_is_masked_only_when_declared() {
    let typed: schema::Schema = schema::Schema::parse(
        r#"{
          "version": 1,
          "groups": [{
            "name": "G",
            "properties": [
              {"key": "PWD", "label": "PWD", "type": "string"},
              {"key": "Token", "label": "Token", "type": "string", "secret": true}
            ]
          }]
        }"#,
    )
    .expect("typed schema");
    let mut typed_plan = plan(Mode::Add, Some("Sales"));
    typed_plan.schema = typed;
    let typed_model = DialogModel::new(&typed_plan);
    let fields = &typed_model.tabs()[0].fields;
    assert!(fields[0].secret);
    assert_eq!(control_kind(&fields[0]), ControlKind::Password);
    assert_eq!(control_kind(&fields[1]), ControlKind::Password);

    let undeclared: schema::Schema = schema::Schema::parse(
        r#"{"version":1,"groups":[{"name":"G","properties":[
          {"key":"Server","label":"Server","type":"string"}]}]}"#,
    )
    .expect("schema");
    let mut undeclared_plan = plan(Mode::Add, Some("Sales"));
    undeclared_plan.schema = undeclared;
    let undeclared_model = DialogModel::new(&undeclared_plan);
    assert!(
        undeclared_model
            .tabs()
            .iter()
            .flat_map(|tab| &tab.fields)
            .all(|field| !field.key.eq_ignore_ascii_case("PWD")),
        "an undeclared PWD produces no control"
    );
}

#[test]
fn every_declared_property_maps_to_a_control_kind() {
    let model = model_with(Mode::Add, Some("Sales"), &[]);
    let kinds: Vec<ControlKind> = model
        .tabs()
        .iter()
        .flat_map(|tab| &tab.fields)
        .map(control_kind)
        .collect();
    assert_eq!(
        kinds,
        vec![
            ControlKind::Text,
            ControlKind::Number,
            ControlKind::Checkbox,
            ControlKind::Dropdown,
            ControlKind::Password,
            ControlKind::Password,
            ControlKind::Number,
            ControlKind::Text,
        ]
    );
}

#[test]
fn prefill_shows_text_checked_and_choice_values() {
    let model = model_with(
        Mode::Add,
        Some("Sales"),
        &[
            ("Server", "db"),
            ("Port", "1234"),
            ("Encrypt", "false"),
            ("Authentication", "windows"),
        ],
    );
    let fields = &model.tabs()[0].fields;
    assert_eq!(fields[0].text, "db");
    assert_eq!(fields[1].text, "1234");
    assert!(!fields[2].checked);
    assert_eq!(fields[3].text, "windows");
    assert_eq!(
        fields[3].choices,
        vec!["sql".to_owned(), "windows".to_owned()]
    );

    let unparseable = model_with(Mode::Add, Some("Sales"), &[("Encrypt", "maybe")]);
    assert!(
        !unparseable.tabs()[0].fields[2].checked,
        "an unparseable bool is unchecked"
    );
}

#[test]
fn an_empty_property_schema_renders_no_fields() {
    let empty = schema::Schema::parse(r#"{"version":1,"groups":[]}"#).expect("schema");
    let mut empty_plan = plan(Mode::Add, Some("Sales"));
    empty_plan.schema = empty;
    assert!(DialogModel::new(&empty_plan).tabs().is_empty());

    let group = schema::Schema::parse(r#"{"version":1,"groups":[{"name":"G","properties":[]}]}"#)
        .expect("schema");
    let mut group_plan = plan(Mode::Add, Some("Sales"));
    group_plan.schema = group;
    let tabs = DialogModel::new(&group_plan).tabs();
    assert_eq!(tabs.len(), 1);
    assert!(tabs[0].fields.is_empty());
}

#[test]
fn shipped_schema_declares_every_representative_type() {
    const SHIPPED: &str = include_str!("../../../../config/setup-schema.json");
    let shipped = schema::Schema::parse(SHIPPED).expect("the shipped setup schema parses");
    let properties: Vec<&schema::Property> = shipped
        .groups
        .iter()
        .flat_map(|group| &group.properties)
        .collect();

    assert!(
        properties.iter().any(|property| matches!(
            property.kind,
            schema::PropertyType::String | schema::PropertyType::Path
        )),
        "a text property"
    );
    assert!(
        properties.iter().any(|property| property.is_secret()),
        "a masked secret property"
    );
    assert!(
        properties
            .iter()
            .any(|property| property.kind == schema::PropertyType::Int),
        "an int property"
    );
    assert!(
        properties.iter().all(|property| !property.required),
        "every shipped property is optional"
    );
    assert!(
        properties
            .iter()
            .all(|property| !property.key.eq_ignore_ascii_case("Description")),
        "the shipped schema declares no Description property"
    );
    assert!(
        properties
            .iter()
            .all(|property| !property.key.eq_ignore_ascii_case("Encrypt")),
        "the shipped schema declares no Encrypt property"
    );
    assert!(
        properties
            .iter()
            .any(|property| property.key == "UID" && property.label == "User"),
        "the shipped schema keys the basic credential as UID"
    );

    let mut shipped_plan = plan(Mode::Add, Some("Sales"));
    shipped_plan.schema = shipped;
    let mut shipped_model = DialogModel::new(&shipped_plan);
    shipped_model.set_choice("AuthType", "User/Password");
    let kinds: Vec<ControlKind> = shipped_model
        .tabs()
        .iter()
        .flat_map(|tab| &tab.fields)
        .map(control_kind)
        .collect();
    for expected in [
        ControlKind::Text,
        ControlKind::Password,
        ControlKind::Number,
    ] {
        assert!(
            kinds.contains(&expected),
            "{expected:?} from the shipped schema"
        );
    }
}

#[test]
fn dialog_render_sends_no_enumerate() {
    let model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    let enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
        names: vec!["Sales".to_owned()],
        truncated: false,
    }]);

    assert_eq!(model.enumeration_status(), &EnumerationStatus::Idle);
    assert!(enumerator.observed().is_empty());
    assert!(model.enumeration_available(EnumerateScope::Databases));
    assert!(model.enumeration_available(EnumerateScope::Schemas));
    assert_eq!(model.enumeration_status_text(), "");

    let mut plan = plan(Mode::Add, Some("Sales"));
    plan.values = values(&[("Server", "db")]);
    let calls = super::win32::render_probe(&plan);
    assert_eq!(calls, 0, "render sends no enumerate probe");
}

#[test]
fn enumeration_status_text_is_silent_for_idle_and_complete_lists() {
    let idle = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    assert_eq!(idle.enumeration_status_text(), "");

    let mut complete = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
        names: vec!["Sales".to_owned()],
        truncated: false,
    }]);
    complete.enumerate(EnumerateScope::Databases, &mut enumerator);
    assert_eq!(complete.enumeration_status_text(), "");

    let mut truncated = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
        names: vec!["Sales".to_owned()],
        truncated: true,
    }]);
    truncated.enumerate(EnumerateScope::Databases, &mut enumerator);
    assert_eq!(
        truncated.enumeration_status_text(),
        "Databases: more exist."
    );

    let mut unsupported = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Unsupported]);
    unsupported.enumerate(EnumerateScope::Schemas, &mut enumerator);
    assert_eq!(
        unsupported.enumeration_status_text(),
        "Schemas list is not available."
    );

    let mut failed_state = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Failed {
        sql_state: Some("IM002".to_owned()),
        message: "missing configuration".to_owned(),
    }]);
    failed_state.enumerate(EnumerateScope::Databases, &mut enumerator);
    assert_eq!(
        failed_state.enumeration_status_text(),
        "Databases list failed (IM002): missing configuration"
    );

    let mut failed_plain = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Failed {
        sql_state: None,
        message: "missing configuration".to_owned(),
    }]);
    failed_plain.enumerate(EnumerateScope::Databases, &mut enumerator);
    assert_eq!(
        failed_plain.enumeration_status_text(),
        "Databases list failed: missing configuration"
    );

    let mut redacted = model_with(
        Mode::Add,
        Some("Sales"),
        &[("Server", "db"), ("PWD", "hunter2")],
    );
    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Failed {
        sql_state: None,
        message: "the value hunter2 was rejected".to_owned(),
    }]);
    redacted.enumerate(EnumerateScope::Databases, &mut enumerator);
    let text = redacted.enumeration_status_text();
    assert_eq!(text, "Databases list failed: the value *** was rejected");
    assert!(!text.contains("hunter2"), "{text}");
}

#[test]
fn list_action_passes_current_values_and_scope() {
    let mut model = model_with(Mode::Add, None, &[("Server", "db")]);
    model.set_text("Port", "1433");
    model.set_text("PWD", "hunter2");
    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
        names: vec!["Sales".to_owned()],
        truncated: false,
    }]);

    model.enumerate(EnumerateScope::Databases, &mut enumerator);

    assert_eq!(enumerator.observed().len(), 1);
    let request = &enumerator.observed()[0];
    assert_eq!(request.driver, "Sample Driver");
    assert_eq!(request.scope, EnumerateScope::Databases);
    assert_eq!(request.values.get("Server").map(String::as_str), Some("db"));
    assert_eq!(request.values.get("Port").map(String::as_str), Some("1433"));
    assert_eq!(
        request.values.get("PWD").map(String::as_str),
        Some("hunter2")
    );
    assert_eq!(request.secret_keys, vec!["ApiKey", "PWD"]);
}

#[test]
fn enumerated_names_populate_without_touching_validation() {
    let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    model.set_text("Port", "abc");
    assert!(model.try_submit().is_none());
    let problems = model.problems().to_vec();
    let fields_before: Vec<String> = model.tabs()[0]
        .fields
        .iter()
        .map(|field| field.text.clone())
        .collect();
    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
        names: vec!["Sales".to_owned(), "Warehouse".to_owned()],
        truncated: false,
    }]);

    let status = model.enumerate(EnumerateScope::Databases, &mut enumerator);

    assert_eq!(
        status,
        EnumerationStatus::Listed {
            scope: EnumerateScope::Databases,
            names: vec!["Sales".to_owned(), "Warehouse".to_owned()],
            truncated: false,
        }
    );
    assert_eq!(model.enumeration_status(), &status);
    assert_eq!(model.problems(), problems.as_slice());
    let fields_after: Vec<String> = model.tabs()[0]
        .fields
        .iter()
        .map(|field| field.text.clone())
        .collect();
    assert_eq!(fields_before, fields_after);
    assert_eq!(enumerator.observed().len(), 1);
}

#[test]
fn unsupported_disables_the_list_control() {
    let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    let mut enumerator = ScriptedEnumerator::new([
        EnumerateOutcome::Unsupported,
        EnumerateOutcome::Enumerated {
            names: vec!["Sales".to_owned()],
            truncated: false,
        },
    ]);

    let first = model.enumerate(EnumerateScope::Databases, &mut enumerator);
    assert_eq!(
        first,
        EnumerationStatus::Unsupported {
            scope: EnumerateScope::Databases,
        }
    );
    assert!(!model.enumeration_available(EnumerateScope::Databases));
    assert!(
        model.enumeration_available(EnumerateScope::Schemas),
        "the other scope stays available"
    );

    let second = model.enumerate(EnumerateScope::Databases, &mut enumerator);
    assert_eq!(
        second,
        EnumerationStatus::Unsupported {
            scope: EnumerateScope::Databases,
        }
    );
    assert_eq!(enumerator.observed().len(), 1, "one probe only");
}

#[test]
fn failed_enumeration_is_inline_and_keeps_values() {
    let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Failed {
        sql_state: Some("IM002".to_owned()),
        message: "missing configuration".to_owned(),
    }]);

    let status = model.enumerate(EnumerateScope::Databases, &mut enumerator);
    assert_eq!(
        status,
        EnumerationStatus::Failed {
            scope: EnumerateScope::Databases,
            sql_state: Some("IM002".to_owned()),
            message: "missing configuration".to_owned(),
        }
    );
    assert!(
        model.enumeration_available(EnumerateScope::Databases),
        "a failed list stays available to retry"
    );
    assert!(model.problems().is_empty());
    let text = model.enumeration_status_text();
    assert!(text.contains("IM002"), "{text}");

    let Some(DialogOutcome::Submit { values, .. }) = model.try_submit() else {
        panic!("expected Submit");
    };
    assert_eq!(values.get("Server").map(String::as_str), Some("db"));
}

#[test]
fn truncated_list_notes_more_exist() {
    let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
        names: vec!["Sales".to_owned()],
        truncated: true,
    }]);

    let status = model.enumerate(EnumerateScope::Databases, &mut enumerator);
    assert_eq!(
        status,
        EnumerationStatus::Listed {
            scope: EnumerateScope::Databases,
            names: vec!["Sales".to_owned()],
            truncated: true,
        }
    );
    let text = model.enumeration_status_text();
    assert!(text.contains("more exist"), "{text}");
}

#[test]
fn status_text_never_contains_a_value_or_secret() {
    let mut model = model_with(
        Mode::Add,
        Some("Sales"),
        &[("Server", "prod-server"), ("PWD", "hunter2")],
    );
    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Failed {
        sql_state: None,
        message: "the value hunter2 was rejected".to_owned(),
    }]);

    model.enumerate(EnumerateScope::Databases, &mut enumerator);
    let text = model.enumeration_status_text();
    assert!(!text.contains("hunter2"), "{text}");
    assert!(!text.contains("prod-server"), "{text}");
}

#[test]
fn save_after_enumeration_is_unchanged() {
    let mut before = model_with(
        Mode::Add,
        Some("Sales"),
        &[("Server", "db"), ("Port", "1433")],
    );
    let mut after = model_with(
        Mode::Add,
        Some("Sales"),
        &[("Server", "db"), ("Port", "1433")],
    );
    let Some(DialogOutcome::Submit {
        dsn: dsn_before,
        values: values_before,
    }) = before.try_submit()
    else {
        panic!("expected Submit");
    };

    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
        names: vec!["Sales".to_owned()],
        truncated: false,
    }]);
    after.enumerate(EnumerateScope::Databases, &mut enumerator);
    assert!(after.enumeration_available(EnumerateScope::Databases));

    let Some(DialogOutcome::Submit {
        dsn: dsn_after,
        values: values_after,
    }) = after.try_submit()
    else {
        panic!("expected Submit");
    };
    assert_eq!(dsn_before, dsn_after);
    assert_eq!(values_before, values_after);
}

pub(super) const AUTH_SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string", "required": true},
      {"key": "Port", "label": "Port", "type": "int", "default": 1433},
      {"key": "AuthType", "label": "Authentication", "type": "enum", "choices": ["Anonymous", "User/Password", "Kerberos", "Access Token", "OAuth2"], "default": "Anonymous", "ui": "auth"},
      {"key": "UID", "label": "User", "type": "string"},
      {"key": "PWD", "label": "Password", "type": "password"},
      {"key": "Trusted_Connection", "label": "Integrated security", "type": "bool"},
      {"key": "AccessToken", "label": "Access token", "type": "string", "secret": true}
    ]
  }]
}"#;

#[test]
fn auth_type_dropdown_follows_port_and_defaults_to_anonymous() {
    let model = model_for_schema(AUTH_SCHEMA, &[]);
    let fields = &model.tabs()[0].fields;
    let keys: Vec<&str> = fields.iter().map(|field| field.key.as_str()).collect();
    assert_eq!(keys, vec!["Server", "Port", "AuthType"]);
    assert_eq!(fields[2].kind, schema::PropertyType::Enum);
    assert_eq!(control_kind(&fields[2]), ControlKind::Dropdown);
    assert_eq!(fields[2].text, "Anonymous");
    assert_eq!(
        fields[2].choices,
        vec![
            "Anonymous",
            "User/Password",
            "Kerberos",
            "Access Token",
            "OAuth2",
        ]
    );
    assert_eq!(fields[2].label, "Authentication:");
    assert_eq!(model.auth_type(), "Anonymous");
    let (rows, _) = model.layout();
    assert_eq!(
        rows.iter()
            .map(|(key, _, _)| key.as_str())
            .collect::<Vec<_>>(),
        vec!["Server", "Port", "AuthType"]
    );
}

#[test]
fn auth_type_drives_visible_credential_fields() {
    let cases: &[(&str, &[&str])] = &[
        ("Anonymous", &[]),
        ("User/Password", &["UID", "PWD"]),
        ("Kerberos", &["Trusted_Connection"]),
        ("Access Token", &["AccessToken"]),
        ("OAuth2", &[]),
    ];
    for (auth, expected) in cases {
        let mut model = model_for_schema(AUTH_SCHEMA, &[]);
        model.set_choice("AuthType", auth);
        let keys: Vec<String> = model.tabs()[0]
            .fields
            .iter()
            .map(|field| field.key.clone())
            .collect();
        let mut expected_keys = vec![
            "Server".to_owned(),
            "Port".to_owned(),
            "AuthType".to_owned(),
        ];
        expected_keys.extend(expected.iter().map(|key| (*key).to_owned()));
        assert_eq!(keys, expected_keys, "{auth}");
        let (rows, _) = model.layout();
        assert_eq!(
            rows.iter()
                .map(|(key, _, _)| key.clone())
                .collect::<Vec<_>>(),
            expected_keys,
            "{auth}"
        );
    }
}

#[test]
fn auth_type_is_ui_only_and_hidden_credentials_are_not_submitted() {
    let mut model = model_for_schema(
        AUTH_SCHEMA,
        &[
            ("Server", "db"),
            ("AuthType", "User/Password"),
            ("UID", "alice"),
            ("PWD", "secret"),
        ],
    );
    assert_eq!(model.auth_type(), "User/Password");
    model.set_text("AccessToken", "hidden-token");
    let Some(DialogOutcome::Submit { values, .. }) = model.try_submit() else {
        panic!("expected Submit");
    };
    assert_eq!(values.get("Server").map(String::as_str), Some("db"));
    assert_eq!(values.get("UID").map(String::as_str), Some("alice"));
    assert_eq!(values.get("PWD").map(String::as_str), Some("secret"));
    assert!(!values.contains_key("AuthType"));
    assert!(!values.contains_key("AccessToken"));

    let mut tester = ScriptedConnectionTester::new([TestOutcome::Success]);
    model.test_connection(&mut tester);
    let request = &tester.observed()[0];
    assert!(!request.values.contains_key("AuthType"));
    assert!(!request.values.contains_key("AccessToken"));
}

#[test]
fn auth_type_inferred_from_existing_credentials() {
    let cases: &[(&[(&str, &str)], &str)] = &[
        (&[("Trusted_Connection", "yes")], "Kerberos"),
        (&[("OAuth2Proxy", "http://proxy")], "OAuth2"),
        (&[("AccessToken", "tok")], "Access Token"),
        (&[("UID", "u"), ("PWD", "p")], "User/Password"),
        (&[("UID", "u")], "User/Password"),
        (&[], "Anonymous"),
    ];
    for (pairs, expected) in cases {
        let model = model_for_schema(AUTH_SCHEMA, pairs);
        assert_eq!(model.auth_type(), *expected, "{pairs:?}");
    }
}

#[test]
fn auth_type_validation_requires_the_selected_credentials() {
    let mut model = model_for_schema(AUTH_SCHEMA, &[("Server", "db")]);
    model.set_choice("AuthType", "User/Password");
    assert!(model.try_submit().is_none());
    assert!(
        model
            .problems()
            .iter()
            .any(|problem| problem.message.contains("User is required"))
    );
    assert!(
        model
            .problems()
            .iter()
            .any(|problem| problem.message.contains("Password is required"))
    );
    model.set_text("UID", "alice");
    model.set_text("PWD", "secret");
    assert!(model.try_submit().is_some());

    let mut token = model_for_schema(AUTH_SCHEMA, &[("Server", "db")]);
    token.set_choice("AuthType", "Access Token");
    assert!(token.try_submit().is_none());
    assert!(
        token
            .problems()
            .iter()
            .any(|problem| problem.message.contains("Access token is required"))
    );
    token.set_text("AccessToken", "tok");
    assert!(token.try_submit().is_some());

    let mut oauth2 = model_for_schema(AUTH_SCHEMA, &[("Server", "db")]);
    oauth2.set_choice("AuthType", "OAuth2");
    assert!(
        oauth2.try_submit().is_some(),
        "OAuth2 uses sidecar configuration and needs no extra inputs"
    );

    let mut kerberos = model_for_schema(AUTH_SCHEMA, &[("Server", "db")]);
    kerberos.set_choice("AuthType", "Kerberos");
    assert!(
        kerberos.try_submit().is_some(),
        "Kerberos enables integrated security"
    );
    kerberos.set_checked("Trusted_Connection", false);
    assert!(kerberos.try_submit().is_none());
    assert!(kerberos.problems().iter().any(|problem| {
        problem
            .message
            .contains("Integrated security must be enabled")
    }));
}

#[test]
fn auth_type_switch_keeps_hidden_values_out_of_submit() {
    let mut model = model_for_schema(
        AUTH_SCHEMA,
        &[("Server", "db"), ("UID", "alice"), ("PWD", "secret")],
    );
    assert_eq!(model.auth_type(), "User/Password");
    model.set_choice("AuthType", "Anonymous");
    let Some(DialogOutcome::Submit { values, .. }) = model.try_submit() else {
        panic!("expected Submit");
    };
    assert!(!values.contains_key("UID"));
    assert!(!values.contains_key("PWD"));
    assert!(!values.contains_key("AuthType"));
}

#[test]
fn required_only_keeps_auth_selector_and_visible_credentials_enabled() {
    let mut required_plan = plan(Mode::Add, Some("Sales"));
    required_plan.schema = schema::Schema::parse(AUTH_SCHEMA).expect("schema");
    required_plan.required_only = true;
    let mut model = DialogModel::new(&required_plan);
    model.set_choice("AuthType", "User/Password");
    let fields = &model.tabs()[0].fields;
    let auth = fields
        .iter()
        .find(|field| field.key == "AuthType")
        .expect("auth field");
    assert!(!auth.disabled);
    let uid = fields
        .iter()
        .find(|field| field.key == "UID")
        .expect("UID field");
    assert!(!uid.disabled);
    assert!(uid.required);
    let port = fields
        .iter()
        .find(|field| field.key == "Port")
        .expect("Port field");
    assert!(port.disabled);
}
