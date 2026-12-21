# Безопасность Moorline

- `findings.md` — находки I5 (R2): серьёзность, сценарий, где чинить, статус. **Открыта одна
  критическая — I5-01**, исправление готово: `patches/I5-01-02-terminal.patch`.
- `audit-r2.md` — что и как проверено по поверхностям атаки (секреты, инъекции, пробросы, локальные
  пути, проброс агента, IPC, терминал), остаточные риски.
- `fuzzing.md` — три цели cargo-fuzz, ночная джоба CI, запуск локально.
- `patches/` — исправления в чужих крейтах, проверенные на копии репозитория; применяет интегратор
  (`git apply docs/security/patches/<имя>.patch`).
- Ревью контрактов v2 до R1 — `docs/reviews/contracts-v2-security.md`.

## Тесты безопасности

Все — в `crates/*/tests/security_*.rs` (общая обвязка агента — `crates/moorline-agent/tests/security_support/`;
её перехват логов `log_capture.rs` подключают ещё `moorline-vault` и `moorline-mcp` через `#[path]`):

| Крейт | Файл | О чём |
|---|---|---|
| moorline-agent | `security_fuzz_requests.rs` | тело фаззера `tool_requests`: корпус инъекций во всех полях (и что он доходит до команд), обещания политики |
| moorline-agent | `security_audit_hashes.rs` | хеш записанного текста не виден в `audit_tail` (открыта I5-05) |
| moorline-agent | `security_socket_dir.rs` | запасная папка сокета — папка Moorline, только Linux (открыта I5-07) |
| moorline-agent | `security_secrets.rs` | секреты не выходят в результаты, аудит, события, логи |
| moorline-agent | `security_forwards.rs` | loopback без вопроса, остальное спрашивает; TTL; закрыть только свой |
| moorline-agent | `security_local_paths.rs` | файлы Moorline под другими написаниями пути |
| moorline-forward | `security_listeners.rs` | loopback для политики = loopback у слушателя |
| moorline-mcp | `security_fuzz_ipc.rs` | тело фаззера `ipc_frames` |
| moorline-mcp | `security_ipc.rs` | токен не в логах, ошибках и `Debug` (открыта I5-06); имя клиента очищено |
| moorline-ssh | `security_agent_forwarding.rs` | проброс агента (testenv, `--ignored`; открыта I5-03) |
| moorline-ssh | `security_proxy_command.rs` | адрес хоста не выполняется в шелле `ProxyCommand` (открыта I5-04) |
| moorline-term | `security_fuzz_advance.rs` | тело фаззера `advance` |
| moorline-term | `security_terminal.rs` | ответы терминала, OSC 52, kitty и локальные файлы, вставка |
| moorline-vault | `security_leaks.rs` | мастер-пароль, passphrase, ключи не в логах, событиях, ошибках |

Все открытые находки (I5-01…I5-07) закреплены тестами с `#[should_panic(expected = "open finding I5-NN")]`
(список — в `findings.md`): тест проверяет безопасное поведение, проходит, пока дыра есть, и падает после
исправления — тогда атрибут снимается.

```bash
cargo test -p moorline-term -p moorline-mcp -p moorline-agent -p moorline-vault -p moorline-ssh -p moorline-forward --test 'security_*'
MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-ssh --test security_agent_forwarding -- --ignored
```
