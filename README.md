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
- Jeden pasek na górze: ustawienia i przyciski okna w tej samej linii, przeciąganie i podwójne kliknięcie jak w zwykłym oknie
- Konta Spotify, SoundCloud i YouTube Music na jednym ekranie: playlisty, polubione i strona główna. Muzyka ze Spotify gra z SoundCloud lub YouTube Music
- Gotowe okładki playlist
- Aktualizacje w tle: Ustawienia, O aplikacji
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

### Jak działają aktualizacje

Program sprawdza ostatnie wydanie w Releases 20 sekund po starcie i co 6 godzin. Pobiera plik dla swojego rodzaju instalacji i używa go tylko wtedy, gdy zgadza się suma SHA-256 podana przez GitHub. Instalator Windows uruchamia się bez okien po zamknięciu programu, a wersja portable i AppImage podmieniają swój plik. Pakiety `.deb` i `.rpm` należą do systemu, więc program tylko informuje o nowej wersji.

Wersje oznaczone jako pre-release nie są proponowane. Nie zmieniaj nazw plików w wydaniu, bo program je po nich rozpoznaje.

## Struktura

| Ścieżka | Rola |
| :--- | :--- |
| `ui/` | interfejs wbudowany w program |
| `src-tauri/src/main.rs` | okno, zasobnik, zapisywanie plików |
| `src-tauri/src/server.rs` | lokalny serwer na `127.0.0.1:41837`, dostępny tylko dla okna programu |
| `src-tauri/src/update.rs` | aktualizacje |
| `src-tauri/src/services/` | SoundCloud, YouTube Music, konta i logowanie, teksty, dodatki, Discord |
| `ui/js/titlebar.js` | pasek tytułu |
| `tools/make-covers.mjs` | rysuje okładki playlist z `ui/covers/playlists` |

Logowanie otwiera prawdziwą stronę serwisu w prywatnym oknie. Metody, które tam nie działają, ukrywa skrypt `services/login_page.js`, który nadaje też stronom kolory aplikacji i pasek z prawdziwym adresem. Sesje Spotify i YouTube Music są w plikach `spotify.json` i `youtube.json` w folderze konfiguracji programu, poza interfejsem. Dane odtwarzacza webowego Spotify (wersja, skróty zapytań) są stałymi w `services/spotify_account.rs` i mogą wymagać aktualizacji razem z wersją w Kotlinie.

Nie zmieniaj portu: biblioteka i ustawienia są przypisane do tego adresu.

## Licencja

[MIT](LICENSE). Części przeniesione z MetroWave i Metrolist pozostają na GPL-3.0, więc cały program rozpowszechniaj zgodnie z GPL-3.0. Szczegóły są w [NOTICE.md](NOTICE.md).
