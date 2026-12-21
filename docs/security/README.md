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

Все — в `crates/*/tests/security_*.rs` (общая обвязка агента — `crates/moorline-agent/tests/security_support/`):

| Крейт | Файл | О чём |
|---|---|---|
| moorline-agent | `security_fuzz_requests.rs` | тело фаззера `tool_requests`: корпус инъекций во всех полях, обещания политики |
| moorline-agent | `security_secrets.rs` | секреты не выходят в результаты, аудит, события, логи |
| moorline-agent | `security_forwards.rs` | loopback без вопроса, остальное спрашивает; TTL; закрыть только свой |
| moorline-agent | `security_local_paths.rs` | файлы Moorline под другими написаниями пути |
| moorline-forward | `security_listeners.rs` | loopback для политики = loopback у слушателя |
| moorline-mcp | `security_fuzz_ipc.rs` | тело фаззера `ipc_frames` |
| moorline-mcp | `security_ipc.rs` | токен не в логах и ошибках; имя клиента очищено |
| moorline-ssh | `security_agent_forwarding.rs` | проброс агента (testenv, `--ignored`) |
| moorline-term | `security_fuzz_advance.rs` | тело фаззера `advance` |
| moorline-term | `security_terminal.rs` | ответы терминала, OSC 52, kitty и локальные файлы, вставка |
| moorline-vault | `security_leaks.rs` | мастер-пароль, passphrase, ключи не в логах, событиях, ошибках |

Открытые находки закреплены тестами с `#[should_panic(expected = "open finding I5-NN")]`: тест
проверяет безопасное поведение, проходит, пока дыра есть, и падает после исправления — тогда
атрибут снимается.

```bash
cargo test -p moorline-term -p moorline-mcp -p moorline-agent -p moorline-vault -p moorline-ssh -p moorline-forward --test 'security_*'
MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-ssh --test security_agent_forwarding -- --ignored
```
