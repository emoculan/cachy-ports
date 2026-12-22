# ADR-004 — Hybrid Rust backend + QML UI (v0.3.0)

- Tarih: 2026-12-20
- Durum: Kabul edildi

## Bağlam

İlk port sürümü (`0.2.0-1`) upstream Python backend'lerini bayt-aynı koruyordu;
ancak bu yapı:

- Ports widget'ında her 5 sn'de bir `cachy-ports-helper` + `ports.py` + `ss`
  (3 süreç) doğurarak medyan ~85.7 ms gecikme üretiyordu;
- Port Doctor'da her 2.5 sn'de bir yeni `python3` + `ip` süreci açıyordu;
- `cachy-ports-core` için `python` ve `iproute2` çalışma zamanı bağımlılığı
  gerektiriyordu.

Kullanıcı, QML arayüzünü ve Plasma 6 entegrasyonunu koruyarak **hibrit mimariye**
(Rust backend/helper/CLI + QML UI) geçilmesini ve gereksiz bağımlılık
kullanılmamasını seçti.

## Karar

Tek bir multi-call Rust ikilisi (`cachy-ports` + symlink `cachy-ports-helper`)
tüm Python backend, CLI ve helper katmanlarının yerini alır:

- **Minimal bağımlılık bütçesi (4 aktif crate):**
  1. `libc 0.2` — doğrudan `NETLINK_SOCK_DIAG`, `NETLINK_ROUTE` (`RTM_GETNEIGH`),
     `getifaddrs`, `pidfd_open`/`pidfd_send_signal`, `getnameinfo`, `setsid`,
     `poll`, `killpg`.
  2. `serde 1` (`derive`) ve `serde_json 1` — JSON kontrat serileştirme.
  3. `ureq 3` (`rustls`, `platform-verifier`, default-features kapalı) — UniFi
     HTTPS istemcisi (`proxy(None)`, `max_redirects(0)`, TLS doğrulaması varsayılan
     açık, `openssl-sys` yok).
  - `clap`, `tokio`, `reqwest`, `regex`, `chrono`, `anyhow`, `thiserror` kullanılmaz.
- **Sıfır `ss` / `ip` / `python3` spawn:**
  - Ports soket keşfi doğrudan Linux `NETLINK_SOCK_DIAG` (hata/izin durumunda
    `/proc/net` fallback) + `/proc` sahiplik taraması kullanır.
  - Port Doctor `getifaddrs()`, `/proc/net/route`, `NETLINK_ROUTE` `RTM_GETNEIGH`,
    `/proc/net/{tcp,tcp6,udp,udp6}`, ham UDP mDNS ve sınırlı TCP connect havuzu
    (128 worker) kullanır.
- **Geriye uyumlu `--helper <path>` modu:** QML entegrasyon testleri hâlâ
  `--helper <fixture.py>` ile Python fixture'larını izole ortamda (`-I -B`),
  süreç grubu timeout'u ve 2 MiB stdout sınırı altında çalıştırabilir.
- **Arayüz ve güvenlik sınırları korunur:** Tüm JSON anahtarları/türleri upstream
  QML beklentisiyle birebir aynıdır; Port Doctor `AppView.qml` + 15 görünüm ve
  Ports `PlasmoidItem` appleti değişmeden çalışır.
- **Bulgu düzeltmeleri:** `config.rs` Plasma applet okumalarını `plugin=org.cachy.ports`
  gruplarıyla sınırlar; `bridge.py` `waitForFinished(1000)` kullanır; `app.py`
  geliştirme ağacında repo-içi yolları `/usr` yollarına tercih eder; Ports ikonu
  native Plasma sağ tık menüsü + orta tık yenileme kullanır (S13).

## Sonuçlar

- Paket `arch=('x86_64')` olur; `cachy-ports-core` yalnızca `ttf-jetbrains-mono-nerd`
  ve `noto-fonts` bağımlılığı taşır (`python`/`iproute2` kalkar).
- Ports appleti çalışma zamanında tamamen Python'suz hale gelir (`--panel-env-json`
  dahil).
- `vendor/` dizini ve `scripts/verify-upstream` lisans ve QML referans çapası
  olarak korunur.
