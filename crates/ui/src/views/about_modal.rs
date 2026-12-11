//! About dialog: the application identity, version and the one in-app place that links out to
//! the published documentation, source, releases and issue tracker. It is deliberately static
//! (no daemon state), so it keeps working while the daemon is offline; the long-form manual lives
//! in `docs/` and on the project site instead of a second in-app copy.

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

/// One outbound link row in the About dialog.
struct AboutLink<'a> {
    glyph: &'a str,
    title: &'a str,
    description: &'a str,
    url: &'a str,
}

pub fn render_about_modal(ctx: &egui::Context, state: &mut GuiState) {
    let t = Tokens::get(ctx);
    let loc = state.loc();
    let is_open = state.show_about_modal;

    let modal_res = Modal::new("about-modal", is_open)
        .width_fraction(0.47)
        .height_fraction(0.64)
        .min_size(vec2(560.0, 500.0))
        .max_size(vec2(620.0, 508.0))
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

                            let links = [
                                AboutLink {
                                    glyph: egui_phosphor::regular::BOOK_OPEN,
                                    title: loc.about_docs_title,
                                    description: loc.about_docs_desc,
                                    url: DOCS_URL,
                                },
                                AboutLink {
                                    glyph: egui_phosphor::regular::GITHUB_LOGO,
                                    title: loc.about_github_title,
                                    description: loc.about_github_desc,
                                    url: GITHUB_URL,
                                },
                                AboutLink {
                                    glyph: egui_phosphor::regular::ROCKET,
                                    title: loc.about_releases_title,
                                    description: loc.about_releases_desc,
                                    url: RELEASES_URL,
                                },
                                AboutLink {
                                    glyph: egui_phosphor::regular::BUG,
                                    title: loc.about_bug_title,
                                    description: loc.about_bug_desc,
                                    url: ISSUES_URL,
                                },
                            ];
                            let last = links.len().saturating_sub(1);
                            for (index, link) in links.iter().enumerate() {
                                ui.spacing_mut().item_spacing.y =
                                    if index == 0 { 0.0 } else { 2.0 };
                                if link_row(ui, link, &t, index != last) {
                                    ui.ctx().open_url(egui::OpenUrl::same_tab(link.url));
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
        let version_text = loc.about_version.replace("{}", env!("CARGO_PKG_VERSION"));
        let version = compact_text(
            ui,
            &version_text,
            FontId::new(11.5, theme::mono()),
            t.muted,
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
        let painter = ui.painter();
        painter.galley(text_rect.min, name, t.ink_strong);
        painter.galley(
            pos2(text_rect.left(), text_rect.top() + 30.0),
            version,
            t.muted,
        );
        painter.galley(
            pos2(text_rect.left(), text_rect.top() + 47.0),
            tagline,
            t.ink,
        );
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

/// One full-width link card: icon, title, description and the external-link arrow.
fn link_row(ui: &mut Ui, link: &AboutLink<'_>, t: &Tokens, separator: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, link.title));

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
        link.glyph,
        FontId::new(18.0, theme::phosphor()),
        if hovered { t.accent_ink } else { t.muted },
    );
    ui.painter().text(
        pos2(rect.left() + 40.0, rect.center().y - 8.0),
        Align2::LEFT_CENTER,
        link.title,
        FontId::new(13.0, theme::semibold()),
        t.ink_strong,
    );
    ui.painter().text(
        pos2(rect.left() + 40.0, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        link.description,
        FontId::new(11.5, egui::FontFamily::Proportional),
        t.muted,
    );
    ui.painter().text(
        pos2(rect.right() - 16.0, rect.center().y),
        Align2::RIGHT_CENTER,
        egui_phosphor::regular::ARROW_SQUARE_OUT,
        FontId::new(13.0, theme::phosphor()),
        if hovered { t.accent_ink } else { t.faint },
    );

    resp.clicked()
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
    /// keeps working when the daemon is offline, and every link and credit label must be painted.
    #[test]
    fn renders_static_links_without_daemon_state() {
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
