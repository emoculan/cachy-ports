# CachyOS Birebir Port Planı — Port Doctor + Ports

Tarih: 2026-12-18 (v0.5.0 KDE-first güncellemesi: 2026-12-20, bkz. `docs/decisions/ADR-005-kde-first-suite.md`)
Durum: İlk birebir port (v0.2.0) ve hibrit Rust çekirdeği (v0.3.0 / v0.4.0) tamamlandı; v0.5.0 ile 4 fazlı KDE-first dönüşüm (`ADR-005`) uygulandı, paketlendi ve doğrulandı. Aşağıdaki bölüm tarihsel başlangıç planı olarak korunur.
Hedef: CachyOS (Arch tabanlı) üzerinde, Omarchy Shell için yazılmış iki eklentinin
**arayüz, özellik ve performans bakımından birebir aynı** karşılıklarını üretmek.

İncelenen upstream sürümleri (sabit pinler):

| Bileşen | Depo | Commit | Sürüm | Lisans |
|---|---|---|---|---|
| Port Doctor | `Kb2uka/omarchy-port-doctor` | `baa13451bfc27d59e8c831c217852279a20901aa` | 0.2.0 | MIT |
| Ports | `RohitKaushal7/omarchy-ports` | `0a6e7c5da15a8915f43be47b6497ae5c3387decf` | 0.2.1 | MIT |
| Omarchy Shell (host referansı) | `basecamp/omarchy` (`shell/` sparse) | `b7e2b6069b5c3aba1d474ce1a6b86db57fb2612e` | — | MIT |
| Quickshell (yalnız referans/opsiyonel) | `quickshell-mirror/quickshell` | — | 0.3.2 (cachyos-extra-v3/extra) | LGPL-3.0 |

Ayrıntılı kaynak analizi: `docs/analysis/port-doctor.md`, `docs/analysis/ports.md`,
`docs/analysis/omarchy-shell-host.md`, `docs/analysis/cachyos-target.md`.
Kabul matrisi: `docs/PARITY_CHECKLIST.md`. Mimari karar: `docs/decisions/ADR-000-hedef-mimari.md`.

---

## 1. Hedef, kapsam ve kabul ölçütü

### 1.1 "Birebir aynı" tanımı

Üç boyutta da upstream ile eşdeğerlik aranır:

1. **Arayüz (UI):** aynı ekranlar/bölümler, aynı pencere ve popup ölçüleri, aynı
   renk paleti, tipografi, ikon glifleri, yerleşim, animasyon süreleri, boş/hata/yükleniyor
   durumları, klavye odağı ve etkileşimler.
2. **Özellikler:** her ekran, aksiyon, ayar, bağlam menüsü/tıklama davranışı, kısayol,
   veri akışı, opsiyonel UniFi entegrasyonu, Docker/süreç yönetimi, güvenlik ve gizlilik
   kuralları eksiksiz.
3. **Performans:** aynı zamanlayıcı aralıkları, aynı süreç çağrı sayısı/argv/env,
   aynı deadline/timeout ve boyut sınırları, aynı eşzamanlılık ve bellek davranışı.

**Parity yorumu: bug-for-bug parity.** Upstream'deki tuhaf davranışlar, hatalı glif
kod noktaları, ölü özellikler, arama kapsamı farkları, `Devices` seçim vurgusu kaybı,
`includeUdp=false` iken Docker UDP satırları, VPN kapsamının yalnız CGNAT/ULA aralıkları
olması, tarama hatasında eski satırların kalması, yalnız ilk uyarının gösterilmesi gibi
davranışlar **bilinçli olarak korunur**. Bunları düzeltmek ayrı bir backlog işidir.
Yalnızca host nedeniyle zorunlu sapmalar `docs/PARITY_CHECKLIST.md` içindeki
"Sapma Kaydı" bölümünde gerekçe + kanıtla listelenir.

### 1.2 Hedef ortam (bu makinede doğrulandı)

- CachyOS Linux, KDE Plasma **6.8.4**, Wayland (KWin 6.8.4), oturum aktif; ekran
  `eDP-1` 1600×900 mantıksal @ DPR 1.2 (1920×1080 fiziksel).
- Qt **6.12.1** (`qt6-base`, `qt6-declarative`, `qt6-tools`, `qt6-svg`, `qt6-shadertools`).
- **PySide6 6.12.1** (`pyside6` paketi; QtQuick/QtQml/QtQuickControls2/QtQuickTest/QtDBus içerir).
- Plasma/KDE: `libplasma`, `plasma-workspace`, `plasma5support`, `kirigami`, `kpackage`,
  `kstatusnotifieritem` (Python bağlaması dahil), `ksvg`, `ki18n`; `plasmawindowed`,
  `kpackagetool6`, `plasma-interactiveconsole`.
- Python **3.14.10** (`/usr/bin/python3`), `iproute2` (`ip`, `ss`), `xdg-open`.
- Test/kanıt: `qmltestrunner`/`qmllint` (`/usr/lib/qt6/bin`), offscreen ve canlı Wayland
  `grabWindow()`/`grabToImage()`, `spectacle -b -n -f -o`, PIL/numpy/tesseract.
- Paketleme: `makepkg 7.1.0`, `base-devel`, `paru`, `yay`.
- Eksik/planlanan bağımlılıklar: `ttf-jetbrains-mono-nerd` (Nerd Font glifleri için zorunlu;
  `noto-fonts` kurulu ve `Noto Sans` çözülüyor), `wl-clipboard` (Ports kopyalama için),
  geliştirme ortamı için `quickshell` + `qt6-wayland` + `weston` (referans render; yalnız
  geliştirme/CI bağımlılığı), opsiyonel `docker`.
- Quickshell kurulu değil; resmi repoda `quickshell 0.3.2` mevcut. KWin 6.8.4
  `zwlr_layer_shell_v1` sunuyor ancak Quickshell KDE'de ikinci bir bar/shell olarak çalışır.

### 1.3 Kapsam

- **v1 hedefi:** CachyOS'un varsayılanı ve bu makinenin oturumu olan **KDE Plasma 6 /
  Wayland**. Port Doctor tam pencere uygulaması + sistem tepsisi girdisi; Ports ise
  Plasma 6 panel/widget (applet) + popup.
- **Kapsam dışı (v1):** Hyprland/Noctalia veya Quickshell bar eklentisi olarak paketleme.
  Ortak backend CLI ve QML bileşenleri korunduğu için bu, sonraki fazda ince bir Quickshell
  sarmalayıcıyla eklenebilir; ayrı planlanır.

---

## 2. Upstream envanteri (özet)

### 2.1 Port Doctor (`omarchy-port-doctor` 0.2.0)

- **Giriş:** `Panel.qml` (299 satır) — Omarchy `Panel` tabanı, `BarIconButton` (glif
  `U+F0317`, sol tık pencere, sağ tık yeniden tarama), tooltip (3 durum), `FloatingWindow`
  (başlık "Port Doctor", 1280×820, min 1080×680, `#0b0f14`), 300 sn varsayılan / 30–3600
  sn aralıklı LAN zamanlayıcısı (pencere kapalıyken de çalışır), pencere açıkken 2.5 sn
  makine zamanlayıcısı, 16 sn LAN / 5 sn makine watchdog (`SIGKILL`), `applyLan` (çevrimdışı
  satırları 2 saat tutma, history 30, yeni IP tespiti) ve `applyMachine`.
- **Pencere:** `AppView.qml` + 15 sunum QML dosyası + `Palette.js`; hepsi yalnız
  `QtQuick`/`QtQuick.Controls` + `Palette.js` kullanır. `AppView` tek `qs.Commons`
  bağımlılığı `Style.font.family` varsayılanıdır.
- **Ekranlar:** Network Map (map/list/table; gateway merkezli topoloji tuvali, 52/64 px
  düğümler, dış yörüngede UniFi ağları), Devices (filtre çipleri, ağ filtresi, 6 sütun,
  satır genişletme), Open Ports, Services, This Machine (3 istatistik döşemesi, trafik
  karışımı, LISTENING/TALKING TO tabloları), Vulnerabilities (sabit izleme kuralları,
  yalnız bağlantı taraması gözlemi), History (oturum belleği, 30 kayıt), Settings (profil
  kartları, UniFi durumu, gizlilik metni).
- **Backend:** `port-doctor.py` + `port_doctor/` (stdlib; Python 3.11+; `/usr/bin/ip`,
  `/proc/net/*`, `/sys/class/dmi`, opsiyonel UniFi HTTPS). 126 Python testi bu makinede
  geçti (2.3 sn). Ağ yalnız özel IPv4 aralıklarına çıplak TCP connect; mDNS/PTR ad çözümü;
  UniFi kimlik dosyası 0600/0400, symlink/izin kontrolleri; çıktı olarak asla iz bırakmaz.
- **Kritik sabitler:** `SCAN_DEADLINE=11.0`, `CONNECT_TIMEOUT=0.3`, `THREADS=128`,
  `MAX_NAMES=192`, `MAX_PORTS_PER_HOST=64` (tablo 52 port), `MAX_REMOTE_HOSTS=128`,
  `MAX_SCAN_HOSTS=256`, `MAX_LISTENERS=256`, `MAX_CONNECTIONS=512`, mDNS 1.2 sn/64 IP/512
  paket, UniFi 2 MiB yanıt / 512 istemci, UI watchdog 16 sn / 5 sn.
- **Bilinen tuhaflıklar (korunacak):** yanlış glif kod noktaları (`U+F030D` NAS, `U+F04BA`
  Table, `U+F0528`, `U+F004B`, `U+F040A`), ölü `newIps`/`onlineOnly`/`compact`/`hostsTotal`,
  4 başlık sekmesine karşı 8 kenar çubuğu sayfası, arama kapsamı dışı sayfalar, Devices
  sayfasında seçim vurgusunun aktarılmaması, rail modunun yarım kalması, `Escape`'in arama
  alanında pencereyi kapatabilmesi, `NAME_THREADS` kullanılmaması.

### 2.2 Ports (`omarchy-ports` 0.2.1)

- **Giriş:** `Panel.qml` (1079 satır) — Omarchy `Panel` (manageIpc false), `BarIconButton`
  (radar glifi `U+F0437`, sol tık popup, sağ tık anında tarama, `iconAlert` kuralına göre
  `urgent` renk), tooltip (`Ports · N listening [· M on the network]` veya hata), 5 sn
  varsayılan / 2–120 sn aralıklı tarama (popup kapalıyken de çalışır), `KeyboardPanel`
  popup, `ScanQueue`, `Process` çağrıları, `applyScan` (aynı JSON gelirse satırları
  yeniden kurmaz), aksiyonlar (`open`, `copy`, `stop`, `terminate`, `kill`), onay diyaloğu
  (varsayılan seçim Cancel), filtre/cursor/klavye durum makinesi, `setInterval` yok.
- **Popup:** `PanelHero` ("Ports", meta, sayaç), filtre alanı (yalnız popup açıkken
  oluşturulur, kapatınca yok edilir — pano gizlilik koruması), hata kartı, durum satırı,
  boş/yükleniyor metni, 430 px yükseklikte kaydırmalı liste, `YOUR PROCESSES` /
  `CONTAINERS` / `SYSTEM` bölümleri, satır başına erişim noktası (`LAN` kırmızı, `VPN` gri,
  loopback işaretsiz), ipucu balonları, aksiyon ikonları, kısayol altlığı, onay diyaloğu.
  Genişlik üst sınırı 440, yükseklik üst sınırı 680, popup padding 14, satır min 40 px,
  izleme alanı `min(liste, 430)`.
- **Backend:** `bin/ports.py` (873 satır) + `lib/ScanQueue.qml` + `lib/dockerHost.js`;
  stdlib + `ss` + /proc + pidfd + opsiyonel yerel Docker CLI; 109 Python testi (Qt QML alt
  testleri dahil) bu makinede geçti (3.4 sn).
- **Ayarlar (9):** `refreshIntervalSec` (5, 2–120), `iconAlert` ("Network" |
  "Network and VPN" | "Never"), `ignoredPorts` ("53,631,5353"), `hiddenNames` (""),
  `showSystem` (true), `showGuesses` (true), `includeDocker` (true), `includeUdp` (false),
  `confirmActions` (true). `flag()` string `"false"`/`"off"`/`"no"`/`"0"` kabul eder.
- **Güvenlik:** yardımcı `/usr/bin/python3 -I` ile boşaltılmış ortamda (`PATH=/usr/bin:/bin`,
  `LC_ALL=C`, yalnız yerel `DOCKER_HOST` veya `DOCKER_CONTEXT`/`DOCKER_CONFIG`), argv-only,
  pidfd önce açılır + başlangıç zamanı/fd inode/comm doğrulaması, 2 MiB yardımcı çıktı
  sınırı, 40 sn tarama / 50 sn aksiyon deadline'ı, `ss` 5 sn, Docker 5/10/30 sn, 4 MiB
  alt süreç çıktı sınırı, 512 listener / 512 karakter alan sınırı.
- **Bilinen tuhaflıklar (korunacak):** Docker UDP `includeUdp=false` iken de görünür;
  overlay sınıflaması yalnız `100.64.0.0/10` + `fd7a:115c:a1e0::/48`; hata sonrası eski
  satırlar kalır; yalnız ilk uyarı gösterilir; `hiddenNames` tam-ad eşleşmesi; `wl-copy` /
  `xdg-open` hataları sessiz; `Tab` bar paneli değiştirir (KDE'de karşılığı yok).

---

## 3. Mimari kararı

**Karar:** Tek monorepo + ortak çekirdek + iki KDE-native ön yüz.

```
cachy-ports/
├── vendor/
│   ├── omarchy-port-doctor/        # pinli, MIT (backend + view QML aynen)
│   ├── omarchy-ports/              # pinli, MIT (backend + ScanQueue + dockerHost aynen)
│   └── omarchy-shell-compat/       # Omarchy shell Ui/Commons alt kümesi, MIT, minimal yamalı
├── src/
│   ├── compat/                     # qs uyumluluk QML modülü (Style/Color/Util/Border + Ui bileşenleri)
│   ├── core/                       # cachy-ports CLI/config + cachy-ports-helper (env/deadline/cap sarmalayıcı)
│   ├── port-doctor/                # PySide6 uygulama host'u, Process köprüsü, tray, config
│   └── ports-plasmoid/             # Plasma 6 applet paketi (metadata.json, contents/ui, config)
├── tests/                          # backend (upstream + ek parity), qml, ui, perf, security
├── packaging/PKGBUILD              # split: cachy-ports-core / cachy-port-doctor / plasma6-applets-cachy-ports
└── docs/                           # analiz, plan, ADR, parity checklist, kanıtlar
```

### 3.1 Port Doctor (tam program) — PySide6 + Qt Quick + tray

- **Uygulama:** `PySide6.QtQml.QQmlApplicationEngine` ile çalışan `cachy-port-doctor`
  (`/usr/bin/cachy-port-doctor`); upstream'in `AppView.qml` + 15 sunum QML'i +
  `Palette.js` **neredeyse bayt bayt aynı** kullanılır. Tek fark `AppView.qml` içindeki
  `qs.Commons`/`Style.font.family` varsayılanının compat modülüne bağlanmasıdır (host
  zaten `fontMono` enjekte eder).
- **`Panel.qml` yerine host denetleyicisi:** PySide6 tarafında `PortDoctorHost`
  (QObject) veya QML `CachyPanel.qml` + Python `CachyProcess`/`StdioCollector` QML tipleri.
  Upstream `Panel.qml`'deki tüm mantık (LAN/makine zamanlayıcıları, watchdog'lar,
  `applyLan`/`applyMachine`, çevrimdışı 2 saat, history 30, tooltip metinleri, profil
  durumu, sağ tık yeniden tarama, `setPage` test kancası) birebir taşınır.
- **Pencere:** başlık "Port Doctor", ilk boyut 1280×820, min 1080×680, arka plan
  `#0b0f14`; `closeRequested`/Esc pencereyi kapatır (uygulama tepside kalır). İçerik
  KWin başlık çubuğu dışında upstream ile aynıdır; başlık çubuğu KDE'nin standart
  pencere süsüdür (kayıtlı sapma).
- **Tray:** `KStatusNotifierItem` (Python bağlaması kurulu ve `activateRequested`
  doğrulandı; alternatif `QSystemTrayIcon` spike'ta karşılaştırılır). Glif `U+F0317`,
  Nerd Font ile pixmap'e çizilir; `active` durumda `urgent` rengi; tooltip upstream'in 3
  metninden biri; sol tık pencereyi açar/kapatır, sağ tık anında yeniden tarar; çıkış için
  `Ctrl+Q` ve/veya tray menüsü (spike sonucu kayda geçer).
- **Ayarlar:** `scanIntervalSec` (varsayılan 300, 30–3600, adım 30) JSON config
  (`~/.config/cachy-ports/config.json`, Ports plugin ayarlarıyla ortak tek JSON depo) + `cachy-ports set kb2uka.port-doctor ...`
  CLI; `profile` upstream'deki gibi kalıcı değildir.
- **Backend:** `vendor/omarchy-port-doctor/port-doctor.py` + `port_doctor/` gerçek dosya
  olarak `/usr/share/cachy-ports/upstream/port-doctor/` altına kurulur; `/usr/bin/python3 -I -B`
  ile çağrılır (izole mod; `port-doctor.py` kendi dizinini `sys.path`'e ekler).

### 3.2 Ports (widget/status) — Plasma 6 applet

- **Paket:** `org.cachy.ports` (`KPackageStructure: "Plasma/Applet"`, MIT,
  `X-Plasma-API-Minimum-Version: "6.0"`), `/usr/share/plasma/plasmoids/org.cachy.ports/`.
  `PlasmoidItem` + `compactRepresentation` (radar glifi, `alerting` rengi, tooltip, sol tık
  popup, sağ tık `refresh()`) + popup.
- **Popup host:** İki aday spike'ta karşılaştırılır: (a) `Plasmoid.expanded` + native
  Plasma applet popup'ı, (b) uygulamanın kendi `PlasmaCore.Dialog` (`AppletPopup`) penceresi
  ve içinde upstream `KeyboardPanel` kartının birebir kopyası (440/680, padding 14, radius,
  border, fade/scale/grow animasyonları, dışına tıkla kapatma, klavye odağı). Hangisi
  ölçü/animasyon/odak parity'sini sağlıyorsa o seçilir; diğerinin farkı sapma kaydına yazılır.
- **QML uyarlaması:** `Panel.qml`'in durum/JS/UI kodu (bölümler, satırlar, tooltip'ler,
  klavye durum makinesi, onay diyaloğu, metinler, glif tablosu) korunur; `import qs.Ui`
  ve `import qs.Commons` compat modülüne yönlenir. `KeyboardPanel` yerine `CachyPopup`
  (kart/animasyon/odak), `BarIconButton` yerine `CachyIconButton`, `Panel` yerine
  `CachyPanel` (PlasmoidItem'i sarar, `opened` ↔ popup, `setting()` ↔ config) gelir.
  `PanelKeyCatcher`, `PanelHero`, `PanelSeparator`, `PanelSectionHeader`,
  `PanelActionButton`, `PanelToolTip`, `CursorSurface`, `ConfirmDialog`, `BorderSurface`,
  `TextField` Omarchy MIT kaynağından uyarlanır (yalnız gerekli minimum değişiklik).
- **Backend köprüsü:** `bin/ports.py` **değişmeden** kullanılır. Plasma QML'de
  `Quickshell.Io` olmadığı için `cachy-ports-helper` (Python) yardımcı süreç sarmalayıcısı:
  QML'in upstream'de yaptığı argv'yi (`scan --ignore=... [--udp] [--no-docker]`, `signal`,
  `stop`) alır; ortamı upstream `DockerHost.helperEnvironment()` ile aynı beyaz listeye
  indirir (`PATH=/usr/bin:/bin`, `LC_ALL=C`, yalnız yerel `DOCKER_HOST` veya
  `DOCKER_CONTEXT`/`DOCKER_CONFIG`), `/usr/bin/python3 -I bin/ports.py` çalıştırır, 40/50 sn
  deadline + 2 MiB çıktı sınırı uygular, stdout/stderr/çıkış kodunu QML'e iletir. QML tarafı
  Bunu `Plasma5Support.DataSource` executable engine (spike ile doğrulandı) veya gerekirse
  küçük bir C++/PySide6 QML eklentisi üzerinden `Process`/`StdioCollector` semantiğiyle
  sarar; `ScanQueue` sıralaması (`onExited` sonrası `running=false`) korunur.
- **Aç/kopyala:** upstream gibi `/usr/bin/xdg-open <url>` ve `/usr/bin/wl-copy <url>`
  (session ortamıyla, detached; paket bağımlılığı `wl-clipboard`). Başarısızlık upstream
  gibi sessizdir.
- **Ayarlar:** KConfig/Plasmoid config diyaloğu (`config/config.qml`) ile 9 anahtar, aynı
  varsayılan/aralıklar; `flag()` string boolean uyumluluğu; değişince `refresh()` ve
  aralık güncellemesi. CLI eşdeğeri `cachy-ports set dev.reuk.ports <key> <value> [--json]`
  aynı JSON depoya yazar. `omarchy bar set` string/JSON davranışı korunur.

### 3.3 Ortak compat QML modülü

- Omarchy `shell/Ui` + `shell/Commons` alt kümesi (MIT, `vendor/omarchy-shell-compat/`)
  hedef modüle (`org.cachy.ports.compat` veya `qs` uyumlu) taşınır; Hyprland/`omarchy-*`
  bağımlılığı olan kısımlar (Style'ın `hyprctl` okumaları, `OverlayWindow`, `PopupCard`
  vb.) çıkarılır, varsayılanlar sabitlenir.
- **Token parity (Omarchy varsayılanları):**
  - `Style.space(n)` = `round(n * spacingScale * fontScale)`, varsayılan ölçek 1.0 → `n`.
  - Font tabanı 12: `caption=10`, `bodySmall=11`, `body=12`, `subtitle=13`, `title=14`,
    `heading=16`, `display=24`, `displayLarge=28`, `icon=14`, `iconLarge=18`.
  - `Style.spacing.xl=10`, `popupPadding=14`, `gapsOut=5`, `cornerRadius=0` (varsayılan),
    `duration(ms)` reduce-motion yoksa `ms`.
  - Renk varsayılanları: `foreground #cacccc`, `background #101315`, `accent #cacccc`,
    `urgent #a55555`, `warning #c4a35a`, `muted #707880`; `popups.background =
    #101315`, `tooltip.*` türevleri.
  - `Style.bar` değerleri: `iconSlot=27`, `iconFont=13`, `iconCanvas=16`, `iconSize=12`.
- Tema politikası: Ports için varsayılan olarak yukarıdaki sabit Omarchy varsayılan
  paleti kullanılır; `~/.local/state/omarchy/current/theme/{colors.toml,shell.toml}` ve
  `~/.config/omarchy/shell.toml` mevcutsa salt-okunur uyarlanır (opsiyonel, testli).
  Port Doctor kendi sabit `Palette.js` paletini kullanmaya devam eder.
- Fontlar: paket bağımlılığı `ttf-jetbrains-mono-nerd` + `noto-fonts`; compat
  `Style.font.family = "JetBrainsMono Nerd Font"` (fontconfig aliasına bağımlı değil),
  `P.sans = "Noto Sans"`. Tüm glif kod noktaları için tofu testi.

### 3.4 Neden diğer seçenekler değil?

| Seçenek | Artı | Eksi | Karar |
|---|---|---|---|
| **KDE-native: PySide6 app + Plasma applet + ortak backend/compat** | Kurulu ve doğrulanmış araçlar; native panel/widget entegrasyonu; upstream QML/JS/Python az değişiklikle yeniden kullanılır; offscreen + canlı test edilebilir | İki ön yüz, popup host'un dikkatli uyarlanması | **Seçildi** |
| Quickshell'i KDE'de çalıştırma | Upstream QML'e en az dokunuş | Quickshell kurulu değil (+`qt6-wayland`), plasmashell yanında ikinci bar/shell; Hyprland API/odak davranışları KWin'de zayıf | v1 dışı; opsiyonel sarmalayıcı |
| Sıfırdan Kirigami/QML yeniden yazım | KDE görünümü | Piksel/özellik parity riski yüksek, çift iş yükü | Reddedildi |
| Yalnız PySide6 tray uygulamaları (Plasma widget yok) | Tek kod tabanı | Panel widget'ı yok; Wayland'de tray geometrisi (0,0,0,0) popup konumlandırmayı zorlaştırır | Ports için yedek |

---

## 4. Dosya eşleme tablosu

### 4.1 Port Doctor

| Upstream dosya | CachyOS karşılığı | İşlem |
|---|---|---|
| `port_doctor/*.py`, `port-doctor.py` | `/usr/share/cachy-ports/upstream/port-doctor/` | **Aynen** (bayt bayt; `-I -B`) |
| `tests/test_*.py` | `tests/backend/port-doctor/` | **Aynen çalıştır** + ek parity testleri |
| `AppView.qml` | `src/port-doctor/qml/AppView.qml` | 2 satır: `qs.Commons` importu → compat; `fontMono` varsayılanı |
| `TopBar.qml`, `Sidebar.qml`, `DeviceTable.qml`, `DevicesView.qml`, `TopologyView.qml`, `PortsView.qml`, `ServicesView.qml`, `MachineView.qml`, `WatchView.qml`, `HistoryView.qml`, `SettingsView.qml`, `DeviceIcon.qml`, `StatusDot.qml`, `PortBadge.qml`, `Palette.js` | `src/port-doctor/qml/` | **Aynen** (glif kod noktaları ve metinler dahil) |
| `Panel.qml` | `src/port-doctor/qml/CachyPanel.qml` + `src/port-doctor/host.py` + `process_bridge.py` | Host yeniden yazımı; mantık/timer/metin parity'si testli |
| `manifest.json` | `src/port-doctor/config.py` + PKGBUILD/desktop | `scanIntervalSec` semantiği korunur |
| `tests/ui/native-parse.sh` fixture'ları | `tests/fixtures/lan.json`, `machine.json` | Fixture verisi olarak kullanılır; harness KDE'ye portlanır |

### 4.2 Ports

| Upstream dosya | CachyOS karşılığı | İşlem |
|---|---|---|
| `bin/ports.py` | `/usr/share/cachy-ports/upstream/ports/bin/ports.py` | **Aynen** |
| `tests/test_ports.py`, `test_ports_system.py`, `tests/qml/*` | `tests/backend/ports/`, `tests/qml/` | **Aynen çalıştır** + ek testler |
| `lib/ScanQueue.qml`, `lib/dockerHost.js` | `src/ports-plasmoid/contents/ui/lib/` | **Aynen** |
| `Panel.qml` | `src/ports-plasmoid/contents/ui/Panel.qml` | Importlar compat'e; `KeyboardPanel`→`CachyPopup`, `BarIconButton`→`CachyIconButton`, `Process`→köprü; JS/UI/metinler korunur |
| `manifest.json` | `src/ports-plasmoid/metadata.json` + `config/config.qml` | Plasma metadata + KConfig; 9 ayar aynı |
| Omarchy `Ui/PanelKeyCatcher, PanelHero, PanelSeparator, PanelSectionHeader, PanelActionButton, PanelToolTip, CursorSurface, ConfirmDialog, BorderSurface, TextField` | `src/compat/ui/` | MIT kopya + minimal host adaptasyonu |
| Omarchy `Commons/Style, Color, Util, Border` (gerekli kısım) | `src/compat/commons/` | Tokenlar sabit; Hyprland kısmı yok |
| `KeyboardPanel.qml` | `src/ports-plasmoid/contents/ui/CachyPopup.qml` | Plasma popup/`PlasmaCore.Dialog` ile kart/animasyon/odak parity'si |
| `BarIconButton.qml`/`WidgetButton.qml` | `src/ports-plasmoid/contents/ui/CachyIconButton.qml` | Nerd glif, 27 px slot, alert rengi, tooltip, sol/sağ tık |
| README/ayarlar | `README.md` + `cachy-ports` CLI | `omarchy bar set` yerine CLI/config |

---

## 5. Bilinçli sapmalar (karar kaydı)

Bunlar dışında hiçbir görsel/davranışsal fark kabul edilmez; her biri test veya ekran
görüntüsü kanıtıyla `docs/PARITY_CHECKLIST.md` "Sapma Kaydı"nda tutulur.

1. **Pencere süsü (Port Doctor):** içerik 1280×820 / min 1080×680 birebir; KWin başlık
   çubuğu/gölgesi Hyprland süsünden farklıdır. İçerik alanı piksel parity hedeflidir.
2. **Popup host kabuğu (Ports):** Plasma diyaloğunun dış gölgesi/konumlandırması ve açılış
   animasyonu compositor'e aittir. Kart içeriği, ölçüler, renkler, radius, padding ve
   animasyon süreleri birebir hedeflenir; `PlasmaCore.Dialog` ile upstream `KeyboardPanel`
   animasyonlarına (180 ms in / 120 ms out / 200 ms grow / 220 ms morph) ulaşılamazsa fark
   kayda geçer.
3. **`Tab` (sonraki bar paneli):** Omarchy bar'ına özgüdür; Plasma'da karşılığı yoktur.
   Onay diyaloğu açıkken Tab Cancel/Confirm arasında geçer (korunur); liste görünümünde
   `switchPanel` false döner (etkisiz). Kayıt altına alınır.
4. **Tray tıklaması (Port Doctor):** hedef sol tık = pencere aç/kapat, sağ tık = yeniden
   tara, tooltip = upstream 3 metin. KDE SNI sağ tıkta menü şart koşarsa menüde ilk öğe
   "Rescan now" olur; hangi yolun seçildiği spike ADR'sinde kayıtlıdır. Çıkış: `Ctrl+Q`
   ve/veya tray menüsü.
5. **Ayar arayüzü:** Port Doctor'da `scanIntervalSec` için JSON config + `cachy-ports set`
   CLI (upstream'de de pencere içinde ayar yoktu; SettingsView metni host'a uyarlanır).
   Ports'ta Plasma applet config diyaloğu + aynı CLI. `hiddenNames`, `ignoredPorts` vb.
   davranışları aynıdır.
6. **Fontlar:** `JetBrainsMono Nerd Font` + `Noto Sans` açıkça seçilir (Omarchy'de
   fontconfig `monospace` aliası üzerinden çözülür). Kullanıcının Omarchy fontu farklıysa
   varsayılan olarak JetBrainsMono kullanılır; fontconfig aliası yazılmaz.
7. **Tema:** Ports varsayılan Omarchy tokenlarıyla sabitlenir; istenirse Omarchy tema
   dosyaları okunur. KDE Breeze renk şemasına otomatik uyum v1'de yoktur (birebir görünüm
   için).
8. **Yol/komut isimleri:** `omarchy plugin add/remove`, `omarchy bar set/move` yerine
   `paru -S`/`cachy-ports` eklentileri; `/usr/share/omarchy/...` yerine
   `/usr/share/cachy-ports/...`; SettingsView'daki "Omarchy plugin settings" gibi host
   adı geçen tek cümleler uyarlanır.
9. **Opsiyonel Quickshell/Hyprland sarmalayıcısı v1 dışıdır.**

---

## 6. Aşamalar ve iş paketleri

Her adım OpenChamber "Project knowledge" panelinde plana bağlı todo olarak açılır;
bağımlılıklar todo `dependsOn` alanıyla zincirlenir. Todo kimlikleri OpenChamber
tarafında üretilir; bu belgedeki T-numaraları sıralamayı gösterir.

### Faz 0 — Ortak temel (T1–T7)

- **T1 — Upstream pinleme ve iskelet:** depo iskeleti, `vendor/` altına üç pin
  (`UPSTREAM.json`: URL/commit/lisans/sha256), MIT lisans+NOTICE dosyaları, `.gitignore`.
  _Kabul:_ vendor ağaçları pinli commitlerle bayt bayt aynı (`.git` hariç); NOTICE
  commit/lisans listeler.
- **T2 — Test altyapısı ve baseline:** `tests/run_backend_tests.sh` (upstream 126 + 109
  test değişmeden), fixture arşivi (`lan.json`, `machine.json`, ports scan/action
  örnekleri), JUnit/log çıktısı `docs/evidence/` altına. _Kabul:_ tek komut 235 test yeşil.
- **T3 — Referans render harness'i:** Quickshell 0.3.2 + `qt6-wayland` + `weston` (yalnız
  geliştirme/CI) ile upstream `tests/ui/native-parse.sh` mantığı headless Weston'da
  çalıştırılır; Port Doctor'ın 8 sayfası/3 topoloji modu ve Ports popup'ının tüm
  durumları için altın PNG'ler `tests/reference/golden/` altına üretilir. Quickshell
  kurulamazsa: vendored compat + PySide6 offscreen harness ile aynı QML render edilir
  (fark raporda belirtilir). _Kabul:_ her ekran/durum için 1 referans PNG + manifest;
  harness tek komutla yeniden üretilebilir.
- **T4 — Host karar spike'ları (ADR-001/002/003):**
  (a) Ports popup host: `Plasmoid.expanded` vs `PlasmaCore.Dialog(AppletPopup)` —
  konum, 440/680 kırpma, dışına tıkla kapatma, odak/Esc/Tab, animasyon, çoklu ekran;
  (b) Ports process köprüsü: `Plasma5Support.DataSource` + `cachy-ports-helper` vs küçük
  C++ QML eklentisi — env beyaz listesi, 40/50 sn deadline, 2 MiB cap, `ScanQueue`
  sıralaması, aksiyon sırasında `SIGKILL` ihtiyacı;
  (c) Port Doctor tray: `KStatusNotifierItem` vs `QSystemTrayIcon` — sol/sağ tık, tooltip,
  `urgent` ikon, SNI kaydı, Wayland'de geometri.
  _Kabul:_ üç spike canlı Plasma Wayland + offscreen testle doğrulanır; seçimler ADR'de.
- **T5 — Compat QML modülü:** Omarchy Ui/Commons alt kümesi (T4 sonucuna göre) `src/compat/`;
  Style/Color token sabitleri, `Util.alpha`, `Border.flat`, Ui bileşenleri; Hyprland
  bağımlılıkları çıkarılır. _Kabul:_ qmltestrunner token/geometri testleri (space(440)=440,
  font boyutları, renkler, popupPadding 14, radius 0) + `qmllint` temiz.
- **T6 — Font/tema provisioning:** `ttf-jetbrains-mono-nerd` + `noto-fonts` bağımlılıkları,
  `Style.font.family` açık aile, tüm glif kod noktaları (F0317, F0437, F03CC, F018F,
  F04DB, F068C, F0349, F0450, F034D, F0279, F04BA, F0379, F030D, F048B, F043F, F042A,
  F07AE, F0502, F011C, F04F6, F0297, F07D0, F0FB0, F0528, F004B, F0322, F0499, F02DA,
  F0493, F040A) için Nerd Font kapsama testi; Omarchy tema dosyası varsa salt-okunur okuma
  testi. _Kabul:_ glyph probe'da 0 tofu; `fc-match "Noto Sans"` ve Nerd Font ailesi doğru.
- **T7 — Backend parity testleri + config/CLI:** upstream sabitlerini/sınırlarını test
  eden ek suite (Port Doctor: 11/3/1.5/1.2 sn deadline, 128 thread, 256/128/64/512
  limitleri, watchdog 16/5 sn; Ports: 5/10/30/40/50 sn, 2/4 MiB cap, 512 listener,
  env beyaz listesi, pidfd/inode/start-time, ScanQueue); `cachy-ports` CLI (config
  get/set, `--json`, string-bool davranışı); Port Doctor `scanIntervalSec` 30–3600/300.
  _Kabul:_ tüm testler yeşil; config roundtrip ve geçersiz değer reddi testli.

### Faz 1 — Port Doctor (T8–T12)

- **T8 — Process köprüsü + backend kurulumu:** PySide6 `CachyProcess` +
  `StdioCollector` QML tipleri (command, running, waitForEnd, onStreamFinished, onExited,
  stderr, `signal(9)`, çıkış sırası); backend `/usr/share/cachy-ports/upstream/port-doctor/`
  altına gerçek dosya; `/usr/bin/python3 -I -B .../port-doctor.py lan|lan-quick|machine`.
  _Kabul:_ fixture ile JSON parse; watchdog kill testi; `-B` sonrası `.pyc` yok.
- **T9 — Uygulama host'u:** `cachy-port-doctor` PySide6 uygulaması; `CachyPanel.qml` +
  `host.py`; upstream `AppView.qml`/15 view/`Palette.js` aynen; pencere 1280×820 / min
  1080×680 / `#0b0f14` / başlık "Port Doctor"; LAN zamanlayıcısı 300 sn (30–3600) her
  zaman, makine 2.5 sn yalnız pencere açıkken, 16/5 sn watchdog, `applyLan`/`applyMachine`
  (2 saat offline, history 30, yeni IP, hata durumunda eski görünüm), profil geçici.
  _Kabul:_ QML birim testleri (zamanlayıcı/merge/hata) + canlı Wayland açılış.
- **T10 — Tray girdisi:** SNI kaydı, Nerd glif pixmap (27 px slot / 13 px ikon),
  active/urgent renk, üç tooltip metni, sol tık toggle, sağ tık rescan, `Ctrl+Q` çıkış.
  _Kabul:_ D-Bus `Activate` testi + tooltip/metin birim testleri + canlı doğrulama.
- **T11 — Port Doctor UI/etkileşim parity:** 8 sayfa + 3 topoloji modu fixture ile
  render; 939/940/1159/1160 kenar çubuğu genişlikleri; arama/filtre davranışı (kapsam
  dahil); klavye Esc/Ctrl+F/Ctrl+R; glif haritası ve metinler; referans altın görüntülerle
  piksel diff. _Kabul:_ tüm sayfalar QML hatasız; piksel farkı eşik altında (≤%0,1 farklı
  piksel veya gözden geçirilmiş sapma); etkileşim testleri yeşil.
- **T12 — Port Doctor kabul kapısı:** `docs/PARITY_CHECKLIST.md` Port Doctor bölümü
  işaretlenir; UniFi, güvenlik/gizlilik, performans maddeleri kanıtlanır. _Kabul:_
  işaretlenmemiş madde veya kayıtsız sapma yok.

### Faz 2 — Ports (T13–T17)

- **T13 — Helper runner + Plasma applet iskeleti + ayarlar:** `cachy-ports-helper`
  (env/argv/deadline/cap/exit kodu; `bin/ports.py` aynen); `metadata.json` (id
  `org.cachy.ports`, Plasma/Applet, MIT); `PlasmoidItem`; `config/config.qml` ile 9 ayar
  (varsayılan/aralık/`flag()` uyumu) + `cachy-ports set dev.reuk.ports`; `onSettingsChanged`
  → `refresh()` + timer güncelleme; `Plasma5Support.DataSource` bağlantısı (veya ADR'deki
  seçenek). _Kabul:_ `plasmawindowed --smoke-test org.cachy.ports` 0; spawn/argv/env/
  timeout/cap testleri; ayar roundtrip; `ScanQueue` testleri.
- **T14 — Compact representation:** radar glifi, `alerting` hesabı (`Network` / `Network
  and VPN` / `Never`), tooltip 3 durum, sol tık popup, sağ tık `refresh()`, boş/hata
  durumları. _Kabul:_ QML testleri + canlı panelde görsel doğrulama.
- **T15 — Popup + Panel.qml parity:** `CachyPopup` (T4 kararı), `CachyIconButton`,
  `Panel.qml` uyarlaması; üç bölüm, satırlar, erişim işaretleri, tahminler, Docker
  durdurma, aç/kopyala, onay diyaloğu (varsayılan Cancel), filtre/cursor/klavye matrisi
  (j/k, ↑/↓, Enter, c, x, K, /, rakam, r, Esc önce temizle sonra kapat, Delete, Tab
  davranışı), yalnız açıkken oluşturulan filtre alanı, 440/680/430/14/98/56 ölçüleri,
  metinler, 60/240/180/120 ms animasyonlar. _Kabul:_ her tuş/durum için QML testi;
  referansla piksel diff; canlı Wayland'de aç/kopyala/öldür testi.
- **T16 — Ports UI/etkileşim parity:** tüm durumlar (initial, boş, hepsi gizli, filtre
  yok, hata, busy, notice), tooltip'ler, alert renkleri, tema tokenları; altın görüntü
  diff'i; canlı `plasmawindowed` + `spectacle` ile doğrulama. _Kabul:_ eşik altı diff,
  hata/uyarı yok.
- **T17 — Ports kabul kapısı:** `docs/PARITY_CHECKLIST.md` Ports bölümü işaretlenir;
  özellik/güvenlik/performans kanıtları tamamlanır. _Kabul:_ işaretsiz madde/kayıtsız
  sapma yok.

### Faz 3 — Doğrulama, paketleme, denetim (T18–T21)

- **T18 — Performans parity:** aynı fixture'larla upstream vs port tarama süreleri, süreç
  sayıları/dakika, watchdog öldürmeleri, bellek (RSS/çıktı boyutu), 384 host / 512
  listener ile UI render süresi; benchmark raporu `docs/evidence/perf/`. _Kabul:_ tüm
  sabitler/zamanlayıcılar birebir; süreler upstream ile eşdeğer sınırlar içinde
  (regresyon yok; hedef ±%5, backend aynı olduğu için pratikte eşit).
- **T19 — Güvenlik/gizlilik parity:** tüm QML'de `Text.PlainText` taraması (upstream
  yalnız Panel.qml'e bakıyordu; açık kapsam genişletmesi kayda geçer), `shell=True` yok,
  argv-only, env beyaz listesi, UniFi dosya izin/symlink/FIFO testleri, `-B` ile yazma
  yok, pano gizliliği (filtre alanı kapalıyken yok), URL doğrulama. _Kabul:_ testler yeşil.
- **T20 — Paketleme:** `packaging/PKGBUILD` split paketler (`cachy-ports-core`,
  `cachy-port-doctor`, `plasma6-applets-cachy-ports`), pinli kaynak+sha256, MIT lisansları
  `/usr/share/licenses/`, bağımlılıklar (`pyside6`, `kstatusnotifieritem`, `libplasma`,
  `plasma5support`, `kirigami`, `python`, `iproute2`, `wl-clipboard`, `xdg-utils`,
  `ttf-jetbrains-mono-nerd`, `noto-fonts`; optdepends `docker`), izole `XDG_*` ile
  `kpackagetool6 --install`, `plasmawindowed --smoke-test`, `makepkg` ve kurulum/kaldırma
  testi. _Kabul:_ `makepkg` başarılı; test paketleri temiz kurulup kaldırılıyor.
- **T21 — Bağımsız denetim ve final sign-off:** `review-agent`/denetçi ile plana ve
  parity checklist'ine karşı inceleme; tüm bulgular kapatılır; sapma kaydı ve kanıt
  manifesti güncellenir; plan adımları işaretlenir. _Kabul:_ açık bulgu yok; tüm kabul
  maddeleri kanıt linkli.

---

## 7. Doğrulama komutları ve eşikler

- Backend: `PYTHONDONTWRITEBYTECODE=1 python3 -B -m unittest discover -s tests/... -v`
  (upstream 126 + 109 test aynen yeşil; ek parity testleri).
- QML: `QT_QPA_PLATFORM=offscreen /usr/lib/qt6/bin/qmltestrunner -input tests/qml -o
  evidence/qml-junit.xml,junitxml`; `/usr/lib/qt6/bin/qmllint` tüm QML'ler.
- Plasma applet: `XDG_DATA_HOME=... kpackagetool6 --type Plasma/Applet --install
  src/ports-plasmoid`; `QT_QPA_PLATFORM=offscreen plasmawindowed --smoke-test
  org.cachy.ports`; canlı `timeout 6 plasmawindowed org.cachy.ports` + `spectacle -b -n
  -f -o ...` (tam masaüstü görüntüsü yerine kırpılmış kanıt; ekran görüntüsü kişisel veri
  içerebilir).
- PySide6 uygulama: offscreen `QQuickWindow.grabWindow()`; canlı Wayland `timeout ...` +
  `grabWindow()`/`spectacle`; `QT_QPA_PLATFORM=xcb` ikincil.
- Görsel diff: PIL/numpy; referans (upstream altın PNG) vs port render; aynı DPR ve font
  ile; hedef 0 fark, kabul ≤%0,1 farklı piksel (yalnız antialias) veya tek tek incelenmiş
  sapma. Ölçü/renk kontrolleri QML testlerinde tam değerlerle ayrıca doğrulanır
  (440/680/430/14/98/56, renk hex'leri, font boyutları, 941/1160 eşikleri).
- Performans: fixture'lı fake-saat testleri (timer aralıkları, spawn sayıları) + gerçek
  duvar saati benchmark'ları; watchdog kill süreleri; `ps`/`/proc` ile süreç sayısı;
  `/usr/bin/time -v` RSS; ölçümler `docs/evidence/perf/` altında.
- Güvenlik: `grep -R "Text\.\w"` PlainText denetimi; `python3 -m py_compile`/`-I -B`
  yazma testi; geçici HOME/XDG ile UniFi izin testleri; D-Bus `Activate` testi;
  `dbus-run-session` izole testler.
- Canlı temizlik: testler `~/.local/share/plasma/plasmoids` veya kullanıcı ayarlarını
  değiştirmez; geçici `XDG_DATA_HOME`/`XDG_CONFIG_HOME`/`XDG_CACHE_HOME` kullanır;
  başlatılan GUI süreçleri `timeout`/kill ile kapatılır.

---

## 8. Riskler ve önlemler

| Risk | Etki | Önlem |
|---|---|---|
| Plasma popup konum/odak/dışına tıkla parity'si | Yüksek | T4 spike; `PlasmaCore.Dialog(AppletPopup)` + `hideOnWindowDeactivate` + `PanelKeyCatcher`; canlı Wayland'de klavye/odak testleri; gerekirse native `Plasmoid.expanded` |
| `Plasma5Support.DataSource`'ın kill/zaman aşımı/çıktı sınırı vermemesi | Orta | `cachy-ports-helper` kendi 40/50 sn timeout + 2 MiB cap'ini uygular; gerekirse T4'te C++/QML plugin seçeneği |
| QML modül import yolu / `Qt.resolvedUrl` qrc sorunu | Orta | Backend dosyaları diskte gerçek dosya; compat modülü `/usr/lib/qt6/qml/...`; yollar test edilir |
| Nerd Font yok/tofu | Orta | Paket bağımlılığı + glyph coverage testi; `Noto Sans` doğrulaması |
| Wayland DPR 1.2 / ekran görüntüsü boyut farkı | Orta | Offscreen 1.0'da geometri testi, canlıda `devicePixelRatio` ile ölçekleme; `grabWindow` fiziksel piksel döndürür |
| Popup'ta filtre alanının erken oluşturulması (pano takibi) | Düşük-Orta | `Loader.active: opened` / `Plasmoid.expanded`; testle "kapalıyken alan yok" doğrulaması |
| Ayarların KConfig/JSON'a taşınması | Orta | T7 config/CLI; tüm varsayılan/aralık/string-bool testleri; Omarchy `shell.json` importu opsiyonel |
| Docker/ss yok veya root olmayan süreç adları | Düşük | Upstream davranışı aynen (isim `Unknown`/`Guess?`, Docker yoksa atlanır); testlerde sahte docker/ss |
| Referans harness için Quickshell/Weston kurulumu | Düşük | Geliştirme bağımlılığı; kurulamazsa PySide6+compat offscreen referansı; fark raporda |
| Upstream güncellemeleri | Düşük | Pinli commitler + `UPSTREAM.json`; güncelleme ayrı iş, parity testleri kapı görevi görür |
| Tema/kullanıcı fontu farkı | Düşük | Varsayılan Omarchy tokenları sabit; opsiyonel tema dosyası okuma; sapma kaydı |

---

## 9. Paketleme ve lisans

- Tek `packaging/PKGBUILD` split paketler:
  - `cachy-ports-core`: backend kopyaları (`/usr/share/cachy-ports/upstream/...`), compat
    QML modülü, `cachy-ports` CLI, `cachy-ports-helper`, lisanslar.
  - `cachy-port-doctor`: PySide6 uygulaması (`/usr/bin/cachy-port-doctor`), QML view'ları,
    desktop dosyası, ikon; bağımlılıklar: `cachy-ports-core`, `pyside6`,
    `kstatusnotifieritem`, `python`, `iproute2`, `ttf-jetbrains-mono-nerd`, `noto-fonts`.
  - `plasma6-applets-cachy-ports`: `/usr/share/plasma/plasmoids/org.cachy.ports/`;
    bağımlılıklar: `cachy-ports-core`, `libplasma`, `plasma5support`, `kirigami`,
    `kpackage`, `python`, `iproute2`, `xdg-utils`, `wl-clipboard`,
    `ttf-jetbrains-mono-nerd`, `noto-fonts`; optdepends: `docker`.
- Tüm upstream MIT telif/lisans metinleri `/usr/share/licenses/<pkg>/` altında; kaynak
  başlıkları korunur; değiştirilen dosyalar NOTICE'ta "değiştirildi" notuyla listelenir.
- Kaynaklar pinli commit/tarball + `sha256sums`; `arch=('any')` (saf QML/Python veri);
  `check()` upstream testlerini ve ek parity testlerini çalıştırır. Kullanıcı verisi
  `/home` veya `/etc` altına yazılmaz; Plasma ayarları Plasma'ya aittir.

---

## 10. Varsayılan kararlar (onay öncesi)

- Hedef KDE Plasma 6 (kullanıcının oturumu); Hyprland/Quickshell v1 dışı.
- Bug-for-bug parity (upstream tuhaflıkları korunur); sapmalar kayıt altında.
- Ürün adları görünürde upstream ile aynı: pencere "Port Doctor", popup "Ports";
  paket/uygulama kimlikleri `cachy-port-doctor`, `org.cachy.ports`, `cachy-ports-core`.
- Font: `JetBrainsMono Nerd Font` + `Noto Sans`; tema: sabit Omarchy varsayılan tokenları
  (opsiyonel tema dosyası okuma).
- Ayar deposu: JSON config + `cachy-ports` CLI; Ports için ayrıca Plasma config diyaloğu.
- Referans render için geliştirme ortamına Quickshell/Weston kurulabilir (yalnız dev/CI;
  ürün bağımlılığı değil).

Bu varsayımlardan biri değişirse (ör. Hyprland'de de birebir bar eklentisi istenirse veya
KDE Breeze tema uyumu tercih edilirse) plan ve todo kapsamı güncellenir.
