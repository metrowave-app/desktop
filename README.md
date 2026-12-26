# MetroWave Desktop

[MetroWave](https://github.com/metrowave-app/metrowave) dla systemów Windows i Linux, napisany w Ruście. Interfejs pochodzi z [MetroWave PWA](https://github.com/metrowave-app/PWA), a zapytania do serwisów muzycznych obsługuje serwer wbudowany w program. Nie potrzebuje Cloudflare ani żadnego hostingu.

## Instalacja

Gotowe pliki są w zakładce Actions, w najnowszym zakończonym przebiegu **Build**, a po dodaniu taga także w Releases.

| System | Plik |
| :--- | :--- |
| Windows 10 i 11 | `MetroWave_*_x64-setup.exe` lub wersja bez instalacji `MetroWave-portable.exe` |
| Debian, Ubuntu, Mint | `MetroWave_*_amd64.deb` |
| Fedora, openSUSE | `MetroWave-*.x86_64.rpm` |
| Inne dystrybucje | `MetroWave_*_amd64.AppImage` |

Instalator nie jest podpisany certyfikatem, więc Windows może pokazać ostrzeżenie SmartScreen.

## Funkcje na komputerze

- Zasobnik systemowy ze sterowaniem i opcją odtwarzania po zamknięciu okna
- Klawisze multimedialne, skróty klawiszowe i regulacja głośności
- Discord Rich Presence: Ustawienia, Integracje, Discord
- Biblioteka z PWA: zapisz kopię w PWA i przywróć ją w Ustawienia, Pamięć

## Discord Rich Presence

Preset MetroWave pokazuje `🎤 Słucha: tytuł - wykonawca` i `🔑 Na: źródło`. Oba wiersze zmieniają się na żywo. Presety są w `ui/js/discord.js`, a ID aplikacji, grafika i przyciski w `src-tauri/src/services/discord.rs`. We własnym presecie działają pola `{title}`, `{artist}`, `{album}` i `{source}`.

## Budowanie

Wymagane: Rust 1.92 lub nowszy i Node.js. Na Debianie i Ubuntu także:

```bash
sudo apt install build-essential libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev patchelf
```

```bash
npx @tauri-apps/cli@2 build
```

Pliki trafiają do `src-tauri/target/release/bundle`. Test zgodności z oryginalnym `_worker.js`:

```bash
cd src-tauri
METROWAVE_WORKER=/sciezka/do/PWA/_worker.js cargo test
```

### Nowe wydanie

Zmień wersję w `src-tauri/Cargo.toml` i `ui/js/config.js`, a potem wypchnij tag, na przykład `v1.0.1`. GitHub Actions zbuduje paczki i doda je do Releases.

## Struktura

| Ścieżka | Rola |
| :--- | :--- |
| `ui/` | interfejs wbudowany w program |
| `src-tauri/src/main.rs` | okno, zasobnik, zapisywanie plików |
| `src-tauri/src/server.rs` | lokalny serwer na `127.0.0.1:41837`, dostępny tylko dla okna programu |
| `src-tauri/src/services/` | SoundCloud, YouTube Music, Spotify, teksty, dodatki, Discord |

Nie zmieniaj portu: biblioteka i ustawienia są przypisane do tego adresu.

## Licencja

[MIT](LICENSE). Części przeniesione z MetroWave i Metrolist pozostają na GPL-3.0, więc cały program rozpowszechniaj zgodnie z GPL-3.0. Szczegóły są w [NOTICE.md](NOTICE.md).
