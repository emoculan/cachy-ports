# ADR-003 — Port Doctor tray (KStatusNotifierItem, QSystemTrayIcon fallback)

- Tarih: 2026-12-19
- Durum: Kabul edildi

## Bağlam

Port Doctor upstream'de bar ikonu bir `BarIconButton`dur: sol tık pencereyi
açar/kapatır, sağ tık LAN taramasını hemen başlatır; tooltip üç durumu
(`Port Doctor · scanning …`, `Port Doctor · scan failed`,
`Port Doctor · N hosts · M open ports`) gösterir. CachyOS hedefinde tam pencere
uygulaması + sistem tepsisi girdisi gerekir.

## Karar

- Tercih edilen yol `KStatusNotifierItem` Python bağlamasıdır: `tray_icon(active)`
  U+F0317 radar işaretine benzeyen 22/32/48 px QPainter pixmap'leri üretir
  (aktifken `#a55555`, pasifken `#cacccc`); `setIconByPixmap`,
  `setToolTipTitle/SubTitle`, `setStatus(Active)`,
  `setCategory(SystemServices)`, `setContextMenu`, `activateRequested(bool,pos)`,
  `secondaryActivateRequested(pos)`, `quitRequested`. Durum `Passive`e
  düşürülmez; Plasma'da `Passive` ikonu gizler, upstream ise yalnız renk değiştirir.
- `HostBridge` özellikleri (`trayActive`, `trayTooltip`, `scannerPath`,
  `trayAvailable`) QML'e `appHost` context property'si olarak verilir;
  `CachyPortDoctor.qml` `onTrayActiveChanged`/`onTrayTooltipChanged` ile
  bunları besler.
- SNI kaydı/aktivasyonu mümkün değilse `QSystemTrayIcon` yedeği kullanılır
  (`Trigger`/`DoubleClick` → toggle, `MiddleClick` → rescan). Offscreen/minimal
  platformda veya `CACHY_PORTS_NO_TRAY=1` iken tray tamamen kapalıdır.
- Sol tık `toggleWindowRequested`, SNI ikincil tık `rescanRequested` üretir;
  menüde Open/Hide, Rescan network, Quit vardır. Upstream'de ayrı `Ctrl+Q`
  işleyicisi yoktur; çıkış menüdeki Quit (`QApplication.quit`), KSNI
  `quitRequested` veya `QSystemTrayIcon` kapanışı ile yapılır.

## Sonuçlar

- Wayland oturumunda `QSystemTrayIcon.geometry()` güvenilir olmadığından
  (probe: `(0,0,0,0)`) popup konumlandırma tray geometrisine bağlanmaz;
  pencere normal QtQuick `Window` olarak konumlanır.

## Kanıt

- `docs/evidence/probes/ksni-probe.log`, `ksni-activate.log`,
  `ksni-clean.log` (SNI kayıt/aktivasyon sinyalleri).
- `docs/evidence/probes/tray-wayland.log`, `tray-xcb.log`,
  `tray-clean.log` (`QSystemTrayIcon` fallback).
- `tests/port_doctor/test_app.py` (HostBridge/TrayController/`--version`).
- `tests/port_doctor/test_app.py` + `docs/evidence/port-doctor-tests.log`.
