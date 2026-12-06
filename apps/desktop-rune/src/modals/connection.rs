//! The connection editor's dialog.

use super::*;

pub(super) fn connection_editor(app: &CellarApp, p: &CellarPalette) -> El {
    let Some(editor) = app.modals.connection_editor.as_ref() else {
        return el();
    };
    let k = &app.theme.kit;
    let mut tabs = row().gap(p.px(4.));
    for tab in ConnectionEditorTab::ALL {
        let active = editor.tab == tab;
        tabs = tabs.child(
            row()
                .key(format!("editor-tab-{}", tab.label()))
                .h(p.px(22.))
                .px(p.px(8.))
                .center()
                .radius(p.px(4.))
                .fill(if active {
                    p.panel_muted
                } else {
                    p.panel_raised
                })
                .on_press(move |app: &mut CellarApp| {
                    if let Some(editor) = app.modals.connection_editor.as_mut() {
                        editor.tab = tab;
                    }
                })
                .child(
                    text(tab.label())
                        .font(TextStyle::new(
                            p.px(11.),
                            if active { 500.0 } else { 400.0 },
                        ))
                        .color(if active { p.fg } else { p.fg_muted }),
                ),
        );
    }

    let body = match editor.tab {
        ConnectionEditorTab::General => col()
            .gap(p.px(6.))
            .child(
                row().gap(p.px(6.)).child(label("Engine", p)).child(
                    text(format!("{:?}", editor.engine))
                        .font(k.ty.mono)
                        .color(p.fg),
                ),
            )
            .child(field(app, "Name", &editor.name.text, p))
            .child(field(app, "Host", &editor.host.text, p))
            .child(field(app, "Port", &editor.port.text, p))
            .child(field(app, "Database", &editor.database.text, p))
            .child(field(app, "User", &editor.user.text, p))
            .child(
                row()
                    .items_center()
                    .gap(p.px(6.))
                    .child(
                        text("Production")
                            .font(TextStyle::new(p.px(11.5), 400.))
                            .color(p.fg_secondary),
                    )
                    .child(widgets::prod_badge(p))
                    .child(
                        text("tags the connection as PROD and adds a confirmation step")
                            .font(TextStyle::new(p.px(10.5), 400.))
                            .color(p.fg_muted),
                    ),
            ),
        ConnectionEditorTab::Ssh => col()
            .gap(p.px(6.))
            .child(label(
                "SSH tunnelling is supported for PostgreSQL, MySQL, and SQL Server.",
                p,
            ))
            .child(
                text(format!(
                    "Host key policy: {} · jump host {}",
                    if editor.ssh_enabled { "on" } else { "off" },
                    if editor.ssh_jump_enabled {
                        "enabled"
                    } else {
                        "disabled"
                    }
                ))
                .font(k.ty.mono)
                .color(p.fg_muted),
            )
            .child(field(app, "SSH host", &editor.ssh_server.host.text, p))
            .child(field(app, "SSH port", &editor.ssh_server.port.text, p))
            .child(field(app, "Jump host", &editor.ssh_jump.host.text, p)),
        ConnectionEditorTab::Ssl => col()
            .gap(p.px(6.))
            .child(label(format!("SSL mode: {:?}", editor.ssl_mode), p)),
        ConnectionEditorTab::Options => col()
            .gap(p.px(6.))
            .child(field(
                app,
                "Application name",
                &editor.application_name.text,
                p,
            ))
            .child(field(app, "Color", &editor.color.text, p)),
    };

    let busy = editor.busy.is_some();
    let footer = row()
        .gap(p.px(8.))
        .child(
            row()
                .key("editor-test")
                .h(p.px(22.))
                .px(p.px(10.))
                .center()
                .radius(p.px(4.))
                .border(1.0, p.border)
                .hover_fill(p.menu_hover)
                .on_press(|app: &mut CellarApp| {
                    if let Some(editor) = app.modals.connection_editor.as_mut() {
                        editor.message = Some(Err(
                            "Testing needs the editor's credential snapshot; wired by the connections panel"
                                .into(),
                        ));
                    }
                })
                .child(
                    text("Test")
                        .font(TextStyle::new(p.px(11.5), 400.))
                        .color(if busy { p.fg_disabled } else { p.fg_secondary }),
                ),
        )
        .child(el().grow(1.0))
        .child(close_button("editor-cancel", p))
        .child(
            row()
                .key("editor-save")
                .h(p.px(22.))
                .px(p.px(12.))
                .center()
                .radius(p.px(4.))
                .fill(p.accent)
                .on_press(|app: &mut CellarApp| {
                    let Some(editor) = app.modals.connection_editor.as_ref() else {
                        return;
                    };
                    let Some(config) =
                        build_config(editor.original.as_ref(), editor)
                    else {
                        return;
                    };
                    if let Some(editor) = app.modals.connection_editor.as_mut() {
                        editor.busy = Some(crate::state::modals::EditorBusy::Saving);
                    }
                    app.spawn_save_connection(config, Default::default(), true);
                })
                .child(
                    text("Save & connect")
                        .font(TextStyle::new(p.px(11.5), 500.))
                        .color(p.accent_fg),
                ),
        );

    let message = editor.message.as_ref().map(|message| match message {
        Ok(text) => label(text.clone(), p),
        Err(error) => text(error.clone())
            .font(TextStyle::new(p.px(11.), 400.))
            .color(p.prod)
            .wrap(),
    });

    dialog(
        "connection-editor",
        editor.title(),
        p,
        560.0,
        col()
            .gap(p.px(8.))
            .child(tabs)
            .child(widgets::divider(p))
            .child(body)
            .children(message),
        footer,
    )
}

pub(super) fn build_config(
    original: Option<&cellar_core::driver::ConnectionConfig>,
    editor: &crate::state::modals::ConnectionEditorState,
) -> Option<cellar_core::driver::ConnectionConfig> {
    let name = editor.name.text.trim();
    if name.is_empty() {
        return None;
    }
    Some(cellar_core::driver::ConnectionConfig {
        id: original
            .map(|config| config.id.clone())
            .unwrap_or_else(|| format!("conn-{}", uuid::Uuid::new_v4())),
        name: name.to_owned(),
        engine: editor.engine,
        host: editor.host.text.trim().to_owned(),
        port: editor.port_value(),
        database: editor.database.text.trim().to_owned(),
        user: editor.user.text.trim().to_owned(),
        ssl_mode: editor.ssl_mode,
        ssh: editor
            .ssh_enabled
            .then(|| cellar_core::driver::SshTunnelConfig {
                server: editor.ssh_server.to_config(),
                jump_host: editor.ssh_jump_enabled.then(|| editor.ssh_jump.to_config()),
            }),
        env_tag: Some(editor.env_tag),
        application_name: (!editor.application_name.text.trim().is_empty())
            .then(|| editor.application_name.text.trim().to_owned()),
        color: (!editor.color.text.trim().is_empty()).then(|| editor.color.text.trim().to_owned()),
    })
}

/// A read-only field row. Editable lenses land with the connections panel;
/// until then the value is shown plainly rather than pretending to accept input.
pub(super) fn field(
    app: &CellarApp,
    label_text: &'static str,
    value: &str,
    p: &CellarPalette,
) -> El {
    let _ = &app.theme.kit;
    row()
        .w_full()
        .items_center()
        .gap(p.px(8.))
        .child(
            text(label_text.to_owned())
                .w(p.px(120.))
                .font(TextStyle::new(p.px(11.5), 400.))
                .color(p.fg_secondary),
        )
        .child(
            row()
                .grow(1.0)
                .h(p.px(22.))
                .px(p.px(6.))
                .items_center()
                .radius(p.px(4.))
                .border(1.0, p.border)
                .fill(p.inset)
                .child(
                    text(if value.is_empty() {
                        "—".to_owned()
                    } else {
                        value.to_owned()
                    })
                    .font(TextStyle::new(p.px(11.5), 400.))
                    .color(if value.is_empty() { p.fg_muted } else { p.fg }),
                ),
        )
}

// ---------------------------------------------------------------------------------------------
// Command palette
// ---------------------------------------------------------------------------------------------
