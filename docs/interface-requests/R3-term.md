# Запросы на изменение интерфейсов — R3-term

## 1. Палитра темы для модели (TERM-2, продолжение P5 §2)

**Сейчас (временный адаптер).** `TerminalModel` не умеет принимать цвета темы. Вью
(`crates/moorline-ui-term/src/view/theme_colours.rs`) при создании модели и при каждой смене темы
подаёт в `advance` те же последовательности, которыми приложение задаёт цвета:
`OSC 10` (текст), `OSC 11` (фон), `OSC 12` (курсор). Модель на wezterm после этого отвечает на
запросы `OSC 10/11/12 ?` цветами темы; на экране ничего не меняется, потому что цвета по умолчанию
вью и так рисует темой (`TermColor::Default`). Тесты: `moorline-term`
`theme_colours_set_by_the_view_answer_colour_queries`, `moorline-ui-term`
`the_model_hears_the_theme_colours_first_and_on_every_change`.

**Чего адаптер не покрывает.**
- `OSC 4 ; n ; ?` (запрос цвета из 16 ANSI) по-прежнему отвечает палитрой wezterm. Подавать `OSC 4`
  тем же способом нельзя: модель считает такие цвета переопределёнными приложением и отдаёт их как
  `TermColor::Rgb`, и тема вью перестанет их перекрашивать.
- Если приложение сбросит цвета (`OSC 110/111/112`), до следующей смены темы ответы снова идут из
  палитры wezterm.
- Смена темы посреди потока: если удалённая сторона разрезала escape-последовательность между двумя
  чтениями, вставка вью может её испортить (одна последовательность, редкое событие — только при
  переключении темы). При создании модели вывода ещё нет, там риска нет.

**Предложение** — как в `docs/interface-requests/P5.md` §2:

```rust
// moorline_api::term
pub struct TermPalette {
    pub foreground: (u8, u8, u8),
    pub background: (u8, u8, u8),
    pub cursor: (u8, u8, u8),
    /// The 16 ANSI colours; 16..=255 follow the xterm cube and ramp.
    pub ansi: [(u8, u8, u8); 16],
}

pub trait TerminalModel: Send + 'static {
    /// The view's theme: answers OSC 4/10/11/12 queries and is the baseline OSC 104/110/111/112
    /// reset to. Indexed colours still reach the view as `TermColor::Indexed`.
    fn set_palette(&mut self, palette: &TermPalette);
    // …
}
```

В `moorline-term` это `TermConfig::color_palette()` из разделяемой палитры (а `colors.rs` уже
сравнивает текущую палитру с настроенной, так что `Indexed` останутся `Indexed`). Вью вызывает
`set_palette` вместо `report_theme_colours`; адаптер удаляется.

## 2. Не API: глобальный аллокатор бинаря (TERM-1)

`advance` 50 МБ упирается в сам wezterm: `perform_actions` — около 90 % времени, наш разбор —
около 10 %, и уже на своём минимуме (проверено A/B: порог коротких строк 8/16/32/64 байта,
разбиение на куски 4/16/32 КиБ — разницы нет или хуже). Заметная доля — системный аллокатор
Windows: разбор и wezterm вместе делают ~3,3 млн выделений и ~0,8 млн realloc на 50 МБ. P5 мерил
mimalloc: +25–35 % на том же потоке. Глобальный аллокатор выбирает бинарь (`moorline-app`,
`moorline-mcp` не нужен), это решение I2/интегратора. Тест `tests/throughput.rs` меряет на
системном аллокаторе, как работает приложение сейчас.
