# cachy-ports

**CachyOS ve KDE Plasma 6 (Wayland)** için geliştirilmiş native **Rust + Qt6 QML** ağ ve port yönetim paketi (`v0.5.0`).

---

## Nedir?

`cachy-ports`, bilgisayarında ve yerel ağında (LAN) hangi portların açık olduğunu, bu portları hangi uygulama, container veya `systemd` servisinin dinlediğini, ağa ne kadar maruz kaldığını tek yerden görüp yönetmeni sağlayan **4 parçalı bütünleşik bir masaüstü araç paketidir**:

1. **Ports (KDE Plasma 6 Panel Appleti — `org.cachy.ports`)**
   Görev çubuğunda duran radar ikonuna tek tıkla yerel dinleyici soketlerini (`YOUR PROCESSES`, `CONTAINERS`, `SYSTEM`) listeler; tarayıcıda açma, URL/komut kopyalama, güvenli süreç sonlandırma (`pidfd`), container veya `systemd --user` servisi durdurma imkânı verir. `plasma5support` bağımlılığı yoktur; native Qt6 C++ QML köprüsü ve D-Bus üzerinden çalışır.
2. **Port Doctor (Tam Pencere Uygulaması + Sistem Tepsisi — `cachy-port-doctor`)**
   Yerel ağının (LAN) görsel topoloji haritasını, bağlı cihaz tablosunu, sağdaki **Device Inspector** panelini, makine dinleyici ve aktif bağlantı görünümünü, güvenlik/maruziyet gözlemlerini (`Vulnerabilities`), tarama diff geçmişini (`History`) ve kaynak durumlarını tek pencerede sunar.
3. **D-Bus & KRunner Kullanıcı Servisi (`cachy-ports daemon`)**
   `org.cachy.Ports1` oturum servisini ve Plasma **KRunner** (`Alt+Space`) eklentisini çalıştırır. Arka planda port değişikliklerini olay-tabanlı (`PortsChanged`) yayınlar ve isteğe bağlı KDE masaüstü bildirimi gönderir.
4. **Geliştirici CLI (`cachy-ports`)**
   Terminalden 1–30 ms içinde portları listeleyen (`ls`), bir portu kimin tuttuğunu gösteren (`who`), güvenli biçimde serbest bırakan (`free`), canlı değişiklik akışı izleyen (`watch`) ve ayarları yöneten tek bir multi-call Rust ikilisidir.

---

## Ne İşe Yarar?

### Günlük Geliştirme ve Sistem Yönetimi
- **"3000 / 5432 / 8080 portunu kim tutuyor?" sorusunu anında yanıtlar:** `node`, `python3`, `java`, `dotnet` gibi genel çalışma zamanlarını gerçek betik/modül/JAR adına (`vite`, `worker_api.py`, `kafka-ui.jar`) ve Linux'un 15 baytlık kesik `comm` değerini tam ikili adına çözer.
- **Docker, Podman ve Distrobox desteği (sıfır CLI spawn):** Doğrudan Unix soketi (`/run/docker.sock`, `$XDG_RUNTIME_DIR/podman/podman.sock`, `/run/podman/podman.sock`) üzerinden HTTP/1.1 ile çalışır; çalışan container'ların port eşlemelerini, Compose proje/servis adlarını ve çalışma zamanını (`docker` / `podman` / `distrobox`) listeler ve tek tıkla durdurur.
- **`systemd` unit ilişkilendirmesi:** `/proc/<pid>/cgroup` okuyarak (alt süreç açmadan) dinleyici sürecin hangi sistem veya kullanıcı servisine (`nginx.service`, `caddy.service` vb.) ait olduğunu gösterir. Kullanıcı servislerini doğrudan `systemctl --user stop|restart` ile durdurup yeniden başlatabilirsin (`Restart=always` tuzağına düşmeden).
- **KRunner (`Alt+Space`) entegrasyonu:** Herhangi bir pencere açmadan `Alt+Space` basıp `:3000`, `port 5432`, `ports lan` veya `ports docker` yazarak sonucu tarayıcıda açabilir, URL'sini kopyalayabilir, süreci durdurabilir veya Port Doctor'da inceleyebilirsin.
- **Ağ Topolojisi & Çoklu Ağ Kaynakları (`NetworkSource`):**
  - Non-blocking `poll()` TCP tarayıcı, Linux `NETLINK_ROUTE` ARP/komşu tablosu, PTR ters DNS (60 sn TTL önbellekli) ve pasif DNS-SD mDNS (`_http`, `_ssh`, `_smb`, `_ipp`) ile yerel alt ağı hızlıca haritalar.
  - **Tailscale** (`/run/tailscale/tailscaled.sock`) otomatik algılanır; isteğe bağlı olarak **UniFi Controller**, **Pi-hole**, **AdGuard Home** ve **OpenWrt / OPNsense / MikroTik** kaynakları takılabilir.
- **Maruziyet Gözlemleri, Firewall Kontrolü ve Kullanıcı Kuralları:**
  - LAN'a açık veritabanı, Telnet, FTP, VNC, geliştirme sunucusu gibi portları `Vulnerabilities` sayfasında özetler; `~/.config/cachy-ports/rules.json` ile kendi servis portlarını, özel kurallarını, susturma istisnalarını ve cihaz notlarını tanımlayabilirsin.
  - Varsayılan kapalı, salt-okunur `firewallCheck` seçeneği ile `ufw` / `firewalld` kurallarına göre yerel LAN portlarının gerçekten açık mı yoksa engelli mi olduğunu görebilirsin.

### Güvenlik, Gizlilik ve Performans İlkeleri
- **Kabuksuz (no-shell) yürütme:** Rust backend, C++ QML köprüsü ve Python host'u hiçbir yerde `/bin/sh` veya `shell=True` kullanmaz; tüm harici çağrılar doğrudan `argv` dizisiyle çalışır.
- **Yarış-durumsuz süreç sonlandırma:** Sinyal göndermeden önce Linux `pidfd_open` + `/proc/<pid>/stat` başlangıç zamanı + UID + `service manager` doğrulaması yapar; PID geri dönüşümünde yanlış süreci öldürmez.
- **Sıkı ağ ve UI sınırları:** LAN taraması yalnızca özel IPv4 (RFC 1918, CGNAT, link-local) adreslerine izin verir; tüm QML `Text` öğeleri `Text.PlainText` zorunluluğu taşır; Ports popup'ındaki metin girişi yalnızca popup açıkken oluşturulur (Wayland pano dinleme sızıntısını önler); tarama geçmişi varsayılan olarak yalnızca RAM'de tutulur.
- **Ölçülen performans (`v0.5.0`, `docs/evidence/perf/report.md`):**
  - 512 dinleyici ile Ports popup `applyScan`: **72.0 ms** (`v0.4.0` `Repeater`: 480.0 ms → **6.7× hızlı**), Peak RSS **117 MiB** (önce 262 MiB → **-%55 bellek**).
  - 384 host ile Port Doctor Peak RSS: **203 MiB** (önce 360 MiB → **-%43 bellek**).

---

## Nasıl Kurulur?

### 1. CachyOS / Arch Linux — Split Paketlerle Kurulum (Önerilen)

Depoda üç ayrı Arch paketi üreten tek bir `packaging/PKGBUILD` bulunur:
- `cachy-ports-core` — Rust ikilisi (`cachy-ports` / `cachy-ports-helper`), native Qt6 QML köprüsü (`org.cachy.ports.bridge`), compat QML, `cachy-ports.service`, D-Bus aktivasyon dosyası, KRunner eklentisi ve bash/zsh/fish tamamlamaları.
- `cachy-port-doctor` — Port Doctor tam pencere uygulaması + tray + masaüstü kısayolu.
- `plasma6-applets-cachy-ports` — Plasma 6 panel appleti (`org.cachy.ports`).

**Derleme bağımlılıkları:** `rust`, `cmake`, `ninja`, `qt6-base`, `qt6-declarative`, `base-devel`.

```bash
git clone <repo-url> cachy-ports
cd cachy-ports

# 1. Split paketleri derle (testler check() aşamasında otomatik çalışır)
mkdir -p /tmp/cachy-ports-build /tmp/cachy-ports-pkg
(cd packaging && BUILDDIR=/tmp/cachy-ports-build PKGDEST=/tmp/cachy-ports-pkg makepkg -f --noconfirm)

# 2. Paketleri kur
sudo pacman -U /tmp/cachy-ports-pkg/*-0.5.0-1-x86_64.pkg.tar.zst

# 3. D-Bus & KRunner kullanıcı servisini etkinleştir ve başlat
systemctl --user daemon-reload
systemctl --user enable --now cachy-ports.service
```

**İlk kurulum sonrası Plasma & KRunner yenileme (isteğe bağlı):**
- Panelde widget'ı eklemek için: Panel'e sağ tık → **Add or Manage Widgets…** → **Ports** ekle.
- Daha önceki bir sürümden güncellediysen önbelleği tazelemek için:
  ```bash
  systemctl --user restart plasma-plasmashell.service
  systemctl --user restart plasma-krunner.service
  ```

### Opsiyonel Bağımlılıklar
- `docker` — Docker container portlarını tespit etmek ve durdurmak için.
- `podman` — Rootless/sistem Podman ve Distrobox container'ları için.
- `tailscale` — Çevrimiçi tailnet cihazlarını `/run/tailscale/tailscaled.sock` üzerinden otomatik göstermek için.

### Kaldırma

```bash
systemctl --user disable --now cachy-ports.service
sudo pacman -Rns plasma6-applets-cachy-ports cachy-port-doctor cachy-ports-core
```

---

## Nasıl Kullanılır?

### 1. Ports (Plasma 6 Panel Appleti)

- **Panel ikonu:**
  - **Sol tık:** Popup kartını açar / kapatır.
  - **Orta tık:** Anında yeniden tarar.
  - **Sağ tık:** Plasma'nın yerel menüsünü açar (**Refresh**, **Open Port Doctor**, **Configure Ports…**).
  - İkon rengi `iconAlert` ayarına göre (`Network`, `Network and VPN`, `Never`) ağa açık port varken uyarı rengine döner.
- **Popup içi etkileşim ve kısayollar:**
  - Üst çubuktaki **All / LAN / VPN / Containers** çipleriyle hızlı filtrele; sağ üstteki topoloji ikonuyla doğrudan **Port Doctor**'ı aç.
  - `↑` / `↓` veya `j` / `k`: satırlar arası gezinme
  - `Enter` / `Space`: tarayıcıda aç (`http://` veya TLS portlarında `https://`)
  - `c`: URL'yi panoya kopyala (`wl-copy`)
  - `i` (veya satırdaki bilgi ikonu): satır içi detay çekmecesini aç/kapa (**Copy cmd**, **Stop unit**, **Ignore :port**, **Hide**, **Port Doctor**)
  - `x` / `Delete`: süreci nazikçe sonlandır (`SIGTERM`) veya container'ı durdur
  - `Shift+K`: süreci zorla öldür (`SIGKILL`)
  - `/` veya rakam (`0-9`): filtre kutusuna odaklanıp aramaya başla
  - `r`: hemen yenile
  - `Esc`: önce filtreyi temizler, ikinci basışta popup'ı kapatır
- **Tema ayarı:** Applet ayarlarından (`Configure Ports…`) **Omarchy (Dark Charcoal)** ile **Follow Plasma Theme** arasında geçiş yapabilirsin.

### 2. Port Doctor (Tam Pencere Uygulaması)

Uygulama menüsünden **Port Doctor** olarak veya terminalden başlat:

```bash
cachy-port-doctor                              # Normal açılış (tepside çalışır)
cachy-port-doctor --hidden                     # Sistem tepsisinde gizli başlat
cachy-port-doctor --page ports --search 5432   # Doğrudan Open Ports sayfasını 5432 filtresiyle aç
cachy-port-doctor --page machine               # Doğrudan This Machine sayfasını aç
```

Uygulama zaten çalışıyorsa tekrar çağrıldığında yeni örnek açmaz; mevcut pencereyi öne getirip istenen sayfaya/aramaya geçer.

- **Sayfalar:**
  - **Network Map (`Map / List / Table`):** Ağ topolojisi, yeni katılan cihazlarda `NEW` rozeti ve bir düğüme tıklayınca sağda açılan **Device Inspector** paneli (IP, MAC, üretici, mDNS servisleri, açık portlar, **Open Web / Copy IP / Copy SSH / Open Ports**).
  - **Devices:** Durum/ağ çipleri, tıklanabilir sütun sıralaması ve genişletilebilir detay satırları.
  - **Open Ports:** LAN + yerel dinleyiciler (`Localhost` çipiyle 127.0.0.1 dahil), `APPLICATION` + `systemd` unit + container/firewall bilgisi ve satır içi aksiyonlar.
  - **Services:** Ağ genelindeki servis kartları — bir karta tıklamak ilgili servise filtrelenmiş **Open Ports** görünümünü açar.
  - **This Machine (`<hostname>`):** Canlı (2.5 sn) dinleyiciler ve aktif bağlantılar (`LAN / PRIVATE / INTERNET / LOOPBACK`), trafik dağılımı ve doğrudan süreç/container/systemd-user kontrolleri.
  - **Vulnerabilities:** Yerleşik maruziyet kuralları + `rules.json` özel kuralları + tek tık **Suppress** susturma.
  - **History:** Oturum tarama geçmişi ve her tarama için `+added / -removed` host ve port diff detayları.
  - **Settings:** Canlı tarama aralığı (`30s`–`1 hour`), tarama profili, tema (`Omarchy` / `Follow Plasma`), masaüstü bildirimleri, salt-okunur firewall kontrolü ve **Network sources → Test Connections**.
- **Klavye & Üst Çubuk Kısayolları:**
  - `Ctrl+F`: arama kutusuna odaklan · `Ctrl+R`: ağı yeniden tara
  - `Esc`: sırasıyla onay penceresini kapat → aramayı temizle → Inspector'ı kapat → pencereyi tepsiye gizle
  - Üst çubuktaki **Export** butonu: sol tık **JSON**, sağ tık **CSV** olarak `~/Downloads/` içine dışa aktarır.
  - Birden fazla özel ağ arayüzü varsa CIDR yanındaki arayüz etiketine tıklayarak alt ağlar arasında geçiş yapabilirsin.

### 3. KRunner (`Alt+Space`)

`cachy-ports.service` çalışırken `Alt+Space` ile KRunner'ı açıp doğrudan sorgula:

| Sorgu | Ne yapar? |
|---|---|
| `:3000` | 3000 portunu dinleyen süreç/container'ı gösterir |
| `port 5432` | 5432 portunu veya bu metinle eşleşen dinleyiciyi listeler |
| `ports` | Tüm yerel dinleyicileri listeler |
| `ports lan` | Yalnızca LAN'a açık dinleyicileri filtreler |
| `ports docker` | Çalışan Docker/Podman/Distrobox portlarını filtreler |
| `ports nginx` | Uygulama / servis / systemd unit adına göre arar |

Her sonuçta **Open in Browser**, **Copy URL**, **Stop / Terminate** ve **Inspect in Port Doctor** eylemleri kullanılabilir.

### 4. Komut Satırı (`cachy-ports` CLI)

```bash
# Dinleyicileri tablo veya JSON olarak listele
cachy-ports ls
cachy-ports ls --lan --udp
cachy-ports ls --json

# Belirli bir portun sahibini (PID, systemd unit, cwd, komut, URL) incele
cachy-ports who 8080
cachy-ports who 5432 --json

# Portu tutan süreci/container'ı pidfd doğrulamasıyla güvenli şekilde durdur
cachy-ports free 3000                # Onaylı SIGTERM / container stop
cachy-ports free 3000 --force --yes  # Onaysız SIGKILL (betikler için)

# Canlı + / - port değişiklik akışını izle
cachy-ports watch --interval 2 --lan

# Port Doctor tarama ve kaynak kontrolü
cachy-ports doctor machine
cachy-ports doctor lan --interface wlan0
cachy-ports doctor test-sources

# Kullanıcı kuralları ve kabuk tamamlama
cachy-ports rules path
cachy-ports rules validate
cachy-ports completions zsh

# Ortak ayarları oku / yaz
cachy-ports get scanIntervalSec
cachy-ports set scanIntervalSec 120
cachy-ports set themeMode plasma
cachy-ports set notificationsEnabled true
cachy-ports set firewallCheck true
cachy-ports set dev.reuk.ports showSystem off
cachy-ports set dev.reuk.ports ignoredPorts "53,631,5353"
```

---

## Yapılandırma Dosyaları

Tüm yapılandırma dosyaları `$XDG_CONFIG_HOME` (varsayılan `~/.config`) altındadır; hassas kimlik dosyaları `chmod 600` ile korunmalıdır.

### 1. Ortak Ayarlar — `~/.config/cachy-ports/config.json`
`cachy-ports set` veya `Settings` / Plasma applet ayarları tarafından otomatik yönetilir (`CACHY_PORTS_CONFIG_DIR` ile değiştirilebilir):

```json
{
  "version": 1,
  "scanIntervalSec": 300,
  "themeMode": "omarchy",
  "notificationsEnabled": false,
  "firewallCheck": false,
  "preferredInterface": "",
  "plugins": {
    "dev.reuk.ports": {
      "refreshIntervalSec": 5,
      "iconAlert": "Network",
      "ignoredPorts": "53,631,5353",
      "hiddenNames": "",
      "showSystem": true,
      "showGuesses": true,
      "includeDocker": true,
      "includeUdp": false,
      "confirmActions": true,
      "themeMode": "omarchy"
    }
  }
}
```

### 2. Kullanıcı Kuralları ve Cihaz Notları — `~/.config/cachy-ports/rules.json`
İsteğe bağlıdır (kullanıcı oluşturmadıkça dosya yaratılmaz). Doğrulamak için `cachy-ports rules validate` çalıştırılabilir:

```json
{
  "version": 1,
  "services": {
    "tcp:9229": { "slug": "node-debug", "display": "Node Inspector", "class": "web" }
  },
  "watch": {
    "suppress": [
      { "ip": "192.168.1.50", "port": 5432, "reason": "Ev içi NAS Postgres" }
    ],
    "rules": [
      {
        "ports": [9229],
        "severity": "review",
        "title": "Node Inspector exposed",
        "detail": "V8 debugger LAN üzerinden erişilebilir durumda."
      }
    ]
  },
  "aliases": {
    "192.168.1.50": { "name": "TrueNAS", "note": "Ana depolama sunucusu" }
  }
}
```

### 3. Ağ Kaynakları — UniFi, Pi-hole, AdGuard Home, Router API
- **Tailscale:** Ek ayar gerekmez; `/run/tailscale/tailscaled.sock` varsa otomatik okunur.
- **UniFi Controller:** `~/.config/port-doctor/unifi.env` (`chmod 600`, yalnızca özel IPv4):
  ```dotenv
  UNIFI_HOST=192.168.1.1
  UNIFI_API_KEY=readonly-api-key
  UNIFI_SITE=default
  UNIFI_VERIFY_TLS=true
  ```
- **Pi-hole / AdGuard Home / OpenWrt / OPNsense / MikroTik:** `~/.config/port-doctor/sources.json` (`chmod 600`, yalnızca özel IPv4):
  ```json
  {
    "pihole": { "host": "192.168.1.2", "port": 80, "https": false, "apiKey": "..." },
    "adguard": { "host": "192.168.1.3", "port": 3000, "https": false, "username": "...", "password": "..." },
    "router": { "kind": "opnsense", "host": "192.168.1.1", "https": true, "verifyTls": true, "username": "...", "password": "..." }
  }
  ```

---

## Depo Düzeni ve Geliştirme

```text
backend/src/                    Native Rust backend, D-Bus/KRunner daemon, helper ve CLI
src/qml_plugin/                 Native Qt6 C++ QML köprü eklentisi (org.cachy.ports.bridge)
src/cachy_port_doctor/          Port Doctor PySide6 host (app, bridge, config, qml/)
src/ports/package/              Plasma 6 appleti (org.cachy.ports, plasma5support yok)
src/qml/qs/                     Omarchy / Follow Plasma uyumluluk QML modülü (Commons + Ui)
vendor/upstream/                Pinli upstream kopyalar (UPSTREAM.json + SHA256SUMS)
packaging/                      Split PKGBUILD, systemd user unit, D-Bus ve KRunner dosyaları
tests/                          Rust, Python, D-Bus/KRunner, QML, font, perf ve render testleri
docs/                           Mimari ADR'ler (ADR-000..005), parity checklist ve kanıtlar
```

### Yerel Derleme ve Tam Test Takımı

```bash
# 1. Rust backend + Qt6 C++ QML köprüsü
cargo test
cargo build --release
cmake -S src/qml_plugin -B target/qml -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build target/qml

# 2. Pinli upstream bütünlüğü ve Python / D-Bus / KRunner testleri
PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 -B scripts/verify-upstream
PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 -B -m unittest discover -s tests/ports -p 'test_*.py' -v
PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 -B -m unittest discover -s tests/port_doctor -p 'test_*.py' -v
PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 -B -m unittest tests/test_font_coverage.py -v

# 3. Compat + Ports QML testleri (offscreen)
QML_IMPORT_PATH="$PWD/src/qml:$PWD/target/qml" QT_QPA_PLATFORM=offscreen \
  /usr/lib/qt6/bin/qmltestrunner -input tests/qml
QML_IMPORT_PATH="$PWD/src/qml:$PWD/target/qml" QT_QPA_PLATFORM=offscreen \
  /usr/lib/qt6/bin/qmltestrunner -input tests/ports/qml

# 4. Performans ve ekran görüntüsü doğrulaması
PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 -B tests/perf/benchmarks.py
QT_QPA_PLATFORM=offscreen PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 -B tests/ports/render/render_ports.py
QT_QPA_PLATFORM=offscreen PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 -B tests/port_doctor/render/render_doctor.py
```

---

## Sorun Giderme

- **KRunner sonuç göstermiyor:** `systemctl --user status cachy-ports.service` ile servisin `active` olduğunu doğrula ve yeni kurulum sonrası `systemctl --user restart plasma-krunner.service` çalıştır.
- **Plasma panelde eski sürüm görünüyor:** `systemctl --user restart plasma-plasmashell.service` çalıştır veya `plasmawindowed org.cachy.ports` ile pencerede test et.
- **Bazı sistem portlarında "owner hidden" yazıyor:** Linux `/proc/<pid>/fd` diğer kullanıcıların (ör. `root`) dosya tanımlayıcılarını gizler; bu bilinçli bir güvenlik sınırıdır (`cachy-ports` asla root yetkisi istemez). İyi bilinen portlar (`SSH?`, `Redis?` vb.) ve arayüz eşleşmeleri (`Tailscale?`) honest guess olarak gösterilir.
- **Docker / Podman portları görünmüyor:** Daemon soketinin (`/run/docker.sock` veya `$XDG_RUNTIME_DIR/podman/podman.sock`) çalıştığını ve kullanıcının sokete erişim izni olduğunu kontrol et.

## Belgeler ve Lisans

- [`docs/decisions/`](docs/decisions/) — ADR-000..ADR-005 mimari karar kayıtları.
- [`docs/PARITY_CHECKLIST.md`](docs/PARITY_CHECKLIST.md) — kabul matrisi ve sapma kaydı (`S1`–`S16`).
- [`docs/evidence/`](docs/evidence/) — performans ölçümleri (`perf/report.md`) ve 19 offscreen ekran görüntüsü (`screens/`).
- [`NOTICE.md`](NOTICE.md) ve [`LICENSE`](LICENSE) — MIT lisansı ve pinli upstream kaynak bilgileri.
