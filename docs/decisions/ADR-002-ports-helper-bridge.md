# ADR-002 — Ports helper process bridge (Plasma5Support.DataSource)

- Tarih: 2026-12-19
- Durum: Kabul edildi

## Bağlam

Upstream `Panel.qml` `Quickshell.Io.Process` + `StdioCollector` kullanır:
`command` (argv dizisi), `clearEnvironment`/`environment`, `running`,
`stdout` toplayıcısı, `exited(exitCode, exitStatus)` ve `signal(9)`.
Plasma QML'de `Quickshell.Io` yoktur; `Plasma5Support.DataSource` executable
engine `/bin/sh -c` ile komut çalıştırır ve çıktıyı iş bitiminde
`{"stdout", "stderr", "exit code", "exit status"}` olarak verir.

## Karar

1. `bin/ports.py` **değiştirilmeden** kalır; QML'in ürettiği argv
   (`scan --ignore=... [--udp] [--no-docker]`, `signal ...`, `stop ...`)
   `scripts/cachy-ports-helper` sarmalayıcısına verilir.
2. Sarmalayıcı:
   - ortamı upstream `lib/dockerHost.js` `helperEnvironment()` ile aynı beyaz
     listeye indirger (`PATH=/usr/bin:/bin`, `LC_ALL=C`; yalnız yerel
     `unix://` `DOCKER_HOST` veya `DOCKER_CONTEXT`/`DOCKER_CONFIG`);
   - `/usr/bin/python3 -I -B <ports.py> ...` çalıştırır (argv-only, shell yok);
   - 40 sn tarama / 50 sn eylem deadline'ı ve 2 MiB stdout sınırını uygular,
     ihlalde süreç grubunu `SIGKILL` ile öldürür ve panelin beklediği JSON
     hata metinlerini yazar (`{"error": ...}` / `{"ok": false, "error": ...}`).
3. `HelperProcess.qml` `Plasma5Support.DataSource` üzerinde upstream
   `Process`+`StdioCollector` sözleşmesini sağlar: `command` (argv dizisi),
   `running` (yazılabilir), `clearEnvironment`/`environment`, `stdout:
   StdioCollector { waitForEnd; text; onDataChanged; onStreamFinished }`,
   `exited(code, status)` sırası `dataChanged → streamFinished → exited →
   running=false`.
4. `signal(9)` DataSource altındaki shell'i hedefleyemediği için çağrı yerel
   olarak bitirilir (collector akışı kapatılır, `exited`, `running=false`);
   gerçek yardımcı süreci sarmalayıcının kendi deadline/cap'i durdurur. Her
   çalıştırma komutu benzersiz bir no-op önek ile başlatılır, böylece iptal
   edilen eski bir DataSource kaynağı yeni çalıştırmayla çakışmaz.
5. `open`/`copy` için `Quickshell.execDetached` yerine aynı DataSource
   üzerinden oturum ortamıyla `/usr/bin/xdg-open` / `/usr/bin/wl-copy`
   başlatılır (hata sessiz).

## Sonuçlar

- Derlenmiş C++ eklenti gerekmez; `plasmashell` içinde ek bağımlılık yoktur.
- DataSource çıktısı iş sonunda geldiği için collector `onDataChanged`
  akış sırasında değil bitişte tetiklenir; `waitForEnd: true` kullanımıyla
  upstream davranışı korunur.
- `signal(9)` sonrası sarmalayıcı süreci kısa süre daha yaşayabilir; çıktısı
  yeni çalıştırmaya karışmayacak şekilde yok sayılır.

## Kanıt

- `tests/ports/test_helper.py` (19 test: env beyaz listesi, argv, deadline,
  2 MiB cap, çıkış kodu, süreç grubu öldürme, `-I -B`).
- `tests/ports/qml/tst_helper_process.qml` (7 test: argv quote, env, olay
  sırası, `signal(9)` yerel bitiş ve geç çıktının yok sayılması).
- `docs/evidence/ports-python-tests.log`, `docs/evidence/ports-qml-tests.log`.
