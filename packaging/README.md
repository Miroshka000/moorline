# Упаковка

Установщики собирает [cargo-packager](https://github.com/crabnebula-dev/cargo-packager) 0.11.8
через `package.sh`; в CI это делает `.github/workflows/release.yml` (пока только `.msi` и `.mcpb`
для Windows).

| Путь | Что |
|---|---|
| `package.sh` | один установщик из готовых release-бинарей: deb, appimage, dmg или msi |
| `lib/` | части `package.sh`: версия под каждый формат (`version.sh`), конфиг cargo-packager (`config.sh`), пути и JSON (`common.sh`) |
| `tests/version.sh` | проверка перевода версий для deb и msi; CI гоняет его в джобе `lint` |
| `about.toml`, `about.hbs` | список лицензий сторонних крейтов для `THIRD-PARTY-LICENSES.txt` ([cargo-about](https://github.com/EmbarkStudios/cargo-about)) |
| `icons/` | иконка: PNG для Linux, `moorline.ico` для Windows, `moorline.icns` для macOS; `make-icons.py` нарезает их из `moorline-source.png` (нужен Pillow) |
| `linux/moorline.desktop.hbs` | ярлык в меню приложений (шаблон cargo-packager), `StartupWMClass` = app id окна |
| `linux/appimage-tools.sh` | кладёт инструменты AppImage фиксированных версий с проверкой SHA-256 туда, где их ищет cargo-packager |
| `macos/Info.plist` | ключи, которые добавляются в Info.plist приложения (объяснение доступа к локальной сети) |
| `macos/sign-adhoc.sh` | подписывает `.app` ad hoc перед упаковкой в DMG |
| `mcpb/`, `skill/` | расширение Claude Desktop и навык (пакет I3); `mcpb/build.sh` вызывает и `release.yml` |

В каждый пакет входят `moorline` (приложение), `moorline-mcp` (MCP-мост), `LICENSE.txt` и
`THIRD-PARTY-LICENSES.txt` — лицензии крейтов внутри бинарей (MIT, BSD, Apache и другие требуют
прикладывать их к каждой копии):

| Формат | Куда ставится |
|---|---|
| msi | `C:\Program Files\Moorline\`, ярлыки в «Пуск» и на рабочем столе; без вопроса о лицензии (GPL не требует согласия) |
| dmg | `Moorline.app`: бинари в `Contents/MacOS/`, лицензии в `Contents/Resources/`, bundle id `org.moorline.app`, macOS 11+ |
| deb | `/usr/bin/moorline`, `/usr/bin/moorline-mcp`, ярлык и иконки hicolor, лицензии в `/usr/share/doc/moorline/` (`copyright` — GPL) |
| AppImage | бинари, ярлык и иконка в одном файле, лицензии в `usr/lib/moorline/`; собирается linuxdeploy |

## Собрать у себя

```bash
cargo install cargo-packager --version 0.11.8 --locked
cargo install cargo-about --version 0.9.3 --locked --features cli
cargo build --release --locked -p moorline-app -p moorline-mcp
sh packaging/package.sh --format deb        # Linux; ещё --format appimage
sh packaging/package.sh --format dmg        # macOS
sh packaging/package.sh --format msi        # Windows, из Git Bash
```

Пакет появляется в `target/packages/moorline-<версия>-<os>-<arch>.<расширение>`; путь скрипт печатает
последней строкой. Если сборка шла с `--target <triple>`, передайте тот же `--target` скрипту.
Другой каталог для пакетов — `--out <каталог>`. Инструменты скачиваются при первой сборке:
для MSI cargo-packager берёт WiX 3.11 (сверяет SHA-256), для DMG — скрипт create-dmg с закреплённого
коммита. Для AppImage `linux/appimage-tools.sh` заранее кладёт AppRun, linuxdeploy, плагин appimage и
рантайм AppImage фиксированных версий и сверяет их SHA-256: cargo-packager сам взял бы плагин и рантайм
из «continuous»-релизов, которые меняются без предупреждения, и ничего не проверил бы.

Версию скрипт берёт у `moorline-app` (`[workspace.package] version` в корневом `Cargo.toml`)
и переводит в формат каждой системы:

- deb: `0.1.0-beta.1` → `0.1.0~beta.1` — dpkg ставит `~` раньше всего, и 0.1.0 потом считается новее.
  Зависимость `libc6 (>= …)` — самая новая версия glibc, которую требуют бинари: на системе старее
  apt откажется ставить пакет, а не установит неработающий;
- msi: Windows Installer принимает только числа: `0.1.0-beta.1` → `0.1.0.1`. Четвёртое число Windows
  при сравнении не учитывает, поэтому любая сборка 0.1.0 ставится поверх любой другой (так задано
  в шаблоне cargo-packager), а номер беты виден в имени файла.

## Релиз

1. Поднять `version` в `[workspace.package]` корневого `Cargo.toml`.
2. Поставить тег `v<версия>` (например `v0.1.0-beta.1`) и отправить его в GitHub.
3. `release.yml` проверит, что тег совпадает с версией, соберёт пакеты с нуля, без кэша, и сложит их
   с `SHA256SUMS` в черновик релиза (тег с `-` — пре-релиз). Черновик проверяет и публикует человек.

Сборки из `main`, из pull request'ов с изменениями в `packaging/` и ручные запуски (Run workflow)
только кладут файлы в артефакты запуска.

## Что пока не сделано

- **Подписи нет.** Windows SmartScreen и macOS Gatekeeper предупреждают при первом запуске
  (обход описан в корневом README). Для настоящей подписи cargo-packager читает сертификат macOS
  из `APPLE_CERTIFICATE`/`APPLE_CERTIFICATE_PASSWORD` и `macos.signingIdentity`, нотаризацию —
  из `APPLE_ID`/`APPLE_PASSWORD`/`APPLE_TEAM_ID`; для Windows — `windows.certificateThumbprint`
  или `windows.signCommand`. `sign-adhoc.sh` не трогает приложение с подписью Developer ID.
- Только x86_64 для Linux и Windows; MSI только на английском.
