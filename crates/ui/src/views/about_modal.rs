//! About dialog: the application identity, version and the one in-app place that links out to the
//! published documentation, source, releases and issue tracker and opens the configuration
//! folder. It renders no daemon state, so it keeps working while the daemon is offline; the
//! long-form manual lives in `docs/` and on the project site instead of a second in-app copy.
//! Opening the dialog starts the automatic update check, and a release the client already knows
//! about is named on the version line.

use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Ui};

use crate::components::modal::{render_modal_header, Modal, ModalHeader};
use crate::components::widgets;
use crate::state::GuiState;
use crate::theme::{self, Tokens};
use synector_core::i18n::Strings;

/// The published user documentation. The site is the canonical end-user entry point; the
/// repository docs stay for contributors and are reachable through the GitHub link.
const DOCS_URL: &str = concat!(env!("CARGO_PKG_HOMEPAGE"), "docs/index.html");
const GITHUB_URL: &str = env!("CARGO_PKG_REPOSITORY");
const RELEASES_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");
const ISSUES_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new/choose");
const AUTHOR_URL: &str = "https://github.com/psyattack";
const CONTRIBUTORS_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/graphs/contributors");
const LICENSE_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/LICENSE");
const THIRD_PARTY_URL: &str = concat!(
    env!("CARGO_PKG_REPOSITORY"),
    "/blob/main/THIRD_PARTY_NOTICES.md"
);

/// Where an About row sends the user when it is activated.
#[derive(Clone, Copy)]
enum AboutTarget<'a> {
    /// An outbound link, opened in the default browser.
    Url(&'a str),
    /// The local data and configuration directory.
    ConfigFolder,
}

/// One row in the About dialog's resources block.
struct AboutRow<'a> {
    glyph: &'a str,
    title: &'a str,
    description: &'a str,
    /// Trailing glyph: the external-link arrow for a URL and the action's own glyph for a local
    /// action, so the row never claims that a folder leaves the application.
    trailing_glyph: &'a str,
    target: AboutTarget<'a>,
}

pub fn render_about_modal(ctx: &egui::Context, state: &mut GuiState) {
    let t = Tokens::get(ctx);
    let loc = state.loc();
    let is_open = state.show_about_modal;

    let modal_res = Modal::new("about-modal", is_open)
        .width_fraction(0.52)
        .height_fraction(0.78)
        .min_size(vec2(600.0, 520.0))
        .max_size(vec2(700.0, 660.0))
        .header_height(56.0)
        .header_sunken(true)
        .show(ctx, &t, |frame| {
            frame.header(|ui, close_req| {
                render_modal_header(
                    ui,
                    close_req,
                    &t,
                    ModalHeader {
                        glyph: Some(egui_phosphor::regular::INFO),
                        glyph_size: 16.0,
                        close_tip: loc.modal_tip_dismiss,
                        left_pad: 20.0,
                        glyph_pad: 10.0,
                        right_pad: 20.0,
                        item_spacing_x: Some(10.0),
                    },
                    |ui| {
                        widgets::hud(ui, loc.about_title, t.ink_strong);
                    },
                    |_| {},
                );
            });

            frame.body(|ui| {
                let body = ui.max_rect().shrink2(vec2(24.0, 18.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                    ui.set_width(body.width());
                    ui.set_height(body.height());
                    egui::ScrollArea::vertical()
                        .id_salt("about_scroll")
                        .auto_shrink([false, false])
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 0.0;

                            render_hero(ui, state, &t, loc);
                            ui.add_space(6.0);
                            divider(ui, &t);
                            ui.add_space(10.0);
                            widgets::hud(ui, loc.about_links_section, t.muted);
                            ui.add_space(6.0);

                            let rows = [
                                AboutRow {
                                    glyph: egui_phosphor::regular::BOOK_OPEN,
                                    title: loc.about_docs_title,
                                    description: loc.about_docs_desc,
                                    trailing_glyph: egui_phosphor::regular::ARROW_SQUARE_OUT,
                                    target: AboutTarget::Url(DOCS_URL),
                                },
                                AboutRow {
                                    glyph: egui_phosphor::regular::GITHUB_LOGO,
                                    title: loc.about_github_title,
                                    description: loc.about_github_desc,
                                    trailing_glyph: egui_phosphor::regular::ARROW_SQUARE_OUT,
                                    target: AboutTarget::Url(GITHUB_URL),
                                },
                                AboutRow {
                                    glyph: egui_phosphor::regular::ROCKET,
                                    title: loc.about_releases_title,
                                    description: loc.about_releases_desc,
                                    trailing_glyph: egui_phosphor::regular::ARROW_SQUARE_OUT,
                                    target: AboutTarget::Url(RELEASES_URL),
                                },
                                AboutRow {
                                    glyph: egui_phosphor::regular::BUG,
                                    title: loc.about_bug_title,
                                    description: loc.about_bug_desc,
                                    trailing_glyph: egui_phosphor::regular::ARROW_SQUARE_OUT,
                                    target: AboutTarget::Url(ISSUES_URL),
                                },
                                // The only local action in the block: it opens the data directory
                                // and therefore carries an enter arrow instead of the external-link
                                // glyph the URL rows use.
                                AboutRow {
                                    glyph: egui_phosphor::regular::FOLDER_OPEN,
                                    title: loc.about_data_folder_title,
                                    description: loc.about_data_folder_desc,
                                    trailing_glyph: egui_phosphor::regular::ARROW_RIGHT,
                                    target: AboutTarget::ConfigFolder,
                                },
                            ];
                            let last = rows.len().saturating_sub(1);
                            for (index, row) in rows.iter().enumerate() {
                                ui.spacing_mut().item_spacing.y =
                                    if index == 0 { 0.0 } else { 2.0 };
                                if link_row(ui, row, &t, index != last) {
                                    match row.target {
                                        AboutTarget::Url(url) => {
                                            ui.ctx().open_url(egui::OpenUrl::same_tab(url))
                                        }
                                        AboutTarget::ConfigFolder => open_config_folder(),
                                    }
                                }
                            }

                            ui.add_space(10.0);
                            divider(ui, &t);
                            ui.add_space(10.0);
                            widgets::hud(ui, loc.about_credits_section, t.muted);
                            ui.add_space(6.0);
                            render_credits(ui, &t, loc);
                        });
                });
            });
        });

    if let Some(res) = modal_res {
        if res.close_requested {
            state.show_about_modal = false;
        }
    }
}

/// Identity block: the embedded app icon, the product name, version and the tagline. The text is
/// laid out and painted at fixed offsets instead of stacked labels: the label layout adds its own
/// line box and inter-widget spacing, which made this block unnecessarily tall.
fn render_hero(ui: &mut Ui, state: &mut GuiState, t: &Tokens, loc: &Strings) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;

        let logo_size = 64.0;
        let (logo_rect, _) = ui.allocate_exact_size(vec2(logo_size, logo_size), Sense::hover());
        if let Some(texture) = state.icon_cache.get_app_icon(ui.ctx()) {
            ui.painter().image(
                texture.id(),
                logo_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            ui.painter()
                .rect_filled(logo_rect, t.card_corner(), t.sunken);
            ui.painter().text(
                logo_rect.center(),
                Align2::CENTER_CENTER,
                egui_phosphor::regular::APP_WINDOW,
                FontId::new(24.0, theme::phosphor()),
                t.muted,
            );
        }

        let text_width = ui.available_width().max(80.0);
        let name = compact_text(
            ui,
            synector_platform::autorun::APP_NAME,
            FontId::new(24.0, theme::display()),
            t.ink_strong,
            26.0,
            None,
        );
        let version = compact_text(
            ui,
            &loc.about_version.replace("{}", env!("CARGO_PKG_VERSION")),
            FontId::new(11.5, theme::mono()),
            t.muted,
            14.0,
            None,
        );
        // The same span after the version carries either the known release or the manual check.
        // A release hands over to the release-notes dialog; without one the text runs the check
        // itself, and "Checking…" is the in-flight state.
        let checking = state.is_checking_update;
        let (link_text, link_clickable) = match state.available_update.as_ref() {
            Some(info) => (loc.about_update_available.replace("{}", &info.version), true),
            None if checking => (loc.about_check_updates_checking.to_string(), false),
            None => (loc.about_check_updates.to_string(), true),
        };
        let link = compact_text(
            ui,
            &link_text,
            FontId::new(11.5, theme::mono()),
            if link_clickable { t.accent_ink } else { t.muted },
            14.0,
            None,
        );
        let tagline = compact_text(
            ui,
            loc.about_tagline,
            FontId::new(12.0, egui::FontFamily::Proportional),
            t.ink,
            15.0,
            Some(text_width),
        );

        let text_height = (47.0 + tagline.size().y).max(logo_size);
        let (text_rect, _) = ui.allocate_exact_size(vec2(text_width, text_height), Sense::hover());
        let version_pos = pos2(text_rect.left(), text_rect.top() + 30.0);
        let link_pos = pos2(version_pos.x + version.size().x, version_pos.y);
        let painter = ui.painter();
        painter.galley(text_rect.min, name, t.ink_strong);
        painter.galley(version_pos, version.clone(), t.muted);
        painter.galley(link_pos, link.clone(), if link_clickable { t.accent_ink } else { t.muted });
        painter.galley(
            pos2(text_rect.left(), text_rect.top() + 47.0),
            tagline,
            t.ink,
        );

        if link_clickable {
            // The catalog string carries the leading " · " separator. Start the hit area and the
            // underline on the first letter of the wording, not on the space before the dot.
            let text_start = link
                .rows
                .iter()
                .flat_map(|row| row.glyphs.iter())
                .find(|glyph| glyph.chr.is_alphanumeric())
                .map_or(0.0, |glyph| glyph.pos.x);
            let link_rect = Rect::from_min_max(
                pos2(link_pos.x + text_start, link_pos.y),
                link_pos + link.size(),
            );
            let response = ui
                .interact(
                    link_rect.expand2(vec2(2.0, 1.0)),
                    ui.scope_id().with("about-update-link"),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Link, true, link.text())
            });
            if response.hovered() {
                ui.painter().hline(
                    link_rect.x_range(),
                    link_rect.bottom(),
                    egui::Stroke::new(1.0, t.accent_ink),
                );
            }
            if response.clicked() {
                if state.available_update.is_some() {
                    // The release-notes dialog owns the install and the GitHub link; leaving
                    // About open would stack two modals, so the click hands over to it.
                    state.show_about_modal = false;
                    state.show_changelog_modal = true;
                } else {
                    state.check_updates_manually();
                }
            }
        }
    });
}

/// Lays out one line with an explicit line height. The stock galley height includes the font's
/// full line box (noticeably larger than the glyphs), which is what kept the old stacked-label
/// hero and credit rows apart; a `LayoutJob` line height removes that leading exactly.
fn compact_text(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    line_height: f32,
    wrap_width: Option<f32>,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    if let Some(width) = wrap_width {
        job.wrap.max_width = width;
    }
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: font,
            color,
            line_height: Some(line_height),
            ..Default::default()
        },
    );
    ui.painter().layout_job(job)
}

/// One full-width row: icon, title, description and the glyph that names its action — the
/// external-link arrow for a URL and the action's own glyph for the configuration folder.
fn link_row(ui: &mut Ui, row: &AboutRow<'_>, t: &Tokens, separator: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, row.title));

    let hovered = resp.hovered();
    if hovered {
        ui.painter().rect_filled(rect, t.control_corner(), t.sunken);
    }
    if separator {
        ui.painter()
            .hline(rect.x_range(), rect.bottom() + 0.5, t.hairline());
    }

    ui.painter().text(
        pos2(rect.left() + 18.0, rect.center().y),
        Align2::CENTER_CENTER,
        row.glyph,
        FontId::new(18.0, theme::phosphor()),
        if hovered { t.accent_ink } else { t.muted },
    );
    ui.painter().text(
        pos2(rect.left() + 40.0, rect.center().y - 8.0),
        Align2::LEFT_CENTER,
        row.title,
        FontId::new(13.0, theme::semibold()),
        t.ink_strong,
    );
    ui.painter().text(
        pos2(rect.left() + 40.0, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        row.description,
        FontId::new(11.5, egui::FontFamily::Proportional),
        t.muted,
    );
    ui.painter().text(
        pos2(rect.right() - 16.0, rect.center().y),
        Align2::RIGHT_CENTER,
        row.trailing_glyph,
        FontId::new(13.0, theme::phosphor()),
        if hovered { t.accent_ink } else { t.faint },
    );

    resp.clicked()
}

/// Opens the configuration directory in File Explorer. The dialog stays open; Explorer comes to
/// the front on its own.
fn open_config_folder() {
    let dir = synector_core::config::AppConfig::config_dir();
    if let Err(err) = std::process::Command::new("explorer").arg(&dir).spawn() {
        synector_core::logging::warn(
            "GUI",
            &format!("Failed to open the configuration folder: {err}"),
        );
    }
}

/// Author, contributors, license and third-party notices, drawn as compact text links so the
/// two credit rows take exactly one text line each.
fn render_credits(ui: &mut Ui, t: &Tokens, loc: &Strings) {
    // The credit rows are text links, not controls: the row height is the galley line, and a
    // small gap separates the two credit lines so they read as one block.
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.spacing_mut().interact_size.y = 15.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        credit_link(
            ui,
            &loc.about_developer.replace("{}", env!("CARGO_PKG_AUTHORS")),
            t.ink,
            AUTHOR_URL,
            t,
        );
        credit_link(ui, loc.about_contributors, t.muted, CONTRIBUTORS_URL, t);
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        credit_link(ui, loc.about_license, t.muted, LICENSE_URL, t);
        credit_link(ui, loc.about_third_party, t.muted, THIRD_PARTY_URL, t);
    });
}

/// A text-only external link: the galley is allocated at its exact size, so no widget minimum
/// height or label line box can reintroduce the spacing this block is trying to remove.
fn credit_link(ui: &mut Ui, text: &str, color: Color32, url: &str, t: &Tokens) {
    let galley = compact_text(
        ui,
        text,
        FontId::new(12.0, egui::FontFamily::Proportional),
        color,
        15.0,
        None,
    );
    let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, text));

    let fg = if resp.hovered() { t.accent_ink } else { color };
    ui.painter()
        .galley_with_override_text_color(rect.min, galley, fg);
    if resp.hovered() {
        ui.painter()
            .hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, fg));
    }
    if resp.clicked() {
        ui.ctx().open_url(egui::OpenUrl::same_tab(url));
    }
}

fn divider(ui: &mut Ui, t: &Tokens) {
    let y = ui.cursor().top();
    ui.painter()
        .hline(ui.available_rect_before_wrap().x_range(), y, t.hairline());
    ui.add_space(1.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;
    use egui::{pos2, vec2, Rect};
    use synector_core::i18n::{self, Language};

    /// A release the client already knows about, for the version-line tests.
    fn release_info() -> synector_core::ipc::ReleaseInfo {
        synector_core::ipc::ReleaseInfo {
            version: "9.9.9".into(),
            tag_name: "v9.9.9".into(),
            name: "v9.9.9".into(),
            body: String::new(),
            html_url: "http://example.com".into(),
            portable: None,
            installer: None,
        }
    }

    fn collect_text(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_string()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect_text(shape, out)),
            _ => {}
        }
    }

    fn collect_text_positions(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
        match shape {
            egui::Shape::Text(text) => out.push((text.galley.text().to_string(), text.pos)),
            egui::Shape::Vec(shapes) => shapes
                .iter()
                .for_each(|shape| collect_text_positions(shape, out)),
            _ => {}
        }
    }

    /// The hero and the credit rows must stay tight: these blocks used to inherit label line
    /// boxes and widget minimum heights, which pushed every row apart. The platform label and
    /// the copyright line were removed from the dialog entirely.
    #[test]
    fn keeps_the_hero_and_credit_rows_compact() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut state = GuiState::new();
        state.show_about_modal = true;
        let loc = i18n::get(Language::English);

        let mut output = None;
        for time in [0.0, 0.1] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        pos2(0.0, 0.0),
                        vec2(1180.0, 760.0),
                    )),
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| render_about_modal(ctx, &mut state),
            );
            frame.textures_delta.clear();
            output = Some(frame);
        }

        let mut texts = Vec::new();
        for clipped in &output.expect("two frames were rendered").shapes {
            collect_text_positions(&clipped.shape, &mut texts);
        }
        let y = |needle: &str| -> f32 {
            texts
                .iter()
                .find(|(text, _)| text == needle)
                .map(|(_, pos)| pos.y)
                .unwrap_or_else(|| panic!("{needle} is painted"))
        };

        let name_y = y(synector_platform::autorun::APP_NAME);
        let version_y = y(&loc.about_version.replace("{}", env!("CARGO_PKG_VERSION")));
        let tagline_y = y(loc.about_tagline);
        let developer_y = y(&loc.about_developer.replace("{}", env!("CARGO_PKG_AUTHORS")));
        let license_y = y(loc.about_license);

        assert!(
            version_y - name_y <= 31.0,
            "the name and version lines must stay tight: {name_y} -> {version_y}"
        );
        assert!(
            tagline_y - version_y <= 18.0,
            "the version and tagline lines must stay tight: {version_y} -> {tagline_y}"
        );
        assert!(
            license_y - developer_y <= 20.0,
            "the two credit rows must stay tight: {developer_y} -> {license_y}"
        );
        assert!(
            !texts.iter().any(|(text, _)| text.contains('©')),
            "the copyright line must not be drawn"
        );
        assert!(
            !texts.iter().any(|(text, _)| text.contains("Windows x64")),
            "the platform label must not be drawn"
        );
    }

    /// The About dialog must render without the daemon state: it is the one help surface that
    /// keeps working when the daemon is offline, and every link, the configuration-folder row and
    /// every credit label must be painted.
    #[test]
    fn renders_about_rows_without_daemon_state() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut state = GuiState::new();
        state.show_about_modal = true;
        let loc = i18n::get(Language::English);

        let mut output = None;
        for time in [0.0, 0.1] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 760.0))),
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| render_about_modal(ctx, &mut state),
            );
            frame.textures_delta.clear();
            output = Some(frame);
        }

        let mut texts = Vec::new();
        for clipped in &output.expect("two frames were rendered").shapes {
            collect_text(&clipped.shape, &mut texts);
        }
        for expected in [
            loc.about_title,
            loc.about_docs_title,
            loc.about_github_title,
            loc.about_releases_title,
            loc.about_bug_title,
            loc.about_data_folder_title,
            loc.about_check_updates,
            loc.about_credits_section,
            loc.about_license,
            loc.about_third_party,
        ] {
            assert!(
                texts.iter().any(|text| text == expected),
                "the About dialog must paint `{expected}`: {texts:?}"
            );
        }
        assert!(
            texts
                .iter()
                .any(|text| text.contains(env!("CARGO_PKG_VERSION"))),
            "the version must be shown: {texts:?}"
        );
        assert!(
            state.show_about_modal,
            "the dialog stays open while rendering"
        );
    }

    /// While the manual check runs, the same span reports it and is not clickable.
    #[test]
    fn the_version_line_reports_a_running_check() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut state = GuiState::new();
        state.show_about_modal = true;
        state.is_checking_update = true;
        let loc = i18n::get(Language::English);

        let mut output = None;
        for time in [0.0, 0.1] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 760.0))),
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| render_about_modal(ctx, &mut state),
            );
            frame.textures_delta.clear();
            output = Some(frame);
        }

        let mut texts = Vec::new();
        for clipped in &output.expect("two frames were rendered").shapes {
            collect_text(&clipped.shape, &mut texts);
        }
        assert!(
            texts.iter().any(|text| text == loc.about_check_updates_checking),
            "the in-flight state must be painted: {texts:?}"
        );
        assert!(
            !texts.iter().any(|text| text == loc.about_check_updates),
            "the idle check wording must give way to the in-flight state"
        );
    }

    /// A known release is named after the running version as its own span; the wording and the
    /// separator come from the catalog, so both languages format it themselves.
    #[test]
    fn the_version_line_names_an_available_release() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut state = GuiState::new();
        state.show_about_modal = true;
        state.available_update = Some(release_info());
        let loc = i18n::get(Language::English);
        let version = loc.about_version.replace("{}", env!("CARGO_PKG_VERSION"));
        let update = loc.about_update_available.replace("{}", "9.9.9");

        let mut output = None;
        for time in [0.0, 0.1] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 760.0))),
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| render_about_modal(ctx, &mut state),
            );
            frame.textures_delta.clear();
            output = Some(frame);
        }

        let mut texts = Vec::new();
        for clipped in &output.expect("two frames were rendered").shapes {
            collect_text(&clipped.shape, &mut texts);
        }
        for expected in [&version, &update] {
            assert!(
                texts.iter().any(|text| text == expected),
                "the version line must paint `{expected}`: {texts:?}"
            );
        }
    }

    /// Clicking the offered release hands over to the release-notes dialog instead of stacking
    /// two modals.
    #[test]
    fn clicking_the_available_release_opens_the_release_notes() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut state = GuiState::new();
        state.show_about_modal = true;
        state.available_update = Some(release_info());
        let loc = i18n::get(Language::English);

        let mut output = None;
        for time in [0.0, 0.1, 0.2] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 760.0))),
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| render_about_modal(ctx, &mut state),
            );
            frame.textures_delta.clear();
            output = Some(frame);
        }

        let mut texts = Vec::new();
        for clipped in &output.expect("the dialog settles").shapes {
            collect_text_positions(&clipped.shape, &mut texts);
        }
        let suffix = loc.about_update_available.replace("{}", "9.9.9");
        let suffix_pos = texts
            .iter()
            .find(|(text, _)| text == &suffix)
            .map(|(_, pos)| *pos)
            .expect("the available-release span is painted");
        let click = pos2(suffix_pos.x + 30.0, suffix_pos.y + 5.0);

        let pointer = |pressed| egui::Event::PointerButton {
            pos: click,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };

        for (time, events) in [
            (
                0.3,
                vec![egui::Event::PointerMoved(click), pointer(true)],
            ),
            (0.4, vec![pointer(false)]),
        ] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 760.0))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| render_about_modal(ctx, &mut state),
            );
            frame.textures_delta.clear();
        }

        assert!(
            !state.show_about_modal,
            "the About dialog must close when its release link is taken"
        );
        assert!(
            state.show_changelog_modal,
            "the release-notes dialog must open from the About version line"
        );
    }

    /// A click on a link row must reach egui's output as an `OpenUrl` command; the platform
    /// integration (`eframe/links`) is what turns that command into a browser launch.
    #[test]
    fn link_rows_emit_an_open_url_command() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut state = GuiState::new();
        state.show_about_modal = true;
        let loc = i18n::get(Language::English);

        let mut output = None;
        for time in [0.0, 0.1, 0.2] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        pos2(0.0, 0.0),
                        vec2(1180.0, 760.0),
                    )),
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| render_about_modal(ctx, &mut state),
            );
            frame.textures_delta.clear();
            output = Some(frame);
        }

        let mut texts = Vec::new();
        for clipped in &output.expect("the dialog settles").shapes {
            collect_text_positions(&clipped.shape, &mut texts);
        }
        let title_pos = texts
            .iter()
            .find(|(text, _)| text == loc.about_docs_title)
            .map(|(_, pos)| *pos)
            .expect("the documentation link title is painted");
        let click = pos2(title_pos.x + 20.0, title_pos.y + 8.0);

        let pointer = |pressed| egui::Event::PointerButton {
            pos: click,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };

        let mut commands = Vec::new();
        for (time, events) in [
            (
                0.3,
                vec![egui::Event::PointerMoved(click), pointer(true)],
            ),
            (0.4, vec![pointer(false)]),
        ] {
            let frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        pos2(0.0, 0.0),
                        vec2(1180.0, 760.0),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| render_about_modal(ctx, &mut state),
            );
            commands.extend(frame.platform_output.commands);
        }

        assert!(
            commands.iter().any(|command| matches!(
                command,
                egui::OutputCommand::OpenUrl(url) if url.url == DOCS_URL
            )),
            "clicking the documentation row must emit OpenUrl: {commands:?}"
        );
    }
}
