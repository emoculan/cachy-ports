# ADR-001 — Ports popup host (PlasmoidItem expanded + fullRepresentation)

- Tarih: 2026-12-19
- Durum: Kabul edildi

## Bağlam

Upstream Ports (`omarchy-ports`) bar ikonunu `BarIconButton` + `KeyboardPanel`
(layer-shell, kendi fade/scale animasyonları, 440/680/430 px ölçüleri, 14 px
padding, 2 px border) olarak çizer. CachyOS hedefi native bir Plasma 6 appleti
(`org.cachy.ports`) olduğundan bar ikonu `compactRepresentation`, popup ise
`PlasmoidItem.expanded` ile açılan `fullRepresentation` olmalıdır.

## Karar

`PlasmoidItem` kullanılır; popup `CachyPopup` (fullRepresentation) içinde
upstream kartın tamamı korunur:

- `CachyPopup` kökü `Style.space(440)` genişliğinde, `min(680, layout + 32)`
  yüksekliğindeki kartı `Color.popups.background`, 2 px
  `Border.surfaceSpec("popups", "border", Color.popups.border, 2)`, 14 px padding,
  `cornerRadius` (0) ile çizer.
- Panel mantığı (`CachyPanel`) PlasmoidItem'dan ayrılmıştır; `expandedHost`
  üzerinden `opened`/`toggle()`/`close()` çağrıları `PlasmoidItem.expanded`e bağlanır.
- Klavye girişi `PanelKeyCatcher` ile `CachyPopup` içinde işlenir; Tab upstream'de
  bar paneli değiştirdiği için Plasma'da etkisizdir (S3).
- Plasma'nın `AppletPopup` kabuğu kartın etrafına kendi tema padding'ini ve
  arka planını ekler; bu host chrome'u sapma kaydında (S2) tutulur.
- `CachyIconButton` `Qt.RightButton` tıklamasını işlemez, böylece Plasma'nın
  yerleşik applet bağlam menüsü açılır; menüye `Plasmoid.contextualActions`
  üzerinden `"Refresh"` (`view-refresh`) eklenir ve `Qt.MiddleButton` doğrudan
  `panel.refresh()` çağırır (S13).

## Sonuçlar

- Native Plasma davranışı (dışına tıkla kapatma, panel konumu, odak, Wayland
  popup yaşam döngüsü) bedava gelir; uygulama kodu QtQuick dışında bağımlılık
  gerektirmez.
- Upstream `KeyboardPanel`'in 180/120 ms fade/scale ve 200 ms grow animasyonları
  Plasma popup animasyonuyla değiştirilir (S2).

## Kanıt

- `tests/ports/qml/tst_popup.qml` (kart ölçüleri, 440/430/680/14/98/56 px, üç
  bölüm, satırlar, onay diyaloğu, klavye).
- `docs/evidence/screens/ports-popup-*.png` + `ports-render-manifest.md`
  (offscreen render).
- `docs/evidence/plasmawindowed-ports-smoke-offscreen.log` ve
  `docs/evidence/packaging-install-smoke.log` (`plasmawindowed --smoke-test org.cachy.ports`).
