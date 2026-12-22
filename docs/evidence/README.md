# Kanıt arşivi

Bu klasör planlama, uygulama ve doğrulama sırasında üretilen kanıtları tutar.
Hassas tam masaüstü ekran görüntüleri ve kişisel veriler arşive alınmaz.

## Güncel doğrulama özeti (v0.5.0 — ADR-005)

- **Pinli upstream doğrulaması:** `scripts/verify-upstream` → 3 pin / 88 dosya OK.
- **Rust çekirdeği:** `cargo clippy --all-targets -- -D warnings` (**0 uyarı**) + `cargo test --release --locked` → **54/54** birim testi OK (`unix_http` satır/CRLF/erken EOF sınırları, `rules` symlink reddi, `sources` eşzamanlı toplama + adım paylaşım bütçesi (`BudgetDeadline`) + Pi-hole v6 `/api/auth` oturum değişimi/çıkış + OpenWrt `ubus` `session.login`/`luci-rpc.getDHCPLeases`/`session.destroy` + OPNsense `get_arp`/`getArp`, `verify_tls` varsayılanı ve `0600`/symlink denetimi, `is_safe_local_url` sıkı IPv4/IPv6 parantez ayrımı, `spawn_blocking_or` panik/eşzamanlılık koruması, `firewall` tam port aralıkları + UFW `DEFAULT_INPUT_POLICY` + devre dışı UFW→`firewalld` geçişi + çalışma zamanı `org.fedoraproject.FirewallD1` D-Bus / `unknown` gerilemesi, `procfs`, Docker/Podman Unix soket HTTP + çözülemeyen bağlam reddi, Tailscale LocalAPI, KRunner sorgu ayrıştırıcı, non-blocking `poll()`, `netlink`, `config`, `apps`).
- **Ports Python + D-Bus/KRunner:** `tests/ports` → **56/56** OK (`test_cli.py` + TCP/UDP hedef tekilleştirmeli `free --yes --json` uçtan uca çocuk süreç testi, `test_helper.py`, `test_panel_markup.py`, `test_security.py`, `test_dbus_krunner.py` izole `dbus-run-session` üzerinde `org.cachy.Ports1` + `org.kde.krunner1`).
- **Port Doctor Python:** `tests/port_doctor` → **85/85** OK (single-instance `flock` yarış koruması + bağlantı tampon boşaltma + dict-dışı JSON reddi + boyut/sayfa beyaz listesi, `exportText` özel dışa aktarma dizini + `O_EXCL|O_NOFOLLOW`, `readRulesJson`/`saveRulesJson` `O_NOFOLLOW`+`fstat`+256 KiB sınırı, artımlı UTF-8 çözücülü `CachyProcess` + `StdioCollector` 4 MiB sınırı, sıkı `is_safe_local_url`, `HostConfig`, `host_smoke`, `ListView` sanallaştırma ve `Text.PlainText` kontrolleri).
- **QML testleri (`qmltestrunner` + `org.cachy.ports.bridge`):** `tests/qml` (**6/6**, reaktif `DoctorPalette` + `plasma` tema modu dahil) + `tests/ports/qml` (**51/51**, `CachyNativeProcess` bloklamayan `detachProcess` + artımlı `QStringDecoder` UTF-8 + 4 MiB cap testi, `CachyDbusClient::execDetached` sıkı argüman/IPv4/IPv6 beyaz liste testi ve `Plasmoid.configuration` bağlamasını koruyan `settingUpdated` testi dahil, sıfır `plasma5support`).
- **Font kapsaması:** `tests/test_font_coverage.py` → **2/2** OK (`JetBrainsMono Nerd Font` sistemde doğrulandı).
- **Offscreen ekran görüntüleri:** `render_ports.py` (**11/11**, 0 uyarı) ve `render_doctor.py` (**10/10**, 0 uyarı) → `screens/`.
- **Performans (`perf/report.md`, `perf/results.json`):** 512 listener Ports popup `applyScan` **72.0 ms** (önce 480.0 ms, 6.7× hızlı) ve **117,644 KiB** Peak RSS (önce 262,364 KiB, -%55); 384 host Port Doctor **203,772 KiB** Peak RSS (önce 359,984 KiB, -%43).
- **Paketleme & kurulum:** `makepkg` ile 3 split paket (`cachy-ports-core`, `cachy-port-doctor`, `plasma6-applets-cachy-ports` `0.5.0-1`) derlendi, `pacman -U` ile kuruldu, `cachy-ports.service` etkinleştirildi (`org.cachy.Ports1` + `/KRunner` canlı doğrulandı) ve `plasmawindowed --smoke-test org.cachy.ports` çıkış kodu `0` verdi.

## Tarihsel kanıt dosyaları (v0.2.0 / v0.3.0 baseline)

- `final-gate.log` — v0.3.0 hibrit Rust kapı günlüğü.
- `upstream-port-doctor-unittest.log` — `vendor/upstream/omarchy-port-doctor` pinli kopyası (126 test, OK).
- `upstream-ports-unittest.log` — `vendor/upstream/omarchy-ports` pinli kopyası (109 test, OK).
- `port-doctor-tests.log`, `ports-python-tests.log`, `ports-qml-tests.log`, `ports-qml-junit.xml` — ilk v0.2.0 teslim günlükleri.
- `wayland-live-smoke.log`, `plasmawindowed-ports-smoke-offscreen.log`, `kpackagetool-ports-install.log`, `packaging-install-smoke.log`, `installed-verification.log`, `font-glyph-coverage.log` — v0.2.0/v0.3.0 kurulum ve ortam günlükleri.
- `probes/` — CachyOS KDE Plasma 6.8.4 ortam probe'ları (`docs/analysis/cachyos-target.md`).
