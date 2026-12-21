# Отчёт R3-agent (agent-mcp)

1. Баги области MCP-1…MCP-17: исправлено 14, адаптер 2 (MCP-3, MCP-4), не исправлено 1 (MCP-5, нужен API),
   MCP-17 частично. Подробно по пунктам и тестам: `docs/qa/fixed/agent-mcp.md`.
2. Не сделано: MCP-5 и точное различие MCP-4 (API), сторона приложения в MCP-2 (app-shell),
   статусы I5-05/I5-07 в `docs/security/findings.md` (не мой путь).
3. Проверка: fmt, clippy `-D warnings`, unit и интеграционные тесты, все e2e на testenv, Linux-прогон
   в контейнере; не проверены macOS и живой Claude. Команды — в `docs/qa/fixed/agent-mcp.md`.
4. Зависимости: новых нет; у `windows-sys` в `moorline-mcp` добавлена фича `Win32_System_Console`.
   Запросы: `docs/interface-requests/R3-agent.md`.
