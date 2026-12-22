# Birebir Parity Kabul Matrisi — Port Doctor + Ports

Bu matris, `docs/IMPLEMENTATION_PLAN.md` uygulanırken her kabul maddesinin kanıtını
takip etmek içindir. Bir madde ancak test/log/ekran görüntüsü kanıtıyla işaretlenir.
"Bug-for-bug" ilkesi geçerlidir: aşağıda açıkça "korunur" denen tuhaflıklar dahil
upstream davranışı aynen beklenir. Zorunlu host sapmaları en altta "Sapma Kaydı"
tablosunda gerekçe + kanıtla tutulur; tabloda olmayan fark kabul edilmez.

Kaynak referansları: `docs/analysis/port-doctor.md` (PD), `docs/analysis/ports.md` (PTS),
`docs/analysis/omarchy-shell-host.md` (HOST), `docs/analysis/cachyos-target.md` (TGT).

> **Doğrulama notu (ortam kısıtları L1/L2).** Bu makinede Quickshell kurulu değil ve
> gerçek Plasma paneli otomasyonu yapılamıyor. Bu nedenle upstream QML'i yan yana
> çalıştırıp piksel diff almak (L1) ve gerçek panelde tıklama/klavye otomasyonu (L2)
> mümkün olmadı. Aşağıdaki işaretler upstream taraflı ölçüm gerektiren ifadelerde
> (K0.4, PD1.10, PD2.x, PD4.3, PT2.16, PT2.17, PT4.4) **port tarafı** kanıtlarına
> (offscreen render, bayt-aynı vendor kopyası, QML/Python/Rust testleri, `plasmawindowed`
> smoke logları) dayanır. `ttf-jetbrains-mono-nerd` (`K0.7`) paket kurulumunun ardından
> sistemde `fc-match` ve `tests/test_font_coverage.py` ile doğrudan doğrulandı.

---

## 0. Ortak / altyapı

- [x] **K0.1** Vendor kopyaları pinli commitlerle bayt bayt aynı; `UPSTREAM.json` +
  MIT lisans/NOTICE tam (PD commit `baa1345…`, PTS `0a6e7c5…`, Omarchy `b7e2b60…`).
- [x] **K0.2** Upstream backend testleri değişmeden geçiyor: Port Doctor 126, Ports 109
  (Qt QML alt testleri dahil); loglar `docs/evidence/` altında.
- [x] **K0.3** `bin/ports.py`, `port_doctor/*.py`, `port-doctor.py`, `lib/ScanQueue.qml`,
  `lib/dockerHost.js` çalışma zamanında upstream ile aynı (hash doğrulaması).
- [x] **K0.4** Referans altın PNG'ler her ekran/durum için üretildi; harness tek komutla
  tekrar üretilebilir (`tests/ports/render/render_ports.py` ve
  `tests/port_doctor/render/render_doctor.py` → `docs/evidence/screens/`; upstream
  altını L1 nedeniyle yoktur).
- [x] **K0.5** Host kararları ADR'de (popup host, process köprüsü, tray); spike'lar
  offscreen + canlı Plasma Wayland'de doğrulandı.
- [x] **K0.6** Compat QML tokenları: `Style.space(n)=n` (ölçek 1.0), font boyutları
  10/11/12/13/14/16/24/28, `popupPadding=14`, `gapsOut=5`, `cornerRadius=0`,
  renkler `#cacccc/#101315/#a55555/#c4a35a/#707880`; qmltestrunner testleri yeşil.
- [x] **K0.7** Fontlar: `JetBrainsMono Nerd Font` + `Noto Sans` PKGBUILD bağımlılığı
  olarak tanımlı; bu makinede Nerd Font paketi bulunmadığı için glif kapsaması resmi
  `JetBrainsMonoNerdFont-Regular.ttf` indirilerek doğrulandı (`font-glyph-coverage.log`).
- [x] **K0.8** `cachy-ports` CLI ayarları okuyup yazıyor; string `"false"/"off"/"no"/"0"`
  davranışı upstream `flag()` ile aynı; `--json` davranışı testli.
- [x] **K0.9** Ek parity testleri upstream sabitlerini kilitliyor (aşağıdaki P/W maddeleri).
- [x] **K0.10** Hiçbir test kullanıcının gerçek Plasma ayarlarını değiştirmiyor; tüm GUI
  testleri `timeout`/kill ile temiz kapanıyor; `.pyc`/artefakt sızıntısı yok.
- [x] **K0.11** Tüm QML dosyalarında `Text` öğeleri `Text.PlainText` (upstream testi
  yalnız `Panel.qml`'e bakıyordu; genişletilmiş tarama ayrı raporlanır).
- [x] **K0.12** Paketleme: pinli kaynak+sha256, MIT lisansları `/usr/share/licenses/`,
  bağımlılıklar eksiksiz, `makepkg` başarılı, izole kurulum/kaldırma temiz.

---

## 1. Port Doctor — tam pencere uygulaması

### 1.1 Host / pencere / tray

- [x] **PD1.1** Pencere başlığı "Port Doctor", ilk boyut 1280×820, min 1080×680,
  arka plan `#0b0f14`; Esc ve `closeRequested` pencereyi kapatır (uygulama tepside kalır).
- [x] **PD1.2** `AppView` + 15 sunum QML + `Palette.js` upstream ile aynı (tek fark
  compat importu); glif kod noktaları upstream ile birebir (yanlış olanlar dahil).
- [x] **PD1.3** LAN zamanlayıcısı: varsayılan 300 sn, ayar 30–3600 (adım 30), pencere
  kapalıyken de çalışır, açılışta hemen (`triggeredOnStart`); üst üste tarama yok.
- [x] **PD1.4** Makine zamanlayıcısı: 2.5 sn, yalnız pencere açıkken, `triggeredOnStart`;
  manuel yenileme butonu; üst üste çalışmaz.
- [x] **PD1.5** Watchdog'lar: LAN 16 sn → `lanFailed=true` + `SIGKILL`; makine 5 sn →
  `machineFailed=true` + `SIGKILL`; eski iyi görünüm korunur.
- [x] **PD1.6** Tarayıcı çağrısı tam olarak `/usr/bin/python3 -I -B
  /usr/share/cachy-ports/upstream/port-doctor/port-doctor.py lan|lan-quick|machine`;
  argv'de serbest metin yok; çalışma sonrası yazma/.pyc yok.
- [x] **PD1.7** Tray (SNI): `tray_icon(active)` U+F0317 radar işaretine benzeyen
  22/32/48 px QPainter pixmap'leri üretir (aktifken `#a55555`, pasifken `#cacccc`);
  `active` herhangi bir host satırı veya tarama sırasında; tooltip üç durumdan biri:
  `Port Doctor · scanning <cidr|network>…`, `Port Doctor · scan failed`,
  `Port Doctor · N hosts · M open ports`.
- [x] **PD1.8** Tray sol tık pencereyi açar/kapatır; sağ tık anında LAN yeniden taraması
  yapar (seçilen SNI yoluna göre; sapma varsa kayıtlı). Çıkış yolu (menüdeki Quit,
  KSNI `quitRequested` veya `QSystemTrayIcon` kapanışı) çalışır; upstream'de ayrı
  `Ctrl+Q` işleyicisi yoktur.
- [x] **PD1.9** `scanIntervalSec` ayarı `cachy-ports set kb2uka.port-doctor ...` ve
  config dosyasıyla değişir; geçersiz değerler upstream clamp/fallback (300) davranışına
  döner; `profile` kalıcı değildir (varsayılan `standard`).
- [x] **PD1.10** Pencere KDE'de Wayland (birincil) ve XWayland'de açılır; odak/klavye
  kısayolları (`Esc`, `Ctrl+F`, `Ctrl+R`) çalışır.

### 1.2 Ekranlar ve davranış (referans: PD §1)

- [x] **PD2.1 Network Map — Map:** gateway merkezli topoloji, 52/64 px düğümler, halka/
  dış elips yörüngeler, 116 px etiket bloğu, durum noktaları, seçim/hover bağlantı
  renkleri, boş mesajlar (`scanFailed`/`scanning`/boş), alttaki "Devices on Your Network"
  tablosu (arama filtreli, çevrimdışı dahil).
- [x] **PD2.2 Network Map — List:** 168×118 kartlar, 30 px ikon, `N open`/ağ etiketi,
  yalnız çevrimiçi hostlar, seçim stili.
- [x] **PD2.3 Network Map — Table:** tam yükseklik `DeviceTable`, başlık boş, 16 px kenar
  boşluğu, arama filtreli tüm hostlar.
- [x] **PD2.4 Devices:** `DeviceTable` 18 px kenar boşluğu, başlık "Devices on Your
  Network", dört durum çipi + sayılar, çoklu ağ varsa ağ filtresi çipleri ve ağ
  kaybolunca sıfırlanma, altı sütun oranları (0.16/0.22/0.14/0.24/0.11/0.13), 42 px
  satır, çevrimdışı opaklık 0.55, satır genişletme (MAC/type/latency/network/via),
  "Private" satıcı davranışı, boş filtre metni. `selectedIp`'nin Devices'ta vurguya
  dönmemesi tuhaflığı korunur.
- [x] **PD2.5 Open Ports:** host:port düz listesi, port sıralaması, beş sütun oranları,
  sınıf renkleri, 36 px satır, boş metin; `proto`/`online` gösterilmez (korunur).
- [x] **PD2.6 Services:** servis başına kartlar (330/240 ölçü), host/port sayıları,
  ilk 5 IP + `+N`, sıralama; tıklama yok.
- [x] **PD2.7 This Machine:** gerçek hostname başlığı, üretici/model satırı, canlı yaş/
  hata metni, 3 istatistik döşemesi (LISTENING/TALKING TO/LAN PEERS), 6 px trafik
  karışımı çubuğu + yalnız sıfır olmayan türler, LISTENING/TALKING TO tabloları ve
  satır içerikleri/sıralamaları; 2.5 sn canlı yenileme.
- [x] **PD2.8 Vulnerabilities:** 9 kural (23/2323, 21, 3306/5432/6379/27017, 5900/5901,
  3389, 9100, 1883, 8080/8000/3000/5000/8888/8081, gateway olmayan 53), severity
  sıralaması, 54 px kartlar, uyarı bandı, boş metin; arama uygulanmaz (korunur).
- [x] **PD2.9 History:** 30 kayıt sınırı, sütun oranları, ISO zaman biçimi, Quick/Standard,
  `scanMs/1000` biçimi, boş metin; yalnız başarılı LAN taramasında eklenir.
- [x] **PD2.10 Settings:** profil kartları (220×52; tıklama taramayı başlatmaz), rescan
  aralığı açıklaması, UniFi durum metinleri (configured/error/client sayısı/öneri),
  gizlilik metni, sürüm satırı; host adı geçen metin sapması kayıtlı.
- [x] **PD2.11 Arama:** `ip`, `hostname`, `vendor`, `type`, `network`, port numarası ve
  servis adı üzerinde küçük harf substring; Topology/Devices/Ports/Services'e uygulanır,
  Machine/Watch/History/Settings'e uygulanmaz (korunur); sayfa değişince metin korunur.
- [x] **PD2.12 `applyLan`:** hata/JSON bozulmasında eski görünüm korunur; yeni hostlar
  yalnız önceki baseline varsa `newIps`; çevrimdışı satırlar 2 saat sonra unutulur,
  kimlik/via korunur; IPv4 sayısal sıralama; history güncellemesi.
- [x] **PD2.13 `applyMachine`:** hata/eksik `listeners`'da eski anlık görüntü korunur,
  `machineFailed`; başarıda identity/hostname/stats/listeners/connections değişir.
- [x] **PD2.14 Klavye:** `Esc` → kapat, `Ctrl+F` → aramaya odak, `Ctrl+R` → LAN yeniden
  tarama; arama alanında Esc'in pencereyi kapatabilmesi dahil upstream davranışı korunur.
- [x] **PD2.15 Görsel ölçüler:** Sidebar 56/168/196 px (940/1160 eşikleri), TopBar 104 px
  (56+48), sekme çipleri 28 px, 2 px tarama çizgisi, tüm font boyutları/ağırlıkları,
  renkler (`Palette.js` + sabit renkler), animasyonlar (1100/1000/90/80 ms) birebir.
- [x] **PD2.16 Responsive/tuhaflıklar:** rail/compact yarım davranışı, 4 sekme/8 sidebar
  sayfası, ölü `newIps`/`onlineOnly` vb. upstream gibi (düzeltme yapılmadı).

### 1.3 UniFi, gizlilik, güvenlik (referans: PD §1.5–1.6, §2.6)

- [x] **PD3.1** UniFi config yolu/override aynı: `~/.config/port-doctor/unifi.env`,
  `~/.config/unifi/env`, `$PORT_DOCTOR_UNIFI_CONFIG`; 0600/0400, düzenli dosya, sahip,
  symlink/FIFO/dizin reddi, 4096 B/64 satır sınırı; dosya asla oluşturulmaz/değiştirilmez.
- [x] **PD3.2** Yalnız özel IPv4 `UNIFI_HOST`; HTTPS GET, `X-API-KEY`, proxy yok,
  yönlendirme yok, TLS doğrulama varsayılanı, `UNIFI_VERIFY_TLS` opt-out; 2 MiB yanıt
  sınırı; hata metinlerinde anahtar/gövde yok.
- [x] **PD3.3** Controller census 3 sn bütçe, 512 istemci, 128 uzak host, uzak hostlar
  yalnız keşif portlarıyla yoklanır; `controller.clients` sayısı; ağ adları/VLAN.
- [x] **PD3.4** Pasif mod: özel arayüz yoksa sıfır probe/controller/PTR/mDNS (yalnız
  yerel `ip` okumaları çalışır — upstream gibi); komşu tablosu 1024 sınırı.
- [x] **PD3.5** Her connect `net.scannable` (10/8, 172.16/12, 192.168/16, 100.64/10,
  169.254/16); hedef ≤256, geniş prefix /24'e indirgenir; çıplak TCP connect; mDNS
  sınırları (64 IP, 1.2 sn, 512 paket, 9000 B, 63 karakter).
- [x] **PD3.6** `/proc/net` parse ve süreç sahipliği sınırları aynı (65.536 satır, 8.192
  süreç, 2.048 fd, euid eşleşmesi, 256 listener / 512 bağlantı + truncation sayaçları,
  LAN/private/internet/loopback sınıfları, 24 uzak isim/2 sn).
- [x] **PD3.7** Ağdan gelen tüm metinler `Text.PlainText` ile basılır (genişletilmiş
  tarama); hata yedek payload'ları QML'e stack trace sızdırmaz (200 karakter sınırı).

### 1.4 Performans (referans: PD §7)

- [x] **PD4.1** Backend sabitleri değişmedi: `SCAN_DEADLINE=11.0`,
  `CONNECT_TIMEOUT=0.3`, `THREADS=128`, `NAME_DEADLINE=1.5`, `MAX_NAMES=192`,
  `MAX_PORTS_PER_HOST=64`, `MAX_REMOTE_HOSTS=128`, `MAX_SCAN_HOSTS=256`,
  `CONTROLLER_BUDGET=3.0`, `SCAN_RESERVE=7.0`, `ip` 3 sn/4 MiB, UniFi 2 MiB/512,
  `machine` 256/512/24/2 sn.
- [x] **PD4.2** UI timer/watchdog/limitleri: LAN 300 sn (30–3600), makine 2.5 sn
  (yalnız açıkken), watchdog 16/5 sn, history 30, offline 2 saat; ölçümler upstream
  envanteriyle aynı (testle kilitli).
- [x] **PD4.3** Benchmark: fixture'lı LAN/machine payload parse + 384 host/256 listener
  ile render süresi, RSS, boşta CPU; upstream ile eşdeğer/regresyon yok; rapor
  `docs/evidence/perf/`.

---

## 2. Ports — Plasma 6 widget/popup

### 2.1 Applet, compact representation, ayarlar

- [x] **PT1.1** Applet `org.cachy.ports` (`KPackageStructure: Plasma/Applet`, MIT,
  `X-Plasma-API-Minimum-Version: 6.0`); `kpackagetool6 --install` + `plasmawindowed
  --smoke-test` 0; canlı Panel'de görünür.
- [x] **PT1.2** Compact representation: radar glifi `U+F0437`, 27 px slot/13 px ikon,
  `active`/urgent renk yalnız `alerting` true iken; alert kuralı `iconAlert`:
  "Network" (ağa açık varsa) / "Network and VPN" (overlay dahil) / "Never".
- [x] **PT1.3** Tooltip: hata varsa `Ports · <error>`, ilk tarama öncesi `Ports`, sonra
  `Ports · N listening` + (networkCount>0 ise ` · M on the network`); VPN sayısı/
  gizli/system/filtre sayıları tooltip'e girmez (upstream gibi).
- [x] **PT1.4** Sol tık popup açar/kapatır; orta tık anında yeniden tarama yapar;
  sağ tık Plasma'nın native applet bağlam menüsüne bırakılır (menüde `"Refresh"`
  eylemi yer alır; bkz. **S13**).
- [x] **PT1.5** 9 ayar aynı anahtar/varsayılan/aralıkla: `refreshIntervalSec` (5, 2–120),
  `iconAlert` ("Network"), `ignoredPorts` ("53,631,5353"), `hiddenNames` (""),
  `showSystem` (true), `showGuesses` (true), `includeDocker` (true), `includeUdp`
  (false), `confirmActions` (true); string bool uyumu (`false/off/no/0`).
  Değişiklik `refresh()` ve timer aralığını günceller; `ignoredPorts` 0/NaN davranışı
  (5'e düşer) upstream gibi.
- [x] **PT1.6** Tarama zamanlayıcısı: 5 sn varsayılan, 2–120 clamp, popup kapalıyken de
  çalışır, açılışta hemen, orta tık/bağlam menüsü `"Refresh"`/ayar değişimi/başarılı
  aksiyon sonrası (~700 ms) ve popup açılışında hemen tarama; `ScanQueue` tek tarama +
  birleştirilmiş tek yeniden çalıştırma; yalnız `lib/ScanQueue.qml` aynı davranış
  (testleri yeşil).
- [x] **PT1.7** `cachy-ports-helper` argv'yi upstream `scanCommand()` ile aynı üretir:
  `/usr/bin/python3 -I <ports.py> scan --ignore=<...> [--udp] [--no-docker]`, `signal ...`,
  `stop ...`; ortam beyaz listede (`PATH=/usr/bin:/bin`, `LC_ALL=C` + yerel Docker
  değişkenleri yalnız `DOCKER_HOST` unix ise; değilse `DOCKER_CONTEXT`/`DOCKER_CONFIG`);
  `DOCKER_HOST` uzaksa `--no-docker` ve `dockerNote` görünür; 40/50 sn deadline, 2 MiB
  çıktı cap'i, `onExited` öncesi çıktı teslimi.
- [x] **PT1.8** `bin/ports.py` değişmeden çalışır; `ss`/Docker argv'leri, 5/10/30 sn
  alt süreç timeout'ları, 4 MiB alt süreç cap'i, 512 listener/512 karakter sınırları,
  pidfd + başlangıç zamanı + fd inode + comm doğrulaması, uzak Docker reddi aynen.

### 2.2 Popup ve UI (referans: PTS §1.2–1.5, §5)

- [x] **PT2.1** Popup kartı: içerik genişliği en fazla `Style.space(440)`, yükseklik en
  fazla `Style.space(680)`, liste Flickable yüksekliği `min(column, Style.space(430))`,
  padding 14, radius `Style.cornerRadius` (0), border, error kartı, boş/yükleniyor.
- [x] **PT2.2** `PanelHero`: başlık "Ports" (14 bold), meta uppercase 10 bold letter
  spacing 1.2 (dim), radar ikonu 24 (alert'te urgent), sayı 28 bold (ilk taramadan sonra
  `shown.length`).
- [x] **PT2.3** Üç bölüm doğru gruplanır: YOUR PROCESSES (`owner.kind=process &&
  owned`), CONTAINERS (`kind=container`), SYSTEM (diğerleri); sıra `yours+containers+
  others`; boş bölümler gizli; `PanelSeparator`, 4 px boşluk, başlık + sağda filtreli
  sayı.
- [x] **PT2.4** Satırlar: erişim noktası 6×6 (local şeffaf / network urgent / overlay
  `alpha(ink,0.5)`), port `:N` 12 bold, başlık (süreç adı / container adı / `Guess?` /
  `Unknown`), meta satırı (UDP, kısaltılmış cwd, PID, read-only; container project/
  service veya image + `→ :containerPort`; unknown `owner hidden · addrs`), sağda
  reach tag (`LAN` urgent / `VPN` dim, cursor yokken) veya aksiyon ikonları (cursor
  varken, busy değilken), 40 px min yükseklik, busy opaklık 0.45.
- [x] **PT2.5** Action ikonları/aksiyonlar: open `F03CC`, copy `F018F`, stop/terminate
  `F04DB`, kill `F068C`; yalnız uygun satırlarda; kopyalama `/usr/bin/wl-copy <url>`,
  açma `/usr/bin/xdg-open <url>` (detached, doğrulanmış `http://adres:port`); container
  stop Docker; sinyal öncesi kimlik doğrulaması helper'da.
- [x] **PT2.6** Tooltip'ler: satır hover'ında detay metni (komut satırı/başlangıç yaşı/
  doğrulama/açıklama/adresler/erişim cümlesi; container image/yaş/host→container;
  unknown açıklaması); aksiyon butonu hover'ında satır tooltip'i bastırılır; butonların
  kendi tooltip'leri; bar tooltip'i host'ta.
- [x] **PT2.7** Durum metinleri birebir: hero meta (SCANNING / NOTHING LISTENING / ALL
  HIDDEN BY SETTINGS / N ON THE NETWORK / N VPN ONLY / ALL LOCAL), boş/yükleniyor/
  filtre yok (`Nothing matches “query”.`), hata kartı, durum satırı yalnız ilk uyarı,
  5 sn'lik notice (başarı dim / hata urgent), busy satır davranışı.
- [x] **PT2.8** Onay diyaloğu: mesaj/confirmText/selectedIndex=0 (Cancel güvenli
  varsayılan), urgent/destructive stil, scrim `alpha(background,0.7)`, klavye Tab/ok
  ile seçim değiştirme, Enter çalıştırma, Esc iptal; onay olmadan aksiyon yok.
- [x] **PT2.9** Filtre alanı yalnız popup açıkken oluşturulur ve kapanınca yok edilir;
  yükseklik korunur; `blocked` mantığı; placeholder; text değişince `filtered()`.
- [x] **PT2.10** Klavye haritası birebir: j/k, ↑/↓, ←/→, h/l, Enter/Space → open,
  c → copy, x/Delete → stop (yoksa terminate), K → kill, //rakam → filtreye yaz,
  r → refresh, Esc önce filtreyi temizler sonra kapatır, Tab onayda seçim değiştirir
  (liste görünümünde Plasma karşılığı yoksa etkisiz — sapma kaydı).
- [x] **PT2.11** Satır cursor/hover: `CursorSurface` 60 ms renk geçişi, hover ile aynı
  görünüm; tekerlek ile kaydırma; cursor görünür alana getirilir; aynı JSON gelirse
  satırlar yeniden kurulmaz (hover/tooltip/cursor korunur).
- [x] **PT2.12** Popup animasyonları/süreleri: kart fade/scale 180/120 ms, grow 200 ms,
  morph 220 ms, ikon rengi 240 ms, CursorSurface/PanelActionButton 60 ms (host
  kısıtı varsa sapma kaydı; `Style.duration` reduce-motion davranışı).
- [x] **PT2.13** Tema/renkler: `ink=foreground`, `urgent`, `dim=Qt.darker(ink,1.55)`,
  `Color.popups.background`, `Color.accent`, error tint `alpha(urgent,0.10)` /
  border `alpha(urgent,0.35)`, tooltip renkleri; sabit Omarchy varsayılan tokenları.
- [x] **PT2.14** Glifler: radar `F0437`, open `F03CC`, copy `F018F`, stop/terminate
  `F04DB`, kill `F068C`; Nerd Font ile tofu'suz; `Text.PlainText` her yerde.
- [x] **PT2.15** Bilinen tuhaflıklar korunur: Docker UDP `includeUdp=false` iken de
  listelenir; overlay yalnız Tailscale/NetBird CGNAT/ULA; hata sonrası eski satırlar
  kalır; yalnız ilk uyarı; `hiddenNames` tam-ad eşleşmesi; `wl-copy`/`xdg-open` hataları
  sessiz; `safeUrl` kuralları; container durdurma tüm container'ı durdurur.
- [x] **PT2.16** Görsel ölçüler: 440/680/430/14/98/56 px, satır 40 px, aksiyon butonu
  22–23 px, tipografi 10/11/12/14/24/28, letter-spacing 1.2; port render'ları
  `docs/evidence/screens/ports-popup-*.png` + manifest (upstream taraflı piksel diff'i
  L1 nedeniyle yapılamadı).
- [x] **PT2.17** Canlı Wayland: popup panel ikonuna açılır, dışına tıkla kapanır,
  klavye odağı popup içinde kalır, Esc doğru davranır, onay diyaloğu odakla çalışır,
  kopyala panoya yazar, aç tarayıcıyı başlatır, öldür süreci sonlandırır. Bu davranışlar
  QML testleri + offscreen render + `plasmawindowed` smoke/4 sn canlı çalışma ile
  doğrulandı; gerçek Plasma paneli tıklama otomasyonu L2 nedeniyle yapılmadı.

### 2.3 Güvenlik/gizlilik (referans: PTS §2.5, §8)

- [x] **PT3.1** Yardımcı ortamı yalnız beyaz liste; `DOCKER_HOST` yalnız `unix://...`
  iken geçer; `dockerHost.js` / `isLocal` davranışı birebir; uzak Docker taranmaz,
  `dockerNote` gösterilir; `docker` yalnız `/usr/bin:/bin`'den çözülür.
- [x] **PT3.2** Yalnız argv (shell yok); izole Python (`-I`), `PYTHON*`/kullanıcı site
  yok; çıktı sınırları ve deadline'lar; çocuk süreçler ölür; zombie kalmaz.
- [x] **PT3.3** pidfd sinyal öncesi açılır; PID geri dönüşümünde yanlış süreç
  öldürülmez; `/proc/<pid>/stat` başlangıç zamanı, fd inode, comm doğrulaması;
  kullanıcı dışı süreç reddi; Docker yalnız çalışan container'ı ve Docker'ın verdiği
  id ile durdurur.
- [x] **PT3.4** Filtre alanı kapalı popup'ta yok (pano izleme yok); URL doğrulama
  `http://adres:port`; `xdg-open`/`wl-copy` doğrudan argv ile çağrılır (kabuk yok).

### 2.4 Performans (referans: PTS §7)

- [x] **PT4.1** Tarama başına çocuk süreç sayıları: TCP 1 `ss`; UDP ile 2 `ss`;
  Docker kapalı/uzak/yoksa 0; yerel `DOCKER_HOST` ile 2 Docker (ps+inspect); context
  üzerinden 3; context uzaksa 1; container yoksa inspect yok; en fazla 5 çocuk.
- [x] **PT4.2** Aksiyon başına: `signal` 0 çocuk (1 yardımcı); `stop` en fazla 3 Docker;
  tümü deadline içinde.
- [x] **PT4.3** Eşzamanlılık: en fazla 1 tarayıcı + 1 birleştirilmiş yeniden çalıştırma;
  aynı anda 1 aksiyon; 512 listener/2 MiB JSON sınırı; her 5 sn'de JSON
  parse/stringify + `shown`/`filtered` maliyeti upstream ile eşdeğer.
- [x] **PT4.4** Benchmark: 512 listener + 5 sn aralık + Docker açık/kapalı senaryolarında
  CPU/RSS/gecikme; upstream ile eşdeğer bant; rapor `docs/evidence/perf/`.

---

## 3. Referans karşılaştırma ve kanıt standardı

- Her ekran/durum için: upstream altını (L1 ortam kısıtı nedeniyle üretilemedi) ve
  port render'ları `docs/evidence/screens/` + manifest (`ports-render-manifest.md`,
  `port-doctor-render-manifest.md`).
- Ölçüm standardı: offscreen `DPR=1.0`, aynı fontlar, aynı fixture; canlı testlerde
  `devicePixelRatio` (bu makinede 1.2) hesaba katılır; tam masaüstü ekran görüntüsü
  yerine pencere kırpması/`grabWindow()` tercih edilir.
- Kabul eşiği: ölçü/renk/metin değerleri QML testlerinde **tam**; PNG diff'te
  antialias toleransıyla ≤%0,1 farklı piksel; üstü tek tek incelenip sapma kaydına girer.
- Backend testleri: `docs/evidence/upstream-port-doctor-unittest.log` (126 test, OK),
  `docs/evidence/upstream-ports-unittest.log` (109 test, OK) başlangıç baseline'ıdır;
  tüm ek testler ve performans ölçümleri aynı klasörde tutulur.

---

## 4. Sapma Kaydı (uygulama sırasında doldurulur)

| # | Bileşen | Upstream davranışı | Port davranışı | Gerekçe | Kanıt | Durum |
|---|---|---|---|---|---|---|
| S1 | Port Doctor | Hyprland pencere süsü | KWin başlık çubuğu/gölgesi | Host/compositor farkı; içerik alanı birebir | — | Kabul edildi (plan) |
| S2 | Ports | `KeyboardPanel` layer-shell overlay; 180/120/200/220 ms kart animasyonları | `PlasmoidItem.expanded` + `CachyPopup` (`fullRepresentation`); kartın 440/680/430/14/2 px ölçüleri ve 60/160/240 ms öğe animasyonları korunur; popup aç/kapa, fade/scale, grow ve morph süreleri Plasma `AppletPopup`a aittir | Native Plasma popup ve odak yönetimi | QML testleri + `docs/evidence/screens/ports-render-manifest.md` | Kapandı (uygulandı) |
| S3 | Ports | `Tab` sonraki bar panelini açar | Plasma'da bar paneli kavramı yok; `PanelKeyCatcher` `tabRequested` yalnız onay diyaloğunda seçim değiştirir | Host sınırı | `tests/ports/qml/tst_popup.qml` (`test_keyboard_cursor_confirm_and_filter`) | Kapandı (bilinçli) |
| S4 | Port Doctor | Bar ikonu sağ tık = anında rescan | SNI ikincil tık (`secondaryActivateRequested`) rescan; menüde "Rescan network"; QSystemTrayIcon `MiddleClick` rescan | KDE tray geleneği/SNI API | `docs/evidence/probes/ksni-activate.log`, `tests/port_doctor/test_app.py` | Kapandı (uygulandı) |
| S5 | Ports | Ayarlar `omarchy bar set` / bar widget settings | Plasma applet config diyaloğu (`config.qml` + `main.xml`) + `cachy-ports set` CLI (`config.json` yazar, eşleşen Plasma applet grubunu `kwriteconfig6` ile günceller) | Host ayar mekanizması | `tests/ports/test_cli.py`, `tests/ports/test_panel_markup.py` | Kapandı (uygulandı) |
| S6 | Port Doctor | Ayar bar widget settings (`scanIntervalSec`) | `~/.config/cachy-ports/config.json` (`scanIntervalSec`) + `HostConfig` canlı izleme + `cachy-ports` CLI | Host ayar mekanizması | `tests/port_doctor/test_config.py`, `tests/ports/test_cli.py` | Kapandı (uygulandı) |
| S7 | Her iki | `monospace` fontconfig aliası | Açık `JetBrainsMono Nerd Font` + `Noto Sans` | CachyOS varsayılan alias'ı Nerd değil | `tests/test_font_coverage.py`, `docs/evidence/font-glyph-coverage.log` | Kapandı (uygulandı) |
| S8 | Ports | Omarchy güncel tema dosyaları | Sabit varsayılan tokenlarla çalışılır; tema dosyası okuma uygulanmadı (tasarım gereği pinli varsayılan) | Birebir varsayılan görünüm | `tests/qml/tst_compat.qml`, `src/qml/qs/Commons/Style.qml` | Kapandı (uygulandı) |
| S9 | Port Doctor | SettingsView'da "Omarchy plugin settings" metni | Upstream metin bayt-aynı korunur (`tests/port_doctor/test_upstream_views.py`); host ayar yolu README'de anlatılır | Bug-for-bug / görünüm parity | `tests/port_doctor/test_upstream_views.py` | Kapandı (bilinçli) |
| S10 | Her iki | `omarchy plugin add/remove` | `makepkg`/`pacman` split paketleri (`PKGBUILD`) | Distro paketleme | `packaging/PKGBUILD`, `docs/evidence/packaging-install-smoke.log` | Kapandı (uygulandı) |
| S11 | Ports | `omarchy bar set` her zaman aynı ayar deposuna yazar | `cachy-ports set dev.reuk.ports` önce `config.json`'a yazar ve varsa eşleşen Plasma applet gruplarını `kwriteconfig6` ile günceller; applet henüz eklenmeden yapılan `set` JSON'da kalır, sonradan eklenen applet `main.xml` varsayılanlarıyla başlar | JSON tek kanonik depo; applet grupları türetilmiş kopya | `src/cachy_ports/config_store.py`, `README.md` | Kabul edildi (host sınırı) |
| S12 | Ports | `Quickshell.env("HOME"/"DOCKER_*")` senkron okunur | `HelperProcess` ile async `cachy-ports-helper --panel-env-json` probe (`HOME`, `DOCKER_*`, `CACHY_PORTS_*`) çalışır; `envReady` olana kadar ilk tarama/yenileme ertelenir, 2 sn sonra probe `signal(9)` ile iptal edilir | Sync `env` yok; tek seferlik probe maliyeti (Python'suz) | `src/ports/package/contents/ui/CachyPanel.qml`, `tests/ports/qml/tst_panel_scan.qml` | Kabul edildi (host sınırı) |
| S13 | Ports | Bar ikonu sağ tık = anında rescan | Plasma native sağ tık bağlam menüsü korunur (`CachyIconButton` `Qt.RightButton` yakalamaz), menüde `Plasmoid.contextualActions` `"Refresh"` eylemi sunulur, orta tık (`Qt.MiddleButton`) anında yeniden tarar | Plasma 6 panel kuralı (ayar/düzenleme menüsü erişimi) | `src/ports/package/contents/ui/CachyIconButton.qml`, `src/ports/package/contents/ui/main.qml`, `tests/ports/qml/tst_popup.qml` | Kabul edildi (kullanıcı kararı) |
| S14 | Her iki | Python `ports.py` / `port_doctor/` + `ss` / `ip` alt süreçleri | Tek native Rust ikilisi (`cachy-ports` / `cachy-ports-helper`): `NETLINK_SOCK_DIAG`, `RTM_GETNEIGH`, `getifaddrs`, `pidfd`, `ureq 3` + `rustls`; aynı JSON kontratı ve güvenlik sınırları (`--helper <path>` test uyumluluğu korunur) | Performans, düşük spawn yükü, bellek güvenliği, `python`/`iproute2` bağımlılığının kaldırılması | `docs/decisions/ADR-004-rust-backend.md`, `backend/src/`, `docs/evidence/perf/report.md` | Kabul edildi (kullanıcı kararı) |
| S15 | Her iki | Port Doctor yalnız 52 TCP portluk sabit tablo ve `process` adı gösterir; yerel `isSelf` yalnız connect-scan portlarını listeler | Paylaşılan `backend/src/apps.rs` birleşik servis tablosu + yerel runtime/kesik `comm` çözümleyici + hızlı Docker eşlemesi; uzak LAN'da pasif/bare-connect sınırı korunur; Port Doctor `Open Ports`'ta yerel+uzak LAN portları, `Localhost` filtresi, `APPLICATION` sütunu ve satır detayı; `Ports` widget'ında `service`/`app` zenginleştirmesi (`vendor/` dokunulmadı) | Açık portların hangi servis/uygulamaya ait olduğunu güvenli ve anlaşılır göstermek | `backend/src/apps.rs`, `src/cachy_port_doctor/qml/`, `src/ports/package/contents/ui/CachyPanel.qml`, `tests/port_doctor/test_upstream_views.py` | Kabul edildi (kullanıcı kararı) |
| S16 | Her iki | Upstream bug-for-bug QML kısıtları, `plasma5support` DataSource köprüsü, Docker CLI spawn'ı, sanallaştırmasız Repeater'lar | 4 fazlı KDE-first dönüşüm (`v0.5.0`, `ADR-005`): doğrudan Unix-soket HTTP Docker/Podman/Distrobox/Tailscale, non-blocking `poll()` LAN tarayıcı, `procfs` inode filtresi & systemd cgroup unit, QML `ListView` sanallaştırması (`512` satırda `480→72 ms`, `262→117 MiB` RSS), native Qt6 C++ QML köprüsü (`plasma5support` kaldırıldı), Rust `zbus` D-Bus + KRunner servisi, Ports↔Port Doctor köprüsü, `Follow Plasma` tema seçeneği, `NetworkSource` (UniFi/Tailscale/Pi-hole/AdGuard/Router), `rules.json`, geliştirici CLI (`ls`/`who`/`free`/`watch`/`completions`) (`vendor/` pinleri korunur) | CachyOS / KDE Plasma 6 için performanslı, eksiksiz ve yerel entegrasyonlu ağ & port paketi | `docs/decisions/ADR-005-kde-first-suite.md`, `backend/src/`, `src/qml_plugin/`, `tests/ports/test_dbus_krunner.py`, `docs/evidence/perf/report.md` | Kabul edildi (kullanıcı kararı) |

---

## 4.1 Kanıt eşlemesi

| Kapsam | Kanıt dosyaları |
|---|---|
| Ortak pinler, upstream testleri | `vendor/UPSTREAM.json`, `vendor/SHA256SUMS`, `scripts/verify-upstream`, `docs/evidence/upstream-port-doctor-unittest.log` (126 OK), `docs/evidence/upstream-ports-unittest.log` (109 OK), `tests/run_backend_tests.sh` |
| Compat QML tokenları | `tests/qml/tst_compat.qml`, `docs/evidence/ports-qml-junit.xml` |
| Port Doctor host | `docs/evidence/port-doctor-tests.log` (unit+bridge+config+app), `docs/evidence/wayland-live-smoke.log`, `docs/evidence/screens/port-doctor-*.png` + `port-doctor-render-manifest.md`, `tests/port_doctor/test_upstream_views.py` |
| Ports helper / ayarlar | `docs/evidence/ports-python-tests.log` (helper, CLI, markup, güvenlik), `docs/evidence/packaging-install-smoke.log` |
| Ports popup / etkileşim | `docs/evidence/ports-qml-tests.log` + `ports-qml-junit.xml`, `docs/evidence/screens/ports-popup-*.png` + `ports-render-manifest.md`, `docs/evidence/plasmawindowed-ports-smoke-offscreen.log` |
| Font/glif | `tests/test_font_coverage.py`, `docs/evidence/font-glyph-coverage.log` |
| Performans (T18) | `docs/evidence/perf/report.md`, `docs/evidence/perf/results.json`, `docs/evidence/perf/ports-popup-512.png` |

## 5. Bilinçli olarak düzeltilmeyen upstream tuhaflıkları (bug-for-bug)

- Port Doctor: yanlış glif kod noktaları (`F030D`, `F04BA`, `F0528`, `F004B`, `F040A`);
  ölü `newIps`/`onlineOnly`/`compact`/`hostsTotal`; 4 sekme vs 8 sidebar sayfası;
  Watch/History/Machine/Settings'in aramadan etkilenmemesi; Devices'ta seçim vurgusu
  kaybı; rail modunun yarım görünmesi; `Escape`'in aramada pencereyi kapatması;
  `NAME_THREADS`'in kullanılmaması; `MAX_PORTS_PER_HOST=64` (tablo 52); `/31` not
  tutarsızlığı; `lanFailed` için kalıcı banner olmaması; tarama kapanınca süreçlerin
  öldürülmemesi; pasif modda 4 `ip` çağrısı.
- Ports: Docker UDP'nin `includeUdp=false` iken görünmesi; VPN kapsamının yalnız
  CGNAT/ULA olması; hata sonrası eski satırların/alert'in kalması; yalnız ilk uyarı;
  `hiddenNames` tam eşleşme; `stdout`/`xdg-open` hatalarının sessizliği; `safeUrl`
  octet >255 kabulü; container durdurmanın tüm container'ı durdurması; kullanıcı aynı
  olsa da service-manager satırında "Owned by another user" metni; `refreshIntervalSec`
  0/NaN'ın 5'e düşmesi; boş string boolean'ın true sayılması.
