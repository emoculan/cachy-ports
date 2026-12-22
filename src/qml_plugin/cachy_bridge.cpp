#include "cachy_bridge.h"

#include <QClipboard>
#include <QDBusConnectionInterface>
#include <QDBusMessage>
#include <QDBusPendingCall>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QGuiApplication>
#include <QProcessEnvironment>
#include <QQmlEngine>
#include <QTimer>
#include <QUrl>

#include <arpa/inet.h>
#include <cmath>
#include <cstring>

namespace {
constexpr const char *kBusName = "org.cachy.Ports1";
constexpr const char *kServicePath = "/org/cachy/Ports1";
constexpr const char *kInterface = "org.cachy.Ports1";
constexpr qsizetype kMaxProcessOutputChars = 4 * 1024 * 1024;
constexpr double kMaxExactJsInt = 9007199254740991.0; // 2^53 - 1

bool isValidDoctorPage(const QString &page) {
    return page == QLatin1String("topology")
        || page == QLatin1String("devices")
        || page == QLatin1String("ports")
        || page == QLatin1String("services")
        || page == QLatin1String("machine")
        || page == QLatin1String("watch")
        || page == QLatin1String("history")
        || page == QLatin1String("settings");
}

bool isSafeLocalIpv4Bytes(const unsigned char oct[4]) {
    return oct[0] == 127
        || oct[0] == 10
        || (oct[0] == 172 && oct[1] >= 16 && oct[1] <= 31)
        || (oct[0] == 192 && oct[1] == 168)
        || (oct[0] == 169 && oct[1] == 254)
        || (oct[0] == 100 && oct[1] >= 64 && oct[1] <= 127);
}

bool isSafeLocalHost(const QString &host, bool bracketedV6) {
    if (!bracketedV6 && host == QLatin1String("localhost")) {
        return true;
    }
    const QByteArray raw = host.toUtf8();
    if (raw.isEmpty() || raw.contains('\0')) {
        return false;
    }
    if (!bracketedV6) {
        struct in_addr v4 {};
        if (inet_pton(AF_INET, raw.constData(), &v4) == 1) {
            unsigned char oct[4];
            std::memcpy(oct, &v4, 4);
            return isSafeLocalIpv4Bytes(oct);
        }
        return false;
    }
    struct in6_addr v6 {};
    if (inet_pton(AF_INET6, raw.constData(), &v6) == 1) {
        const unsigned char *b = v6.s6_addr;
        // Loopback ::1
        bool isLoopback = (b[15] == 1);
        for (int i = 0; i < 15 && isLoopback; ++i) {
            if (b[i] != 0) isLoopback = false;
        }
        if (isLoopback) {
            return true;
        }
        // ULA fc00::/7 or Link-local fe80::/10
        if ((b[0] & 0xfe) == 0xfc || (b[0] == 0xfe && (b[1] & 0xc0) == 0x80)) {
            return true;
        }
        // IPv4-mapped ::ffff:a.b.c.d
        bool isV4Mapped = (b[10] == 0xff && b[11] == 0xff);
        for (int i = 0; i < 10 && isV4Mapped; ++i) {
            if (b[i] != 0) isV4Mapped = false;
        }
        if (isV4Mapped) {
            return isSafeLocalIpv4Bytes(&b[12]);
        }
    }
    return false;
}

bool isSafeLocalHttpUrl(const QString &raw) {
    QString rest;
    if (raw.startsWith(QLatin1String("http://"))) {
        rest = raw.mid(7);
    } else if (raw.startsWith(QLatin1String("https://"))) {
        rest = raw.mid(8);
    } else {
        return false;
    }
    if (rest.isEmpty()) {
        return false;
    }
    for (QChar ch : rest) {
        const ushort uc = ch.unicode();
        if (uc < 0x20 || uc == 0x7f || ch.isSpace()
            || ch == QLatin1Char('@') || ch == QLatin1Char('/') || ch == QLatin1Char('\\')
            || ch == QLatin1Char('?') || ch == QLatin1Char('#')
            || ch == QLatin1Char('%') || ch == QLatin1Char(';')) {
            return false;
        }
    }
    const bool bracketedV6 = rest.startsWith(QLatin1Char('['));
    QString rawHost;
    QString portStr;
    if (bracketedV6) {
        const qsizetype closeIdx = rest.indexOf(QLatin1String("]:"));
        if (closeIdx <= 1) {
            return false;
        }
        rawHost = rest.mid(1, closeIdx - 1);
        portStr = rest.mid(closeIdx + 2);
    } else {
        const qsizetype colonIdx = rest.lastIndexOf(QLatin1Char(':'));
        if (colonIdx <= 0) {
            return false;
        }
        rawHost = rest.left(colonIdx);
        portStr = rest.mid(colonIdx + 1);
    }
    if (portStr.isEmpty() || portStr.size() > 5 || portStr.startsWith(QLatin1Char('0'))) {
        return false;
    }
    for (QChar ch : portStr) {
        if (ch < QLatin1Char('0') || ch > QLatin1Char('9')) {
            return false;
        }
    }
    bool portOk = false;
    const int port = portStr.toInt(&portOk, 10);
    if (!portOk || port < 1 || port > 65535) {
        return false;
    }
    const QUrl url(raw, QUrl::StrictMode);
    if (!url.isValid() || url.isRelative() || url.port(-1) != port
        || !url.userInfo().isEmpty() || !url.path().isEmpty() || url.hasQuery() || url.hasFragment()) {
        return false;
    }
    // Validate the unnormalized raw host directly (never QUrl::host()) so octal,
    // hex, or shorthand IPv4 notations cannot be normalized into local addresses.
    return isSafeLocalHost(rawHost, bracketedV6);
}
} // namespace

// ------------------------------------------------------------------ CachyNativeProcess

CachyNativeProcess::CachyNativeProcess(QObject *parent)
    : QObject(parent) {}

CachyNativeProcess::~CachyNativeProcess() {
    m_proc = nullptr;
    const auto children = findChildren<QProcess *>(Qt::FindDirectChildrenOnly);
    for (QProcess *proc : children) {
        proc->disconnect(this);
        proc->disconnect(proc);
        if (proc->state() != QProcess::NotRunning) {
            proc->kill();
            proc->waitForFinished(500);
        }
        delete proc;
    }
}

void CachyNativeProcess::detachProcess(QProcess *proc, int stopSignal) {
    if (!proc) {
        return;
    }
    proc->disconnect(this);
    if (proc->state() == QProcess::NotRunning) {
        proc->deleteLater();
        return;
    }
    // Never schedule deleteLater() while QProcess is still running (which would
    // block up to 30 s inside ~QProcess() on the GUI thread); let finished reap it.
    connect(proc, &QProcess::finished, proc, &QObject::deleteLater);
    connect(proc, &QProcess::errorOccurred, proc, [proc](QProcess::ProcessError err) {
        if (err == QProcess::FailedToStart) {
            proc->deleteLater();
        }
    });
    if (stopSignal == 9) {
        proc->kill();
    } else if (stopSignal > 0) {
        proc->terminate();
        QTimer::singleShot(3000, proc, [proc]() {
            if (proc->state() != QProcess::NotRunning) {
                proc->kill();
            }
        });
    }
}

void CachyNativeProcess::setCommand(const QVariantList &cmd) {
    if (m_command == cmd) {
        return;
    }
    m_command = cmd;
    emit commandChanged();
}

void CachyNativeProcess::setClearEnvironment(bool value) {
    if (m_clearEnvironment == value) {
        return;
    }
    m_clearEnvironment = value;
    emit clearEnvironmentChanged();
}

void CachyNativeProcess::setEnvironment(const QVariantMap &env) {
    if (m_environment == env) {
        return;
    }
    m_environment = env;
    emit environmentChanged();
}

void CachyNativeProcess::setRunning(bool value) {
    if (m_running == value) {
        return;
    }
    if (value) {
        startProcess();
    } else {
        signal(9);
    }
}

void CachyNativeProcess::startProcess() {
    if (m_proc) {
        QProcess *old = m_proc;
        m_proc = nullptr;
        detachProcess(old, 9);
    }

    m_stdout.clear();
    m_stderr.clear();
    m_stdoutDecoder.resetState();
    m_stderrDecoder.resetState();
    m_exitCode = 0;
    m_exitStatus = 0;
    m_aborted = false;
    emit stdoutTextChanged();
    emit stderrTextChanged();
    emit exitCodeChanged();
    emit exitStatusChanged();

    m_running = true;
    emit runningChanged();

    QStringList argv;
    argv.reserve(m_command.size());
    for (const QVariant &item : m_command) {
        argv.append(item.toString());
    }

    if (argv.isEmpty() || argv.first().isEmpty()) {
        m_stderr = QStringLiteral("empty command");
        emit stderrTextChanged();
        QTimer::singleShot(0, this, [this]() {
            if (m_running) {
                finishProcess(127, 0);
            }
        });
        return;
    }

    auto *proc = new QProcess(this);
    proc->setProcessChannelMode(QProcess::SeparateChannels);

    QProcessEnvironment env = m_clearEnvironment
        ? QProcessEnvironment()
        : QProcessEnvironment::systemEnvironment();
    for (auto it = m_environment.cbegin(); it != m_environment.cend(); ++it) {
        env.insert(it.key(), it.value().toString());
    }
    proc->setProcessEnvironment(env);

    auto abortOnCap = [this, proc]() {
        m_aborted = true;
        m_stdout.clear();
        m_stderr = QStringLiteral("process stdout exceeded 4 MiB safety limit");
        emit stdoutTextChanged();
        emit stderrTextChanged();
        if (m_proc == proc) {
            m_proc = nullptr;
        }
        detachProcess(proc, 9);
        finishProcess(137, 1);
    };

    auto appendStdoutCapped = [this, abortOnCap](const QByteArray &raw, bool eof) -> bool {
        if (m_aborted) {
            return true;
        }
        if (raw.size() > kMaxProcessOutputChars) {
            abortOnCap();
            return false;
        }
        QString chunk;
        if (!raw.isEmpty()) {
            chunk = m_stdoutDecoder.decode(raw);
        }
        if (eof) {
#if QT_VERSION >= QT_VERSION_CHECK(6, 11, 0)
            QChar tail[8];
            const auto fin = m_stdoutDecoder.finalize(tail, 8);
            if (fin.next > tail) {
                chunk.append(QChar::ReplacementCharacter);
            }
#endif
        }
        if (chunk.isEmpty()) {
            return true;
        }
        if (m_stdout.size() + chunk.size() > kMaxProcessOutputChars) {
            abortOnCap();
            return false;
        }
        m_stdout.append(chunk);
        emit stdoutTextChanged();
        emit stdoutChunk(chunk);
        return true;
    };

    auto appendStderrCapped = [this](const QByteArray &raw, bool eof) {
        if (m_aborted || m_stderr.size() >= kMaxProcessOutputChars) {
            return;
        }
        QString chunk;
        if (!raw.isEmpty()) {
            chunk = m_stderrDecoder.decode(raw);
        }
        if (eof) {
#if QT_VERSION >= QT_VERSION_CHECK(6, 11, 0)
            QChar tail[8];
            const auto fin = m_stderrDecoder.finalize(tail, 8);
            if (fin.next > tail) {
                chunk.append(QChar::ReplacementCharacter);
            }
#endif
        }
        if (chunk.isEmpty()) {
            return;
        }
        const qsizetype remaining = kMaxProcessOutputChars - m_stderr.size();
        m_stderr.append(chunk.left(remaining));
        emit stderrTextChanged();
    };

    connect(proc, &QProcess::readyReadStandardOutput, this, [this, proc, appendStdoutCapped]() {
        if (proc != m_proc || m_aborted) return;
        appendStdoutCapped(proc->readAllStandardOutput(), false);
    });

    connect(proc, &QProcess::readyReadStandardError, this, [this, proc, appendStderrCapped]() {
        if (proc != m_proc || m_aborted) return;
        appendStderrCapped(proc->readAllStandardError(), false);
    });

    connect(proc, &QProcess::finished, this, [this, proc, appendStdoutCapped, appendStderrCapped](int code, QProcess::ExitStatus status) {
        if (proc != m_proc) return;
        if (!appendStdoutCapped(proc->readAllStandardOutput(), true)) {
            return;
        }
        appendStderrCapped(proc->readAllStandardError(), true);
        finishProcess(code, status == QProcess::NormalExit ? 0 : 1);
    });

    connect(proc, &QProcess::errorOccurred, this, [this, proc](QProcess::ProcessError err) {
        if (proc != m_proc) return;
        if (err == QProcess::FailedToStart) {
            m_stderr = proc->errorString();
            emit stderrTextChanged();
            finishProcess(127, 0);
        }
    });

    m_proc = proc;
    const QString program = argv.takeFirst();
    proc->start(program, argv);
}

void CachyNativeProcess::signal(int signum) {
    if (!m_running) {
        return;
    }
    m_aborted = true;
    if (m_proc) {
        QProcess *proc = m_proc;
        m_proc = nullptr;
        detachProcess(proc, signum);
    }
    m_stdout.clear();
    emit stdoutTextChanged();
    finishProcess(137, 0);
}

void CachyNativeProcess::finishProcess(int code, int status) {
    if (!m_running) {
        return;
    }
    if (m_proc) {
        QProcess *proc = m_proc;
        m_proc = nullptr;
        detachProcess(proc, 0);
    }
    m_exitCode = code;
    m_exitStatus = status;
    emit exitCodeChanged();
    emit exitStatusChanged();
    emit exited(code, status);
    if (m_running) {
        m_running = false;
        emit runningChanged();
    }
}

// ------------------------------------------------------------------ CachyDbusClient

CachyDbusClient::CachyDbusClient(QObject *parent)
    : QObject(parent) {
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (bus.isConnected()) {
        m_watcher = new QDBusServiceWatcher(
            QString::fromLatin1(kBusName),
            bus,
            QDBusServiceWatcher::WatchForRegistration | QDBusServiceWatcher::WatchForUnregistration,
            this);
        connect(m_watcher, &QDBusServiceWatcher::serviceRegistered, this, &CachyDbusClient::refreshAvailability);
        connect(m_watcher, &QDBusServiceWatcher::serviceUnregistered, this, &CachyDbusClient::refreshAvailability);

        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kServicePath),
            QString::fromLatin1(kInterface),
            QStringLiteral("PortsChanged"),
            this,
            SLOT(onPortsChangedSignal(QString)));

        refreshAvailability();
    }
}

void CachyDbusClient::refreshAvailability() {
    QDBusConnection bus = QDBusConnection::sessionBus();
    bool avail = false;
    if (bus.isConnected() && bus.interface()) {
        auto reply = bus.interface()->isServiceRegistered(QString::fromLatin1(kBusName));
        avail = reply.isValid() && reply.value();
    }
    if (avail != m_daemonAvailable) {
        m_daemonAvailable = avail;
        emit daemonAvailableChanged();
    }
}

void CachyDbusClient::onPortsChangedSignal(const QString &payloadJson) {
    emit portsChanged(payloadJson);
}

void CachyDbusClient::requestScan(bool includeUdp, bool includeDocker, const QString &ignoredPorts) {
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        emit scanFinished(QString(), false);
        return;
    }
    QDBusMessage call = QDBusMessage::createMethodCall(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kServicePath),
        QString::fromLatin1(kInterface),
        QStringLiteral("ScanPorts"));
    call << includeUdp << includeDocker << ignoredPorts;
    auto *watcher = new QDBusPendingCallWatcher(bus.asyncCall(call, 15000), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, watcher]() {
        QDBusPendingReply<QString> reply = *watcher;
        watcher->deleteLater();
        if (reply.isValid()) {
            emit scanFinished(reply.value(), true);
        } else {
            emit scanFinished(QString(), false);
        }
    });
}

void CachyDbusClient::signalProcess(int pid, double startTicks, const QString &sig) {
    if (pid <= 1 || !std::isfinite(startTicks) || startTicks < 1.0 || startTicks > kMaxExactJsInt
        || (sig != QLatin1String("term") && sig != QLatin1String("kill"))) {
        emit actionFinished(QStringLiteral("{\"ok\":false,\"error\":\"Refusing an unexpected process identity.\"}"), true);
        return;
    }
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        emit actionFinished(QString(), false);
        return;
    }
    QDBusMessage call = QDBusMessage::createMethodCall(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kServicePath),
        QString::fromLatin1(kInterface),
        QStringLiteral("SignalProcess"));
    call << static_cast<qint32>(pid) << static_cast<quint64>(startTicks) << sig;
    auto *watcher = new QDBusPendingCallWatcher(bus.asyncCall(call, 20000), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, watcher]() {
        QDBusPendingReply<QString> reply = *watcher;
        watcher->deleteLater();
        emit actionFinished(reply.isValid() ? reply.value() : QString(), reply.isValid());
    });
}

void CachyDbusClient::stopContainer(const QString &containerId) {
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        emit actionFinished(QString(), false);
        return;
    }
    QDBusMessage call = QDBusMessage::createMethodCall(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kServicePath),
        QString::fromLatin1(kInterface),
        QStringLiteral("StopContainer"));
    call << containerId;
    auto *watcher = new QDBusPendingCallWatcher(bus.asyncCall(call, 35000), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, watcher]() {
        QDBusPendingReply<QString> reply = *watcher;
        watcher->deleteLater();
        emit actionFinished(reply.isValid() ? reply.value() : QString(), reply.isValid());
    });
}

void CachyDbusClient::controlUserService(const QString &unit, const QString &action) {
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        emit actionFinished(QString(), false);
        return;
    }
    QDBusMessage call = QDBusMessage::createMethodCall(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kServicePath),
        QString::fromLatin1(kInterface),
        QStringLiteral("ControlUserService"));
    call << unit << action;
    auto *watcher = new QDBusPendingCallWatcher(bus.asyncCall(call, 20000), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, watcher]() {
        QDBusPendingReply<QString> reply = *watcher;
        watcher->deleteLater();
        emit actionFinished(reply.isValid() ? reply.value() : QString(), reply.isValid());
    });
}

void CachyDbusClient::openPortDoctor(const QString &page, const QString &search) {
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (m_daemonAvailable && bus.isConnected()) {
        QDBusMessage call = QDBusMessage::createMethodCall(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kServicePath),
            QString::fromLatin1(kInterface),
            QStringLiteral("OpenPortDoctor"));
        call << page << search;
        bus.asyncCall(call, 5000);
        return;
    }
    QVariantList argv;
    argv << QStringLiteral("/usr/bin/cachy-port-doctor");
    if (!page.isEmpty()) {
        argv << QStringLiteral("--page") << page;
    }
    if (!search.isEmpty()) {
        argv << QStringLiteral("--search") << search;
    }
    execDetached(argv);
}

void CachyDbusClient::setConfig(const QString &plugin, const QString &key, const QString &value) {
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        emit configSetFinished(key, QString(), false);
        return;
    }
    QDBusMessage call = QDBusMessage::createMethodCall(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kServicePath),
        QString::fromLatin1(kInterface),
        QStringLiteral("SetConfig"));
    call << plugin << key << value;
    auto *watcher = new QDBusPendingCallWatcher(bus.asyncCall(call, 10000), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, key, watcher]() {
        QDBusPendingReply<QString> reply = *watcher;
        watcher->deleteLater();
        emit configSetFinished(key, reply.isValid() ? reply.value() : QString(), reply.isValid());
    });
}

void CachyDbusClient::notify(const QString &summary, const QString &body, int urgency) {
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) return;
    QDBusMessage call = QDBusMessage::createMethodCall(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kServicePath),
        QString::fromLatin1(kInterface),
        QStringLiteral("Notify"));
    call << summary << body << static_cast<quint8>(qBound(0, urgency, 2));
    bus.asyncCall(call, 5000);
}

QString CachyDbusClient::envVar(const QString &name) const {
    return qEnvironmentVariable(name.toUtf8().constData());
}

bool CachyDbusClient::copyText(const QString &text) const {
    if (text.isEmpty()) {
        return false;
    }
    QClipboard *cb = QGuiApplication::clipboard();
    if (!cb) {
        return false;
    }
    cb->setText(text);
    return true;
}

bool CachyDbusClient::execDetached(const QVariantList &argv) const {
    if (argv.isEmpty()) {
        return false;
    }
    QStringList args;
    args.reserve(argv.size());
    for (const QVariant &v : argv) {
        args.append(v.toString());
    }
    const QString program = args.takeFirst();
    if (program == QLatin1String("/usr/bin/xdg-open")) {
        if (args.size() != 1 || !isSafeLocalHttpUrl(args.first())) {
            return false;
        }
        return QProcess::startDetached(program, args);
    }
    if (program == QLatin1String("/usr/bin/wl-copy")) {
        if (args.size() != 1 || args.first().isEmpty()) {
            return false;
        }
        return QProcess::startDetached(program, {QStringLiteral("--"), args.first()});
    }
    if (program == QLatin1String("/usr/bin/cachy-port-doctor")) {
        QStringList clean;
        for (qsizetype i = 0; i < args.size(); ++i) {
            if (args[i] == QLatin1String("--page") && i + 1 < args.size()) {
                const QString page = args[++i];
                if (!isValidDoctorPage(page)) {
                    return false;
                }
                clean << QStringLiteral("--page") << page;
            } else if (args[i] == QLatin1String("--search") && i + 1 < args.size()) {
                const QString search = args[++i].left(128);
                clean << QStringLiteral("--search") << search;
            } else {
                return false;
            }
        }
        return QProcess::startDetached(program, clean);
    }
    if (program == QLatin1String("/usr/bin/cachy-ports")) {
        if (args.size() == 4
            && args[0] == QLatin1String("set")
            && args[1] == QLatin1String("dev.reuk.ports")
            && (args[2] == QLatin1String("ignoredPorts") || args[2] == QLatin1String("hiddenNames"))) {
            return QProcess::startDetached(program, args);
        }
        return false;
    }
    return false;
}

// ------------------------------------------------------------------ Plugin registration

void CachyPortsBridgePlugin::registerTypes(const char *uri) {
    qmlRegisterType<CachyNativeProcess>(uri, 1, 0, "CachyNativeProcess");
    qmlRegisterType<CachyDbusClient>(uri, 1, 0, "CachyDbusClient");
}
