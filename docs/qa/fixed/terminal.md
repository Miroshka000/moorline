# terminal — R3-term

Ветка `pkg/R3-term`, правки только в `crates/moorline-term/` и `crates/moorline-ui-term/`.

## Баги из `docs/qa/bugs.md`

**TERM-1. Пропускная способность на грани бюджета — частично.**
- Тест `tests/throughput.rs` меряет CPU-время потока (dev-зависимость `cpu-time`), а не настенное,
  и проверяет медиану пяти прогонов, а не лучший из трёх. Время, которое планировщик отдал чужим
  процессам, больше не считается, и удачный прогон не прячет плохие.
- Замеры: при загрузке CPU ~30 % — 1,53 / 1,55 / 1,55 / 1,56 / 1,58 с (медиана 1,55 с, бюджет 2 с).
  Во время параллельных сборок других агентов (CPU 100 %) — медиана 2,6–3,0 с и красный тест:
  CPU-время растёт от конкуренции за кэш и частоту, этого измерение не убирает.
- Ускорить свою часть не удалось, и это проверено, а не предположено. Раскладка: разбор ~0,27 с,
  `perform_actions` самого wezterm ~2,1 с из 2,4 с. A/B в одном процессе, чередуя варианты:
  куски разбора 4/16/32 КиБ вместо 64 КиБ — без разницы; порог коротких строк 16/32/64 вместо 8 —
  хуже. Эти правки откачены. Следующий рычаг — mimalloc в бинаре (P5 мерил +25–35 %), это
  решение I2/интегратора: `docs/interface-requests/R3-term.md` §2.

**TERM-2. Ответы на OSC 10/11 из палитры wezterm — да (адаптер), OSC 4 — нет.**
- Вью при создании модели и при смене темы сообщает ей цвета темы теми же `OSC 10/11/12`, которыми
  их задаёт приложение (`ui-term/src/view/theme_colours.rs`). vim `background`, bat, delta, fzf
  получают фон темы. На экране ничего не меняется: цвета по умолчанию вью и так рисует темой.
- Тесты: `moorline-term` `theme_colours_set_by_the_view_answer_colour_queries` (реальная модель
  отвечает цветами темы, `Indexed` остаётся `Indexed`); `moorline-ui-term`
  `the_model_hears_the_theme_colours_first_and_on_every_change` (без фикса падает).
- Не покрыто: `OSC 4 ; n ; ?` для 16 цветов ANSI, сброс `OSC 110/111/112` приложением до следующей
  смены темы. Нужен `TerminalModel::set_palette`: `docs/interface-requests/R3-term.md` §1.

**TERM-3. Нет скриншотов ui-term — нет.** Снимки экрана в этом запуске запрещены (на экране личные
окна). Оставлено пользователю: `cargo run -p moorline-ui-term --example local_shell --features local-shell`,
светлая и тёмная тема, в `docs/reports/P8/`.

## Найдено и исправлено сверх списка

**TERM-4. Новый шелл наследовал режимы убитого приложения** (чтение кода, подтверждено тестом).
- Шаги: vim (или любое полноэкранное приложение) открыт по SSH; соединение рвётся; сессия
  переподключается, и вью открывает новый шелл. То же при «Открыть снова» после выхода шелла.
- Было: модель оставалась на альтернативном экране с отчётами мыши, bracketed paste, флагами
  kitty-клавиатуры, режимом клавиш курсора и скрытым курсором. Клик и колесо печатали
  escape-последовательности в приглашение bash, история вывода была спрятана, кнопки профиля vim
  висели над шеллом.
- Стало: перед новым шеллом вью сбрасывает эти режимы (`APP_MODES_RESET` в
  `ui-term/src/view/lifecycle.rs`: выход с альтернативного экрана, DECSTR, мышь, фокус, 2004, kitty,
  курсор), текст на экране сохраняется.
- Тесты: `a_reopened_shell_does_not_inherit_a_dead_apps_modes`,
  `a_shell_reopened_after_a_reconnect_starts_on_the_main_screen` (оба без фикса падали),
  `the_reset_undoes_a_full_screen_apps_modes_on_the_real_model` (та же последовательность на
  настоящей модели wezterm: экран, мышь, клавиши, вставка, курсор, кодировка).

**TERM-5. Невидимые символы в вопросах и заголовках** (чтение кода).
- `escape_for_display` и `clean_title` пропускали разделители строк U+2028/U+2029, CGJ U+034F,
  хангыльские заполнители (U+115F, U+1160, U+3164, U+FFA0), символы-теги U+E0000–U+E007F,
  аннотации U+FFF9–U+FFFB и музыкальное форматирование U+1D173–U+1D17A. Они не `is_control`, но
  прячут или переносят текст в окне вопроса (ссылка, буфер обмена, вставка) и в имени вкладки.
- Тест `separators_fillers_and_tags_become_visible_too` (без фикса падал).

## Как проверено

- `cargo fmt --all -- --check` — чисто.
- `cargo clippy -p moorline-term -p moorline-ui-term --all-targets --all-features -- -D warnings` — чисто.
- `cargo test -p moorline-term` — 59 unit + 4 + 24 + 3 + 7, зелёные.
- `cargo test -p moorline-ui-term --all-features` — 115 unit + 1 `local_backends`, зелёные.
- testenv (`MOORLINE_TESTENV_PROJECT=moorline`, `-- --ignored`): `moorline-term` `testenv` 1/1,
  `moorline-ui-term` `e2e_testenv` 5/5 и `local_backends` 1/1.
- `cargo test -p moorline-term --release --test throughput -- --ignored` — зелёный при обычной
  загрузке (медиана 1,55 с), красный при CPU 100 % (см. TERM-1).
- `cargo check --workspace` — собирается.
- Не проверено: скриншоты (TERM-3), окно приложения вживую, Linux и macOS, `cargo deny`
  (новая dev-зависимость `cpu-time` 1.0.0 — MIT/Apache-2.0).

## Что решить

- mimalloc в бинаре `moorline` (TERM-1) — I2/интегратор.
- `TerminalModel::set_palette` в `moorline-api` (TERM-2, OSC 4) — интегратор; тогда адаптер
  `theme_colours.rs` удаляется.
- Скриншоты ui-term — пользователь.
