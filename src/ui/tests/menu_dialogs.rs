use super::*;

fn menu_item(
    owner: &str,
    id: &str,
    command: &str,
    visibility: MenuCondition,
) -> MenuItemDeclaration {
    MenuItemDeclaration {
        id: format!("{owner}.{id}"),
        menu: format!("{owner}.menu"),
        label: format!("{owner}.{id}").into(),
        command: Some(format!("{owner}.{command}").into()),
        order: 0,
        separator_before: false,
        shortcut_hint: None,
        icon: None,
        indent: 0,
        selected: false,
        visibility,
        enabled: MenuCondition::always(),
    }
}

#[test]
fn menu_condition_combines_all_any_and_none() {
    let mut context = MenuContext::new();
    context.set("session", true);
    context.set("selection", true);
    context.set("busy", false);
    let condition: MenuCondition = serde_json::from_str(
        r#"{"all":["session"],"any":["selection","missing"],"none":["busy"]}"#,
    )
    .expect("condition must deserialize");
    assert!(condition.matches(&context));
    context.set("busy", true);
    assert!(!condition.matches(&context));
    context.set("busy", false);
    context.set("session", false);
    assert!(!condition.matches(&context));
    assert!(MenuCondition::always().matches(&context));
    assert!(!MenuCondition::when("missing").matches(&context));
    assert!(MenuCondition::unless("missing").matches(&context));
}

#[test]
fn panel_menu_filters_visibility_and_keeps_declaration_defaults() {
    let owner = "dev.example.one";
    let menu = PanelMenu::new(
        format!("{owner}.menu"),
        vec![
            menu_item(owner, "always", "always", MenuCondition::always()),
            menu_item(
                owner,
                "selected",
                "selected",
                MenuCondition::when("selection"),
            ),
            menu_item(owner, "hidden", "hidden", MenuCondition::when("missing")),
        ],
    );
    let mut context = MenuContext::new();
    context.set("selection", true);
    let ids = menu
        .visible_items(&context)
        .into_iter()
        .map(|item| item.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        ids,
        vec!["dev.example.one.always", "dev.example.one.selected"]
    );
    assert!(menu.validate(owner).is_ok());

    let defaults: MenuItemDeclaration = serde_json::from_str(
        r#"{"id":"dev.example.one.default","menu":"dev.example.one.menu","label":"x","order":0}"#,
    )
    .expect("menu item must accept missing optional fields");
    assert!(defaults.visibility.matches(&context));
    assert!(defaults.enabled.matches(&context));
    assert_eq!(defaults.indent, 0);
}

#[test]
fn panel_menu_rejects_foreign_ids_duplicates_and_wrong_surface() {
    let owner = "dev.example.one";
    let mut menu = PanelMenu::new(
        format!("{owner}.menu"),
        vec![
            menu_item(owner, "one", "one", MenuCondition::always()),
            menu_item(owner, "two", "two", MenuCondition::always()),
        ],
    );
    assert!(menu.validate(owner).is_ok());
    menu.items[1].id = menu.items[0].id.clone();
    assert!(menu.validate(owner).is_err());

    let mut foreign = PanelMenu::new(
        format!("{owner}.menu"),
        vec![menu_item(
            "dev.example.two",
            "one",
            "one",
            MenuCondition::always(),
        )],
    );
    assert!(foreign.validate(owner).is_err());
    foreign.items[0] = menu_item(owner, "one", "one", MenuCondition::always());
    foreign.items[0].menu = "other".into();
    assert!(foreign.validate(owner).is_err());
}

#[test]
fn dialog_request_builds_a_valid_panel_tree_and_returns_field_keys() {
    let request = DialogRequest::new("dev.example.dialog", "Rename", "OK")
        .message("Enter a new name")
        .cancel("Cancel")
        .field(
            DialogField::new("name", "Name")
                .value("old")
                .placeholder("new name"),
        );
    assert!(request.validate_ui().is_ok());
    let panel = request.panel_ui();
    assert!(panel.validate(CORE_OWNER).is_ok());
    let UiNodeKind::Column(root) = &panel.root.kind else {
        panic!("dialog root must be a column");
    };
    let ids = root
        .children
        .iter()
        .map(|node| node.id.as_str())
        .collect::<Vec<_>>();
    assert!(ids.contains(&"snowfairy.core.dialog.dev.example.dialog.row.name"));
    let buttons = root
        .children
        .iter()
        .find(|node| node.id.as_str() == "snowfairy.core.dialog.dev.example.dialog.buttons")
        .and_then(|row| match &row.kind {
            UiNodeKind::Row(row) => Some(&row.children),
            _ => None,
        })
        .expect("button row must exist");
    assert!(
        buttons
            .iter()
            .any(|node| node.id.as_str() == request.confirm_node_id())
    );
    assert!(
        buttons
            .iter()
            .any(|node| node.id.as_str() == request.cancel_node_id())
    );

    let input = root
        .children
        .iter()
        .find(|node| node.id.as_str() == "snowfairy.core.dialog.dev.example.dialog.row.name")
        .and_then(|row| match &row.kind {
            UiNodeKind::Row(row) => row
                .children
                .iter()
                .find(|node| node.id.as_str() == request.field_node_id("name")),
            _ => None,
        })
        .expect("field input must exist");
    let UiNodeKind::Input(input) = &input.kind else {
        panic!("field node must be an input");
    };
    assert_eq!(input.value, UiBinding::literal(UiValue::Text("old".into())));
}

#[test]
fn dialog_result_roundtrips_request_and_values() {
    let mut values = DialogValues::new();
    values.insert("name", "new");
    let result = DialogResult {
        request_id: "dev.example.dialog".into(),
        outcome: DialogOutcome::Confirmed(values),
    };
    let json = serde_json::to_string(&result).unwrap();
    let decoded: DialogResult = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded.request_id, "dev.example.dialog");
    let DialogOutcome::Confirmed(values) = decoded.outcome else {
        panic!("confirmed result must stay confirmed");
    };
    assert_eq!(values.get("name"), Some("new"));
}

#[test]
fn dialog_rejects_empty_labels_and_duplicate_fields() {
    assert!(
        DialogRequest::new("dev.example.dialog", " ", "OK")
            .validate()
            .is_err()
    );
    assert!(
        DialogRequest::new("dev.example.dialog", "Title", " ")
            .validate()
            .is_err()
    );
    let duplicate = DialogRequest::new("dev.example.dialog", "Title", "OK")
        .field(DialogField::new("name", "Name"))
        .field(DialogField::new("name", "Other"));
    assert!(duplicate.validate().is_err());
}

#[test]
fn dialog_validation_accounts_for_the_node_prefix_and_suffixes() {
    // 検証は `id` 単体ではなく、接頭辞と接尾辞を足したノード ID の長さで行う。
    // 上限は `valid_identifier` の 128 で、超過分は公開 accessor から求める。
    let sample = DialogRequest::new("dev.example.dialog", "Title", "OK");
    let prefix = sample.node_id().len() - sample.id.len();
    let suffix = sample.confirm_node_id().len() - sample.node_id().len();
    let budget = 128 - prefix - suffix;
    let at_limit = "a".repeat(budget);
    assert!(
        DialogRequest::new(&at_limit, "Title", "OK")
            .validate()
            .is_ok()
    );
    let over_limit = "a".repeat(budget + 1);
    assert!(
        DialogRequest::new(&over_limit, "Title", "OK")
            .validate()
            .is_err()
    );

    let field_key = "k".repeat(110);
    let request = DialogRequest::new("dev.example.dialog", "Title", "OK")
        .field(DialogField::new(&field_key, "Name"));
    assert!(request.validate().is_err());
}

#[test]
fn dialog_field_and_row_namespaces_do_not_collide() {
    let request = DialogRequest::new("dev.example.dialog", "Title", "OK")
        .field(DialogField::new("x", "X"))
        .field(DialogField::new("x.row", "X row"));
    assert!(request.validate().is_ok());
}
