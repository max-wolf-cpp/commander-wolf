use super::*;

#[test]
fn session_memory_is_opt_in_and_clean_ignores_the_user_setting() {
    let root = TestDirectory::new();
    let user_paths = paths(&root.0);
    assert!(
        !ConfigRuntime::load(user_paths.clone(), false)
            .unwrap()
            .remember_directories()
    );
    fs::create_dir_all(&user_paths.config).unwrap();
    fs::write(
        user_paths.config.join("init.lua"),
        "wolf.option.set('session.remember_directories', true)",
    )
    .unwrap();
    assert!(
        ConfigRuntime::load(user_paths.clone(), false)
            .unwrap()
            .remember_directories()
    );
    assert!(
        !ConfigRuntime::load(user_paths.clone(), true)
            .unwrap()
            .remember_directories()
    );
    fs::write(
        user_paths.config.join("init.lua"),
        "wolf.option.set('session.remember_directories', 'yes')",
    )
    .unwrap();
    let fallback = ConfigRuntime::load(user_paths, false).unwrap();
    assert!(!fallback.remember_directories());
    assert!(
        fallback
            .load_warning
            .unwrap()
            .contains("session.remember_directories must be a boolean")
    );
}

#[test]
fn trash_and_permanent_delete_options_are_independent_booleans() {
    let root = TestDirectory::new();
    let paths = paths(&root.0);
    fs::create_dir_all(&paths.config).unwrap();
    let default = ConfigRuntime::load(paths.clone(), false)
        .unwrap()
        .delete_options();
    assert!(default.delete_to_trash && default.confirm_trash && default.confirm_delete);
    let init = paths.config.join("init.lua");
    for name in [
        "files.delete_to_trash",
        "files.confirm_trash",
        "files.confirm_delete",
    ] {
        fs::write(&init, format!("wolf.option.set('{name}', false)")).unwrap();
        let options = ConfigRuntime::load(paths.clone(), false)
            .unwrap()
            .delete_options();
        assert_eq!(options.delete_to_trash, name != "files.delete_to_trash");
        assert_eq!(options.confirm_trash, name != "files.confirm_trash");
        assert_eq!(options.confirm_delete, name != "files.confirm_delete");

        fs::write(&init, format!("wolf.option.set('{name}', 'false')")).unwrap();
        let runtime = ConfigRuntime::load(paths.clone(), false).unwrap();
        assert!(runtime.load_warning.as_deref().unwrap().contains(name));
        assert_eq!(runtime.delete_options(), default);
    }
}

#[test]
fn shipped_workspace_options_and_user_overrides_are_typed() {
    let root = TestDirectory::new();
    let paths = paths(&root.0);
    fs::create_dir_all(&paths.config).unwrap();
    fs::write(
        paths.config.join("init.lua"),
        r#"
        wolf.option.set("workspace.line_numbers", "absolute")
        wolf.option.set("workspace.scroll_offset", 4)
        wolf.style.icons = "ascii"
        wolf.option.set("workspace.show_hidden", false)
        wolf.option.set("workspace.show_size", false)
        wolf.option.set("workspace.show_panel_info", false)
        wolf.option.set("workspace.sort_by", "date")
        wolf.option.set("workspace.sort_order", "desc")
    "#,
    )
    .unwrap();
    let runtime = ConfigRuntime::load(paths, false).unwrap();
    assert_eq!(
        runtime.workspace_options(),
        WorkspaceOptions {
            columns: crate::workspace::PanelColumns {
                size: false,
                modified: true
            },
            line_numbers: LineNumberMode::Absolute,
            show_panel_info: false,
            sort: crate::workspace::PanelSort {
                by: crate::workspace::SortKey::Date,
                order: crate::workspace::SortOrder::Descending,
            },
            color_file_names: false,
            show_hidden: false,
            scroll_offset: 4,
            icon_mode: IconMode::None,
            panel_style: PanelStyle::Framed,
        }
    );
}

#[test]
fn invalid_sort_defaults_identify_the_option_and_roll_back() {
    use crate::workspace::{PanelSort, SortKey, SortOrder};

    let root = TestDirectory::new();
    let paths = paths(&root.0);
    fs::create_dir_all(&paths.config).unwrap();
    for (name, value) in [
        ("workspace.sort_by", "'type'"),
        ("workspace.sort_order", "'reverse'"),
        ("workspace.sort_by", "true"),
        ("workspace.sort_order", "42"),
    ] {
        fs::write(
            paths.config.join("init.lua"),
            format!("wolf.option.set('{name}', {value})"),
        )
        .unwrap();
        let runtime = ConfigRuntime::load(paths.clone(), false).unwrap();
        assert!(runtime.load_warning.as_deref().unwrap().contains(name));
        assert_eq!(
            runtime.workspace_options().sort,
            PanelSort {
                by: SortKey::Name,
                order: SortOrder::Ascending
            }
        );
    }
}

#[test]
fn panel_columns_and_info_default_to_visible_and_require_independent_booleans() {
    let root = TestDirectory::new();
    let paths = paths(&root.0);
    fs::create_dir_all(&paths.config).unwrap();
    let init = paths.config.join("init.lua");
    fs::write(&init, "wolf.option.set('workspace.show_modified', false)").unwrap();

    let defaults = ConfigRuntime::load(paths.clone(), true)
        .unwrap()
        .workspace_options()
        .columns;
    assert!(defaults.size && defaults.modified);
    let configured = ConfigRuntime::load(paths.clone(), false)
        .unwrap()
        .workspace_options()
        .columns;
    assert!(configured.size && !configured.modified);

    for name in [
        "workspace.show_size",
        "workspace.show_modified",
        "workspace.show_panel_info",
    ] {
        fs::write(&init, format!("wolf.option.set('{name}', 'yes')")).unwrap();
        let runtime = ConfigRuntime::load(paths.clone(), false).unwrap();
        assert!(
            runtime
                .load_warning
                .as_deref()
                .is_some_and(|warning| warning.contains(name))
        );
        assert_eq!(runtime.workspace_options().columns, defaults);
        assert!(runtime.workspace_options().show_panel_info);
    }
}

#[test]
fn status_file_info_defaults_to_on_and_is_independent_of_panel_info() {
    let root = TestDirectory::new();
    let paths = paths(&root.0);
    fs::create_dir_all(&paths.config).unwrap();
    let init = paths.config.join("init.lua");
    fs::write(&init, "wolf.option.set('status.show_file_info', false)").unwrap();

    let configured = ConfigRuntime::load(paths.clone(), false).unwrap();
    assert!(!configured.status_line_options().show_file_info);
    assert!(configured.workspace_options().show_panel_info);
    let clean = ConfigRuntime::load(paths.clone(), true).unwrap();
    assert!(clean.status_line_options().show_file_info);

    fs::write(&init, "wolf.option.set('status.show_file_info', 'yes')").unwrap();
    let fallback = ConfigRuntime::load(paths, false).unwrap();
    assert!(fallback.status_line_options().show_file_info);
    assert!(
        fallback
            .load_warning
            .unwrap()
            .contains("status.show_file_info must be a boolean")
    );
}

#[test]
fn status_mode_position_is_typed_and_invalid_values_roll_back() {
    let root = TestDirectory::new();
    let user_paths = paths(&root.0);
    fs::create_dir_all(&user_paths.config).unwrap();
    fs::write(
        user_paths.config.join("init.lua"),
        "wolf.option.set('status.mode_position', 'right')\nwolf.style.footer.layout = 'framed'\nwolf.style.panels.layout = 'borderless'",
    )
    .unwrap();
    let runtime = ConfigRuntime::load(user_paths, false).unwrap();
    assert_eq!(
        runtime.status_line_options(),
        StatusLineOptions {
            mode_position: ModePosition::Right,
            style: UiStyle::Framed,
            show_file_info: true,
        }
    );
    assert_eq!(
        runtime.workspace_options().panel_style,
        PanelStyle::Borderless
    );

    let invalid = TestDirectory::new();
    let invalid_paths = paths(&invalid.0);
    fs::create_dir_all(&invalid_paths.config).unwrap();
    fs::write(
        invalid_paths.config.join("init.lua"),
        "wolf.option.set('status.mode_position', 'center')",
    )
    .unwrap();
    let runtime = ConfigRuntime::load(invalid_paths, false).unwrap();
    assert!(
        runtime
            .load_warning
            .as_ref()
            .is_some_and(|warning| warning.contains("status.mode_position"))
    );
    assert_eq!(runtime.status_line_options(), StatusLineOptions::default());

    let invalid = TestDirectory::new();
    let invalid_paths = paths(&invalid.0);
    fs::create_dir_all(&invalid_paths.config).unwrap();
    fs::write(
        invalid_paths.config.join("init.lua"),
        "wolf.style.panels.layout = 'cornered'",
    )
    .unwrap();
    let runtime = ConfigRuntime::load(invalid_paths, false).unwrap();
    assert!(
        runtime
            .load_warning
            .as_ref()
            .is_some_and(|warning| warning.contains("panel style must be"))
    );
    assert_eq!(runtime.status_line_options(), StatusLineOptions::default());
}

#[test]
fn dialog_display_defaults_to_float_and_accepts_command_line() {
    let defaults = TestDirectory::new();
    let runtime = ConfigRuntime::load(paths(&defaults.0), true).unwrap();
    assert_eq!(runtime.dialog_options().display, DialogDisplay::Float);

    let configured = TestDirectory::new();
    let configured_paths = paths(&configured.0);
    fs::create_dir_all(&configured_paths.config).unwrap();
    fs::write(
        configured_paths.config.join("init.lua"),
        "wolf.option.set('ui.dialogs', 'command_line')",
    )
    .unwrap();
    let runtime = ConfigRuntime::load(configured_paths, false).unwrap();
    assert_eq!(runtime.dialog_options().display, DialogDisplay::CommandLine);

    let invalid = TestDirectory::new();
    let invalid_paths = paths(&invalid.0);
    fs::create_dir_all(&invalid_paths.config).unwrap();
    fs::write(
        invalid_paths.config.join("init.lua"),
        "wolf.option.set('ui.dialogs', 'popup')",
    )
    .unwrap();
    let runtime = ConfigRuntime::load(invalid_paths, false).unwrap();
    assert!(
        runtime
            .load_warning
            .as_ref()
            .is_some_and(|warning| warning.contains("ui.dialogs"))
    );
    assert_eq!(runtime.dialog_options().display, DialogDisplay::Float);
}

#[test]
fn invalid_workspace_option_rolls_back_to_shipped_defaults() {
    let root = TestDirectory::new();
    let paths = paths(&root.0);
    fs::create_dir_all(&paths.config).unwrap();
    fs::write(
        paths.config.join("init.lua"),
        "wolf.option.set('workspace.scroll_offset', -1)",
    )
    .unwrap();
    let runtime = ConfigRuntime::load(paths, false).unwrap();
    assert!(runtime.load_warning.is_some());
    assert_eq!(
        runtime.workspace_options(),
        WorkspaceOptions {
            columns: crate::workspace::PanelColumns {
                size: true,
                modified: true
            },
            line_numbers: LineNumberMode::Relative,
            show_panel_info: true,
            sort: Default::default(),
            color_file_names: false,
            show_hidden: true,
            scroll_offset: 10,
            icon_mode: IconMode::NerdFont,
            panel_style: PanelStyle::Framed,
        }
    );
}

#[test]
fn workspace_option_errors_name_the_invalid_parameter() {
    let root = TestDirectory::new();
    let first_paths = paths(&root.0);
    fs::create_dir_all(&first_paths.config).unwrap();
    fs::write(
        first_paths.config.join("init.lua"),
        "wolf.option.set('workspace.line_numbers', 42)",
    )
    .unwrap();
    let runtime = ConfigRuntime::load(first_paths, false).unwrap();
    assert!(
        runtime
            .load_warning
            .as_ref()
            .is_some_and(|warning| { warning.contains("workspace.line_numbers") })
    );

    let second = TestDirectory::new();
    let second_paths = paths(&second.0);
    fs::create_dir_all(&second_paths.config).unwrap();
    fs::write(
        second_paths.config.join("init.lua"),
        "wolf.option.set('workspace.unknown', true)",
    )
    .unwrap();
    let runtime = ConfigRuntime::load(second_paths, false).unwrap();
    assert!(
        runtime
            .load_warning
            .as_ref()
            .is_some_and(|warning| warning.contains("workspace.unknown"))
    );

    let third = TestDirectory::new();
    let third_paths = paths(&third.0);
    fs::create_dir_all(&third_paths.config).unwrap();
    fs::write(
        third_paths.config.join("init.lua"),
        "wolf.style.icons = 'emoji'",
    )
    .unwrap();
    let runtime = ConfigRuntime::load(third_paths, false).unwrap();
    assert!(
        runtime
            .load_warning
            .as_ref()
            .is_some_and(|warning| warning.contains("emoji"))
    );
}

#[test]
fn finder_options_are_typed_overridable_and_bounded() {
    let root = TestDirectory::new();
    let user_paths = paths(&root.0);
    fs::create_dir_all(&user_paths.config).unwrap();
    fs::write(
        user_paths.config.join("init.lua"),
        r#"
        wolf.option.set("finder.show_hidden", true)
        wolf.option.set("finder.scroll_offset", 3)
        wolf.option.set("finder.max_results", 77)
    "#,
    )
    .unwrap();
    let runtime = ConfigRuntime::load(user_paths, false).unwrap();
    assert_eq!(
        runtime.finder_options(),
        FinderOptions {
            show_hidden: true,
            scroll_offset: 3,
            max_results: 77,
        }
    );

    let invalid = TestDirectory::new();
    let invalid_paths = paths(&invalid.0);
    fs::create_dir_all(&invalid_paths.config).unwrap();
    fs::write(
        invalid_paths.config.join("init.lua"),
        "wolf.option.set('finder.max_results', 0)",
    )
    .unwrap();
    let runtime = ConfigRuntime::load(invalid_paths, false).unwrap();
    assert!(
        runtime
            .load_warning
            .as_ref()
            .is_some_and(|warning| { warning.contains("finder.max_results") })
    );
    assert_eq!(runtime.finder_options(), FinderOptions::default());
}
