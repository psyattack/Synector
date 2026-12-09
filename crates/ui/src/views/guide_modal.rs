//! GitBook-style dual-pane documentation and editor guide modal.
//! Provides comprehensive architectural documentation, shortcuts,
//! trigger/action deep-dive, token reference, output piping, and recipes.

use egui::{pos2, vec2, Rect, RichText, Sense, Stroke, Ui};
use crate::components::modal::{render_modal_header, Modal, ModalHeader};
use crate::components::widgets;
use crate::state::GuiState;
use crate::theme::{self, Tokens};
use synector_core::i18n::Language;

#[derive(Clone, Copy, PartialEq, Eq)]
enum GuideTopic {
    Architecture,
    Shortcuts,
    Triggers,
    Actions,
    Tokens,
    OutputPiping,
    Recipes,
}

impl GuideTopic {
    fn all() -> &'static [GuideTopic] {
        &[
            GuideTopic::Architecture,
            GuideTopic::Shortcuts,
            GuideTopic::Triggers,
            GuideTopic::Actions,
            GuideTopic::Tokens,
            GuideTopic::OutputPiping,
            GuideTopic::Recipes,
        ]
    }

    /// Sidebar chapter title. Chrome, so it comes from `Strings`; the chapter bodies below keep
    /// their `if lang == Language::Russian { ... } else { ... }` prose branches.
    fn title(&self, loc: &synector_core::i18n::Strings) -> &'static str {
        match self {
            GuideTopic::Architecture => loc.guide_topic_architecture,
            GuideTopic::Shortcuts => loc.guide_topic_shortcuts,
            GuideTopic::Triggers => loc.guide_topic_triggers,
            GuideTopic::Actions => loc.guide_topic_actions,
            GuideTopic::Tokens => loc.guide_topic_tokens,
            GuideTopic::OutputPiping => loc.guide_topic_output_piping,
            GuideTopic::Recipes => loc.guide_topic_recipes,
        }
    }

    fn glyph(&self) -> &'static str {
        match self {
            GuideTopic::Architecture => egui_phosphor::regular::TREE_STRUCTURE,
            GuideTopic::Shortcuts => egui_phosphor::regular::COMMAND,
            GuideTopic::Triggers => egui_phosphor::regular::LIGHTNING,
            GuideTopic::Actions => egui_phosphor::regular::PLAY_CIRCLE,
            GuideTopic::Tokens => egui_phosphor::regular::CODE,
            GuideTopic::OutputPiping => egui_phosphor::regular::ARROWS_LEFT_RIGHT,
            GuideTopic::Recipes => egui_phosphor::regular::LIGHTBULB,
        }
    }
}

/// Resolves the stored chapter index through [`GuideTopic::all`] — the same list the sidebar
/// enumerates — so inserting or reordering a topic cannot silently render a different chapter.
/// An out-of-range index falls back to the first chapter.
fn selected_topic(index: usize) -> GuideTopic {
    GuideTopic::all()
        .get(index)
        .copied()
        .unwrap_or(GuideTopic::Architecture)
}

pub fn render_guide_modal(ctx: &egui::Context, state: &mut GuiState) {
    let is_open = state.show_guide_modal;
    let t = Tokens::get(ctx);
    let lang = state.language;
    let loc = state.loc();

    let modal_res = Modal::new("guide-modal", is_open)
        .width_fraction(0.86)
        .height_fraction(0.84)
        .min_size(vec2(800.0, 520.0))
        .max_size(vec2(1120.0, 780.0))
        .header_height(48.0)
        .header_sunken(true)
        .show(ctx, &t, |frame| {
            // --- 1. HEADER ZONE ---
            frame.header(|ui, close_req| {
                render_modal_header(
                    ui,
                    close_req,
                    &t,
                    ModalHeader {
                        glyph: Some(egui_phosphor::regular::BOOK_OPEN),
                        glyph_size: 18.0,
                        close_tip: loc.macro_studio_close_tip,
                        left_pad: 20.0,
                        glyph_pad: 8.0,
                        right_pad: 16.0,
                        item_spacing_x: None,
                    },
                    |ui| { widgets::eyebrow(ui, loc.guide_eyebrow, loc.guide_eyebrow_sub); },
                    |_| {},
                );
            });

            // --- 2. DUAL-PANE BODY ZONE ---
            frame.body(|ui| {
                let body_rect = ui.max_rect();
                let sidebar_w = 230.0;
                let sidebar_rect = Rect::from_min_size(body_rect.min, vec2(sidebar_w, body_rect.height()));
                let content_rect = Rect::from_min_max(
                    pos2(sidebar_rect.right() + 1.0, body_rect.top()),
                    body_rect.max,
                );

                // Divider line between sidebar and content
                let v_divider = Rect::from_min_max(
                    pos2(sidebar_rect.right(), body_rect.top() + 1.0),
                    pos2(sidebar_rect.right() + 1.0, body_rect.bottom() - 1.0),
                );
                ui.painter().rect_filled(v_divider, t.inset_corner(), t.hairline().color);

                // Left Sidebar (Table of Contents)
                ui.scope_builder(egui::UiBuilder::new().max_rect(sidebar_rect), |ui| {
                    egui::Frame::new()
                        .fill(t.bg)
                        .inner_margin(egui::Margin { left: 10, right: 10, top: 12, bottom: 12 })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 3.0;

                            widgets::hud(ui, loc.guide_chapters_hud, t.muted);
                            ui.add_space(4.0);

                            let topics = GuideTopic::all();
                            for (idx, topic) in topics.iter().enumerate() {
                                let is_active = state.guide_selected_topic == idx;
                                let title = topic.title(loc);
                                let glyph = topic.glyph();

                                let bg = if is_active { t.accent_ink.gamma_multiply(0.12) } else { egui::Color32::TRANSPARENT };
                                let fg = if is_active { t.accent_ink } else { t.muted };

                                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                                if resp.hovered() && !is_active {
                                    ui.painter().rect_filled(rect, t.control_corner(), t.sunken);
                                }
                                if is_active {
                                    ui.painter().rect_filled(rect, t.control_corner(), bg);
                                }

                                ui.painter().text(
                                    pos2(rect.left() + 10.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    glyph,
                                    egui::FontId::new(14.0, theme::phosphor()),
                                    fg,
                                );

                                ui.painter().text(
                                    pos2(rect.left() + 32.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    title,
                                    egui::FontId::new(12.5, theme::semibold()),
                                    fg,
                                );

                                if resp.clicked() && state.guide_selected_topic != idx {
                                    state.guide_selected_topic = idx;
                                    // A chapter is a page: flipping to it always starts at the top.
                                    state.guide_scroll_to_top = true;
                                }
                            }
                        });
                });

                // Right Content Area
                ui.scope_builder(egui::UiBuilder::new().max_rect(content_rect), |ui| {
                    egui::Frame::new()
                        .fill(t.bg)
                        .inner_margin(egui::Margin::symmetric(26, 20))
                        .show(ui, |ui| {
                            let mut scroll = egui::ScrollArea::vertical()
                                .id_salt("guide_content_scroll")
                                .auto_shrink([false, false])
                                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
                            if std::mem::take(&mut state.guide_scroll_to_top) {
                                scroll = scroll.vertical_scroll_offset(0.0);
                            }
                            scroll.show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 8.0;

                                // Resolve through the same list the sidebar enumerates, so
                                // reordering or inserting a topic cannot silently render a
                                // different chapter (the old hardcoded match fell through to
                                // Recipes).
                                let cur_topic = selected_topic(state.guide_selected_topic);

                                render_topic_content(ui, cur_topic, &t, lang);
                            });
                        });
                });
            });
        });

    if let Some(res) = modal_res {
        if res.close_requested {
            state.show_guide_modal = false;
        }
    }
}

fn render_topic_content(ui: &mut Ui, topic: GuideTopic, t: &Tokens, lang: Language) {
    match topic {
        GuideTopic::Architecture => render_architecture_guide(ui, t, lang),
        GuideTopic::Shortcuts => render_shortcuts_guide(ui, t, lang),
        GuideTopic::Triggers => render_triggers_guide(ui, t, lang),
        GuideTopic::Actions => render_actions_guide(ui, t, lang),
        GuideTopic::Tokens => render_tokens_guide(ui, t, lang),
        GuideTopic::OutputPiping => render_output_piping_guide(ui, t, lang),
        GuideTopic::Recipes => render_recipes_guide(ui, t, lang),
    }
}

// ----------------------------------------------------------------------------
// Helpers for GitBook-style formatting
// ----------------------------------------------------------------------------

fn doc_header(ui: &mut Ui, title: &str, t: &Tokens) {
    ui.add(
        egui::Label::new(
            RichText::new(title)
                .family(theme::display())
                .size(17.0)
                .color(t.ink_strong),
        )
        .wrap()
        .wrap_mode(egui::TextWrapMode::Wrap),
    );
    ui.add_space(3.0);
    ui.painter().hline(ui.available_rect_before_wrap().x_range(), ui.cursor().top() + 1.0, t.hairline());
    ui.add_space(6.0);
}

fn doc_section_title(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.add_space(6.0);
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .family(theme::semibold())
                .size(13.0)
                .color(t.ink_strong),
        )
        .wrap()
        .wrap_mode(egui::TextWrapMode::Wrap),
    );
    ui.add_space(2.0);
}

fn doc_paragraph(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.add(
        egui::Label::new(RichText::new(text).size(12.5).color(t.ink))
            .wrap()
            .wrap_mode(egui::TextWrapMode::Wrap),
    );
}

fn doc_callout(ui: &mut Ui, title: &str, body: &str, t: &Tokens, is_tip: bool) {
    let border_color = if is_tip { t.accent_ink } else { t.line_strong };
    let bg = t.sunken;

    ui.add_space(3.0);
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, border_color.gamma_multiply(0.35)))
        .corner_radius(t.inset_corner())
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let icon = if is_tip { egui_phosphor::regular::LIGHTBULB } else { egui_phosphor::regular::INFO };
                ui.label(
                    RichText::new(icon)
                        .font(egui::FontId::new(15.0, theme::phosphor()))
                        .color(border_color),
                );
                ui.label(RichText::new(title).family(theme::semibold()).size(13.0).color(t.ink_strong));
            });
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(RichText::new(body).size(12.0).color(t.ink))
                    .wrap()
                    .wrap_mode(egui::TextWrapMode::Wrap),
            );
        });
    ui.add_space(3.0);
}

fn doc_code_block(ui: &mut Ui, code: &str, t: &Tokens) {
    ui.add_space(3.0);
    egui::Frame::new()
        .fill(t.sunken)
        .stroke(t.hairline())
        .corner_radius(t.inset_corner())
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(code)
                        .family(theme::mono())
                        .size(11.5)
                        .color(t.accent_ink),
                )
                .wrap()
                .wrap_mode(egui::TextWrapMode::Wrap),
            );
        });
    ui.add_space(3.0);
}

fn doc_table_row(ui: &mut Ui, col1: &str, col2: &str, t: &Tokens) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let chip = RichText::new(col1).family(theme::mono_bold()).size(11.5).color(t.accent_ink);
        ui.label(chip);
        ui.label(RichText::new("—").color(t.muted));
        ui.add(
            egui::Label::new(RichText::new(col2).size(12.0).color(t.ink))
                .wrap()
                .wrap_mode(egui::TextWrapMode::Wrap),
        );
    });
}

// ----------------------------------------------------------------------------
// Chapter 01: Architecture
// ----------------------------------------------------------------------------
fn render_architecture_guide(ui: &mut Ui, t: &Tokens, lang: Language) {
    if lang == Language::Russian {
        doc_header(ui, "Концепция и Архитектура Правил", t);
        doc_paragraph(ui, "Synector работает на базе детерминированного асинхронного движка событий. Каждое правило (Rule) — это независимый контур со своим жизненным циклом.", t);

        doc_callout(
            ui,
            "Анатомия Правила",
            "1. Триггеры (Triggers) — один или несколько источников события (запуск процесса, фокус окна, таймер, горячая клавиша, файл или вебхук); любой из них запускает правило, а правило без триггеров запускается только вручную.\n\
             2. Предварительные Условия (Pre-conditions) — опциональная цепочка проверок (процесс, окно, время и дни недели, системные события, нагрузка CPU/RAM, файл или папка, активность другого правила) с логикой И / ИЛИ. Если условия не выполнены, запуск правила пропускается.\n\
             3. Actions Pipeline — единая последовательная цепочка шагов, исполняемых сверху вниз. Каждый триггер процесса выбирает «При запуске / При завершении» — какое событие запускает эту цепочку.",
            t,
            true,
        );

        ui.add_space(2.0);
        doc_section_title(ui, "Параметры контроля и защиты:", t);
        doc_table_row(ui, "Cooldown (сек)", "Минимальный интервал между повторными срабатываниями (защита от спама и циклов).", t);
        doc_table_row(ui, "Квота выполнений", "Ограничивает число запусков: за всё время (правило встаёт на паузу при исчерпании) либо за период — час, день, неделя, месяц или своё окно от первого запуска; периодическая квота после сброса счётчика продолжает работать.", t);
        doc_table_row(ui, "Остановка при ошибке", "Прерывание цепочки действий, если один из шагов завершился аварийно.", t);
        doc_table_row(ui, "Single Instance", "Правило срабатывает только для первого экземпляра при запуске и для последнего — при завершении; ресурсы с временем жизни until_trigger_process_exit ждут закрытия всех экземпляров.", t);
        doc_table_row(ui, "Скрытие иконки в трее (Stealth)", "Фоновый демон работает без значка в области уведомлений.", t);
        doc_table_row(ui, "Маскировка (PE Masking)", "Копия демона запускается как WindowsServiceHost.exe со стандартной иконкой Windows; в Диспетчере задач она выглядит как системный процесс.", t);
        doc_table_row(ui, "Test Rule / Step", "Проверка всей цепочки или отдельного шага прямо в редакторе без ожидания триггера.", t);
        doc_table_row(ui, "Backup & Sharing", "Экспорт и импорт правил в JSON, а также коды SYN1:, которые переносят связанные пресеты и оверлеи; импортированные правила создаются выключенными, дубликаты пропускаются.", t);
        doc_table_row(ui, "Теги и Сортировка", "Цветные теги с иконками, фильтрация списка, автоматическая сортировка и ручное перетаскивание карточек (Drag & Drop).", t);
        doc_table_row(ui, "Ярлыки (.lnk)", "Создание ярлыков Windows на рабочем столе для мгновенного прямого запуска правил из проводника или внешних лаунчеров.", t);
        doc_table_row(ui, "Библиотека Пресетов", "Сохранение и загрузка готовых пресетов оверлеев и макросов, открепление в кастомные копии и управление операциями.", t);

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Companion Mode (Сопровождение процесса)",
            "Если среди триггеров есть процесс, Synector отслеживает его PID и передаёт контекст в токены. Событие «При завершении» запускает ту же цепочку действий, поэтому общие условия, кулдаун и квота действуют и там. Start Process и оверлей с временем жизни until_trigger_process_exit доступны, только когда все триггеры правила — «При запуске», и закрываются вместе с основным процессом; until_run_end закрывает ресурс при завершении самого выполнения, а detach оставляет его.",
            t,
            false,
        );
    } else {
        doc_header(ui, "Concepts & Architecture", t);
        doc_paragraph(ui, "Synector operates on a deterministic, asynchronous event loop. Each rule is an autonomous pipeline with an isolated lifecycle.", t);

        doc_callout(
            ui,
            "Rule Anatomy",
            "1. Triggers — one or more origin events (process start, window focus, schedule, hotkey, file, or webhook); any of them starts the rule, and a rule with no triggers runs only on demand.\n\
             2. Pre-conditions — optional gating criteria (process running, active window focus, time range & days, system events, sustained CPU/RAM load, file or folder presence, another rule's activity) chained with AND / OR operators. If not met, execution is skipped.\n\
             3. Actions Pipeline — the rule's single ordered chain of steps, executed top-to-bottom. Each process trigger entry chooses On Process Start / On Process Exit to select which lifecycle event launches it.",
            t,
            true,
        );

        ui.add_space(2.0);
        doc_section_title(ui, "Execution Controls:", t);
        doc_table_row(ui, "Cooldown (sec)", "Minimum elapsed time before the rule can trigger again (prevents event flooding).", t);
        doc_table_row(ui, "Execution Quota", "Caps the number of runs: for the rule's lifetime (auto-pauses when spent) or per period — hour, day, week, month, or a custom window that starts with the first run. A periodic quota resumes by itself once the counter resets.", t);
        doc_table_row(ui, "Stop on Error", "Aborts pipeline execution immediately if any action reports a failure.", t);
        doc_table_row(ui, "Single Instance", "Fires only for the first instance on process start and for the last instance on process exit; host-lifetime resources wait until all instances have closed.", t);
        doc_table_row(ui, "Hide Tray Icon (Stealth)", "Runs the background daemon without a notification-area icon.", t);
        doc_table_row(ui, "PE Masking", "Runs a daemon copy as WindowsServiceHost.exe with the generic Windows icon, so Task Manager sees it as a system process.", t);
        doc_table_row(ui, "Test Rule / Step", "Test the full pipeline or single actions directly in the studio without waiting for real triggers.", t);
        doc_table_row(ui, "Backup & Sharing", "Export and import rules as JSON, or use SYN1: codes that bundle the referenced macro presets and overlays; imports are created disabled and duplicates are skipped.", t);
        doc_table_row(ui, "Tags & Reordering", "Custom colored tags with icons, tag filtering, multi-mode sorting, and precision drag-and-drop rule card reordering.", t);
        doc_table_row(ui, "Shortcuts (.lnk)", "Generate Windows desktop shortcuts for direct 1-click rule invocation from shell or external launchers.", t);
        doc_table_row(ui, "Template Presets", "Reusable Overlay and Macro preset libraries with detach support, quick operations (Run, Stop, Toggle), and runtime text updates.", t);

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Companion Mode",
            "With a Process trigger entry, Synector tracks the executable's PIDs and exposes them to tokens. The On Process Exit event runs the same action pipeline, so pre-conditions, cooldown and quota apply there too. Start Process steps and overlays with lifetime until_trigger_process_exit require every trigger of the rule to be an On Process Start entry and close together with the primary process; until_run_end releases the resource when the run ends, and detach leaves it running.",
            t,
            false,
        );
    }
}

// ----------------------------------------------------------------------------
// Chapter 02: Shortcuts & Recording
// ----------------------------------------------------------------------------
// Parity checklist for the two branches below: editor shortcuts (Ctrl+Z, Ctrl+Y /
// Ctrl+Shift+Z, F9, F10, Escape incl. cancelling an active Drag & Drop) and every capability
// listed in the table must appear in both languages (AUDIT U03-003).
fn render_shortcuts_guide(ui: &mut Ui, t: &Tokens, lang: Language) {
    if lang == Language::Russian {
        doc_header(ui, "Горячие Клавиши и Запись", t);
        doc_paragraph(ui, "В Synector встроен мощный движок истории изменений (Undo/Redo), глобальный аппаратный рекордер макросов и интерактивные редакторы.", t);

        doc_callout(
            ui,
            "Клавиатурные Сочетания Редактора",
            "• Ctrl + Z — Отмена последнего действия (Undo). Поддерживает историю до 50 снимков состояния. В развёрнутом редакторе скрипта (Script Modal) действует его собственная история текста: Ctrl+Z шагает по правкам скрипта, а не по правилу.\n\
             • Ctrl + Y или Ctrl + Shift + Z — Повтор отмененного действия (Redo).\n\
             • F9 — Старт / стоп аппаратной записи макроса; при открытой Студии макросов работает из любого окна Windows.\n\
             • F10 — Быстрый запуск пробного тестирования макроса (Test Run live).\n\
             • Escape — Мгновенная остановка записи макроса, отмена активного Drag & Drop или закрытие модальных окон.",
            t,
            true,
        );

        ui.add_space(2.0);
        doc_section_title(ui, "Студия Макросов (Macro Studio):", t);
        doc_paragraph(ui, "Единый шаг «Аппаратный Макрос» объединяет физические нажатия клавиш (KeyDown / KeyUp), управление кнопками мыши (MouseDown / MouseUp), ввод текста, паузы и плавные перемещения курсора. Нажатие F9 запускает низкоуровневый перехват Windows (WH_KEYBOARD_LL / WH_MOUSE_LL), фиксируя действия с фильтрами записи (клавиатура, клики, перемещения, колесо, задержки). Повторное нажатие F9 или Escape останавливает запись с подтверждающим звуковым сигналом.", t);

        ui.add_space(2.0);
        doc_section_title(ui, "Возможности Студии Макросов (Macro Studio):", t);
        doc_table_row(ui, "F9 / Кнопка Записи", "Низкоуровневая запись клавиатуры и мыши с гибкими фильтрами: клавиши, клики, курсор, колесо и паузы", t);
        doc_table_row(ui, "Drag & Drop со скроллом", "Изменение порядка шагов перетаскиванием; во время переноса работает колесико мыши и автоскролл у границ холста", t);
        doc_table_row(ui, "Группировка Движений", "Последовательные перемещения мыши без задержек автоматически объединяются в раскрываемую серию «A → B», сохраняя точную траекторию без захламления холста", t);
        doc_table_row(ui, "Хуманизация (Анти-бот)", "Полноценная анти-бот защита: Гауссово распределение пауз, микро-тремор, вариативность удержания клавиш, дисперсия кликов и естественные задержки", t);
        doc_table_row(ui, "Объединять нажатия", "Визуальное объединение связанных шагов (Зажатие + Пауза + Отпускание) в единые удобные карточки", t);
        doc_table_row(ui, "Бесконечный режим", "Непрерывное циклическое выполнение макроса; выключается повторным нажатием хоткея или отпусканием кнопки в Hold mode", t);
        doc_table_row(ui, "Захват Точки", "Инструмент захвата экранных координат: наведите мышь на экран и нажмите Space или Enter для фиксации", t);
        doc_table_row(ui, "Физические События", "Раздельные события зажатия (Down) и отпускания (Up) для клавиатуры и мыши", t);
        doc_table_row(ui, "Прокрутка Колеса", "Возможность записи и ручной вставки шагов прокрутки колесика мыши (+ Колесо)", t);
        doc_table_row(ui, "Дублирование и Удаление", "Быстрое клонирование шагов и удаление ненужных событий аккуратными значками без лишних рамок", t);
        doc_table_row(ui, "Повтор и Скорость", "Множитель скорости воспроизведения (0.1x – 10x) и цикл повторов макроса", t);
        doc_table_row(ui, "Повороты в 3D-Играх", "Запись и воспроизведение поворотов камеры в играх через Raw Input; дельта-импульсы ΔX/ΔY отправляются шагами примерно по 3 мс, переключение [КУРСОР] ↔ [ПОВОРОТ] кликом по бейджику", t);
        doc_table_row(ui, "Защита от Залипания", "При отмене макроса или отпускании хоткея движок мгновенно сбрасывает все физически зажатые клавиши и кнопки мыши", t);
        doc_table_row(ui, "DirectInput и ScanCodes", "Аппаратная симуляция скан-кодов с выдержкой нажатия не менее 30–35 мс, совместимая с играми и полноэкранными приложениями", t);
        doc_table_row(ui, "Безопасный Тест (F10)", "Запуск и остановка тестового прогона макроса на изолированном фоновом потоке без вылетов и зависаний", t);
    } else {
        doc_header(ui, "Keyboard Shortcuts & Recording", t);
        doc_paragraph(ui, "Synector features deep state history tracking (Undo/Redo), a global hardware macro recorder, and interactive studio editors.", t);

        doc_callout(
            ui,
            "Studio Editor Shortcuts",
            "• Ctrl + Z — Undo previous rule edit (supports up to 50 historical snapshots). The expanded script editor (Script Modal) keeps its own text history instead: Ctrl+Z steps through the script's own edits, not the rule's.\n\
             • Ctrl + Y or Ctrl + Shift + Z — Redo reverted modification.\n\
             • F9 — Start / Stop hardware macro recording; while Macro Studio is open it works from any window.\n\
             • F10 — Start / Stop live safe test run of the macro sequence.\n\
             • Escape — Immediately stops recording, cancels active Drag & Drop, or closes modal window.",
            t,
            true,
        );

        ui.add_space(2.0);
        doc_section_title(ui, "Macro Studio & Timeline:", t);
        doc_paragraph(ui, "The unified «Hardware Macro» action unifies physical key presses (KeyDown / KeyUp), mouse buttons (MouseDown / MouseUp), plain text typing, delays, scroll wheel steps, and smooth cursor motion. Pressing F9 activates low-level Windows hooks (WH_KEYBOARD_LL / WH_MOUSE_LL), capturing events with selective filters (keys, clicks, cursor moves, scroll wheel, delays). Pressing F9 or Escape cleanly stops recording with an audio chime.", t);

        ui.add_space(2.0);
        doc_section_title(ui, "Macro Studio Capabilities:", t);
        doc_table_row(ui, "F9 / Record Button", "Low-level hardware recording with modular filters for keys, clicks, moves, wheel, and delays", t);
        doc_table_row(ui, "Drag & Drop with Scrolling", "Intuitive step reordering; supports mouse wheel scrolling and boundary auto-scrolling while dragging", t);
        doc_table_row(ui, "Stacked Move Sequences", "Sequential cursor movements without delays automatically stack into an expandable «A → B» group, preserving exact coordinates without canvas clutter", t);
        doc_table_row(ui, "Humanize (Anti-Bot)", "Full anti-bot protection: Gaussian timing delays, micro-tremor, key hold variance, click dispersion, and natural hesitation", t);
        doc_table_row(ui, "Group", "Visually groups connected Down, Delay, and Up events into unified full-press cards", t);
        doc_table_row(ui, "Infinite Mode", "Continuous macro looping; stops via hotkey toggle or immediately upon release in Hold mode", t);
        doc_table_row(ui, "Coordinate Picker", "Target position tool: hover anywhere on desktop and press Space or Enter to lock exact X/Y", t);
        doc_table_row(ui, "Physical Hardware Actions", "Separated Down / Up events for keys and mouse buttons matching real hardware physics", t);
        doc_table_row(ui, "Scroll Wheel", "Full support for capturing and manually adding mouse wheel scrolling steps (+ Wheel)", t);
        doc_table_row(ui, "Clone & Delete", "Clean ghost actions for fast duplication and deletion without clunky button outlines", t);
        doc_table_row(ui, "Repeat & Speed", "Playback speed multiplier (0.1x – 10x) and loop iteration repeat counts", t);
        doc_table_row(ui, "In-Game 3D Camera Turns", "Live capture and playback of camera rotation via Raw Input relative deltas; ΔX/ΔY pulses are sent roughly every 3 ms, with [MOVE] ↔ [TURN] toggled on the badge", t);
        doc_table_row(ui, "Anti-Stuck Key Safety", "Cancelling a macro or releasing a Hold hotkey immediately releases all simulated down keys and mouse buttons", t);
        doc_table_row(ui, "DirectInput ScanCodes", "Hardware scan-code simulation with frame-safe press durations of at least 30–35 ms for compatibility with games and full-screen engines", t);
        doc_table_row(ui, "Safe Test Run (F10)", "Toggle test execution on an isolated background thread without freezing or crashes", t);
    }
}

// ----------------------------------------------------------------------------
// Chapter 03: Triggers Deep-Dive
// ----------------------------------------------------------------------------
// Parity checklist for the two branches below: trigger categories, pre-condition catalog
// entries (including the file/folder extension filters), File Watcher events, resource
// thresholds and duration, webhook address and hotkey modes must appear in both languages
// (AUDIT U03-003).
fn render_triggers_guide(ui: &mut Ui, t: &Tokens, lang: Language) {
    if lang == Language::Russian {
        doc_header(ui, "Все Виды Триггеров", t);
        doc_paragraph(ui, "Триггеры определяют события, которые запускают правило; любой из них запускает одну и ту же цепочку действий. Добавить триггер можно в любой момент кнопкой внизу секции, а выбрать нужный — через встроенную Библиотеку Триггеров с мгновенным поиском по ключевым словам:", t);

        doc_table_row(ui, "PROCESSES", "Process — запуск или завершение .exe (событие выбирается в триггере) с режимами Exact / Wildcard / Regex и опцией Single Instance; Window — получение или потеря фокуса окном процесса.", t);
        doc_table_row(ui, "SCHEDULE & TIME", "Interval (каждые N секунд), Daily (время и выбранные дни недели), One-Shot (точная дата и время) и Monthly (заданный день месяца). У Daily, Monthly и One-Shot есть переключатель «Точное время»: пропущенный запуск не догоняется.", t);
        doc_table_row(ui, "SYSTEM & HARDWARE", "Global Hotkey (клавиши и кнопки мыши, Hold/repeat), Resource (порог CPU/RAM с выдержкой), File Watcher (папка или отдельный файл) и Webhook.", t);
        doc_table_row(ui, "EVENTS & LIFECYCLE", "Запуск и завершение Synector, блокировка/разблокировка сеанса, сон/пробуждение, питание от сети/батареи, простой/активность пользователя, подключение/отключение устройств, включение/выключение монитора и подключение/отключение сети.", t);

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Несколько Триггеров в Правиле",
            "Правило может нести любое число триггеров: между карточками стоит разделитель OR, и любой из них запускает весь конвейер. Логики AND/OR у триггеров нет — требование «только пока…» задаётся предусловиями. Кулдаун, квота и переключатель правила общие для всех входов, а правило без триггеров запускается только вручную: кнопкой Test Run, через --run-rule или вызовом из другого правила.",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Предварительные Условия (Каталог Условий)",
            "• Интерактивный каталог: быстрый выбор условий через библиотеку с категориями и полнотекстовым поиском.\n\
             • Доступные проверки: состояние процесса (запущен/закрыт), активность окна (в фокусе/в фоне), диапазон времени и дни недели, системные события (блокировка экрана, сон/пробуждение, питание от сети/аккумулятора, простой пользователя, состояние монитора, подключение оборудования, доступность сети), пороги нагрузки CPU/RAM, слежение за папкой или отдельным файлом с фильтрами по расширению, а также активность другого правила (выполняется ли его пайплайн прямо сейчас).\n\
             • Логика связывания: объединение операторами И (AND) и ИЛИ (OR) в любых сочетаниях.\n\
             • Тихий пропуск: при невыполнении условий запуск правила мягко пропускается без ошибок.",
            t,
            false,
        );

        doc_callout(
            ui,
            "File Watcher для папок и одиночных файлов",
            "File Watcher умеет следить как за целыми папками, так и за отдельным конкретным файлом. Отслеживаются события: On Created, On Modified, On Deleted.",
            t,
            false,
        );

        doc_callout(
            ui,
            "Resource Thresholds (Порог CPU и RAM)",
            "Позволяет отслеживать превышение процента CPU (%) или объема памяти RAM (MB) конкретным процессом. Правило срабатывает только если нагрузка удерживается дольше заданного времени в секундах.",
            t,
            false,
        );

        doc_callout(
            ui,
            "Webhook Trigger",
            "Локальный REST-сервер слушает вызовы по адресу http://127.0.0.1:48123/api/v1/trigger/<endpoint_id или id правила>. Отвечает JSON-статусом и совместим с Stream Deck, Home Assistant, curl и браузерными закладками.",
            t,
            false,
        );

        doc_callout(
            ui,
            "Глобальные Хоткеи и Режимы Работы",
            "• Поддержка клавиш и мыши: в качестве хоткея можно задавать любые клавиатурные сочетания, а также кнопки мыши: M4, M5, ПКМ, СКМ, ЛКМ.\n\
             • Обычный триггер: нажатие хоткея запускает выполнение правила, а повторное нажатие останавливает текущее выполнение или бесконечный макрос.\n\
             • Повторять в цикле (Repeat in loop): при обычном нажатии правило циклически повторяется до повторного нажатия хоткея.\n\
             • Режим Hold mode: правило непрерывно выполняется пока физически зажата клавиша или кнопка мыши, и мгновенно прерывается при ее отпускании.\n\
             • Повтор при удержании (repeat_while_held): в Hold mode пайплайн повторяется, пока клавиша или кнопка зажата, а в обычном режиме — до повторного нажатия. Каждая итерация проходит проверку квоты (max_executions). При отпускании все зажатые макросом кнопки сбрасываются мгновенно.\n\
             • Права Администратора: для перехвата хоткеев и эмуляции ввода в играх или программах, запущенных с повышенными привилегиями, Synector также должен быть запущен от имени администратора.",
            t,
            false,
        );
    } else {
        doc_header(ui, "Triggers Deep-Dive", t);
        doc_paragraph(ui, "Triggers define the events that start a rule; any of them starts the same action pipeline. Add an entry at any time with the button below the section and pick its kind from the built-in Trigger Catalog with instant search:", t);

        doc_table_row(ui, "PROCESSES", "Process — start or exit of an executable (the firing event is chosen in the trigger) with Exact / Wildcard / Regex matching and Single Instance; Window — a process window gains or loses focus.", t);
        doc_table_row(ui, "SCHEDULE & TIME", "Interval (every N seconds), Daily (time plus selected weekdays), One-Shot (exact date and time), and Monthly (selected day of month). Daily, Monthly and One-Shot also offer exact time: a run missed while the daemon was not running is skipped.", t);
        doc_table_row(ui, "SYSTEM & HARDWARE", "Global Hotkey (keys and mouse buttons with Hold/repeat), Resource (CPU/RAM threshold sustained for a duration), File Watcher (folder or single file), and Webhook.", t);
        doc_table_row(ui, "EVENTS & LIFECYCLE", "Synector startup and shutdown, session lock/unlock, sleep/resume, AC/battery power, user idle/active, device connect/disconnect, display on/off, and network connect/disconnect.", t);

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Several Triggers in One Rule",
            "A rule may carry any number of trigger entries: an OR separator sits between the cards and any of them starts the whole pipeline. There is no AND/OR logic between triggers — an \"only while ...\" requirement belongs to the pre-conditions. Cooldown, quota and the rule's enable switch are shared by every entry, and a rule without triggers runs only on demand: Test Run, --run-rule or a call from another rule.",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Rule Pre-conditions (Condition Catalog)",
            "• Interactive Catalog: browse and select pre-conditions from an organized catalog with instant keyword search.\n\
             • Environmental Checks: process state (running/closed), active window focus, time windows with days of week, system events (screen lock, sleep/wake, AC/battery, idle duration, display power, device plug & play, network connectivity), sustained CPU/RAM load thresholds, folder or file presence with extension filters, and another rule's pipeline activity.\n\
             • Flexible Logic: chain checks with AND / OR operators in any sequence.\n\
             • Silent Skip: when preconditions are not met, the rule quietly skips without errors.",
            t,
            false,
        );

        doc_callout(
            ui,
            "File Watcher for Directories and Single Files",
            "File Watcher monitors either entire directories or single specific files. Supported events: On Created, On Modified, On Deleted.",
            t,
            false,
        );

        doc_callout(
            ui,
            "Resource Thresholds (CPU & RAM)",
            "Monitors CPU usage (%) or Working Set memory (MB) of a target process. The rule executes only when the consumption exceeds limits continuously for the configured duration.",
            t,
            false,
        );

        doc_callout(
            ui,
            "Webhook Trigger",
            "Local REST server listens for calls at http://127.0.0.1:48123/api/v1/trigger/<endpoint_id or rule id>. It answers with a JSON status and works with Stream Deck, Home Assistant, curl, and browser bookmarks.",
            t,
            false,
        );

        doc_callout(
            ui,
            "Global Hotkeys & Execution Modes",
            "• Keyboard & Mouse Buttons: hotkey combinations support keyboard keys as well as mouse buttons: M4, M5, RMB, MMB, LMB.\n\
             • Standard Trigger: pressing the hotkey starts execution, and pressing it again cleanly stops active rules or infinite macros.\n\
             • Repeat in Loop: in toggle mode, repeats rule pipeline execution continuously until the hotkey is pressed again.\n\
             • Hold Mode: execution continues while the hotkey or mouse button is physically held down, and automatically terminates on release.\n\
             • Loop While Held (repeat_while_held): with Hold mode, repeats the pipeline while the key or button is held; without it, repeats until the hotkey is pressed again. Every iteration goes through the execution quota check, and released inputs are cleaned up.\n\
             • Admin Privileges: to trigger shortcuts or dispatch inputs in elevated games or tools, Synector must also be run as administrator.",
            t,
            false,
        );
    }
}

// ----------------------------------------------------------------------------
// Chapter 04: Actions Pipeline
// ----------------------------------------------------------------------------
fn render_actions_guide(ui: &mut Ui, t: &Tokens, lang: Language) {
    if lang == Language::Russian {
        doc_header(ui, "Пайплайн Действий", t);
        doc_paragraph(ui, "Actions Pipeline позволяет составлять цепочки из унифицированных и высокоточных действий:", t);

        doc_table_row(ui, "Launch / Kill Process", "Запуск со скрытием окна или от админа; завершение процессов с деревом потоков.", t);
        doc_table_row(ui, "Скрипты (PS / CMD / Lua)", "Единый шаг для PowerShell, CMD/Batch и встроенного Lua с передачей вывода в {PrevOutput}.", t);
        doc_table_row(ui, "Аппаратный Макрос", "Единый воркфлоу клавиатуры и мыши: зажатия, клики, перемещения, плавный ход, текст, паузы и запись по F9.", t);
        doc_table_row(ui, "Управление Звуком", "Единый контроллер громкости динамиков, микрофона и конкретных процессов (Mute, Set Volume, баланс L/R).", t);
        doc_table_row(ui, "Формат Аудио", "Переключение частоты дискретизации (до 192 кГц), разрядности (16-32 бит) и каналов (Stereo/Mono).", t);
        doc_table_row(ui, "Воспроизведение Звука", "Воспроизведение WAV через PlaySound, других форматов (MP3/WMA/M4A/OGG) через MCI или генерация тональных сигналов (Beep) с настраиваемой частотой.", t);
        doc_table_row(ui, "Устройство по Умолчанию", "Мгновенное переключение основного аудиовыхода или микрофона по имени устройства.", t);
        doc_table_row(ui, "Window & Display", "Управление окнами (свернуть/восстановить, скрыть/показать, прижать, TopMost), выбор целевого монитора, разрешение и Гц.", t);
        doc_table_row(ui, "Tuning & Firewall", "Изменение приоритета процессов, привязка к ядрам CPU (Affinity) и блокировка/переключение трафика в Windows Firewall.", t);
        doc_table_row(ui, "Очистка RAM (Trim)", "Сброс страниц памяти (Working Set) процесса обратно в систему с поддержкой мягких лимитов и пропуска активного окна.", t);
        doc_table_row(ui, "Discord Rich Presence", "Трансляция активности в Discord: статус игры/приложения, подробности, таймер, изображения и интерактивные кнопки с автосбросом.", t);
        doc_table_row(ui, "Архивация (Archive)", "Упаковка и распаковка Zip, Tar, Tar.gz, Tar.xz и 7z через встроенные средства; Rar требует установленного WinRAR (rar.exe) или unrar.exe.", t);
        doc_table_row(ui, "Файловые Операции", "Создание файлов/папок, копирование, переименование, удаление, запись и дозапись текста с поддержкой токенов контекста.", t);
        doc_table_row(ui, "HTTP Webhook (Outbound)", "Отправка исходящих REST-запросов (GET, POST, PUT, DELETE) с заголовками и телом.", t);
        doc_table_row(ui, "Power & System", "Схемы питания Windows; сон, выключение экрана, перезагрузка, выключение и блокировка рабочей станции.", t);
        doc_table_row(ui, "Экранный Оверлей (HUD)", "Автономный GPU-оверлей поверх окон и игр: прицелы, текст с токенами, интерактивные кнопки/слайдеры, графики, телеметрия (CPU/RAM/сеть/микрофон), таймеры и медиаплеер с защитой от захвата.", t);
        doc_table_row(ui, "Ожидание (Wait)", "Универсальная пауза: таймер задержки или ожидание событий (окно, процесс, хоткей, файл, запуск или остановка другого правила) с таймаутом и политикой прерывания.", t);
        doc_table_row(ui, "Проверка (Check)", "Валидация условий посередине цепочки (включая активность другого правила) с мягким завершением выполнения последующих шагов без ошибок.", t);
        doc_table_row(ui, "Всплывающие Уведомления", "Информационные toast-уведомления Windows с поддержкой токенов контекста.", t);
        doc_table_row(ui, "Управление Правилами", "Вызов пайплайна другого правила (с ожиданием завершения или без) и остановка его текущих выполнений без выключения самого правила.", t);
        doc_table_row(ui, "Ветвление (Если / Иначе)", "Динамическая проверка условий на лету с выполнением веток Если (THEN), Иначе Если (ELSE IF) и Иначе (ELSE).", t);

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Overlay Studio и Графические Оверлеи",
            "• Полнофункциональная Студия: модальный редактор с артбордом мониторов, каталогом элементов, панорамированием, масштабированием и историей Undo/Redo.\n\
             • Интерактивные Элементы: кнопки, тумблеры и слайдеры с привязкой действий (Mute, громкость, управление медиа, прозрачность, закрытие процессов).\n\
             • Системная Телеметрия: мониторинг CPU, RAM, сетевой скорости, заряда батареи и уровня микрофона в реальном времени.\n\
             • Графики и Таймеры: графики истории (линейные, с заливкой, гистограммы) и таймеры (часы, секундомер, обратный отсчет, аптайм).\n\
             • Гейминг и Медиа: кастомные прицелы (Crosshair), визуализаторы нажатий клавиш (WASD, стрелки), медиаплеер и векторные фигуры.\n\
             • Защита от захвата (Anti-Capture): режим WDA_EXCLUDEFROMCAPTURE гарантирует полную невидимость оверлея в OBS Studio, Discord стримах и скриншотах.\n\
             • Автономное окно и калибровка: отдельное легковесное окно с DWM-стилизацией, сквозным кликом, калибровкой из Студии (в этом режиме оверлей можно перетаскивать) и Lua API (syn.overlay_*).",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Единая Студия Макросов и Управление Мышью",
            "• Объединенный конвейер: любые комбинации физических нажатий клавиш, кнопок мыши, прокрутки колеса, набора текста, пауз и перемещений курсора.\n\
             • Интерактивная Студия: модальное окно с визуальным таймлайном, Drag & Drop сортировкой со скроллом колесиком и безопасным тестом (F10).\n\
             • Повороты Камеры в Играх (Relative Mode): воспроизведение импульсов смещения ΔX, ΔY шагами примерно по 3 мс для плавного движения камеры в 3D-играх.\n\
             • Плавность и Органика: поддержка настраиваемой длительности движения (мс) и флуктуаций (Organic) для естественного человекоподобного перемещения.\n\
             • Запись по F9: глобальный аппаратный перехват в реальном времени с настраиваемыми фильтрами и звуковым подтверждением.\n\
             • Бесконечный Режим: циклическое воспроизведение макроса с возможностью прерывания по хоткею или при отпускании в Hold mode.\n\
             • Группировка Движений: последовательные перемещения курсора объединяются в блоки «A → B» с возможностью раскрытия для детальной правки координат.\n\
             • Хуманизация (Анти-бот): включение естественной вариативности задержек по Гауссу, микро-тремора курсора, разброса кликов и пауз для защиты от бот-детекторов.\n\
             • Объединять Нажатия: компактное группирование связанных шагов (Зажатие + Пауза + Отпускание) в единую карточку.",
            t,
            false,
        );
    } else {
        doc_header(ui, "Actions Pipeline", t);
        doc_paragraph(ui, "The Actions Pipeline allows constructing sequences from clean, unified action modules:", t);

        doc_table_row(ui, "Launch / Kill Process", "Run hidden/admin; terminate processes with full process tree kill.", t);
        doc_table_row(ui, "Script (PS / CMD / Lua)", "Unified runner for PowerShell, CMD/Batch, and Lua with piped output in {PrevOutput}.", t);
        doc_table_row(ui, "Hardware Macro", "Unified keyboard and mouse workflow: press/release, clicks, cursor move, wheel scroll, typing, delays, and F9 recording.", t);
        doc_table_row(ui, "Audio & Mic Control", "Unified volume and mute controller for playback speakers, microphones, and per-process audio with L/R balance.", t);
        doc_table_row(ui, "Audio Format", "Configure sample rate (up to 192 kHz), bit depth (16-32 bit), and channels (Stereo/Mono) for audio devices.", t);
        doc_table_row(ui, "Play Sound", "Play WAV through PlaySound, other formats (MP3/WMA/M4A/OGG) through MCI, or generate a system beep with configurable frequency and duration.", t);
        doc_table_row(ui, "Default Audio Device", "Switch default system playback audio output or recording microphone by name.", t);
        doc_table_row(ui, "Window & Display", "Window positioning, show/hide or minimize/restore toggles, TopMost, target monitor index selection, resolution & Hz.", t);
        doc_table_row(ui, "Tuning & Firewall", "Process priority class, CPU core affinity masks, and Windows Firewall traffic blocking/toggling.", t);
        doc_table_row(ui, "Trim RAM (Working Set)", "Releases process working set memory pages back to the OS with configurable soft limits and active window skip safeguards.", t);
        doc_table_row(ui, "Discord Rich Presence", "Broadcast custom Rich Presence to Discord: game activity, state details, timer, image assets, and action buttons with auto-clear.", t);
        doc_table_row(ui, "Archive (Pack/Unpack)", "Compress or extract Zip, Tar, Tar.gz, Tar.xz and 7z with built-in tooling; Rar requires WinRAR (rar.exe) or unrar.exe to be installed.", t);
        doc_table_row(ui, "File System Operations", "Create files/folders, copy/clone, rename/move, delete, write and append text with context tokens.", t);
        doc_table_row(ui, "HTTP Webhook (Outbound)", "Send outbound HTTP requests (GET, POST, PUT, DELETE) with custom headers and body.", t);
        doc_table_row(ui, "Power & System", "Windows power plans; sleep, turn the display off, restart, shut down, and lock the workstation.", t);
        doc_table_row(ui, "Screen Overlay (HUD)", "Standalone GPU overlay over apps and games: reticles, text with tokens, interactive buttons/sliders, live graphs, telemetry (CPU/RAM/net/mic), timers, and media player with anti-capture protection.", t);
        doc_table_row(ui, "Wait Condition", "Universal wait: timer pause or waiting for events (window, process, hotkey, file, another rule starting or stopping) with timeout and abort/continue policies.", t);
        doc_table_row(ui, "Check Condition", "Inline condition evaluation mid-pipeline (including another rule's activity) that halts remaining steps cleanly without error.", t);
        doc_table_row(ui, "Desktop Notifications", "Windows toast notifications with execution context tokens.", t);
        doc_table_row(ui, "Rule Control", "Invoke another rule's pipeline (optionally waiting for it) or stop what it is running without disabling the rule.", t);
        doc_table_row(ui, "Branching (If / Else)", "Evaluate conditions dynamically and branch into Then, Else If, and Else sub-action sequences.", t);

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Overlay Studio & On-Screen HUD",
            "• Visual Canvas Studio: interactive WYSIWYG modal editor with multi-monitor artboard support, element catalog, pan/zoom canvas, and multi-step Undo/Redo.\n\
             • Interactive Controls: buttons, toggle switches, and sliders with action bindings (mute, master volume, media controls, opacity, process termination).\n\
             • Real-Time Telemetry: hardware monitoring for CPU, RAM, network throughput, battery status, and microphone input level.\n\
             • Graphs & Timers: history charts (line, filled area, histogram) and versatile timers (system clock, stopwatch, countdown, uptime).\n\
             • Gaming & Media: custom crosshairs, key visualizer layouts (WASD, Arrows, 6-Key), media player widgets, and vector shapes.\n\
             • Anti-Capture Mode: WDA_EXCLUDEFROMCAPTURE flag keeps the overlay completely invisible to OBS Studio, Discord screen sharing, and screenshot captures.\n\
             • Standalone Window & Calibration: dedicated lightweight borderless window with DWM styling, click-through mode, studio-driven calibration (the overlay becomes draggable), and Lua scripting API (syn.overlay_*).",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Unified Macro Studio & Smart Mouse Control",
            "• Unified Workflow: seamlessly combine physical key presses, mouse buttons, wheel scroll, text typing, delays, and cursor motion.\n\
             • Interactive Studio: full-featured modal canvas with visual event rows, smooth Drag & Drop reordering with wheel scroll, and test run (F10).\n\
             • In-Game 3D Camera Turns: relative displacement pulses ΔX, ΔY sent in roughly 3 ms steps for smooth camera rotations in 3D games.\n\
             • Smooth & Organic Motion: configurable duration (ms) and organic humanized curve toggles to simulate realistic mouse movements.\n\
             • F9 Global Recording: real-time low-level hardware capture with customizable action filters and audio chime confirmation.\n\
             • Infinite Mode: continuous macro cycling with on-demand cancellation via hotkey toggle or release in Hold mode.\n\
             • Stacked Move Sequences: sequential mouse movements group into expandable «A → B» blocks with inline inspection.\n\
             • Holistic Humanization (Anti-Bot): full anti-bot protection with Gaussian timing jitter, micro-tremor, click coordinate dispersion, and hesitation patterns.\n\
             • Group: optional visual grouping of connected Down, Delay, and Up events into single cards.",
            t,
            false,
        );
    }
}

// ----------------------------------------------------------------------------
// Chapter 05: Tokens & Context
// ----------------------------------------------------------------------------
fn render_tokens_guide(ui: &mut Ui, t: &Tokens, lang: Language) {
    if lang == Language::Russian {
        doc_header(ui, "Токены и Контекст Выполнения", t);
        doc_paragraph(ui, "В текстовых полях любого действия можно указывать плейсхолдеры в фигурных скобках {}. Движок автоматически заменит их перед исполнением.", t);

        doc_section_title(ui, "Токены процессов и окон:", t);
        doc_table_row(ui, "{ProcessName}", "Имя исполняемого файла процесса (напр. notepad.exe)", t);
        doc_table_row(ui, "{ProcessId}", "Числовой PID процесса в системе", t);
        doc_table_row(ui, "{ProcessPath}", "Полный путь к .exe файлу (C:\\Program Files\\...)", t);
        doc_table_row(ui, "{ProcessDir}", "Папка, в которой лежит исполняемый файл", t);
        doc_table_row(ui, "{WindowTitle}", "Заголовок текущего активного окна", t);

        ui.add_space(2.0);
        doc_section_title(ui, "Токены File Watcher:", t);
        doc_table_row(ui, "{FilePath}", "Полный путь к созданному или измененному файлу", t);
        doc_table_row(ui, "{FileName}", "Имя файла с расширением (напр. report.csv)", t);
        doc_table_row(ui, "{FileDir}", "Директория, где находится отслеживаемый файл", t);

        ui.add_space(2.0);
        doc_section_title(ui, "Токены вызова правила:", t);
        doc_table_row(ui, "{CallerRule}", "Имя правила, запустившего это выполнение через Rule Control", t);
        doc_table_row(ui, "{CallerRuleId}", "Стабильный id правила-вызывающего", t);

        ui.add_space(2.0);
        doc_section_title(ui, "Глобальные токены:", t);
        doc_table_row(ui, "{Clipboard}", "Текущий текст из буфера обмена Windows", t);
        doc_table_row(ui, "{Date}", "Сегодняшняя дата (ГГГГ-ММ-ДД)", t);
        doc_table_row(ui, "{Time}", "Текущее время (ЧЧ:ММ:СС)", t);
        doc_table_row(ui, "{Env:NAME}", "Значение переменной окружения Windows (напр. {Env:USERPROFILE})", t);
    } else {
        doc_header(ui, "Available Tokens & Execution Context", t);
        doc_paragraph(ui, "You can embed placeholders inside braces {} in any text field. Synector interpolates them at runtime.", t);

        doc_section_title(ui, "Process & Window Tokens:", t);
        doc_table_row(ui, "{ProcessName}", "Process executable name (e.g. notepad.exe)", t);
        doc_table_row(ui, "{ProcessId}", "Operating system Process ID (PID)", t);
        doc_table_row(ui, "{ProcessPath}", "Absolute path to executable", t);
        doc_table_row(ui, "{ProcessDir}", "Directory hosting the executable", t);
        doc_table_row(ui, "{WindowTitle}", "Foreground window title text", t);

        ui.add_space(2.0);
        doc_section_title(ui, "File Watcher Tokens:", t);
        doc_table_row(ui, "{FilePath}", "Full path to created, modified, or deleted file", t);
        doc_table_row(ui, "{FileName}", "File name including extension", t);
        doc_table_row(ui, "{FileDir}", "Parent folder containing the file", t);

        ui.add_space(2.0);
        doc_section_title(ui, "Rule Call Tokens:", t);
        doc_table_row(ui, "{CallerRule}", "Name of the rule that started this execution through Rule Control", t);
        doc_table_row(ui, "{CallerRuleId}", "Stable id of the calling rule", t);

        ui.add_space(2.0);
        doc_section_title(ui, "Global Tokens:", t);
        doc_table_row(ui, "{Clipboard}", "Current text contents of Windows clipboard", t);
        doc_table_row(ui, "{Date}", "Current date (YYYY-MM-DD)", t);
        doc_table_row(ui, "{Time}", "Current time (HH:MM:SS)", t);
        doc_table_row(ui, "{Env:NAME}", "Environment variable value (e.g. {Env:USERPROFILE})", t);
    }
}

// ----------------------------------------------------------------------------
// Chapter 06: Output Piping
// ----------------------------------------------------------------------------
fn render_output_piping_guide(ui: &mut Ui, t: &Tokens, lang: Language) {
    if lang == Language::Russian {
        doc_header(ui, "Output Piping (Конвейер Вывода)", t);
        doc_paragraph(ui, "Output Piping позволяет передавать данные между шагами в Actions Pipeline без использования временных файлов.", t);

        doc_callout(
            ui,
            "Как работает перехват вывода",
            "1. Если шаг (PowerShell, CMD или Lua) возвращает текст (stdout или return), движок сохраняет его в контекст.\n\
             2. {PrevOutput} — содержит вывод непосредственно предыдущего шага.\n\
             3. {Step1.Output}, {Step2.Output} — содержат вывод конкретного шага с номером N.",
            t,
            true,
        );

        ui.add_space(2.0);
        doc_section_title(ui, "Пример использования:", t);
        doc_code_block(
            ui,
            "# Шаг 1: PowerShell (получение внешнего IP)\n\
             (Invoke-WebRequest -Uri 'https://api.ipify.org').Content\n\n\
             # Шаг 2: Notification\n\
             Заголовок: Внешний IP\n\
             Текст: Ваш публичный адрес: {PrevOutput}",
            t,
        );

        ui.add_space(2.0);
        doc_paragraph(ui, "В PowerShell все переменные контекста также доступны как переменные окружения с префиксом `$env:SYN_...` (например `$env:SYN_PROCESSNAME`, `$env:SYN_PREVOUTPUT`).", t);
        ui.add_space(2.0);
        doc_paragraph(ui, "В скриптах Lua достаточно вернуть строку через `return \"результат\"`, чтобы движок передал её в {PrevOutput}. Прочитать её из скрипта можно через `syn.get(\"PrevOutput\")` или `syn.context.PrevOutput`.", t);
    } else {
        doc_header(ui, "Output Piping & Data Flow", t);
        doc_paragraph(ui, "Output Piping allows passing output between actions without intermediate files.", t);

        doc_callout(
            ui,
            "Output Flow Mechanics",
            "1. When PowerShell, CMD, or Lua executes and returns output, it is automatically captured.\n\
             2. {PrevOutput} — contains the output of the immediately preceding action.\n\
             3. {Step1.Output}, {Step2.Output} — contains the output of step number N.",
            t,
            true,
        );

        ui.add_space(2.0);
        doc_section_title(ui, "Pipeline Example:", t);
        doc_code_block(
            ui,
            "# Step 1: PowerShell (fetches external IP)\n\
             (Invoke-WebRequest -Uri 'https://api.ipify.org').Content\n\n\
             # Step 2: Notification\n\
             Title: Public IP\n\
             Message: Current IP address: {PrevOutput}",
            t,
        );

        ui.add_space(2.0);
        doc_paragraph(ui, "In PowerShell, all context variables are also accessible as environment variables prefixed with `$env:SYN_...` (e.g. `$env:SYN_PROCESSNAME`, `$env:SYN_PREVOUTPUT`).", t);
        ui.add_space(2.0);
        doc_paragraph(ui, "In Lua scripts, returning a string via `return \"result\"` captures it into {PrevOutput}. Read it from inside a script with `syn.get(\"PrevOutput\")` or `syn.context.PrevOutput`.", t);
    }
}

// ----------------------------------------------------------------------------
// Chapter 07: Practical Recipes
// ----------------------------------------------------------------------------
fn render_recipes_guide(ui: &mut Ui, t: &Tokens, lang: Language) {
    if lang == Language::Russian {
        doc_header(ui, "Практические Рецепты Правил", t);

        doc_callout(
            ui,
            "Рецепт: Игровой Турбо-Режим (Game Boost)",
            "• Правило 1 — Триггер: Process -> game.exe, событие: При запуске\n\
             • Шаг 1: Power Plan -> High Performance\n\
             • Шаг 2: Process Tuning -> Priority: High\n\
             • Правило 2 — Триггер: Process -> game.exe, событие: При завершении: Power Plan -> Balanced (вернёт баланс при выходе из игры)",
            t,
            true,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Рецепт: Авто-резервное копирование документов",
            "• Триггер: File Watcher -> путь к папке C:\\MyWork, расширение: .docx, событие: On Modified\n\
             • Шаг 1: CMD -> copy \"{FilePath}\" \"D:\\Backups\\{FileName}_{Date}.bak\"\n\
             • Шаг 2: Notification -> Заголовок: \"Бэкап\", Сообщение: \"{FileName} сохранен в архив\"",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Рецепт: Управление через Stream Deck или Webhook",
            "• Триггер: Webhook -> Endpoint ID: \"toggle_work\"\n\
             • Шаг 1: Launch Process -> запуск IDE или корпоративного чата\n\
             • Шаг 2: Play Sound -> системный сигнал подтверждения",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Рецепт: Организация рабочего пространства",
            "• Триггер: Window Focus -> Gained Focus для code.exe\n\
             • Шаг 1: Window -> Snap Left (прижать окно к левой половине экрана)\n\
             • Шаг 2: Audio Device -> переключение звука на наушники\n\
             • Шаг 3: Process Tuning -> Priority: Above Normal",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Рецепт: Автоматическая очистка памяти при утечке",
            "• Триггер: Resource Threshold -> RAM > 3000 MB на протяжении 30 сек\n\
             • Шаг 1: Process Tuning -> Trim Working Set RAM (мгновенный сброс неиспользуемой памяти)\n\
             • Шаг 2: Notification -> Заголовок: \"Оптимизация\", Сообщение: \"Память {ProcessName} очищена\"",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Рецепт: Энергосбережение ноутбука при отключении от сети",
            "• Триггер: System Event -> Power: On Battery (переход на питание от аккумулятора)\n\
             • Шаг 1: Power Plan -> Power Saver (режим экономии батареи)\n\
             • Шаг 2: Display -> Частота 60 Hz (снижение с 144/240 Гц для сохранения заряда)\n\
             • Шаг 3: Audio Control -> Уровень громкости 25%",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Рецепт: Аппаратный Макрос (клики и ввод)",
            "• Триггер: Global Hotkey -> Ctrl + Alt + M (или кнопка мыши, напр. M4 в режиме Hold mode)\n\
             • Шаг 1: Аппаратный Макрос (Hardware Macro) в Студии:\n\
               — Перемещение мыши в координаты (1400, 450) + Клик ЛКМ\n\
               — Набор текста «Status: Approved» с органической задержкой\n\
               — Физическое нажатие клавиши Enter\n\
               — Клик боковой кнопкой мыши M4 (Back) для навигации назад",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Рецепт: Discord Rich Presence для игры или программы",
            "• Правило 1 — Триггер: Process -> game.exe, событие: При запуске\n\
             • Шаг 1: Discord Rich Presence -> Application ID: 1234567890, Details: 'В игре {ProcessName}', State: 'Основная кампания', Таймер: Вкл\n\
             • Правило 2 — Триггер: Process -> game.exe, событие: При завершении: Clear Discord RPC (сбросит активность при закрытии)",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Рецепт: Автоматическая архивация файлов (Archive)",
            "• Триггер: Schedule -> Monthly (День 1 в 03:00) или File Watcher\n\
             • Шаг 1: Архивация -> Pack Zip из C:\\MyWork в D:\\Backups\\Work_{Date}.zip\n\
             • Шаг 2: Notification -> Заголовок: 'Бэкап', Сообщение: 'Архив Work_{Date}.zip успешно создан'",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Рецепт: Игровой HUD и Кастомный Прицел (Overlay)",
            "• Триггер: Process -> game.exe, событие: При запуске (или Global Hotkey для переключения)\n\
             • Шаг 1: Экранный Оверлей -> Показать кастомный прицел (Crosshair) и бейдж статуса в центре экрана\n\
             • Опции: Сквозной клик (Click-Through), Защита от захвата экрана (скрыт на стриме OBS), «Закрывать при выходе процесса» — HUD исчезнет вместе с игрой",
            t,
            false,
        );
    } else {
        doc_header(ui, "Practical Rule Recipes", t);

        doc_callout(
            ui,
            "Recipe: Game Booster",
            "• Rule 1 — Trigger: Process -> game.exe, event: On Process Start\n\
             • Step 1: Power Plan -> High Performance\n\
             • Step 2: Process Tuning -> Priority: High\n\
             • Rule 2 — Trigger: Process -> game.exe, event: On Process Exit: Power Plan -> Balanced (restores the plan on game exit)",
            t,
            true,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Recipe: File Auto-Backup",
            "• Trigger: File Watcher -> C:\\WorkDocs, extension: .docx, event: On Modified\n\
             • Step 1: CMD -> copy \"{FilePath}\" \"D:\\Backups\\{FileName}_{Date}.bak\"\n\
             • Step 2: Notification -> Title: \"Backup\", Message: \"{FileName} archived\"",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Recipe: Stream Deck or Webhook Control",
            "• Trigger: Webhook -> Endpoint ID: \"toggle_work\"\n\
             • Step 1: Launch Process -> launch IDE or corporate chat\n\
             • Step 2: Play Sound -> system confirmation chime",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Recipe: Workspace Layout & Audio Routing",
            "• Trigger: Window Focus -> Gained Focus for code.exe\n\
             • Step 1: Window -> Snap Left (dock window to left half of screen)\n\
             • Step 2: Audio Device -> switch default playback device to Headphones\n\
             • Step 3: Process Tuning -> Priority: Above Normal",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Recipe: Auto-Heal Memory Leak",
            "• Trigger: Resource Threshold -> RAM > 3000 MB persisting for 30 sec\n\
             • Step 1: Process Tuning -> Trim Working Set RAM (instant memory compaction)\n\
             • Step 2: Notification -> Title: \"Optimized\", Message: \"RAM trimmed for {ProcessName}\"",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Recipe: Laptop Battery Saver",
            "• Trigger: System Event -> Power: On Battery (switched to battery power)\n\
             • Step 1: Power Plan -> Power Saver\n\
             • Step 2: Display -> Refresh Rate 60 Hz (reduced from 144/240 Hz to conserve battery)\n\
             • Step 3: Audio Control -> Set Volume 25%",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Recipe: Hardware Macro (clicks and typing)",
            "• Trigger: Global Hotkey -> Ctrl + Alt + M (or mouse button e.g. M4 in Hold mode)\n\
             • Step 1: Hardware Macro configured in Macro Studio:\n\
               — Move cursor to coordinates (1400, 450) + LMB click\n\
               — Type text \"Status: Approved\" with organic delay\n\
               — Physical key press Enter\n\
               — Mouse click Side Button 1 (Back / M4) to navigate back",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Recipe: Discord Rich Presence Game Status",
            "• Rule 1 — Trigger: Process -> game.exe, event: On Process Start\n\
             • Step 1: Discord Rich Presence -> Application ID: 1234567890, Details: 'Playing {ProcessName}', State: 'Main Campaign', Show elapsed: On\n\
             • Rule 2 — Trigger: Process -> game.exe, event: On Process Exit: Clear Discord RPC (removes activity when the process terminates)",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Recipe: Scheduled Archive Auto-Backup",
            "• Trigger: Schedule -> Monthly (Day 1 at 03:00) or File Watcher\n\
             • Step 1: Archive -> Pack Zip from C:\\MyWork to D:\\Backups\\Work_{Date}.zip\n\
             • Step 2: Notification -> Title: 'Backup', Message: 'Archive Work_{Date}.zip created successfully'",
            t,
            false,
        );

        ui.add_space(2.0);
        doc_callout(
            ui,
            "Recipe: In-Game HUD & Custom Reticle (Overlay)",
            "• Trigger: Process -> game.exe, event: On Process Start (or Global Hotkey for on-demand toggle)\n\
             • Step 1: Screen Overlay -> Show custom crosshair reticle and status badge anchored to screen center\n\
             • Options: Click-Through enabled, Hide from Capture active (invisible to OBS stream / screenshots), Close when process exits — the HUD disappears with the game",
            t,
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// U03-002: the content pane resolves the stored index through the same list the sidebar
    /// enumerates, so every chapter round-trips and an out-of-range index falls back to the
    /// first chapter instead of silently rendering the last one.
    #[test]
    fn test_selected_topic_matches_sidebar_order() {
        for (index, topic) in GuideTopic::all().iter().enumerate() {
            assert!(selected_topic(index) == *topic, "chapter {index} must resolve to its own topic");
        }
        assert!(selected_topic(usize::MAX) == GuideTopic::Architecture);
        assert_eq!(GuideTopic::all().len(), 7);
    }

    /// U03-001 / U16-013: the guide chrome — the eyebrow prefix and the seven sidebar chapter
    /// titles — comes from `Strings`, and each topic maps to its own field. The catalogs must
    /// differ, otherwise a title pinned to one language would leak into the other UI.
    #[test]
    fn test_guide_chrome_uses_catalog_and_differs_by_language() {
        let en = synector_core::i18n::get(Language::English);
        let ru = synector_core::i18n::get(Language::Russian);

        assert_eq!(en.guide_eyebrow, "GUIDE");
        assert_eq!(ru.guide_eyebrow, "СПРАВОЧНИК");
        assert_ne!(en.guide_eyebrow, ru.guide_eyebrow);

        // Same order as `GuideTopic::all`, so a title mapped to the wrong field fails here.
        let expected_en = [
            en.guide_topic_architecture,
            en.guide_topic_shortcuts,
            en.guide_topic_triggers,
            en.guide_topic_actions,
            en.guide_topic_tokens,
            en.guide_topic_output_piping,
            en.guide_topic_recipes,
        ];
        for (topic, expected) in GuideTopic::all().iter().zip(expected_en) {
            assert_eq!(topic.title(en), expected);
            assert_ne!(
                topic.title(en),
                topic.title(ru),
                "chapter title {expected:?} must be translated"
            );
        }
    }
}
