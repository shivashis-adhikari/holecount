use tauri::menu::{AboutMetadata, IsMenuItem, Menu, MenuItem, PredefinedMenuItem as Usual, Submenu};
use tauri::{AppHandle, Result, Wry};

/// An item's id is what the page hears: a view, "home" or "settings".
pub fn set(app: &AppHandle) -> Result<()> {
    let item = |text, id: &str, keys| MenuItem::with_id(app, id, text, true, Some(keys));
    let menu = |text, items: &[&dyn IsMenuItem<Wry>]| Submenu::with_items(app, text, true, items);
    let line = Usual::separator(app)?;
    let bar = Menu::with_items(app, &[
        &menu("Holecount", &[
            &Usual::about(app, None, Some(AboutMetadata::default()))?, &line, &item("Settings…", "settings", "Cmd+,")?, &line, &Usual::services(app, None)?, &line,
            &Usual::hide(app, None)?, &Usual::hide_others(app, None)?, &Usual::show_all(app, None)?, &line, &Usual::quit(app, None)?,
        ])?,
        &menu("File", &[&item("Projects", "home", "Cmd+0")?, &line, &Usual::close_window(app, None)?])?,
        &menu("Edit", &[&Usual::undo(app, None)?, &Usual::redo(app, None)?, &line, &Usual::cut(app, None)?, &Usual::copy(app, None)?, &Usual::paste(app, None)?, &Usual::select_all(app, None)?])?,
        &menu("View", &[&item("Chat", "chat", "Cmd+1")?, &item("Files", "files", "Cmd+2")?, &item("Transcripts", "talk", "Cmd+3")?, &item("Themes", "themes", "Cmd+4")?, &item("Tables", "tables", "Cmd+5")?, &item("Report", "report", "Cmd+6")?, &line, &Usual::fullscreen(app, None)?])?,
        &menu("Window", &[&Usual::minimize(app, None)?, &Usual::maximize(app, None)?])?,
    ])?;
    app.set_menu(bar).map(|_| ())
}
