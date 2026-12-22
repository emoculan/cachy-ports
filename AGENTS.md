# cachy-ports — Ajan Çalışma Sözleşmesi

CachyOS / KDE Plasma 6 (Wayland) için native Rust backend/D-Bus/KRunner/CLI +
Qt6 QML ağ ve port yönetim paketi (**Port Doctor** + **Ports** appleti). Bu dosya
bu depoda çalışan her ajan için bağlayıcıdır ve `~/.codex/AGENTS.md` genel
sözleşmesinin proje-özel üst katmanıdır.

---

## 1. Git, Dal, Worktree ve PR Kuralları (bağlayıcı)

- **Ana dal `main`'dir.** `main` üzerine doğrudan `git commit` veya `git push`
  yapılmaz (küresel `repo-guard.js` de bunu zorunlu kılar).
- **Worktree & çalışma dalı kuralı:** Her yeni özellik, geliştirme planı,
  güvenlik düzeltmesi veya hata giderme işi `main` tabanından açılan **ayrı bir
  Git worktree** ve anlamlı bir çalışma dalında yürütülür:
  - `feat/<kebab-slug>` · `fix/<kebab-slug>` · `security/<kebab-slug>` · `docs/<kebab-slug>`
- **PR ve birleştirme akışı:** İş tamamlanıp zorunlu kapılardan geçtikten sonra
  çalışma dalında commit edilir, uzak çalışma dalına push edilir ve `main` dalına
  **Pull Request** açılır.
- **Worktree temizliği:** PR `main`'e birleştikten ve teslim edilen kanıtların
  birleşen `main` ağacında okunabildiği doğrulandıktan sonra ilgili worktree ve
  dal şu komutlarla temizlenir (gereksiz worktree yükü biriktirilmez):
  ```bash
  node ~/.codex/hooks/repo-guard.js cleanup --branch <branch> --json
  node ~/.codex/hooks/repo-guard.js cleanup --branch <branch> --apply
  ```
  Ardından bekleyen `codebase-memory` kaydı varsa `delete_project` + `--ack <id>`
  tamamlanır.
- **Onay sınırları:** Açık kullanıcı talebi/onayı olmadan `git push`, PR
  oluşturma/birleştirme, sistem geneli `pacman -U` kurulumu veya yayın yapılmaz.

---

## 2. Mimari Sınırlar

- **`backend/src/` (Rust çekirdeği):** Tek multi-call ikili (`cachy-ports` /
  `cachy-ports-helper`). `ss`, `ip`, `docker` CLI veya periyodik `python3` spawn
  etmez; Linux Netlink, `/proc`, `pidfd`, non-blocking `poll()`, doğrudan
  Unix-soket HTTP/1.1 ve `zbus 5` kullanır.
- **`src/qml_plugin/` (Qt6 C++ QML köprüsü — `org.cachy.ports.bridge 1.0`):**
  Plasma 6 appleti için tek süreç/D-Bus köprüsüdür. `plasma5support` ve `/bin/sh`
  kullanımı yasaktır.
- **`src/ports/package/` (Plasma 6 appleti — `org.cachy.ports`):** `lib/ScanQueue.qml`
  ve `lib/dockerHost.js` upstream ile bayt-aynı korunur. `main.qml` içindeki
  `Plasmoid.configuration` bağlamaları `CachyPanel.qml` içinden doğrudan
  ezilmez; ayar güncellemeleri sinyal ile yukarı taşınır.
- **`src/cachy_port_doctor/` (Port Doctor):** PySide6 + QtQuick host (`app.py`,
  `bridge.py`, `config.py`) ve `qml/` görünümleri. Büyük listeler (`DeviceTable`,
  `PortsView`, `MachineView`, `WatchView`, `HistoryView`) `ListView` +
  `reuseItems: true` ile sanallaştırılır.
- **`vendor/` salt-okunur referanstır:** Pinli upstream kopyalara ve
  `vendor/SHA256SUMS` dosyasına dokunulmaz (`scripts/verify-upstream` ile kilitli).

---

## 3. Güvenlik ve Gizlilik Sınırları (ihlal = bloke eden bulgu)

- **Kabuksuz yürütme:** Rust, C++ ve Python katmanlarında `sh`, `bash`,
  `shell=True` yasaktır. `CachyDbusClient::execDetached` yalnızca açık ikili
  beyaz listesini çalıştırır.
- **Sıkı QML metin ve pano sınırı:**
  - Tüm `src/**/*.qml` dosyalarındaki her `Text` öğesi `textFormat: Text.PlainText`
    taşır.
  - Plasma popup'ındaki her düzenlenebilir metin alanı yalnızca popup açıkken
    var olan bir `Loader { active: ...opened }` içindedir (Wayland pano gizliliği).
- **Dosya ve sır güvenliği:**
  - `unifi.env`, `sources.json` ve `rules.json` okumaları `O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC`
    + aynı fd üzerinde `fstat` (`S_IFREG`, `st_uid == euid`, sır dosyaları `0600`)
    ile yapılır; `metadata()` + `read_to_string()` TOCTOU deseni yasaktır.
  - Tüm HTTPS sağlayıcılarında TLS doğrulaması varsayılan olarak **açık**tır;
    proxy ve yönlendirme kapalıdır; yalnızca özel IPv4 literal host kabul edilir.
  - Sırlar, kişisel kullanıcı yolları, gerçek makine hostname/IP/DNS/MAC/süreç
    listeleri, makine önbellekleri (`mesa_shader_cache`, `*.qmlc`, `*.pkg.tar.zst`)
    repoya commit edilmez; tüm test/ekran görüntüsü fikstürleri tamamen sentetik
    ve anonim değerler kullanır.
- **Süreç ve IPC güvenliği:**
  - Sinyal gönderimi yalnız `pidfd_open` + `/proc/<pid>/stat` başlangıç zamanı +
    UID + service-manager kontrolüyle yapılır.
  - D-Bus / `QLocalServer` / HTTP girişlerinde boyut sınırı, beyaz liste ve
    URL doğrulaması (`http`/`https`, geçerli IPv4/IPv6/localhost + port `1..65535`)
    sunucu/köprü tarafında da zorlanır.

---

## 4. Zorunlu Doğrulama Kapıları

Değişiklik kapsamına göre teslim öncesi ilgili kapılar yeşil olmalıdır:

```bash
# 1. Upstream pin bütünlüğü
PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 -B scripts/verify-upstream

# 2. Rust clippy (0 uyarı) + testler + release derleme
cargo clippy --all-targets -- -D warnings
cargo test --release --locked
cargo build --release --locked

# 3. Native Qt6 C++ QML köprüsü
cmake -S src/qml_plugin -B target/qml -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build target/qml

# 4. Python + D-Bus/KRunner + Font testleri
PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 -B -m unittest discover -s tests/ports -p 'test_*.py' -v
PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 -B -m unittest discover -s tests/port_doctor -p 'test_*.py' -v
PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 -B -m unittest tests/test_font_coverage.py -v

# 5. QML testleri
QML_IMPORT_PATH="$PWD/src/qml:$PWD/target/qml" QT_QPA_PLATFORM=offscreen \
  /usr/lib/qt6/bin/qmltestrunner -input tests/qml
QML_IMPORT_PATH="$PWD/src/qml:$PWD/target/qml" QT_QPA_PLATFORM=offscreen \
  /usr/lib/qt6/bin/qmltestrunner -input tests/ports/qml

# 6. UI/görünüm değişikliklerinde offscreen ekran görüntüleri (0 uyarı)
QT_QPA_PLATFORM=offscreen PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 -B tests/ports/render/render_ports.py
QT_QPA_PLATFORM=offscreen PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 -B tests/port_doctor/render/render_doctor.py

# 7. Paketleme değişikliklerinde izole makepkg
mkdir -p /tmp/opencode/cachy-ports-build /tmp/opencode/cachy-ports-pkg
(cd packaging && BUILDDIR=/tmp/opencode/cachy-ports-build PKGDEST=/tmp/opencode/cachy-ports-pkg makepkg -f --noconfirm)
```

---

## 5. Beceri Yönlendirmesi

- Rust syscall / IPC / güvenlik / clippy işleri → `rust-systems-security`
- QML / Plasma 6 appleti / Kirigami tema / Qt6 C++ köprü işleri → `qt6-qml-plasma6`
- `PKGBUILD` / `systemd` / D-Bus / KRunner paketleme işleri → `arch-packaging`
- Güvenlik incelemesi → `security-audit` · Kod/diff incelemesi → `review-agent`
