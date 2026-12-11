<p align="center">
  <img src="assets/logo.svg" alt="Логотип Synector" width="120" height="120">
</p>

<h1 align="center">Synector</h1>

<p align="center">Супервизор и автоматизация для Windows с открытым исходным кодом, на чистом Rust.</p>

<p align="center">
  <a href="https://github.com/psyattack/Synector/releases/latest"><img alt="Последний релиз" src="https://img.shields.io/github/v/release/psyattack/Synector"></a>
  <a href="https://github.com/psyattack/Synector/releases"><img alt="Загрузки" src="https://img.shields.io/github/downloads/psyattack/Synector/total"></a>
  <a href="https://github.com/psyattack/Synector/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/psyattack/Synector/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="Лицензия: MIT" src="https://img.shields.io/badge/license-MIT-blue"></a>
  <a href="https://github.com/psyattack/Synector/releases/latest"><img alt="Платформа" src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D6"></a>
</p>

<p align="center">
  <a href="README.md">English</a>
  ·
  <strong>Русский</strong>
</p>

<p align="center">
  <a href="https://psyattack.github.io/Synector/">Сайт</a>
  ·
  <a href="https://github.com/psyattack/Synector/releases/latest">Скачать</a>
  ·
  <a href="https://github.com/psyattack/Synector/issues/new">Issues</a>
</p>

> [!WARNING]
> Synector напрямую взаимодействует с системными процессами Windows и административными API.
> Разработчики не несут ответственности за любые ошибки, в том числе вызванные пользователем, как
> указано в лицензии.

<p align="center"><img src="docs/screenshots/rules-app.png" width="50%" alt="Список правил Synector"><img src="docs/screenshots/analytics-app.png" width="50%" alt="Аналитика Synector"><br><img src="docs/screenshots/builder-app.png" width="50%" alt="Редактор правил Synector"><img src="docs/screenshots/settings-app.png" width="50%" alt="Настройки Synector"></p>

## Содержание

- [Обзор](#обзор)
- [Что он делает](#что-он-делает)
- [Установка](#установка)
- [Первое правило](#первое-правило)
- [Разработка](#разработка)
- [Конфигурация](#конфигурация)
- [Правила из CLI](#правила-из-cli)
- [Документация](#документация)
- [Лицензия](#лицензия)
- [Поддержка и участие](#поддержка-и-участие)

## Обзор

Synector — супервизор для Windows с открытым исходным кодом. Он ждёт триггер, проверяет условия,
выполняет упорядоченную цепочку действий в трее и убирает за собой. Закройте окно — правила
продолжат работать.

Приложение — один нативный исполняемый файл с двумя уровнями: **демон в трее** владеет правилами,
триггерами, таймерами и состоянием системы, а аппаратно-ускоренный **GUI** (eframe/egui) редактирует
черновик и показывает, что делает демон. Без браузерного движка, веб-рантайма и телеметрии.

В релиз также входит **`Synector-cli.exe`** — отдельный консольный файл, который проверяет,
применяет, экспортирует и передаёт те же JSON-правила. Он необязателен: правила можно собирать в GUI
без JSON.

## Что он делает

У правила четыре части:

- **Следит** — что его запускает: горячая клавиша, запуск или выход приложения, расписание,
  изменение файла или папки, вебхук, фокус окна, простой пользователя или нагрузка CPU/RAM.
- **Проверяет** — необязательные условия перед цепочкой: приложение запущено, окно в фокусе, питание
  от сети, время внутри окна, пользователь в простое, переменная совпадает.
- **Делает** — что выполняется: запуск, остановка и настройка процесса; перемещение окна; звук и
  питание; уведомление; вебхук; PowerShell, Batch или Lua; вызов другого правила; пауза; ветка
  If/Else; показ **HUD-оверлея**; проигрывание **макроса**.
- **Убирает** — что происходит в конце: оставить помощник или оверлей до выхода приложения, закрыть
  вместе с запуском или оставить отдельно; кулдауны, квоты и общая пауза не дают цепочке уйти
  в разнос.

HUD-оверлей и проигрывание макроса — это действия в цепочке, а не отдельные продукты. Это
возможности для правил, которым они нужны.

У правила может быть несколько триггеров; любой из них запускает одну и ту же защищённую цепочку.
Правило без триггера запускается только вручную: через **TEST RUN**, `--run-rule` или из другого
правила.

Остальное в том же окне:

- **Редактор правил** — упорядоченные действия, паузы, условия, ветвления и управление другими
  правилами.
- **Аналитика** — счётчики правил, успешность, активность, нагрузка CPU/RAM и живой журнал.
- **SHARE и MANAGE** — упаковка правил и пресетов, импорт кодов `SYN1:`, пауза триггерных запусков,
  включение, отключение и удаление выбранных записей.
- **Общий поиск** — правила, настройки, триггеры, действия, пресеты и логи в одном поле.
- **О программе** — версия и состояние обновлений, папка данных и конфигурации, документация,
  исходники, релизы и трекер задач в одном диалоге.

## Установка

Нужны Windows 10 или 11, x64.

- **Установщик** — `Synector-Setup-<version>-Windows-x64.exe` со
  [страницы релизов](https://github.com/psyattack/Synector/releases/latest).
- **Портативная версия** — `Synector-v<version>-Windows-x64.zip`: распакуйте и запустите
  `Synector.exe`.

В обеих формах есть `Synector.exe` и консольный CLI `Synector-cli.exe`. Портативная копия может
работать без CLI, но обновления заменяют оба исполняемых файла как одну сборку.

Каждый релиз публикует `SHA256SUMS.txt`; сравните его с `Get-FileHash -Algorithm SHA256`, если
проверяете загрузку вручную. SmartScreen, повышение прав и обновления описаны в
[FAQ](docs/FAQ.md#installation-and-updates).

> [!IMPORTANT]
> Synector запускается с правами администратора по умолчанию; отключить это можно флагом
> `--no-elevate`. Права нужны, чтобы видеть и контролировать процессы с повышенными правами,
> отправлять ввод в такие приложения и регистрировать задачу тихого автозапуска.

> [!NOTE]
> При первом запуске демон регистрирует автозапуск через Планировщик заданий; его можно отключить в
> настройках.

## Первое правило

1. Откройте **Synector.exe** и нажмите **NEW RULE**.
2. Выберите, что его запускает: например, старт `game.exe`, горячую клавишу или ежедневное
   расписание.
3. Добавьте действия: пауза, высокая производительность, выключение звука, показ оверлея.
4. Добавьте условия, только если правило должно быть ограничено; они необязательны.
5. Сохраните и закройте окно. Демон в трее продолжит работу.

JSON на этом пути не нужен. То же правило можно экспортировать, отредактировать как JSON или
применить из CLI (ниже).

## Разработка

Нужен свежий стабильный Rust на Windows; зависимостям `eframe`/`egui` 0.38 нужен Rust **1.95 или
новее**. Проект не фиксирует MSRV.

Процесс участия, стиль кода и правила документации — в [CONTRIBUTING.md](CONTRIBUTING.md).

```powershell
# Клонировать репозиторий
git clone https://github.com/psyattack/Synector.git
cd Synector

# Проверка и все юнит-тесты
cargo check --workspace --all-targets
cargo test --workspace

# Линт из CI (предупреждения — ошибки)
cargo clippy --workspace --all-targets -- -D warnings

# Запуск в режиме разработки (демон и GUI)
cargo run

# Только фоновый демон (трей)
cargo run -- --daemon

# Только GUI (демон запустится при необходимости)
cargo run -- --gui

# Статус демона через именованный канал
cargo run -- --status

# CLI авторства правил в разработке
cargo run -p synector-cli -- --rules-list

# Оптимизированные релизные файлы (приложение и CLI)
cargo build --release --workspace
```

CI (`.github/workflows/ci.yml`) запускает `cargo check`, `cargo test` и
`cargo clippy --workspace --all-targets -- -D warnings` на `windows-latest`.

### Стек

- **UI:** egui / eframe, egui_extras, egui-phosphor
- **Runtime:** Tokio
- **Движок:** mlua (встроенный Lua 5.4.9), windows-rs
- **Данные:** Serde / Serde JSON, schemars
- **Сеть:** reqwest + rustls
- **Сжатие и хеши:** brotli, flate2, zip, sha2

### Структура проекта

```
Synector/
├── src/        # точка входа: диспетчер режимов (main.rs), src/app/
├── crates/     # библиотеки: core, platform, daemon, ui, cli (консольный CLI)
├── assets/     # логотип и встроенные шрифты; лицензии в THIRD_PARTY_NOTICES.md
├── docs/       # документация, скриншоты для README, индекс в docs/README.md
├── site/       # сайт проекта: сборка, шаблон страницы и ручные страницы
├── installer/  # скрипт Inno Setup (собирается в CI)
└── .github/    # CI, релизный workflow, шаблоны issue и PR
```

Карта модулей — в [CONTRIBUTING.md](CONTRIBUTING.md) («Where changes belong»), поведение
подсистем — в [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Конфигурация

Все пользовательские файлы лежат в **`%LOCALAPPDATA%\Synector\`**. Переменная `SYNECTOR_CONFIG_DIR`
переносит весь каталог для портативного или изолированного запуска.

| Файл / папка | Содержимое |
|---|---|
| `settings.json` | Геометрия окна, видимость трея, пользовательская иконка трея, маскировка демона, запись логов, язык, палитра, акцент, следование теме Windows и параметры обновлений |
| `rules.json` | Правила; счётчики выполнения записываются нулевыми |
| `library.json` | Пресеты оверлеев и макросов |
| `runtime.json` | Счётчики запусков правил, время последнего запуска и якоря квот |
| `logs\` | Ежедневные логи, один файл в день, хранение 7 дней и лимит 8 МиБ на файл |
| `bin\` | Замаскированная копия демона (`WindowsServiceHost.exe`), пока включена маскировка; создаётся по необходимости |

Запись атомарная и версионированная. Пока демон запущен, он единственный писатель, поэтому
резервные копии и ручное редактирование делайте при остановленном Synector. Путь записи,
карантин повреждённой секции и кеши описаны в
[docs/ARCHITECTURE.md#configuration-storage](docs/ARCHITECTURE.md#configuration-storage).

Сеть используется только локальным вебхук-сервером, исходящими вебхуками из правил и проверкой
обновлений на GitHub. Телеметрии нет.

## Правила из CLI

Правила — обычный JSON. Их можно проверять, применять, экспортировать, передавать и сбрасывать без
открытия GUI:

```powershell
Synector-cli.exe --rules-schema > schema.json
Synector-cli.exe --rules-template schedule:play_sound > rule.json
Synector-cli.exe --rules-validate rule.json
Synector-cli.exe --rules-apply rule.json
Synector-cli.exe --rules-sync rule.json --dry-run --json
Synector-cli.exe --rules-share my_rule
Synector-cli.exe --share-export rules.syn.json
Synector-cli.exe --library-export library.syn.json --presets hud,macro
Synector-cli.exe --rules-import-share rules.syn.json --enable-imported
```

`Synector-cli.exe` — обычная консольная программа: PowerShell дожидается её завершения и получает
вывод и `$LASTEXITCODE` без `cmd /c`. В ней реализовано авторство правил; приложение GUI/демона
эти команды не принимает. CLI работает без GUI и демона (пишет `rules.json` напрямую), а при
запущенном демоне передаёт изменение по IPC.

Полное описание команд, семантики квот, формат JSON-отчётов, share-коды и обменные файлы — в
[docs/RULE_AUTHORING.md](docs/RULE_AUTHORING.md); готовые рецепты — в
[docs/EXAMPLES.md](docs/EXAMPLES.md).

## Документация

Полная карта — какой документ что описывает и для кого — в [docs/README.md](docs/README.md).
Точки входа: [FAQ](docs/FAQ.md) — неполадки, [RULE_AUTHORING](docs/RULE_AUTHORING.md) — CLI и JSON,
[SCRIPTING](docs/SCRIPTING.md) — Lua, [EXAMPLES](docs/EXAMPLES.md) — готовые рецепты,
[ARCHITECTURE](docs/ARCHITECTURE.md) — внутреннее устройство,
[CONTRIBUTING](CONTRIBUTING.md) — сборка и ревью, [RELEASING](docs/RELEASING.md) — выпуск версий.
Сайт собирается из этих же Markdown-файлов и каталога `site/`.

## Лицензия

Проект распространяется по [лицензии MIT](LICENSE). Компоненты третьих сторон:
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Поддержка и участие

- **Ошибки и предложения:** создайте issue в
  [GitHub Issues](https://github.com/psyattack/Synector/issues/new/choose). Укажите версию Synector,
  `winver`, запуск с правами администратора, шаги воспроизведения и соответствующие строки лога без
  секретов.
- **Вопросы и неполадки:** см. [docs/FAQ.md](docs/FAQ.md).
- **Участие:** сборка, стиль и ревью — в [CONTRIBUTING.md](CONTRIBUTING.md); правила сообщества — в
  [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
- **Безопасность:** сообщайте приватно, как описано в [SECURITY.md](SECURITY.md). Не открывайте
  публичный issue для уязвимости.
