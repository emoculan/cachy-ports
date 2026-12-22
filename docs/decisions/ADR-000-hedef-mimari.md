# ADR-000 — CachyOS hedef mimarisi

- Tarih: 2026-12-18
- Durum: Kabul edildi (plan aşaması)
- İlgili: `docs/IMPLEMENTATION_PLAN.md`

## Bağlam

İki upstream proje Omarchy Shell (Quickshell/QML) için yazılmış bar eklentileridir:

- **Port Doctor** (`kb2uka.port-doctor` 0.2.0): tam pencere ağ/port tarayıcı; Python
  stdlib backend + QtQuick görünümleri. QML'de yalnız `Panel.qml` ve `AppView.qml`
  host'a bağlıdır; diğer 15 dosya + `Palette.js` saf QtQuick/QtQuick.Controls'tur.
- **Ports** (`dev.reuk.ports` 0.2.1): bar ikonu + klavyeli popup; Python yardımcı
  (`bin/ports.py`) + `ScanQueue.qml` + `dockerHost.js` host bağımsızdır; `Panel.qml`
  Omarchy `qs.Ui`/`qs.Commons` bileşenlerine (Panel, BarIconButton, KeyboardPanel,
  PanelKeyCatcher, PanelHero, ConfirmDialog, vb.) ve `Quickshell.Io`/`env`/`execDetached`'e
  dayanır.

Hedef makine CachyOS + KDE Plasma 6.8.4 Wayland (Qt 6.12.1, PySide6 6.12.1, Plasma
6.8.4, `kpackagetool6`, `plasmawindowed`, `qmltestrunner`, `KStatusNotifierItem` Python
bağlaması kurulu; `quickshell` kurulu değil). Kullanıcı iki programın da arayüz,
özellik ve performans bakımından **birebir aynısını** istiyor.

## Karar

1. **Ortak çekirdek:** Upstream Python backend'leri (Port Doctor `port_doctor/` +
   `port-doctor.py`, Ports `bin/ports.py`) ve `ScanQueue.qml`/`dockerHost.js` MIT
   lisansına uygun olarak **değiştirilmeden** vendor edilir. Omarchy `shell/Ui` +
   `shell/Commons` alt kümesi `compat` QML modülüne uyarlanır (tokenlar sabit, Hyprland
   bağımlılıkları çıkarılmış).
2. **Port Doctor = PySide6 + QtQuick tam pencere uygulaması + SNI tray girdisi:**
   upstream `AppView.qml` + 15 görünüm + `Palette.js` aynen kullanılır; `Panel.qml`
   yerine PySide6 host denetleyicisi ve `CachyProcess`/`StdioCollector` köprüsü gelir.
   Pencere 1280×820 / min 1080×680 / başlık "Port Doctor"; tray sol tık aç/kapat,
   sağ tık yeniden tara; `scanIntervalSec` JSON config + CLI.
3. **Ports = native Plasma 6 applet (`org.cachy.ports`):** `PlasmoidItem` compact
   representation (radar glifi, alert rengi, tooltip, sol/sağ tık) + popup (Plasma
   native popup veya `PlasmaCore.Dialog(AppletPopup)` — T4 spike kararı) içinde
   upstream `Panel.qml` mantığı/UI'si compat modülüyle. Backend çağrıları
   `cachy-ports-helper` sarmalayıcısı + `Plasma5Support.DataSource` (veya T4'te
   seçilen eşdeğer) üzerinden, upstream argv/env/deadline/cap semantiği korunarak yapılır.
4. **Paketleme:** tek PKGBUILD'de split paketler: `cachy-ports-core`,
   `cachy-port-doctor`, `plasma6-applets-cachy-ports`; pinli kaynak + sha256 + MIT
   lisans/NOTICE; `/usr` altına kurulum.
5. **v1 kapsamı KDE Plasma 6 / Wayland'dır.** Hyprland/Quickshell sarmalayıcısı sonraki
   fazdır.

## Değerlendirilen alternatifler

- **Quickshell'i KWin üzerinde çalıştırmak:** upstream QML'e en az dokunuşu sağlar;
  ancak Quickshell + `qt6-wayland` kurulumu gerekir, plasmashell yanında ikinci bar/shell
  olarak çalışır ve Hyprland'e özgü odak/global kısayol davranışları KWin'de zayıftır.
  KDE varsayılanı için native applet daha doğru entegrasyon verir.
- **Sıfırdan Kirigami/QML yeniden yazımı:** görsel ve davranışsal birebir parity riskini
  artırır, upstream testlerinin ve ince davranışların yeniden üretilmesini gerektirir.
- **İki ayrı PySide6 tray uygulaması:** Ports için panel widget'ı ve güvenilir Wayland
  popup konumlandırması sağlamaz (`QSystemTrayIcon.geometry()` bu makinede
  `(0,0,0,0)` döndü); yedek seçenek.

## Sonuçlar

- Upstream kodun büyük kısmı (backend + görünümler) korunur; parity testleri upstream
  testleri + ek sınır/limit/UI/performans testleriyle güvence altına alınır.
- İki ön yüz ve compat katmanı bakım yükü getirir; ortak core ve tek PKGBUILD bunu
  sınırlar.
- KDE'ye özgü zorunlu sapmalar (pencere süsü, Plasma popup kabuğu, Tab panel değiştirme,
  tray sağ tık) `docs/PARITY_CHECKLIST.md` Sapma Kaydı'nda tutulur.
- T4 spike'ları (popup host, process köprüsü, tray) uygulamanın ilk adımıdır; sonuçlar
  ADR-001/002/003 olarak kaydedilir.
