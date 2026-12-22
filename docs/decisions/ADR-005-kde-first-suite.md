# ADR-005 — KDE-First CachyOS Network & Port Suite (v0.5.0)

- Tarih: 2026-12-20
- Durum: Kabul edildi

## Bağlam

`v0.2.0` ile birebir Omarchy parity portu tamamlandı, `ADR-004` (`v0.3.0`) ile
native Rust çekirdeğine geçildi ve `S15` (`v0.4.0`) ile ortak servis/uygulama
çözümlemesi eklendi. Kullanıcı, 4 fazlık yol haritasının tamamını onaylayarak
projeyi salt Omarchy portundan **CachyOS / KDE Plasma 6 için en iyi ağ ve port
yönetim paketine** dönüştürme kararı aldı.

## Karar

`vendor/` dizini ve `scripts/verify-upstream` lisans ve referans çapası olarak
korunurken, `src/` ve `backend/` katmanlarında şu 4 faz uygulanır:

1. **Faz 1 (Hızlı Düzeltmeler & Temizlik):** `ports/mod.rs` içinde yerel soket
   ön kontrolü, SMBIOS dizüstü `chassis_type` (`8/9/10/14`), TLS portları için
   `https://` ve sıkı IPv4/port `safeUrl` doğrulaması, `cachy-port-doctor`
   tek-örnek (`QLocalServer`) + `--page`/`--search` aktivasyonu, canlı yaş
   saati, `SettingsView` canlı `scanIntervalSec` ve `0.5.0` sürüm hizalaması.
2. **Faz 2 (Performans & Native Container Motoru):** `std::os::unix::net::UnixStream`
   üzerinden doğrudan HTTP/1.1 istemcisiyle sıfır alt süreçli Docker/Podman/Distrobox
   keşfi ve durdurma; `procfs::socket_holders_filtered` hedef inode filtresi;
   non-blocking `SOCK_NONBLOCK` + `libc::poll()` LAN tarayıcı; PTR TTL önbelleği
   ve diff-aware `MachineView`; `CachyPopup`, `DeviceTable`, `PortsView`,
   `MachineView`, `WatchView`, `HistoryView` içinde `ListView` sanallaştırması.
3. **Faz 3 (UI/UX & Paket Köprüsü):** Ports ↔ Port Doctor köprüsü, Port Doctor
   içinden güvenli `pidfd`/container/systemd-user eylemleri, `/proc/<pid>/cgroup`
   ile sıfır alt süreçli systemd unit ilişkilendirmesi, Ports popup satır içi
   detay çekmecesi + hızlı filtre çipleri + tek tık ignore/hide, opsiyonel
   `Follow Plasma` (`Kirigami.Theme`) tema modu, Port Doctor sadeleştirilmiş
   `TopBar`, `TopologyView` sağ Inspector paneli + `NEW` rozeti + çakışmasız
   yerleşim, tıklanabilir `ServicesView`, sütun sıralama, JSON/CSV dışa aktarma,
   çoklu arayüz seçici, pasif DNS-SD mDNS, opsiyonel salt-okunur firewall durumu,
   geçmiş diff kaydı ve opsiyonel KDE masaüstü bildirimleri.
4. **Faz 4 (Ekosistem & Eklentiler):** `zbus 5` (tokio'suz) tabanlı Rust D-Bus
   kullanıcı servisi (`cachy-ports daemon`, `org.cachy.Ports1` + KRunner
   `org.kde.krunner1`), `plasma5support` bağımlılığını kaldıran native Qt6 C++
   QML köprü eklentisi (`org.cachy.ports.bridge`), `NetworkSource` trait'i
   (UniFi, Tailscale local API, Pi-hole/AdGuard Home, OpenWrt/OPNsense/MikroTik),
   `~/.config/cachy-ports/rules.json` kullanıcı kuralları/notları ve geliştirici
   CLI (`ls`, `who`, `free`, `watch`, `completions`).

## Sonuçlar

- `plasma5support` çalışma zamanı bağımlılığı kaldırılır; `cachy-ports-core`
  native Qt6 QML köprüsü + D-Bus + systemd user + KRunner dosyalarını paketler.
- Tüm güvenlik sınırları (tüm QML `Text.PlainText`, kapalı popup'ta editör yok,
  kabuksuz yürütme, `pidfd` kimlik doğrulaması, yerel soket ve özel IPv4 beyaz
  listesi) korunur ve testlerle kilitlenir.
- `tests/port_doctor/test_upstream_views.py` artık 10 dosya için bayt-aynı
  kısıt yerine tüm görünümlerin `Text.PlainText`, doğru glif ve güvenlik
  sözleşmelerini doğrular.
